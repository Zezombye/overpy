/*
 * This file is part of OverPy (https://github.com/Zezombye/overpy).
 * Copyright (c) 2019 Zezombye.
 *
 * This program is free software: you can redistribute it and/or modify
 * it under the terms of the GNU General Public License as published by
 * the Free Software Foundation, version 3.
 *
 * This program is distributed in the hope that it will be useful, but
 * WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the GNU
 * General Public License for more details.
 *
 * You should have received a copy of the GNU General Public License
 * along with this program. If not, see <http://www.gnu.org/licenses/>.
 */

//! Port of src/utils/logging.ts.
//!
//! Error model: the TS code throws an `OpyError` from `this.error(...)` (typed `never`) deep inside the
//! compiler, and catches it at the API boundary (and in a few try/catch blocks). The Rust port uses
//! `Result`: every function that can raise an OpyError returns `OpyResult<T>`, `self.error(...)` builds the
//! error (`return Err(self.error(...))`), and `?` propagates it. Panics are only used for internal bugs
//! (the equivalent of JS TypeErrors), which keeps the error model working on wasm32, where panics abort.

use std::fmt;

use crate::compiler::tokenizer::Token;
use crate::global_vars::{g, DEBUG_MODE};
use crate::god_classes::OverPyCompiler;
use crate::types::{CompilationDiagnostic, FileStack, FileStackMember, Severity, Type};
use crate::utils::ast::Ast;
use crate::utils::other::tab_level;
use crate::utils::strings::escape_string;

#[derive(Clone, Debug)]
pub struct OpyError {
    pub message: String,
    pub file_stack: Option<FileStack>,
    pub severity: Severity,
}

impl OpyError {
    pub fn new(message: impl Into<String>, file_stack: Option<FileStack>) -> OpyError {
        OpyError { message: message.into(), file_stack, severity: Severity::Error }
    }
    pub fn to_diagnostic(&self) -> CompilationDiagnostic {
        CompilationDiagnostic { message: self.message.clone(), file_stack: self.file_stack.clone(), severity: Severity::Error }
    }
}

impl fmt::Display for OpyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for OpyError {}

pub type OpyResult<T> = Result<T, OpyError>;

/// Builds an OpyError when no compiler instance is at hand (the TS code used `ast.compiler.error(...)` in such
/// places). Usage: `return Err(opy_error(...))`.
pub fn opy_error(message: &str, file_stack: Option<&FileStack>) -> OpyError {
    let mut err = message.to_string();
    err += &display_file_stack(file_stack);
    OpyError::new(err, file_stack.cloned())
}

impl OverPyCompiler {
    //Logging stuff
    /// `this.error(str, fileStackOverride?)`: builds the error (and sets `this.fileStack` like the TS code).
    /// Usage: `return Err(self.error(...))`, or `.ok_or_else(|| self.error(...))?`.
    pub fn error(&self, str: &str, file_stack_override: Option<&FileStack>) -> OpyError {
        if let Some(fs) = file_stack_override {
            self.set_file_stack(fs.clone());
        }
        let file_stack = self.file_stack();
        let mut err = String::new();
        err += str;
        err += &display_file_stack(Some(&file_stack));
        OpyError::new(err, Some(file_stack))
    }

    pub fn warn(&self, warn_type: &str, message: &str, file_stack_override: Option<&FileStack>) {
        let mut warning = format!("{} ({})", message, warn_type);
        let file_stack = match file_stack_override {
            Some(fs) => fs.clone(),
            None => self.file_stack(),
        };
        warning += &display_file_stack(Some(&file_stack));

        if !self.is_decompiler {
            let suppressed = self.suppressed_warning_types.borrow().iter().any(|x| x == warn_type) || self.globally_suppressed_warning_types.borrow().iter().any(|x| x == warn_type);
            if suppressed {
                self.hidden_warnings.borrow_mut().push(warning);
                return;
            }
        }

        //console.warn
        eprintln!("{}", warning);
        self.encountered_warnings.borrow_mut().push(CompilationDiagnostic { message: warning, file_stack: Some(file_stack), severity: Severity::Warning });
    }

    /// `this.debug(data)`
    pub fn debug(&self, data: &str) {
        debug(data);
    }

    pub fn get_type_check_failed_message(&self, content: &Ast, arg_nb: usize, expected_type: &Type, received: &Ast) -> OpyResult<String> {
        let func_display_name = function_name_to_string(content);
        let arg_kind = if func_display_name.starts_with("operator ") { "operand" } else { "argument" };

        let received_func_name = function_name_to_string(received);

        Ok(format!(
            "Expected type '{}' for the {} {} of {}, but got {} of type '{}'",
            self.type_to_string(expected_type)?,
            nth_of_number(arg_nb + 1),
            arg_kind,
            func_display_name,
            received_func_name,
            self.type_to_string(&Type::name(received.type_().js_to_string()))?
        ))
    }

    pub fn type_to_string(&self, type_: &Type) -> OpyResult<String> {
        Ok(match type_ {
            Type::Name(n) => n.to_string(),
            Type::Union(v) => v.iter().map(|x| self.type_to_string(x)).collect::<OpyResult<Vec<_>>>()?.join(" | "),
            Type::Obj(key, value) => {
                if &**key == "Array" {
                    if matches!(**value, Type::Union(_)) {
                        return Err(self.error("Can't pass an array to typeToString()", None));
                    }
                    format!("{}[]", self.type_to_string(value)?)
                } else if ["Vector", "Direction", "Position", "Velocity"].contains(&&**key) {
                    match &**value {
                        Type::Union(components) => format!("{}[{}]", key, components.iter().map(|x| self.type_to_string(x)).collect::<OpyResult<Vec<_>>>()?.join(", ")),
                        _ => return Err(self.error("Unexpected singular type when stringifying a vector type", None)),
                    }
                } else {
                    return Err(self.error(&format!("Could not display type '{}'", type_.to_json().stringify()), None));
                }
            }
        })
    }

    /// Returns the file stack spanning from the first to the last token of `tokens[start..end]`.
    /// TS: `getFileStackRange(tokens, start = 0, end = tokens.length)`; callers pass the defaults explicitly.
    pub fn get_file_stack_range(&self, tokens: &[Token], start: usize, end: usize) -> OpyResult<FileStack> {
        if end <= start {
            return Err(self.error("Cannot get file stack range from an empty array of tokens, please report to Zezombye", None));
        }
        //Only the last member is modified, so shallow copy the stack and only copy that member.
        let first_token_filestack = &tokens[start].file_stack;
        let last_index = first_token_filestack.len() - 1;
        let mut result = first_token_filestack.clone();
        let last_token_filestack = tokens[end - 1].file_stack.last().expect("token without file stack");
        result[last_index].end_line = last_token_filestack.end_line;
        result[last_index].end_col = last_token_filestack.end_col;
        Ok(result)
    }
}

pub fn debug(data: &str) {
    if DEBUG_MODE {
        eprintln!("DEBUG: {}", data);
    }
}

/// `this.isTypeSuitable("StringLiteral", type, valueTypeIsSuitable)` without needing a compiler instance.
/// "StringLiteral" is not a child of "Object", so the special "Value" type is never suitable for it.
fn is_string_literal_type(type_: &Type) -> bool {
    match type_ {
        Type::Name(n) => g().type_matrix_sets.get("StringLiteral").map(|s| s.contains(&**n)).unwrap_or(false),
        Type::Union(v) => v.iter().all(is_string_literal_type),
        Type::Obj(_, _) => false,
    }
}

pub fn function_name_to_string(content: &Ast) -> String {
    let func_to_operator_mapping: &[(&str, &str)] = &[
        ("__add__", "'+' or '+='"),
        ("__and__", "'and'"),
        ("__arrayContains__", "'in'"),
        ("__assignTo__", "'='"),
        ("__divide__", "'/' or '/='"),
        ("__equals__", "'=='"),
        ("__inequals__", "'!='"),
        ("__greaterThan__", "'>'"),
        ("__greaterThanOrEquals__", "'>='"),
        ("__lessThan__", "'<'"),
        ("__lessThanOrEquals__", "'<='"),
        ("__modulo__", "'%' or '%='"),
        ("__multiply__", "'*' or '*='"),
        ("__not__", "'not'"),
        ("__or__", "'or'"),
        ("__raiseToPower__", "'**' or '**='"),
        ("__subtract__", "'-' or '-='"),
        //todo
    ];

    let func_to_display_mapping: &[(&str, &str)] = &[
        ("__chase__", "chase"),
        ("__raycast__", "raycast"),
        ("__all__", "all"),
        ("__any__", "any"),
        ("__createWorkshopSetting__", "createWorkshopSetting"),
        ("__xComponentOf__", ".x"),
        ("__yComponentOf__", ".y"),
        ("__zComponentOf__", ".z"),
    ];

    //JS: content.originalName || content.name
    let func_name = match content.original_name() {
        Some(n) if !n.is_empty() => n,
        _ => content.name().to_string(),
    };

    if let Some((_, op)) = func_to_operator_mapping.iter().find(|(k, _)| *k == func_name) {
        format!("operator {}", op)
    } else if let Some((_, disp)) = func_to_display_mapping.iter().find(|(k, _)| *k == func_name) {
        format!("function '{}'", disp)
    } else if is_string_literal_type(&content.type_()) {
        format!("string {}", escape_string(&func_name, false))
    } else if func_name == "__number__" {
        format!("number '{}'", crate::js::num_to_str(content.arg(0).num_value()))
    } else if func_name == "__globalVar__" {
        format!("global variable '{}'", content.arg(0).name())
    } else if func_name == "__playerVar__" {
        format!("player variable '{}'", content.arg(1).name())
    } else if ["__button__", "__color__", "__hero__", "__map__", "__gamemode__", "__team__"].contains(&func_name.as_str()) {
        format!("enum '{}'", content.type_().js_to_string())
    } else {
        format!("function '{}'", func_name)
    }
}

pub fn nth_of_number(nb: usize) -> String {
    match nb {
        1 => "1st".to_string(),
        2 => "2nd".to_string(),
        3 => "3rd".to_string(),
        _ => format!("{}th", nb),
    }
}

/// `astToString(ast, nbTabs = 0)`
pub fn ast_to_string(ast: &Ast, nb_tabs: usize) -> String {
    let mut result = String::new();
    let name = ast.name();
    result += &(if is_string_literal_type(&ast.type_()) { escape_string(&name, false) } else { name.to_string() });
    let args = ast.args();
    if !args.is_empty() {
        result += &format!("({})", args.iter().map(|x| ast_to_string(x, 0)).collect::<Vec<_>>().join(", "));
    }
    let children = ast.children();
    if !children.is_empty() {
        result += ":\n";
        for child in children.iter() {
            result += &format!("{}{}\n", tab_level(nb_tabs + 1, false), ast_to_string(child, nb_tabs + 1));
        }
    }
    result
}

pub fn display_file_stack(file_stack: Option<&FileStack>) -> String {
    let file_stack = match file_stack {
        Some(fs) if !fs.is_empty() => fs,
        _ => return String::new(),
    };
    let mut result = String::new();
    for file in file_stack.iter().rev() {
        result += "\n    | ";
        if let (Some(line), Some(col)) = (file.start_line, file.start_col) {
            result += &format!("line {}, col {}, ", line, col);
        }
        result += &format!("at {}", file.name);
    }
    result
}

pub fn get_internal_file_stack() -> FileStack {
    vec![FileStackMember::script("<internal>", None, None, None)].into()
}
