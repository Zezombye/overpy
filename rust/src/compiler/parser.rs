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

//! Port of src/compiler/parser.ts.

use crate::fxhash::{FxHashMap as HashMap, FxHashSet as HashSet};
use std::sync::OnceLock;

use crate::compiler::tokenizer::current_base_path;
use crate::global_vars::{big_letters_mapping, BIG_LETTERS_MAPPINGS, CASE_SENSITIVE_REPLACEMENTS, OPERATOR_PRECEDENCE, RESERVED_MEMBER_NAMES};
use crate::prelude::*;
use crate::utils::ast::{are_asts_always_equal, replace_function_in_ast};
use crate::utils::logging::{debug, function_name_to_string, get_internal_file_stack};
use crate::utils::other::is_number;
use crate::utils::strings::{escape_string, get_utf8_length};
use crate::utils::tokens::disp_tokens;

/// `builtInEnumNameToAstInfo[name]`, as `(name, type)`.
pub fn built_in_enum_name_to_ast_info(name: &str) -> Option<(&'static str, &'static str)> {
    match name {
        "Hero" => Some(("__hero__", "HeroLiteral")),
        "Map" => Some(("__map__", "MapLiteral")),
        "Gamemode" => Some(("__gamemode__", "GamemodeLiteral")),
        "Team" => Some(("__team__", "TeamLiteral")),
        "Button" => Some(("__button__", "ButtonLiteral")),
        "Color" => Some(("__color__", "ColorLiteral")),
        _ => None,
    }
}

/// `kwargs` of parse/parseRange/parseString (`Record<string, any>` in the TS code, where only these keys are used).
#[derive(Clone, Debug, Default)]
pub struct ParseKwargs {
    /// `minOperatorPrecedence` (None = undefined, defaults to 1)
    pub min_operator_precedence: Option<i64>,
    /// `isDictKey`: the expression is the key of a dictionary
    pub is_dict_key: bool,
    /// `disableTranslation`: the 't' string modifier cannot be used
    pub disable_translation: bool,
}

struct OperatorTables {
    /// operatorPrecedenceKeys / operatorPrecedenceMap
    operator_precedence_map: HashMap<&'static str, i64>,
    max_operator_precedence: i64,
    if_precedence: i64,
    //Unary plus/minus are not in operatorPrecedence; their precedence is between "%" and "**"
    unary_plus_minus_precedence: i64,
    //Template for the per-precedence operator positions in parseRange (copied at each call)
    no_operator_positions: Vec<i64>,
}

//Lazily initialized, as globalVars may not be evaluated yet when this module is (esbuild bundle order with circular imports).
fn init_operator_tables() -> &'static OperatorTables {
    static TABLES: OnceLock<OperatorTables> = OnceLock::new();
    TABLES.get_or_init(|| {
        let operator_precedence_map: HashMap<&'static str, i64> = OPERATOR_PRECEDENCE.iter().map(|(k, v)| (*k, *v)).collect();
        let max_operator_precedence = operator_precedence_map["**"];
        let mut no_operator_positions = Vec::new();
        for _precedence in 0..=max_operator_precedence {
            no_operator_positions.push(-1);
        }
        let if_precedence = operator_precedence_map["if"];
        let unary_plus_minus_precedence = operator_precedence_map["%"] + 1;
        if unary_plus_minus_precedence >= max_operator_precedence {
            panic!("Expected a free precedence level between '%' and '**' for unary plus/minus");
        }
        OperatorTables {
            operator_precedence_map,
            max_operator_precedence,
            if_precedence,
            unary_plus_minus_precedence,
            no_operator_positions,
        }
    })
}

/// `tokenToFuncMapping[token]`
fn token_to_func_mapping(token: &str) -> Option<&'static str> {
    match token {
        "rule" => Some("__rule__"),
        "enum" => Some("__enum__"),
        "if" => Some("__if__"),
        "elif" => Some("__elif__"),
        "else" => Some("__else__"),
        "do" => Some("__doWhile__"),
        "for" => Some("__for__"),
        "def" => Some("__def__"),
        "while" => Some("__while__"),
        "switch" => Some("__switch__"),
        "case" => Some("__case__"),
        "default" => Some("__default__"),
        "macro" => Some("__macro__"),
        _ => None,
    }
}

//Old functions
fn function_alias(name: &str) -> Option<&'static str> {
    match name {
        "destroyAllInWorldText" => Some("destroyAllInWorldTexts"),
        "disableEnvironmentCollision" => Some(".disableEnvironmentCollision"),
        "enableEnvironmentCollision" => Some(".enableEnvironmentCollision"),
        "enablePlayerCollision" => Some(".enablePlayerCollision"),
        "horizontalAngleFromDirection" => Some("horizontalAngleOfDirection"),
        "getLastAssistID" => Some("getLastAssistId"),
        "getLastDoT" => Some("getLastDamageOverTimeId"),
        "getLastHoT" => Some("getLastHealingOverTimeId"),
        "getNumberOfDoTIds" => Some("getNumberOfDamageOverTimeIds"),
        "getNumberOfHoTIds" => Some("getNumberOfHealingOverTimeIds"),
        "moveToTeam" => Some(".moveToTeam"),
        "printLog" => Some("logToInspector"),
        "rgba" => Some("rgb"),
        "hsla" => Some("hsl"),
        "updateEveryTick" => Some("updateEveryFrame"),
        "angleToDirection" => Some("directionFromAngles"),
        "buttonString" => Some("inputBindingString"),
        "teamHasHero" => Some("isHeroBeingPlayed"),
        "removeFromGame" => Some(".removeFromGame"),
        "stopChasingVariable" => Some("stopChasing"),
        "stopDoT" => Some("stopDamageOverTime"),
        "stopHoT" => Some("stopHealingOverTime"),
        _ => None,
    }
}

//Old member functions
fn member_function_alias(name: &str) -> Option<&'static str> {
    match name {
        "setCamera" => Some("startCamera"),
        "disableHeroHUD" => Some("disableHeroHud"),
        "startDoT" => Some("startDamageOverTime"),
        "startHoT" => Some("startHealingOverTime"),
        "getCurrentHero" => Some("getHero"),
        "hasStatusEffect" => Some("hasStatus"),
        "stopAllDoT" => Some("stopAllDamageOverTime"),
        "stopAllHoT" => Some("stopAllHealingOverTime"),
        _ => None,
    }
}

/// `s.trim()` (JS whitespace set).
fn js_trim(s: &str) -> &str {
    s.trim_matches(|c: char| js::is_js_whitespace(c))
}

/// JS `String(error)` for a caught OpyError (`${name}: ${message}`).
fn js_error_to_string(e: &OpyError) -> String {
    if e.message.is_empty() {
        "OpyError".to_string()
    } else {
        format!("OpyError: {}", e.message)
    }
}

/// JS `typeof value` for a JSON value.
fn js_typeof(value: &Json) -> &'static str {
    match value {
        Json::Null => "object",
        Json::Bool(_) => "boolean",
        Json::Number(_) => "number",
        Json::String(_) => "string",
        Json::Array(_) | Json::Object(_) => "object",
    }
}

/// `tokens.slice(start, end)` (empty if start >= end).
fn slice_tokens(tokens: &[Token], start: usize, end: usize) -> &[Token] {
    let end = end.min(tokens.len());
    if start >= end {
        &[]
    } else {
        &tokens[start..end]
    }
}

/// `this.getFileStackRange(tokens)` (whole array).
fn file_stack_range(compiler: &OverPyCompiler, tokens: &[Token]) -> OpyResult<FileStack> {
    compiler.get_file_stack_range(tokens, 0, tokens.len())
}

/// `this.getFileStackRange(object.concat(...member))`, without copying the token arrays (only the first and last tokens matter).
fn file_stack_range_concat(compiler: &OverPyCompiler, object: &[Token], member: &[Token]) -> OpyResult<FileStack> {
    let first = object.first().or(member.first());
    let last = member.last().or(object.last());
    match (first, last) {
        (Some(first), Some(last)) => compiler.get_file_stack_range(&[first.clone(), last.clone()], 0, 2),
        _ => compiler.get_file_stack_range(&[], 0, 0),
    }
}

/// `"" + tokens` (JS array to string: the token texts joined with ",").
fn tokens_to_js_string(tokens: &[Token]) -> String {
    tokens.iter().map(|x| x.text.as_str()).collect::<Vec<_>>().join(",")
}

/// Puts back the lines that were moved into `children_lines` (after the optional one-line child).
fn restore_children_lines(lines: &mut [LogicalLine], children_start: usize, nb_one_line_children: usize, children_lines: Vec<LogicalLine>) {
    for (k, line) in children_lines.into_iter().skip(nb_one_line_children).enumerate() {
        lines[children_start + k] = line;
    }
}

/// Last value of an enum, for auto-increment (`number | Ast`).
enum EnumLastValue {
    Number(f64),
    Ast(Ast),
}

/// `funcInfo.args` in parseArgs: the arguments of a built-in function or of a user-declared macro.
enum FuncArgsInfo {
    BuiltIn(&'static [ArgDef]),
    Macro(Vec<AstMacroArg>),
}

impl FuncArgsInfo {
    fn len(&self) -> usize {
        match self {
            FuncArgsInfo::BuiltIn(args) => args.len(),
            FuncArgsInfo::Macro(args) => args.len(),
        }
    }
    fn name(&self, i: usize) -> &str {
        match self {
            FuncArgsInfo::BuiltIn(args) => &args[i].name,
            FuncArgsInfo::Macro(args) => &args[i].name,
        }
    }
    /// `arg.default !== undefined`
    fn has_default(&self, i: usize) -> bool {
        match self {
            FuncArgsInfo::BuiltIn(args) => args[i].default.is_some(),
            FuncArgsInfo::Macro(args) => args[i].default.is_some(),
        }
    }
    /// `this.getAstForArgDefault(arg)`
    fn default_ast(&self, i: usize, compiler: &OverPyCompiler) -> OpyResult<Ast> {
        match self {
            FuncArgsInfo::BuiltIn(args) => compiler.get_ast_for_arg_default(&args[i]),
            FuncArgsInfo::Macro(args) => compiler.get_ast_for_macro_arg_default(&args[i]),
        }
    }
}

/// Element of `positionalArgs` in parseArgs (`Token[] | Ast | null`).
enum PositionalArg<'a> {
    Null,
    Tokens(&'a [Token]),
    Ast(Ast),
}

impl OverPyCompiler {
    pub fn parse_lines(&self, lines: &[LogicalLine]) -> OpyResult<Vec<Ast>> {
        //The TS code mutates the lines it receives (end-of-line comments are popped, etc), and the macro declarations read the mutated lines. Work on a copy.
        let mut lines = lines.to_vec();
        parse_lines_in_place(self, &mut lines)
    }
}

/// Body of `parseLines`. Mutates the lines like the TS code does.
fn parse_lines_in_place(this: &OverPyCompiler, lines: &mut [LogicalLine]) -> OpyResult<Vec<Ast>> {
    let mut result: Vec<Ast> = Vec::new();
    let mut current_comments: Vec<String> = Vec::new();

    let mut i = 0;
    while i < lines.len() {
        if lines[i].tokens.is_empty() {
            return Err(this.error("Received an empty line", None));
        }
        let line_file_stack = file_stack_range(this, &lines[i].tokens)?;
        this.set_file_stack(line_file_stack);

        if lines[i].tokens[0].text.starts_with('#') {
            current_comments.push(lines[i].tokens[0].text[1..].to_string());
            i += 1;
            continue;
        }

        //Check for end of line comment
        if !lines[i].tokens.is_empty() && lines[i].tokens[lines[i].tokens.len() - 1].text.starts_with('#') {
            let comment = lines[i].tokens.pop().unwrap();
            current_comments.push(comment.text[1..].to_string());
        }

        let first_text = lines[i].tokens[0].text.clone();

        // Handle variable declarations
        if first_text == "globalvar" || first_text == "playervar" || first_text == "subroutine" {
            let mut init_directive: Option<Vec<Token>> = None;
            //Check for assignment
            for j in 0..lines[i].tokens.len() {
                if lines[i].tokens[j].text == "=" {
                    init_directive = Some(lines[i].tokens[j + 1..].to_vec());
                    lines[i].tokens.truncate(j);
                    break;
                }
            }

            let current_line = &lines[i];
            let tokens = &current_line.tokens;
            if tokens.len() < 2 || tokens.len() > 3 {
                return Err(this.error(&format!("Malformed {} declaration", tokens[0].text), None));
            }
            if current_line.indent_level != 0 {
                return Err(this.error(&format!("{} directive cannot be indented", tokens[0].text), None));
            }
            let index: f64 = if tokens.len() > 2 { js::parse_int(&tokens[2].text, 10) } else { -1.0 };
            if index.is_nan() {
                return Err(this.error(&format!("Invalid index for {} directive:{}", tokens[0].text, tokens[2].text), None));
            }
            let index = index as i64;

            let file_stack = file_stack_range(this, tokens)?;
            if tokens[0].text == "globalvar" {
                this.add_variable(&tokens[1].text, true, index, &file_stack, init_directive.as_deref())?;
            } else if tokens[0].text == "playervar" {
                this.add_variable(&tokens[1].text, false, index, &file_stack, init_directive.as_deref())?;
            } else {
                //JS: index is -1 when not specified
                this.add_subroutine(&tokens[1].text, Some(index), &file_stack, false)?;
            }
            current_comments.clear();
            i += 1;
            continue;
        }

        //Handle macro constants
        if first_text == "macro" && lines[i].tokens.len() >= 4 && lines[i].tokens[lines[i].tokens.len() - 1].text != ":" {
            let current_line = &lines[i];
            let tokens = &current_line.tokens;
            if current_line.indent_level != 0 {
                return Err(this.error("Macro directive cannot be indented", None));
            }
            if tokens.len() < 4 {
                return Err(this.error("Malformed macro declaration", None));
            }
            let mut name = tokens[1].text.to_string();
            let mut class_: Option<String> = None;
            if tokens[2].text == "." {
                class_ = Some(name.clone());
                name = format!(".{}", tokens[3].text);
                if tokens.len() < 6 {
                    return Err(this.error("Malformed macro declaration", None));
                }
            }
            if tokens[if class_.is_some() { 4 } else { 2 }].text != "=" {
                return Err(this.error("Malformed macro declaration", None));
            }
            if class_.is_some() {
                this.ast_macro_local_variables.borrow_mut().push("self".to_string());
            }
            let value_tokens = &tokens[if class_.is_some() { 5 } else { 3 }..];
            let value = this.parse(value_tokens, None)?;
            *this.ast_macro_local_variables.borrow_mut() = Vec::new();
            let name_without_dot = name.replacen('.', "", 1);
            let is_reserved = if class_.is_some() { RESERVED_MEMBER_NAMES.contains(&name_without_dot.as_str()) } else { g().reserved_names.contains(&name_without_dot) };
            if is_reserved {
                return Err(this.error(&format!("Macro name '{}' is a reserved word", name), Some(&tokens[1].file_stack)));
            }
            if this.ast_constants.borrow().contains_key(&name) {
                return Err(this.error(&format!("Macro '{}' already exists", name), Some(&tokens[1].file_stack)));
            }
            if this.is_var_name(&name_without_dot, class_.is_none()) {
                return Err(this.error(&format!("Macro '{}' is already a {} variable", name, if class_.is_some() { "player" } else { "global" }), Some(&tokens[1].file_stack)));
            }
            let value_str = disp_tokens(value_tokens, true);
            this.ast_constants.borrow_mut().insert(
                name.clone(),
                AstConstantData {
                    name,
                    value,
                    class_,
                    value_str,
                },
            );
            current_comments.clear();
            i += 1;
            continue;
        }

        // Handle custom game settings
        if first_text == "settings" {
            let line_tokens: &[Token] = &lines[i].tokens;
            let custom_game_settings_attempt = (|| -> OpyResult<Vec<Token>> {
                if line_tokens.len() == 2 {
                    let base_path = current_base_path(this);
                    let path = this.get_file_paths(&line_tokens[1].text, &base_path)?[0].clone();
                    let file_content = this.get_file_content(&path)?;
                    let mut custom_game_settings_lines = this.tokenize(&file_content)?;
                    if custom_game_settings_lines.len() != 1 {
                        return Err(this.error(&format!("Could not parse custom game settings (got {} logical lines, expected 1)", custom_game_settings_lines.len()), None));
                    }
                    Ok(custom_game_settings_lines.remove(0).tokens)
                } else {
                    Ok(line_tokens[1..].to_vec())
                }
            })();
            let custom_game_settings: Vec<Token> = match custom_game_settings_attempt {
                Ok(tokens) => tokens,
                Err(e) => return Err(this.error(&js_error_to_string(&e), None)),
            };

            let parsed_settings = this.parse(&custom_game_settings, None)?;
            let settings_ast = this.ast_args("__settings__", vec![parsed_settings])?;
            let custom_game_settings_ast = this.parse_ast(&settings_ast)?;
            if DEBUG_MODE {
                println!("Settings AST: {:?}", custom_game_settings_ast);
            }
            let custom_game_settings_object = this.custom_game_settings_ast_to_object(&custom_game_settings_ast)?;
            this.compile_custom_game_settings(custom_game_settings_object)?;
            current_comments.clear();
            i += 1;
            continue;
        }

        // Handle directives
        if first_text.starts_with('@') {
            let tokens = &lines[i].tokens;
            let current_line_ast = if ["@Condition", "@Name", "@NewPage"].contains(&first_text.as_str()) {
                let annotation_args = if first_text == "@NewPage" && tokens.len() == 1 { Vec::new() } else { vec![this.parse(&tokens[1..], None)?] };
                this.ast(&first_text, annotation_args, Vec::new(), Some(Type::name("__Annotation__")))?
            } else {
                let annotation_args: Vec<Ast> = tokens[1..].iter().map(|x| this.ast_typed(&x.text, "__AnnotationArg__")).collect::<OpyResult<Vec<_>>>()?;
                this.ast(&first_text, annotation_args, Vec::new(), Some(Type::name("__Annotation__")))?
            };
            if !current_comments.is_empty() {
                current_line_ast.set_comment(Some(comment_array_to_string(&current_comments)));
            }
            result.push(current_line_ast);
        } else if let Some(func_name) = token_to_func_mapping(&first_text) {
            let mut args: Vec<Ast> = Vec::new();
            let children: Vec<Ast>;
            let mut instruction_rule_attributes: Option<RuleAttributes> = None;
            let line_members = this.split_tokens(&lines[i].tokens, ":", true, false)?;
            if line_members.len() == 1 {
                return Err(this.error("Expected a ':' at the end of the line", None));
            }

            if func_name == "__rule__" {
                if line_members[0].len() < 2 {
                    return Err(this.error("Malformatted 'rule' declaration", None));
                }
                let rule_name = line_members[0][1..].iter().map(|x| this.unescape_string(&x.text, true)).collect::<OpyResult<Vec<_>>>()?.join("");
                *this.current_rule_name.borrow_mut() = rule_name.clone();
                instruction_rule_attributes = Some(RuleAttributes {
                    name: Some(rule_name),
                    ..Default::default()
                });
            } else if func_name == "__enum__" {
                if line_members[0].len() != 2 {
                    return Err(this.error("Malformatted 'enum' declaration", None));
                }
                args = vec![this.ast_typed(&line_members[0][1].text, "__EnumName__")?];
            } else if func_name == "__def__" {
                if line_members[0].len() != 4 || line_members[0][2].text != "(" || line_members[0][3].text != ")" {
                    return Err(this.error("Malformatted 'def' declaration", None));
                }
                let subroutine_name = line_members[0][1].text.to_string();
                *this.current_rule_name.borrow_mut() = format!("Subroutine {}", subroutine_name);
                if this.is_subroutine_name(&subroutine_name) {
                    //The first subroutine with that name decides (the TS loop breaks on it)
                    let is_from_def_statement = this.subroutines.borrow().iter().find(|x| x.name == subroutine_name).map(|x| x.is_from_def_statement);
                    if is_from_def_statement == Some(true) {
                        return Err(this.error(&format!("Duplicate definition of subroutine '{}'", subroutine_name), Some(&line_members[0][1].file_stack)));
                    }
                } else {
                    this.add_subroutine(&subroutine_name, None, &line_members[0][1].file_stack, true)?;
                }
                instruction_rule_attributes = Some(RuleAttributes {
                    subroutine_name: Some(subroutine_name),
                    ..Default::default()
                });
            }

            if !["__else__", "__doWhile__", "__rule__", "__enum__", "__def__", "__default__", "__macro__"].contains(&func_name) {
                args = vec![this.parse(&line_members[0][1..], None)?];
            }

            let current_line_indent = lines[i].indent_level;
            let mut children_lines: Vec<LogicalLine> = Vec::new();

            //Handle one-line children such as "if A: B++"
            if !line_members[1].is_empty() {
                children_lines.push(LogicalLine {
                    indent_level: current_line_indent + 1,
                    tokens: line_members[1].clone(),
                });
            }
            let nb_one_line_children = children_lines.len();

            //Get children lines
            let mut next_indent_level: Option<usize> = None;
            let mut j = i + 1;
            while j < lines.len() {
                this.set_file_stack(lines[j].tokens[0].file_stack.clone());

                if lines[j].indent_level <= current_line_indent {
                    break;
                }
                if lines[j].indent_level > current_line_indent && next_indent_level.is_some() && lines[j].indent_level < next_indent_level.unwrap() {
                    return Err(this.error("Indentation does not match any outer indentation level", None));
                }

                //JS: `if ((nextIndentLevel = null)) {...}` is an assignment: nextIndentLevel is always reset to null,
                //and the block (which sets nextIndentLevel and the indent level of the one-line child) never runs.
                next_indent_level = None;
                j += 1;
            }
            //childrenLines.push(lines[j]): the lines are moved into childrenLines, and moved back once processed
            //(the TS code shares the line objects, which are mutated through childrenLines).
            let children_start = i + 1;
            for k in children_start..j {
                children_lines.push(std::mem::take(&mut lines[k]));
            }

            if func_name == "__doWhile__" {
                //There should be a "while" matching the "do"
                if j < lines.len() && lines[j].tokens[0].text == "while" {
                    let last_index = lines[j].tokens.len() - 1;
                    if lines[j].tokens[last_index].text.starts_with('#') {
                        let comment = lines[j].tokens.pop().unwrap();
                        current_comments.push(comment.text[1..].to_string());
                    }
                    args = vec![this.parse(&lines[j].tokens[1..], None)?];
                    j += 1;
                } else {
                    return Err(this.error("Found 'do', but no matching 'while'", None));
                }
            }

            if func_name == "__enum__" {
                //JS: typeof args[0] === "string" check ("First argument for enum must be an instance of Ast"): args are always Asts in the Rust port.
                let enum_name = args[0].name();

                //Implement our own mini-parser to not get "function does not exist" errors.
                this.enum_members.borrow_mut().get_or_insert_with(&enum_name, OrderedMap::new);
                let mut last_int_value = EnumLastValue::Number(0.0);
                for k in 0..children_lines.len() {
                    this.set_file_stack(children_lines[k].tokens[0].file_stack.clone());
                    //Skip comments
                    if children_lines[k].tokens[0].text.starts_with('#') {
                        continue;
                    }
                    //Remove comments at end of lines
                    if children_lines[k].tokens[children_lines[k].tokens.len() - 1].text.starts_with('#') {
                        children_lines[k].tokens.pop();
                    }
                    //Remove comma at end of line, if there is one
                    if children_lines[k].tokens[children_lines[k].tokens.len() - 1].text == "," {
                        children_lines[k].tokens.pop();
                    }
                    let assign_operands = this.split_tokens(&children_lines[k].tokens, "=", false, false)?;
                    let enum_value: Ast;
                    if assign_operands.len() == 1 {
                        //Enum member was not assigned a value
                        let (value, next_int_value): (Ast, EnumLastValue) = match &last_int_value {
                            EnumLastValue::Number(n) => {
                                let n = *n;
                                (this.get_ast_for_number(n), EnumLastValue::Number(n + 1.0))
                            }
                            EnumLastValue::Ast(last) if last.is("__negate__") && last.arg(0).is("__number__") => {
                                //JS: lastIntValue = -lastIntValue.args[0].args[0].numValue + 1; enumValue = this.getAstForNumber(lastIntValue); lastIntValue++;
                                let n = -last.arg(0).arg(0).num_value() + 1.0;
                                (this.get_ast_for_number(n), EnumLastValue::Number(n + 1.0))
                            }
                            EnumLastValue::Ast(last) => {
                                return Err(this.error(&format!("Cannot auto-increment enum member, as last value was {}", function_name_to_string(last)), None));
                            }
                        };
                        enum_value = value;
                        last_int_value = next_int_value;
                    } else {
                        let operand = match assign_operands.get(1) {
                            Some(x) => x,
                            //JS: this.parse(undefined)
                            None => return Err(this.error("Content is undefined", None)),
                        };
                        enum_value = this.parse(operand, None)?;
                        if enum_value.is("__number__") {
                            last_int_value = EnumLastValue::Number(enum_value.arg(0).num_value() + 1.0);
                        } else {
                            //Check that there are only constant functions, as to not mislead the programmer; enums are just macros in disguise
                            let not_constant_functions: Vec<&str> = g().not_constant_functions.iter().map(|x| x.as_str()).collect();
                            if this.ast_contains_functions(&enum_value, &not_constant_functions, false, None)? {
                                this.warn("w_enum_constant", &format!("The value of {}.{} seems to not be constant; it will be inlined and not stored.", enum_name, children_lines[k].tokens[0].text), None);
                            }

                            last_int_value = EnumLastValue::Ast(enum_value.clone());
                        }
                    }
                    let enum_member_name = children_lines[k].tokens[0].text.clone();
                    let is_duplicate = this.enum_members.borrow().get(&enum_name).map(|x| x.contains_key(&enum_member_name)).unwrap_or(false);
                    if is_duplicate && !this.allow_macro_redeclaration.get() {
                        return Err(this.error(&format!("Duplicate enum member '{}.{}''", enum_name, enum_member_name), None));
                    }
                    this.enum_members.borrow_mut().get_mut(&enum_name).unwrap().insert(enum_member_name, enum_value);
                }
                restore_children_lines(lines, children_start, nb_one_line_children, children_lines);
                //We do not care about enums in the AST
                //JS: i += j - i - 1; continue; (then i++)
                i = j;
                continue;
            } else if func_name == "__macro__" {
                let line_members_0 = &line_members[0];
                if line_members_0.len() < 4 {
                    return Err(this.error("Malformatted 'macro' declaration", None));
                }
                if lines[i].indent_level != 0 {
                    return Err(this.error("Macro declaration cannot be indented", None));
                }
                let mut name = line_members_0[1].text.to_string();
                let mut class_: Option<String> = None;
                if line_members_0[2].text == "." {
                    class_ = Some(name.clone());
                    name = format!(".{}", line_members_0[3].text);
                }
                let mut macro_arg_tokens: &[Token] = &line_members_0[if class_.is_some() { 4 } else { 2 }..];
                if macro_arg_tokens[0].text != "(" || macro_arg_tokens[macro_arg_tokens.len() - 1].text != ")" {
                    return Err(this.error("Malformatted macro arguments", None));
                }
                macro_arg_tokens = &macro_arg_tokens[1..macro_arg_tokens.len() - 1];
                let macro_args_tokens = this.split_tokens(macro_arg_tokens, ",", true, false)?;
                let mut macro_args: Vec<AstMacroArg> = Vec::new();
                if macro_args_tokens.is_empty() && class_.is_some() {
                    macro_args.push(AstMacroArg {
                        name: "self".to_string(),
                        default: None,
                        default_str: None,
                        type_: Type::name("Value"),
                    });
                }

                for (arg_tokens_idx, arg_tokens) in macro_args_tokens.iter().enumerate() {
                    if arg_tokens.is_empty() {
                        return Err(this.error("Empty argument in macro declaration", None));
                    }
                    if arg_tokens.len() == 1 {
                        if arg_tokens[0].text == "self" && class_.is_none() {
                            return Err(this.error("Cannot use 'self' in a non-class macro", Some(&arg_tokens[0].file_stack)));
                        }
                        if arg_tokens[0].text == "self" && arg_tokens_idx != 0 {
                            return Err(this.error("The 'self' argument must be the first argument in a class macro", Some(&arg_tokens[0].file_stack)));
                        }
                        macro_args.push(AstMacroArg {
                            name: arg_tokens[0].text.to_string(),
                            default: None,
                            default_str: None,
                            type_: Type::name("Value"),
                        });
                    } else {
                        if arg_tokens[1].text != "=" {
                            return Err(this.error(&format!("Malformed macro argument '{}'", arg_tokens[0].text), Some(&arg_tokens[0].file_stack)));
                        }
                        if arg_tokens[0].text == "self" {
                            return Err(this.error("Cannot assign default value to 'self'", Some(&arg_tokens[0].file_stack)));
                        }
                        let default = this.parse(&arg_tokens[2..], None)?;
                        macro_args.push(AstMacroArg {
                            name: arg_tokens[0].text.to_string(),
                            default: Some(default),
                            default_str: Some(disp_tokens(&arg_tokens[2..], true)),
                            type_: Type::name("Value"),
                        });
                    }
                }
                if class_.is_some() && macro_args[0].name != "self" {
                    macro_args.insert(
                        0,
                        AstMacroArg {
                            name: "self".to_string(),
                            default: None,
                            default_str: None,
                            type_: Type::name("Value"),
                        },
                    );
                }

                this.ast_macro_local_variables.borrow_mut().extend(macro_args.iter().map(|x| x.name.clone()));
                let macro_lines = parse_lines_in_place(this, &mut children_lines)?;
                let line_file_stack = file_stack_range(this, &lines[i].tokens)?;
                this.set_file_stack(line_file_stack);
                if macro_lines.is_empty() {
                    return Err(this.error(&format!("Macro '{}' cannot be empty (use 'pass' for a no-op macro)", name), None));
                }
                if macro_lines[0].is("__elif__") || macro_lines[0].is("__else__") {
                    return Err(this.error(&format!("Macro '{}' cannot start with an 'elif' or 'else' statement", name), None));
                }
                *this.ast_macro_local_variables.borrow_mut() = Vec::new();

                //Do not use args as signature (to allow macro overloading), it would make the code too complex and is unnecessary with default values
                if this.ast_macros.borrow().contains_key(&name) {
                    if !this.allow_macro_redeclaration.get() {
                        return Err(this.error(&format!("Macro '{}' already exists", name), Some(&line_members_0[1].file_stack)));
                    }
                }
                if g().func_kw.contains_key(&name) {
                    return Err(this.error(&format!("Macro '{}' is already a built-in function", name), Some(&line_members_0[1].file_stack)));
                }

                let lines_str: Vec<String> = children_lines.iter().map(|x| format!("{}{}", " ".repeat(x.indent_level), disp_tokens(&x.tokens, true))).collect();
                this.ast_macros.borrow_mut().insert(
                    name.clone(),
                    AstMacroData {
                        name,
                        class_,
                        lines: macro_lines,
                        lines_str,
                        args: macro_args,
                    },
                );

                restore_children_lines(lines, children_start, nb_one_line_children, children_lines);
                //We do not care about macros in the AST
                //JS: i += j - i - 1; continue; (then i++)
                i = j;
                continue;
            } else {
                children = parse_lines_in_place(this, &mut children_lines)?;
                restore_children_lines(lines, children_start, nb_one_line_children, children_lines);
            }

            this.set_file_stack(lines[i].tokens[0].file_stack.clone());
            let instruction = this.ast(func_name, args, children, None)?;
            if !current_comments.is_empty() {
                instruction.set_comment(Some(comment_array_to_string(&current_comments)));
            }
            if let Some(attributes) = instruction_rule_attributes {
                instruction.set_rule_attributes(attributes);
            }

            result.push(instruction);
            //JS: i += j - i - 1 (then currentComments = [] and i++)
            current_comments.clear();
            i = j;
            continue;
        } else {
            let current_line_ast = this.parse(&lines[i].tokens, None)?;
            if !current_comments.is_empty() {
                current_line_ast.set_comment(Some(comment_array_to_string(&current_comments)));
            }
            result.push(current_line_ast);
        }
        current_comments.clear();
        i += 1;
    }

    Ok(result)
}

pub fn comment_array_to_string(comments: &[String]) -> String {
    if comments.is_empty() {
        return String::new();
    }
    let mut result = js_trim(&comments[comments.len() - 1]).to_string();
    let mut nb_chars = get_utf8_length(&result);
    if nb_chars > 256 {
        return result;
    }
    for i in (0..comments.len() - 1).rev() {
        let added_chars = get_utf8_length(js_trim(&comments[i]));
        if nb_chars + added_chars + 1 > 256 {
            break;
        }
        result = format!("{}\n{}", js_trim(&comments[i]), result);
        nb_chars += added_chars + 1;
    }
    result
}

/// `comparisonOpToFuncMapping[op]`
fn comparison_op_to_func_mapping(op: &str) -> Option<&'static str> {
    match op {
        "==" => Some("__equals__"),
        "!=" => Some("__inequals__"),
        "<=" => Some("__lessThanOrEquals__"),
        ">=" => Some("__greaterThanOrEquals__"),
        "<" => Some("__lessThan__"),
        ">" => Some("__greaterThan__"),
        _ => None,
    }
}

/// `modifyOpToFuncMapping[op]`
fn modify_op_to_func_mapping(op: &str) -> Option<&'static str> {
    match op {
        "+=" => Some("__add__"),
        "-=" => Some("__subtract__"),
        "*=" => Some("__multiply__"),
        "/=" => Some("__divide__"),
        "%=" => Some("__modulo__"),
        "**=" => Some("__raiseToPower__"),
        "min=" => Some("min"),
        "max=" => Some("max"),
        _ => None,
    }
}

/// `arithmeticOpToFuncMapping[op]`
fn arithmetic_op_to_func_mapping(op: &str) -> Option<&'static str> {
    match op {
        "/" => Some("__divide__"),
        "*" => Some("__multiply__"),
        "%" => Some("__modulo__"),
        "**" => Some("__raiseToPower__"),
        _ => None,
    }
}

impl OverPyCompiler {
    /// `getOperator(tokens, operators, rtlPrecedence = false, allowUnaryPlusOrMinus = false)`
    pub fn get_operator(&self, tokens: &[Token], operators: &[&str], rtl_precedence: bool, allow_unary_plus_or_minus: bool) -> OpyResult<OperatorSearchResult> {
        let tables = init_operator_tables();
        let mut operator_found: Option<String> = None;
        let mut operator_position: i64 = -1;
        let mut brackets_level: i64 = 0;

        let (start, end, step): (i64, i64, i64) = if !rtl_precedence { (tokens.len() as i64 - 1, -1, -1) } else { (0, tokens.len() as i64, 1) };

        let mut i = start;
        while i != end {
            let iu = i as usize;
            let text = tokens[iu].text.as_str();
            if text == "(" || text == "[" || text == "{" {
                brackets_level += step;
            } else if text == ")" || text == "]" || text == "}" {
                brackets_level -= step;
            } else if brackets_level == 0 && operators.contains(&text) {
                if allow_unary_plus_or_minus || (i != 0 && (!tables.operator_precedence_map.contains_key(tokens[iu - 1].text.as_str()) || (tokens[iu - 1].text == "not" && text == "in"))) || (i == 0 && text == "not") {
                    //Support "not in" operator
                    if text == "not" && iu < tokens.len() - 1 && tokens[iu + 1].text == "in" {
                        i += step;
                        continue;
                    }
                    operator_found = Some(text.to_string());
                    operator_position = i;
                    break;
                }
            }
            i += step;
        }

        if brackets_level != 0 {
            return Err(self.error(&format!("Lexer broke (bracket level is {})", brackets_level), None));
        }

        Ok(OperatorSearchResult { operator_found, operator_position })
    }

    /// `parseArgs(funcName, args)`: always returns ASTs.
    pub fn parse_args(&self, func_name: &str, args: &[Vec<Token>]) -> OpyResult<Vec<Ast>> {
        //None = `funcInfo.args === null`
        let func_info_args: Option<FuncArgsInfo>;
        if let Some(func) = g().func_kw.get(func_name) {
            func_info_args = func.args.as_ref().map(|x| FuncArgsInfo::BuiltIn(x.as_slice()));
        } else {
            let macro_args: Option<Vec<AstMacroArg>> = self.ast_macros.borrow().get(func_name).map(|x| x.args.clone());
            match macro_args {
                Some(macro_args) => func_info_args = Some(FuncArgsInfo::Macro(macro_args)),
                None => return Err(self.error(&format!("Unknown function '{}'", func_name), None)),
            }
        }
        let func_info_args = match func_info_args {
            Some(x) => x,
            None => {
                if !args.is_empty() {
                    return Err(self.error(&format!("Function '{}' takes no argument", func_name), None));
                }
                return Ok(Vec::new());
            }
        };
        //Note: the argument arrays are built with push() rather than Array(n).fill()/map(), so that they are "packed" arrays like the array literals used elsewhere (mixing both kinds makes every args[i] access polymorphic).
        if [".format", "__customString__", "__localizedString__", "__array__", "__dict__", "__enumType__", "range"].contains(&func_name) {
            //Those functions take infinite arguments or a wacky number of arguments
            let mut result: Vec<Ast> = Vec::new();
            for arg in args.iter() {
                result.push(self.parse(arg, None)?);
            }
            return Ok(result);
        }

        //Only built if a keyword argument is encountered, as most calls only use positional arguments
        let mut func_args_dict: Option<HashMap<String, usize>> = None;
        let mut positional_args: Vec<PositionalArg> = Vec::new();
        for _i in 0..func_info_args.len() {
            positional_args.push(PositionalArg::Null);
        }
        let mut has_kw_arg = false;
        for (i, arg) in args.iter().enumerate() {
            if arg.len() > 2 && arg[1].text == "=" {
                if func_args_dict.is_none() {
                    let mut dict: HashMap<String, usize> = HashMap::default();
                    for k in 0..func_info_args.len() {
                        dict.insert(func_info_args.name(k).to_string(), k);
                    }
                    func_args_dict = Some(dict);
                }
                let arg_index = match func_args_dict.as_ref().unwrap().get(&*arg[0].text) {
                    Some(x) => *x,
                    None => return Err(self.error(&format!("Unknown keyword argument '{}' for function '{}'", arg[0].text, func_name), Some(&arg[0].file_stack))),
                };
                has_kw_arg = true;
                if !matches!(positional_args[arg_index], PositionalArg::Null) {
                    return Err(self.error(&format!("Argument '{}' of function '{}' is defined twice", arg[0].text, func_name), Some(&arg[0].file_stack)));
                }
                positional_args[arg_index] = PositionalArg::Tokens(&arg[2..]);
            } else {
                if has_kw_arg {
                    let file_stack = file_stack_range(self, arg)?;
                    return Err(self.error("Cannot use positional arguments after keyword arguments", Some(&file_stack)));
                }
                //JS: assigning past the end of the array extends it (with holes if needed)
                while positional_args.len() <= i {
                    positional_args.push(PositionalArg::Null);
                }
                positional_args[i] = PositionalArg::Tokens(arg.as_slice());
            }
        }

        for i in 0..func_info_args.len() {
            if matches!(positional_args[i], PositionalArg::Null) {
                if func_info_args.has_default(i) {
                    positional_args[i] = PositionalArg::Ast(func_info_args.default_ast(i, self)?);
                } else {
                    return Err(self.error(&format!("Missing argument '{}' for function '{}'", func_info_args.name(i), func_name), None));
                }
            }
        }

        let mut result: Vec<Ast> = Vec::new();
        for positional_arg in positional_args {
            match positional_arg {
                PositionalArg::Ast(ast) => result.push(ast),
                PositionalArg::Tokens(tokens) => result.push(self.parse(tokens, None)?),
                //JS: a hole in the array, parsed as undefined
                PositionalArg::Null => return Err(self.error("Content is undefined", None)),
            }
        }
        Ok(result)
    }

    /// `parse(content, kwargs = {})`
    pub fn parse(&self, content: &[Token], kwargs: Option<&ParseKwargs>) -> OpyResult<Ast> {
        //JS: if (content === undefined) this.error("Content is undefined"); (cannot happen with a slice)
        self.parse_range(content, 0, content.len(), kwargs)
    }

    /// Parses the tokens in [start, end). This is the core of the parser: the expression is split on the operator with the lowest precedence, and the operands are parsed recursively.
    ///
    /// The operators are found with a single scan of the tokens. For each precedence level, the scan records the operator that would be selected for this level:
    /// - levels parsed left-to-right (most of them) select the rightmost operator, so the operand split is left-associative;
    /// - levels parsed right-to-left ("if", unary plus/minus, "**") select the leftmost one.
    ///
    /// An operator token only qualifies if it is at the top bracket level and is not immediately preceded by another operator (the "not in" and unary cases are handled specially).
    pub fn parse_range(&self, tokens: &[Token], start: usize, end: usize, kwargs: Option<&ParseKwargs>) -> OpyResult<Ast> {
        if end <= start {
            return Err(self.error("Content is empty (missing operand or argument?)", None));
        }

        self.set_file_stack(tokens[start].file_stack.clone());
        if DEBUG_MODE {
            debug(&format!("Parsing '{}'", disp_tokens(&tokens[start..end], false)));
        }

        let first_text = tokens[start].text.as_str();

        //Handle the "del" directive.
        if first_text == "del" {
            let deleted = self.parse_range(tokens, start + 1, end, None)?;
            let result = self.ast_args("__del__", vec![deleted])?;
            result.set_file_stack(self.get_file_stack_range(tokens, start, end)?);
            return Ok(result);
        }

        //Parse the "goto" directive.
        if first_text == "goto" {
            if end - start < 2 {
                return Err(self.error("Expected a label or a formula after 'goto'", None));
            }
            if end - start == 2 {
                //Check for the special "RULE_START" and convert to the "Loop" instruction.
                if tokens[start + 1].text == "RULE_START" {
                    return self.ast0("loop");
                }
                //The goto goes to a label.
                let label = self.ast_typed(&tokens[start + 1].text, "Label")?;
                let distance_to = self.ast_args("__distanceTo__", vec![label])?;
                return self.ast_args("__skip__", vec![distance_to]);
            } else {
                //The goto should be of the format "loc+XXX".
                if tokens[start + 1].text != "loc" || tokens[start + 2].text != "+" {
                    return Err(self.error("Expected a label or 'loc+XXX' after 'goto'", None));
                }
                let skipped = self.parse_range(tokens, start + 3, end, None)?;
                let result = self.ast_args("__skip__", vec![skipped])?;
                result.set_file_stack(self.get_file_stack_range(tokens, start, end)?);
                return Ok(result);
            }
        }

        //Parse labels. We do not need to care about 'else:' as they are already parsed in the parseLines function.
        if end - start == 2 && tokens[start + 1].text == ":" {
            return self.ast_typed(first_text, "Label");
        }

        //Check for ++/--.
        if end - start > 2 && tokens[end - 1].text == "+" && tokens[end - 2].text == "+" {
            let op1 = self.parse_range(tokens, start, end - 2, None)?;
            self.set_file_stack(self.get_file_stack_range(tokens, start, end)?);
            let one = self.get_ast_for_1();
            let added = self.ast_args("__add__", vec![op1.clone(), one])?;
            return self.ast_args("__assignTo__", vec![op1, added]);
        }
        if end - start > 2 && tokens[end - 1].text == "-" && tokens[end - 2].text == "-" {
            let op1 = self.parse_range(tokens, start, end - 2, None)?;
            self.set_file_stack(self.get_file_stack_range(tokens, start, end)?);
            let one = self.get_ast_for_1();
            let subtracted = self.ast_args("__subtract__", vec![op1.clone(), one])?;
            return self.ast_args("__assignTo__", vec![op1, subtracted]);
        }

        //Parse operators, according to the operator precedence in operatorPrecedence.
        let mut kwargs: ParseKwargs = kwargs.cloned().unwrap_or_default();
        if kwargs.min_operator_precedence.is_none() {
            kwargs.min_operator_precedence = Some(1);
        }
        let tables = init_operator_tables();

        //Single scan of the tokens: for each precedence level, the position of the operator to split on (-1 if none).
        //Also records the top-level brackets and the last top-level "." for the array/parentheses/member checks below.
        let mut operator_positions: Vec<i64> = tables.no_operator_positions.clone();
        let mut last_top_level_dot_index: i64 = -1;
        let mut nb_top_level_bracket_pairs = 0;
        let mut first_top_level_open_bracket: i64 = -1;
        let mut last_top_level_open_bracket: i64 = -1;
        let mut first_top_level_close_bracket: i64 = -1;
        {
            let mut brackets_level: i64 = 0;
            for i in start..end {
                let text = tokens[i].text.as_str();
                if text == "(" || text == "[" || text == "{" {
                    if brackets_level == 0 {
                        nb_top_level_bracket_pairs += 1;
                        if first_top_level_open_bracket == -1 {
                            first_top_level_open_bracket = i as i64;
                        }
                        last_top_level_open_bracket = i as i64;
                    }
                    brackets_level += 1;
                } else if text == ")" || text == "]" || text == "}" {
                    brackets_level -= 1;
                    if brackets_level == 0 {
                        if first_top_level_close_bracket == -1 {
                            first_top_level_close_bracket = i as i64;
                        }
                    } else if brackets_level < 0 {
                        return Err(self.error(&format!("Lexer broke (bracket level is {})", brackets_level), None));
                    }
                } else if brackets_level == 0 {
                    if text == "." {
                        last_top_level_dot_index = i as i64;
                        continue;
                    }
                    let precedence = match tables.operator_precedence_map.get(text) {
                        Some(x) => *x,
                        None => continue,
                    };
                    let is_preceded_by_operator = i > start && tables.operator_precedence_map.contains_key(tokens[i - 1].text.as_str());
                    if text == "+" || text == "-" {
                        //Unary plus/minus: parsed right to left, and any plus/minus qualifies
                        if operator_positions[tables.unary_plus_minus_precedence as usize] == -1 {
                            operator_positions[tables.unary_plus_minus_precedence as usize] = i as i64;
                        }
                        //Binary plus/minus: parsed left to right
                        if i > start && !is_preceded_by_operator {
                            operator_positions[precedence as usize] = i as i64;
                        }
                    } else if text == "not" {
                        //"not in" is handled by the "in" operator
                        if i + 1 < end && tokens[i + 1].text == "in" {
                            continue;
                        }
                        if i == start || !is_preceded_by_operator {
                            operator_positions[precedence as usize] = i as i64;
                        }
                    } else if i > start && (!is_preceded_by_operator || (text == "in" && tokens[i - 1].text == "not")) {
                        if precedence == tables.max_operator_precedence || precedence == tables.if_precedence {
                            //Parsed right to left: keep the leftmost operator
                            if operator_positions[precedence as usize] == -1 {
                                operator_positions[precedence as usize] = i as i64;
                            }
                        } else {
                            operator_positions[precedence as usize] = i as i64;
                        }
                    }
                }
            }
            if brackets_level != 0 {
                return Err(self.error(&format!("Lexer broke (bracket level is {})", brackets_level), None));
            }
        }

        let mut precedence = kwargs.min_operator_precedence.unwrap();
        while precedence <= tables.max_operator_precedence {
            let operator_position = operator_positions[precedence as usize];
            if operator_position == -1 {
                precedence += 1;
                continue;
            }
            let operator_position = operator_position as usize;

            //The operator is present; parse it. The operands are [start, operatorPosition) and [operatorPosition+1, end).
            let operator = tokens[operator_position].text.as_str();

            if operator == "=" {
                let op1 = self.parse_range(tokens, start, operator_position, None)?;
                let op2 = self.parse_range(tokens, operator_position + 1, end, None)?;
                let result = self.ast_args("__assignTo__", vec![op1, op2])?;
                result.set_file_stack(self.get_file_stack_range(tokens, start, end)?);
                return Ok(result);
            } else if operator == "if" {
                //"true if condition else false"

                let true_expr = self.parse_range(tokens, start, operator_position, None)?;
                //Find the first top-level "else" in the right operand
                let mut else_position: i64 = -1;
                let mut brackets_level: i64 = 0;
                for i in operator_position + 1..end {
                    let text = tokens[i].text.as_str();
                    if text == "(" || text == "[" || text == "{" {
                        brackets_level += 1;
                    } else if text == ")" || text == "]" || text == "}" {
                        brackets_level -= 1;
                    } else if text == "else" && brackets_level == 0 {
                        else_position = i as i64;
                        break;
                    }
                }
                if else_position == -1 {
                    return Err(self.error("Found 'if', but no 'else'", None));
                }
                let else_position = else_position as usize;
                let false_expr = self.parse_range(tokens, else_position + 1, end, None)?;
                let condition = self.parse_range(tokens, operator_position + 1, else_position, None)?;

                self.set_file_stack(self.get_file_stack_range(tokens, start, end)?);
                return self.ast_args("__ifThenElse__", vec![condition, true_expr, false_expr]);
            } else if operator == "or" || operator == "and" {
                let op1 = self.parse_range(tokens, start, operator_position, None)?;
                let op2 = self.parse_range(tokens, operator_position + 1, end, None)?;
                self.set_file_stack(self.get_file_stack_range(tokens, start, end)?);
                return self.ast_args(&format!("__{}__", operator), vec![op1, op2]);
            } else if operator == "not" {
                let op1 = self.parse_range(tokens, operator_position + 1, end, None)?;
                self.set_file_stack(self.get_file_stack_range(tokens, start, end)?);
                return self.ast_args("__not__", vec![op1]);
            } else if operator == "in" {
                let mut is_not_in_operator = false;
                let mut value_end = operator_position;
                if operator_position - start > 1 && tokens[operator_position - 1].text == "not" {
                    is_not_in_operator = true;
                    value_end -= 1;
                }
                let value = self.parse_range(tokens, start, value_end, None)?;
                let array = self.parse_range(tokens, operator_position + 1, end, None)?;
                self.set_file_stack(self.get_file_stack_range(tokens, start, end)?);
                if is_not_in_operator {
                    let array_contains = self.ast_args("__arrayContains__", vec![array, value])?;
                    return self.ast_args("__not__", vec![array_contains]);
                } else {
                    return self.ast_args("__arrayContains__", vec![array, value]);
                }
            } else if let Some(func_name) = comparison_op_to_func_mapping(operator) {
                let op1 = self.parse_range(tokens, start, operator_position, None)?;
                let op2 = self.parse_range(tokens, operator_position + 1, end, None)?;
                self.set_file_stack(self.get_file_stack_range(tokens, start, end)?);
                return self.ast_args(func_name, vec![op1, op2]);
            } else if let Some(op_name) = modify_op_to_func_mapping(operator) {
                //Actually de-optimize so we can keep the logic in one place.
                //Transform "A += 1" to "A = A + 1".

                let variable = self.parse_range(tokens, start, operator_position, None)?;
                let value = self.parse_range(tokens, operator_position + 1, end, None)?;

                self.set_file_stack(self.get_file_stack_range(tokens, start, end)?);
                //Do not de-optimize if the variable is random. Else we get random.choice(A) += 1 transformed to random.choice(A) = random.choice(A) + 1.
                if !are_asts_always_equal(&variable, &variable) {
                    // This is not a mistake: areAstsAlwaysEqual checks if its arguments are equal when called twice, which includes randomness.
                    let operation = self.ast_typed(op_name, "__Operation__")?;
                    return self.ast_args("__modifyVar__", vec![variable, operation, value]);
                }

                let operation = self.ast_args(op_name, vec![variable.clone(), value])?;
                return self.ast_args("__assignTo__", vec![variable, operation]);
            } else if operator == "+" || operator == "-" {
                if precedence == tables.unary_plus_minus_precedence {
                    //unary plus/minus
                    if operator_position - start > 1 && tokens[operator_position - 1].text == "**" {
                        //In case of things like "A ** -B", go to the next operator (which will be **)
                        precedence += 1;
                        continue;
                    }
                    if operator == "+" {
                        return self.parse_range(tokens, operator_position + 1, end, None);
                    } else {
                        let negated = self.parse_range(tokens, operator_position + 1, end, None)?;
                        let result = self.ast_args("__negate__", vec![negated])?;
                        result.set_file_stack(self.get_file_stack_range(tokens, start, end)?);
                        return Ok(result);
                    }
                } else {
                    let op1 = self.parse_range(tokens, start, operator_position, None)?;
                    let op2 = self.parse_range(tokens, operator_position + 1, end, None)?;
                    let result = self.ast_args(if operator == "+" { "__add__" } else { "__subtract__" }, vec![op1, op2])?;
                    result.set_file_stack(self.get_file_stack_range(tokens, start, end)?);
                    return Ok(result);
                }
            } else if let Some(func_name) = arithmetic_op_to_func_mapping(operator) {
                let op1 = self.parse_range(tokens, start, operator_position, None)?;
                let op2 = self.parse_range(tokens, operator_position + 1, end, None)?;
                self.set_file_stack(self.get_file_stack_range(tokens, start, end)?);
                return self.ast_args(func_name, vec![op1, op2]);
            }
            return Err(self.error(&format!("Unhandled operator {}", operator), None));
        }

        //Parse array
        if tokens[end - 1].text == "]" {
            if nb_top_level_bracket_pairs == 1 && first_top_level_open_bracket == start as i64 {
                //It is a literal array such as [1,2,3] or [i for i in A if x].
                return self.parse_literal_array(&tokens[start..end]);
            } else {
                let last_top_level_open_bracket = last_top_level_open_bracket as usize;
                let array = self.parse_range(tokens, start, last_top_level_open_bracket, None)?;
                let value = self.parse_range(tokens, last_top_level_open_bracket + 1, end - 1, None)?;
                self.set_file_stack(self.get_file_stack_range(tokens, start, end)?);
                return self.ast_args("__valueInArray__", vec![array, value]);
            }
        }

        //Parse dictionary
        if first_text == "{" {
            return self.parse_dictionary(&tokens[start..end]);
        }

        //Check for "." operator, which has the highest precedence.
        //It must be parsed from right to left.
        if last_top_level_dot_index != -1 {
            let last_top_level_dot_index = last_top_level_dot_index as usize;
            return self.parse_member(&tokens[start..last_top_level_dot_index], &tokens[last_top_level_dot_index + 1..end]);
        }

        //Check for parentheses
        if first_text == "(" {
            if nb_top_level_bracket_pairs == 1 && first_top_level_close_bracket == end as i64 - 1 {
                //All the expression is in parentheses; just remove them
                return self.parse_range(tokens, start + 1, end - 1, None);
            } else {
                return Err(self.error("Malformatted parentheses", None));
            }
        }

        //The remaining cases are leaves of the expression (strings, function calls, names), handled on the range
        let content: &[Token] = &tokens[start..end];

        //Check for strings
        if content[content.len() - 1].text.starts_with('"') || content[content.len() - 1].text.starts_with('\'') {
            return self.parse_string(content, Some(&kwargs));
        }

        //Parse args and name of function.
        let mut name = content[0].text.to_string();
        let mut args: Option<Vec<Vec<Token>>> = None;
        if content.len() > 1 {
            if content[1].text == "(" {
                args = Some(self.split_tokens(slice_tokens(content, 2, content.len() - 1), ",", true, false)?);
            } else {
                return Err(self.error(&format!("Expected '(' after '{}', but got '{}' (is '{}' a valid keyword/variable?)", name, content[1].text, name), None));
            }
        }

        let mut args = match args {
            Some(x) => x,
            None => {
                //Check for current array element variable name
                if *self.current_array_element_name.borrow() == name {
                    let result = self.ast0("__currentArrayElement__")?;
                    result.set_original_name(Some(name));
                    return Ok(result);
                }

                //Check for current array index variable name
                if *self.current_array_index_name.borrow() == name {
                    let result = self.ast0("__currentArrayIndex__")?;
                    result.set_original_name(Some(name));
                    return Ok(result);
                }

                //Check for enums
                let enum_values: Option<Vec<Ast>> = self.enum_members.borrow().get(&name).map(|x| x.values().cloned().collect());
                if let Some(enum_values) = enum_values {
                    let values: Vec<Ast> = enum_values.iter().map(|x| x.deep_clone()).collect();
                    return self.ast("__enumType__", values, Vec::new(), Some(Type::name("Type")));
                } else if let Some((ast_info_name, ast_info_type)) = built_in_enum_name_to_ast_info(&name) {
                    let values: Vec<Ast> = g().constant_values[ast_info_type]
                        .keys()
                        .iter()
                        .filter(|key| key.as_str() != "description")
                        .map(|key| {
                            let literal = self.ast_typed(key, ast_info_type)?;
                            self.ast_args(ast_info_name, vec![literal])
                        })
                        .collect::<OpyResult<Vec<_>>>()?;
                    return self.ast("__enumType__", values, Vec::new(), Some(Type::name("Type")));
                }

                //Check for global variable
                if self.is_var_name(&name, true) {
                    let variable = self.ast_typed(&name, "GlobalVariable")?;
                    return self.ast_args("__globalVar__", vec![variable]);
                }

                //Check for local variable
                if self.ast_macro_local_variables.borrow().contains(&name) {
                    return self.ast0(&format!("${}", name));
                }

                //Check for constant
                let constant_value: Option<Ast> = self.ast_constants.borrow().get(&name).map(|x| x.value.clone());
                if let Some(constant_value) = constant_value {
                    let result = constant_value.deep_clone();
                    result.set_file_stack(file_stack_range(self, content)?);
                    return Ok(result);
                }

                //Check for number. A word (letters, digits, "_", "@", "$") can only be a number if it starts with a digit or is "Infinity" (parseFloat accepts it), so skip the parseInt/parseFloat calls otherwise.
                let first_char_code = name.as_bytes()[0];
                if ((48..=57).contains(&first_char_code) || name == "Infinity") && is_number(&Json::String(name.clone())) {
                    //It is an int, else it would have a dot, and wouldn't be processed here.
                    //It is also an unsigned int, as the negative sign is not part of the name.
                    if name.starts_with("0x") {
                        //Convert hex numbers to decimal. Do not do that for all numbers, to keep stuff like 1e10 which is accepted by the workshop.
                        name = js::num_to_str(js::parse_int(&name, 16));
                    }
                    let literal = self.ast_typed(&name, "UnsignedIntLiteral")?;
                    return self.ast("__number__", vec![literal], Vec::new(), Some(Type::name("unsigned int")));
                }

                if name == "RULE_CONDITION" {
                    name = "ruleCondition".to_string();
                }
                if name == "default" {
                    name = "__default__".to_string();
                }

                match self.ast0(&name) {
                    Ok(result) => return Ok(result),
                    Err(e) => {
                        if kwargs.is_dict_key {
                            //Macros such as splitDictArray can have dicts with arbitrary keys. Try again but set it as dict key
                            return self.ast_typed(&name, "DictKey");
                        }
                        return Err(e);
                    }
                }
            }
        };

        self.set_file_stack(file_stack_range(self, content)?);
        if DEBUG_MODE {
            debug(&format!("args: {}", args.iter().map(|x| format!("'{}'", disp_tokens(x, false))).collect::<Vec<_>>().join(", ")));
        }

        //Special functions

        if name == "_" || name == "__" || name == "___" {
            if args.len() != 1 && args.len() != 2 {
                return Err(self.error(&format!("Function '{}' takes 2 arguments, received {}", name, args.len()), None));
            }
            let mut context: Option<String> = None;
            if args.len() == 2 {
                if args[0].len() != 1 || (!args[0][0].text.starts_with('\'') && !args[0][0].text.starts_with('"')) {
                    return Err(self.error(&format!("First argument of function '{}' must be a string literal", name), None));
                }
                context = Some(self.unescape_string(&args[0][0].text, true)?);
            }
            let translation_target = self.parse(
                &args[args.len() - 1],
                Some(&ParseKwargs {
                    disable_translation: true,
                    ..Default::default()
                }),
            )?;
            self.set_file_stack(file_stack_range(self, content)?);
            let result: Ast;
            let mut format_args: Vec<Ast> = Vec::new();
            if translation_target.is("__customString__") {
                format_args = translation_target.args()[1..].to_vec();
                result = self.get_translated_string(&translation_target.arg(0).name(), context.as_deref(), &content[content.len() - 1].file_stack)?;
            } else {
                //It is a variable; assume the value is a translated string (string array)
                if args.len() != 1 {
                    return Err(self.error("Cannot specify translation context when not translating a string literal", None));
                }
                result = self.ast_args("__translateString__", vec![translation_target])?;
            }
            if name == "__" {
                result.m().is_spectator_translation = true;
            }
            if name == "___" {
                result.m().force_not_resolving_translation = true;
            }
            if !format_args.is_empty() {
                let mut format_ast_args = vec![result];
                format_ast_args.extend(format_args);
                return self.ast_args(".format", format_ast_args);
            }
            return Ok(result);
        }

        if name == "async" || name == "startRule" {
            if args.len() != 1 && args.len() != 2 {
                return Err(self.error(&format!("Function '{}' takes 1 or 2 arguments, received {}", name, args.len()), None));
            }
            //Check if first arg is indeed a subroutine
            let subroutine_arg = args[0][0].text.clone();
            if !self.is_subroutine_name(&subroutine_arg) {
                return Err(self.error("Expected subroutine name as first argument", None));
            }

            let subroutine = self.ast_typed(&subroutine_arg, "Subroutine")?;
            let behavior = if args.len() > 1 { self.parse(&args[1], None)? } else { self.ast_typed("RESTART", "StartRuleBehavior")? };
            let result = self.ast_args("startRule", vec![subroutine, behavior])?;
            result.set_file_stack(file_stack_range(self, content)?);
            return Ok(result);
        }

        if name == "chase" {
            if args.len() != 4 {
                return Err(self.error(&format!("Function 'chase' takes 4 arguments, received {}", args.len()), None));
            }
            if (args[2][0].text != "rate" && args[2][0].text != "duration") || args[2][1].text != "=" {
                return Err(self.error("3rd argument of function 'chase' must be 'rate = xxxx' or 'duration = xxxx'", Some(&args[2][0].file_stack)));
            }

            if args[3].len() != 3 || args[3][0].text != "ChaseReeval" || args[3][1].text != "." {
                return Err(self.error(&format!("Expected a member of the 'ChaseReeval' enum as 4th argument for function 'chase', but got '{}'", disp_tokens(&args[3], false)), None));
            }
            //The TS code mutates the tokens (shared with the caller); the Rust port only mutates its copy.
            args[3][0].text = "__ChaseReeval__".into();
            let func_name;
            if args[2][0].text == "rate" {
                func_name = "chaseAtRate";
                args[3][0].text = "ChaseRateReeval".into();
            } else {
                func_name = "chaseOverTime";
                args[3][0].text = "ChaseTimeReeval".into();
            }

            let arg0 = self.parse(&args[0], None)?;
            let arg1 = self.parse(&args[1], None)?;
            let arg2 = self.parse(&args[2][2..], None)?;
            let arg3 = self.parse(&args[3], None)?;
            let result = self.ast_args(func_name, vec![arg0, arg1, arg2, arg3])?;
            result.set_file_stack(file_stack_range(self, content)?);
            return Ok(result);
        }

        if name == "__distanceTo__" {
            if args.len() != 1 {
                return Err(self.error(&format!("Function '__distanceTo__' takes 1 argument, received {}", args.len()), None));
            }
            if args[0].len() != 1 {
                return Err(self.error("Function '__distanceTo__' takes a label as argument", None));
            }
            let label = self.ast_typed(&args[0][0].text, "Label")?;
            return self.ast_args("__distanceTo__", vec![label]);
        }

        if name == "raycast" {
            if args.len() == 5 {
                if args[2].len() >= 2 && (args[2][0].text == "include" || args[2][1].text == "=") {
                    args[2] = args[2][2..].to_vec();
                }
                if args[3].len() >= 2 && (args[3][0].text == "exclude" || args[3][1].text == "=") {
                    args[3] = args[3][2..].to_vec();
                }
                if args[4].len() >= 2 && (args[4][0].text == "includePlayerObjects" || args[4][1].text == "=") {
                    args[4] = args[4][2..].to_vec();
                }

                let parsed_args: Vec<Ast> = args.iter().map(|x| self.parse(x, None)).collect::<OpyResult<Vec<_>>>()?;
                let result = self.ast_args("raycast", parsed_args)?;
                result.set_file_stack(file_stack_range(self, content)?);
                return Ok(result);
            } else {
                return Err(self.error(&format!("Function 'raycast' takes 5 arguments, received {}", args.len()), None));
            }
        }

        if name == "sorted" {
            //Lazy & dirty way of properly parsing "sorted(x, lambda a,b: z)" as the parser also splits on the comma on "lambda a,b".
            if args.len() == 3 {
                //Use a real Token so all tokens have the same shape (faster property accesses)
                let arg2 = args[2].clone();
                args[1].push(Token::new(",", get_internal_file_stack()));
                args[1].extend(arg2);
                args.truncate(2);
            }

            let mut sorted_condition: Option<Ast> = None;

            if args.len() == 2 {
                let mut lambda_args = self.split_tokens(&args[1], ":", true, false)?;
                if lambda_args.len() != 2 {
                    return Err(self.error("Syntax for sorted array condition is 'lambda x: condition(x)'", None));
                }
                if lambda_args[0].len() < 2 {
                    return Err(self.error("Expected 'lambda x' before ':'", None));
                }
                if lambda_args[0][0].text == "key" && lambda_args[0][1].text == "=" {
                    lambda_args[0] = lambda_args[0][2..].to_vec();
                }
                if lambda_args[0][0].text != "lambda" {
                    return Err(self.error("Expected 'lambda x' before ':'", None));
                }
                if lambda_args[0].len() == 2 {
                    *self.current_array_element_name.borrow_mut() = lambda_args[0][1].text.to_string();
                    *self.current_array_index_name.borrow_mut() = String::new();
                } else if lambda_args[0].len() == 4 {
                    if lambda_args[0][2].text != "," {
                        return Err(self.error(&format!("Expected ',' after '{}', but found '{}", lambda_args[0][1].text, lambda_args[0][2].text), Some(&lambda_args[0][2].file_stack)));
                    }
                    *self.current_array_element_name.borrow_mut() = lambda_args[0][1].text.to_string();
                    *self.current_array_index_name.borrow_mut() = lambda_args[0][3].text.to_string();
                } else {
                    return Err(self.error(&format!("Expected 1 or 3 tokens after 'lambda', but got {}", lambda_args.len() - 1), Some(&lambda_args[0][0].file_stack)));
                }

                sorted_condition = Some(self.parse(&lambda_args[1], None)?);
                *self.current_array_element_name.borrow_mut() = String::new();
                *self.current_array_index_name.borrow_mut() = String::new();
            } else if args.len() != 1 {
                return Err(self.error(&format!("Function 'sorted' takes 1 or 2 arguments, received {}", args.len()), None));
            }
            let mut ast_args = vec![self.parse(&args[0], None)?];
            match sorted_condition {
                Some(condition) => ast_args.push(condition),
                None => ast_args.push(self.ast0("__currentArrayElement__")?),
            }
            self.set_file_stack(file_stack_range(self, content)?);
            return self.ast_args("sorted", ast_args);
        }

        if name == "createWorkshopSetting" {
            if args.len() != 4 && args.len() != 5 {
                return Err(self.error(&format!("Function 'createWorkshopSetting' takes 4 or 5 arguments, received {}", args.len()), None));
            }
            if args.len() == 4 {
                args.push(vec![Token::new("0", get_internal_file_stack())]);
            }

            let mut setting_args = vec![self.parse_type(&args[0])?];
            for arg in args[1..].iter() {
                setting_args.push(self.parse(arg, None)?);
            }
            let result = self.ast_args("__createWorkshopSetting__", setting_args)?;
            result.set_file_stack(file_stack_range(self, content)?);
            return Ok(result);
        }

        //Check for subroutine call
        if args.is_empty() {
            if self.is_subroutine_name(&name) {
                let subroutine = self.ast_typed(&name, "Subroutine")?;
                return self.ast_args("__callSubroutine__", vec![subroutine]);
            }
        }

        if let Some(alias) = function_alias(&name) {
            name = alias.to_string();
        }

        let parsed_args = self.parse_args(&name, &args)?;
        let ast_result = self.ast_args(&name, parsed_args)?;
        ast_result.set_file_stack(file_stack_range(self, content)?);
        if name == "debug" {
            ast_result.m().token_args_str = Some(disp_tokens(slice_tokens(content, 2, content.len() - 1), true));
        }
        Ok(ast_result)
    }
}

impl OverPyCompiler {
    /// `parseMember(object, member)`: always returns an AST.
    pub fn parse_member(&self, object: &[Token], member: &[Token]) -> OpyResult<Ast> {
        if DEBUG_MODE {
            debug(&format!("Parsing member '{}' of object '{}'", disp_tokens(member, false), disp_tokens(object, false)));
        }

        if member.is_empty() {
            return Err(self.error("Expected tokens after '.'", None));
        }
        self.set_file_stack(member[0].file_stack.clone());

        let mut name = member[0].text.to_string();
        //debug("name = "+name);
        let mut args: Option<Vec<Vec<Token>>> = None;
        if member.len() > 1 {
            if member[1].text == "(" {
                if member[member.len() - 1].text != ")" {
                    return Err(self.error(&format!("Unexpected token '{}'", member[member.len() - 1].text), Some(&member[member.len() - 1].file_stack)));
                }
                args = Some(self.split_tokens(slice_tokens(member, 2, member.len() - 1), ",", true, false)?);
            } else {
                return Err(self.error(&format!("Expected '(' after '{}', but got '{}' (is '{}' a valid keyword/variable?)", name, member[1].text, name), None));
            }
        }

        let mut args = match args {
            Some(x) => x,
            None => {
                if ["x", "y", "z"].contains(&name.as_str()) {
                    let parsed_object = self.parse(object, None)?;
                    let result = self.ast_args(&format!("__{}ComponentOf__", name), vec![parsed_object])?;
                    result.set_file_stack(file_stack_range_concat(self, object, member)?);
                    return Ok(result);
                }

                //The TS code mutates object[0].text (a token shared with the caller); the Rust port uses a modified copy.
                let object_owned: Vec<Token>;
                let mut object: &[Token] = object;

                if object.len() == 1 {
                    if object[0].text == "AsyncBehavior" {
                        let mut token = object[0].clone();
                        token.text = "StartRuleBehavior".into();
                        object_owned = vec![token];
                        object = &object_owned;
                    }
                    let object_text = object[0].text.as_str();
                    //Check for member of a user-declared enum
                    //Do not throw an error if the name is not in the enum, as it can be in a built-in enum
                    let enum_member: Option<Ast> = self.enum_members.borrow().get(object_text).and_then(|x| x.get(&name)).cloned();
                    if let Some(enum_member) = enum_member {
                        let result = enum_member.deep_clone();
                        result.set_file_stack(file_stack_range_concat(self, object, member)?);
                        return Ok(result);
                    }

                    //Fix for older gamemodes
                    if object_text == "Hero" && name == "MCCREE" {
                        name = "CASSIDY".to_string();
                    }
                    if object_text == "Hero" && name == "HAMMOND" {
                        name = "WRECKING_BALL".to_string();
                    }

                    //Check for enums
                    if g().constant_values.has(object_text) {
                        return self.ast_typed(&name, object_text);
                    } else if let Some((ast_info_name, ast_info_type)) = built_in_enum_name_to_ast_info(object_text) {
                        let constant = &g().constant_values[ast_info_type][name.as_str()];
                        if ast_info_name == "__color__" && constant["onlyInOverpy"].truthy() {
                            let red = self.get_ast_for_number(constant["red"].as_f64().unwrap_or(0.0));
                            let green = self.get_ast_for_number(constant["green"].as_f64().unwrap_or(0.0));
                            let blue = self.get_ast_for_number(constant["blue"].as_f64().unwrap_or(0.0));
                            let alpha = self.get_ast_for_number(constant["alpha"].as_f64().unwrap_or(255.0));
                            return self.ast_args("rgb", vec![red, green, blue, alpha]);
                        }
                        if ast_info_name == "__map__" {
                            let map_name = name.to_lowercase();
                            let mut used_maps = self.used_maps.borrow_mut();
                            if !used_maps.contains(&map_name) {
                                used_maps.push(map_name);
                            }
                        }
                        let literal = self.ast_typed(&name, ast_info_type)?;
                        return self.ast_args(ast_info_name, vec![literal]);
                        //Check the pseudo-enum "math"
                    } else if object_text == "Math" {
                        if name == "PI" {
                            return Ok(self.get_ast_for_number(std::f64::consts::PI));
                        } else if name == "E" {
                            return Ok(self.get_ast_for_e());
                        } else if name == "INFINITY" {
                            return Ok(self.get_ast_for_infinity());
                        } else if name == "EPSILON" {
                            return Ok(self.get_ast_for_number(0.0000001192093));
                        } else if name == "SPHERE_HORIZONTAL_RADIUS_MULT" {
                            return Ok(self.get_ast_for_number(0.984724));
                        } else if name == "SPHERE_VERTICAL_RADIUS_MULT" {
                            return Ok(self.get_ast_for_number(0.998959));
                        } else if name == "INNER_RING_RADIUS_MULT" {
                            return Ok(self.get_ast_for_number(0.9415));
                        } else if name == "OUTER_RING_RADIUS_MULT" {
                            return Ok(self.get_ast_for_number(0.94965));
                        } else if name == "RING_EXPLOSION_RADIUS_MULT" {
                            return Ok(self.get_ast_for_number(0.48));
                        } else if name == "FUCKTON_OF_SPACES" || name == "LOTS_OF_SPACES" {
                            return self.get_ast_for_fuckton_of_spaces();
                        } else if name == "FUCKTON_OF_NEWLINES" || name == "LOTS_OF_NEWLINES" {
                            return self.get_ast_for_custom_string(&"\n".repeat(125), Vec::new());
                        } else {
                            return Err(self.error(&format!("Unhandled member 'Math.{}'", name), None));
                        }

                        //Check the pseudo-enum "Vector"
                    } else if object_text == "Vector" {
                        return self.ast0(&format!("Vector.{}", name));

                        //Check for textures
                    } else if object_text == "Texture" {
                        self.enable_tags_setup.set(true);
                        if !self.is_var_name("__holygrail__", true) {
                            self.add_variable("__holygrail__", true, -1, &get_internal_file_stack(), None)?;
                        }
                        if g().opy_textures.has(&name) {
                            let texture = g().opy_textures.get_str(&name).unwrap_or_else(|| panic!("Texture '{}' is not a string", name));
                            //JS: string.replace with a string pattern replaces the first occurrence
                            let texture_string = texture.replacen('<', "{0}", 1);
                            let holygrail_var = self.ast_typed("__holygrail__", "GlobalVariable")?;
                            let holygrail = self.ast_args("__globalVar__", vec![holygrail_var])?;
                            return self.get_ast_for_custom_string(&texture_string, vec![holygrail]);
                        } else {
                            return Err(self.error(&format!("Unhandled member 'Texture.{}'", name), None));
                        }

                        //Check for number
                    } else if is_number(&Json::String(object_text.to_string())) {
                        if !is_number(&Json::String(name.clone())) {
                            return Err(self.error(&format!("Expected a number after '.' but got '{}'", name), None));
                        }
                        let literal = self.ast_typed(&format!("{}.{}", object_text, name), "UnsignedFloatLiteral")?;
                        return self.ast("__number__", vec![literal], Vec::new(), Some(Type::name("unsigned float")));
                    }
                }

                //Check for member constant
                let member_constant: Option<Ast> = self.ast_constants.borrow().get(&format!(".{}", name)).map(|x| x.value.clone());
                if let Some(member_constant) = member_constant {
                    let mut result = member_constant.deep_clone();
                    let parsed_object = self.parse(object, None)?;
                    result = replace_function_in_ast(&result, "$self", &parsed_object);
                    result.set_file_stack(file_stack_range_concat(self, object, member)?);
                    return Ok(result);
                }

                //Should be a player variable.
                if !self.is_var_name(&name, false) {
                    return Err(self.error(&format!("Unknown member '{}' of '{}'", name, disp_tokens(object, false)), None));
                }
                let parsed_object = self.parse(object, None)?;
                let variable = self.ast_typed(&name, "PlayerVariable")?;
                let result = self.ast_args("__playerVar__", vec![parsed_object, variable])?;
                result.set_file_stack(file_stack_range_concat(self, object, member)?);
                return Ok(result);
            }
        };

        self.set_file_stack(file_stack_range_concat(self, object, member)?);

        if object[0].text == "random" && object.len() == 1 {
            if name == "randint" || name == "uniform" {
                if args.len() != 2 {
                    return Err(self.error(&format!("Function 'random.{}' takes 2 arguments, received {}", name, args.len()), None));
                }
                let arg0 = self.parse(&args[0], None)?;
                let arg1 = self.parse(&args[1], None)?;
                let result = self.ast_args(&format!("random.{}", name), vec![arg0, arg1])?;
                result.set_file_stack(file_stack_range_concat(self, object, member)?);
                Ok(result)
            } else if name == "shuffle" || name == "choice" {
                if args.len() != 1 {
                    return Err(self.error(&format!("Function 'random.{}' takes 1 argument, received {}", name, args.len()), None));
                }
                let arg0 = self.parse(&args[0], None)?;
                let result = self.ast_args(&format!("random.{}", name), vec![arg0])?;
                result.set_file_stack(file_stack_range_concat(self, object, member)?);
                Ok(result)
            } else {
                return Err(self.error(&format!("Unhandled member 'random.{}'", name), None));
            }
        } else if name == "format" {
            let string_ast = self.parse(object, None)?;
            if !string_ast.name_in(&["__customString__", "__translatedString__", "__localizedString__"]) {
                let file_stack = file_stack_range(self, object)?;
                return Err(self.error(&format!("Expected a string literal for .format(), but got '{}'", disp_tokens(object, false)), Some(&file_stack)));
            }
            let args_ast = self.parse_args(&format!(".{}", name), &args)?;
            if string_ast.is("__translatedString__") {
                //Handle that in the AST, as we need to know the parent for getAstForTranslatedString
                let mut format_args = vec![string_ast];
                format_args.extend(args_ast);
                let result = self.ast_args(&format!(".{}", name), format_args)?;
                result.set_file_stack(file_stack_range_concat(self, object, member)?);
                return Ok(result);
            }
            if string_ast.nb_args() > 1 {
                return Err(self.error("Cannot use .format() on f-strings", None));
            }
            for arg in args_ast {
                string_ast.push_arg(arg);
            }
            string_ast.set_file_stack(file_stack_range_concat(self, object, member)?);
            Ok(string_ast)
        } else {
            //Array member functions that take a lambda: .map, .filter, .all, .any
            if ["map", "filter", "all", "any"].contains(&name.as_str()) {
                //Lazy & dirty way of properly parsing ".map(lambda a,b: z)" as the parser also splits on the comma on "lambda a,b".
                if args.len() == 2 {
                    let arg1 = args[1].clone();
                    args[0].push(Token::new(",", get_internal_file_stack()));
                    args[0].extend(arg1);
                    args.truncate(1);
                }
                if (name == "all" || name == "any") && args.is_empty() {
                    //No argument: default to current array element
                    let parsed_object = self.parse(object, None)?;
                    let current_array_element = self.ast0("__currentArrayElement__")?;
                    let result = self.ast_args(&format!("__{}__", name), vec![parsed_object, current_array_element])?;
                    result.set_file_stack(file_stack_range_concat(self, object, member)?);
                    return Ok(result);
                }

                if args.len() != 1 {
                    return Err(self.error(&format!("Function '.{}' takes 1 argument (a lambda expression), received {}", name, args.len()), None));
                }
                let lambda_args = self.split_tokens(&args[0], ":", true, false)?;
                if lambda_args.len() != 2 {
                    return Err(self.error(&format!("Syntax for .{}() is '.{}(lambda x: expression(x))'", name, name), None));
                }
                if lambda_args[0].len() < 2 {
                    return Err(self.error("Expected 'lambda x' before ':'", None));
                }
                if lambda_args[0][0].text != "lambda" {
                    return Err(self.error("Expected 'lambda x' before ':'", None));
                }
                if lambda_args[0].len() == 2 {
                    *self.current_array_element_name.borrow_mut() = lambda_args[0][1].text.to_string();
                    *self.current_array_index_name.borrow_mut() = String::new();
                } else if lambda_args[0].len() == 4 {
                    if lambda_args[0][2].text != "," {
                        return Err(self.error(&format!("Expected ',' after '{}', but found '{}", lambda_args[0][1].text, lambda_args[0][2].text), Some(&lambda_args[0][2].file_stack)));
                    }
                    *self.current_array_element_name.borrow_mut() = lambda_args[0][1].text.to_string();
                    *self.current_array_index_name.borrow_mut() = lambda_args[0][3].text.to_string();
                } else {
                    return Err(self.error(&format!("Expected 1 or 3 tokens after 'lambda', but got {}", lambda_args[0].len() - 1), Some(&lambda_args[0][0].file_stack)));
                }

                let lambda_body = self.parse(&lambda_args[1], None)?;
                *self.current_array_element_name.borrow_mut() = String::new();
                *self.current_array_index_name.borrow_mut() = String::new();

                let func_name = match name.as_str() {
                    "map" => "__mappedArray__",
                    "filter" => "__filteredArray__",
                    "all" => "__all__",
                    _ => "__any__",
                };
                let parsed_object = self.parse(object, None)?;
                let result = self.ast_args(func_name, vec![parsed_object, lambda_body])?;
                result.set_file_stack(file_stack_range_concat(self, object, member)?);
                return Ok(result);
            }

            //Assume it is a generic member function

            if let Some(alias) = member_function_alias(&name) {
                name = alias.to_string();
            }
            let mut member_args: Vec<Vec<Token>> = vec![object.to_vec()];
            member_args.extend(args);
            let parsed_args = self.parse_args(&format!(".{}", name), &member_args)?;
            let result = self.ast_args(&format!(".{}", name), parsed_args)?;
            result.set_file_stack(file_stack_range_concat(self, object, member)?);
            Ok(result)
        }

        //this.error("This shouldn't happen"): unreachable, every branch above returns.
    }

    //Parses a literal array such as [1,2,3] or [i for i in x if cond].
    pub fn parse_literal_array(&self, content: &[Token]) -> OpyResult<Ast> {
        if content.len() == 2 {
            return self.ast0("__array__");
        }

        //Check for "for" keyword
        let for_operands = self.split_tokens(&content[1..content.len() - 1], "for", true, false)?;
        if for_operands.len() == 2 {
            let in_operands = self.split_tokens(&for_operands[1], "in", false, false)?;
            if in_operands.len() != 2 {
                return Err(self.error("Expected 'in' after 'for'", None));
            }
            let if_operands = self.split_tokens(&in_operands[1], "if", true, false)?;

            if if_operands.len() == 1 {
                //Expect something like "[x == y for x in z]"
                //Parse as the "mapped array" function.
                let in_operands = self.split_tokens(&for_operands[1], "in", false, false)?;
                if in_operands[0].len() == 1 {
                    //It is the current array element name
                    *self.current_array_element_name.borrow_mut() = in_operands[0][0].text.to_string();
                    *self.current_array_index_name.borrow_mut() = String::new();
                } else if in_operands[0].len() == 3 {
                    if in_operands[0][1].text != "," {
                        return Err(self.error(&format!("Malformed '[x for a, b in z]': expected ',' but found '{}'", in_operands[0][1].text), None));
                    }
                    *self.current_array_element_name.borrow_mut() = in_operands[0][0].text.to_string();
                    *self.current_array_index_name.borrow_mut() = in_operands[0][2].text.to_string();
                } else {
                    return Err(self.error(&format!("Malformed '[x for y in z]': 1st operand of 'in' has length {}, expected 1 or 3", in_operands[0].len()), None));
                }
                let parsed_mapping_function = self.parse(&for_operands[0], None)?;
                *self.current_array_element_name.borrow_mut() = String::new();
                *self.current_array_index_name.borrow_mut() = String::new();

                let array = self.parse(&in_operands[1], None)?;
                self.ast_args("__mappedArray__", vec![array, parsed_mapping_function])
            } else if if_operands.len() == 2 {
                //Filtered array
                //Expect something like "[a for x in y if z == 2]"

                if in_operands[0].len() == 1 {
                    //It is the current array element name
                    *self.current_array_element_name.borrow_mut() = in_operands[0][0].text.to_string();
                    *self.current_array_index_name.borrow_mut() = String::new();
                } else if in_operands[0].len() == 3 {
                    if in_operands[0][1].text != "," {
                        return Err(self.error(&format!("Malformed '[x for a,b in y if z]': expected ',' but found '{}'", in_operands[0][1].text), None));
                    }
                    *self.current_array_element_name.borrow_mut() = in_operands[0][0].text.to_string();
                    *self.current_array_index_name.borrow_mut() = in_operands[0][2].text.to_string();
                } else {
                    return Err(self.error(&format!("Malformed '[x for a,b in y if z]': 1st operand of 'in' has length {}, expected 1 or 3", in_operands[0].len()), None));
                }

                if DEBUG_MODE {
                    debug(&format!(
                        "Parsing 'a for x in y if z', a='{}', x='{}', y='{}', z='{}'",
                        tokens_to_js_string(&for_operands[0]),
                        tokens_to_js_string(&in_operands[0]),
                        tokens_to_js_string(&if_operands[0]),
                        tokens_to_js_string(&if_operands[1])
                    ));
                }

                let mut filter_condition = self.parse(&if_operands[1], None)?;
                let mut mapping_function = self.parse(&for_operands[0], None)?;

                *self.current_array_element_name.borrow_mut() = String::new();
                *self.current_array_index_name.borrow_mut() = String::new();

                //#302 - code generation for current array index won't work as expected with filtered+mapped arrays if the current array index is in the mapping function
                //Map to [elem, index], then filter, then apply the actual mapping function.
                //currentArrayElement becomes currentArrayElement[0] and currentArrayIndex becomes currentArrayElement[1].
                if self.ast_contains_functions(&mapping_function, &["__currentArrayIndex__"], false, None)? {
                    let element_replacement = self.ast_args("__valueInArray__", vec![self.ast0("__currentArrayElement__")?, self.get_ast_for_0()])?;
                    mapping_function = replace_function_in_ast(&mapping_function, "__currentArrayElement__", &element_replacement);
                    let index_replacement = self.ast_args("__valueInArray__", vec![self.ast0("__currentArrayElement__")?, self.get_ast_for_1()])?;
                    mapping_function = replace_function_in_ast(&mapping_function, "__currentArrayIndex__", &index_replacement);

                    let element_replacement = self.ast_args("__valueInArray__", vec![self.ast0("__currentArrayElement__")?, self.get_ast_for_0()])?;
                    filter_condition = replace_function_in_ast(&filter_condition, "__currentArrayElement__", &element_replacement);
                    let index_replacement = self.ast_args("__valueInArray__", vec![self.ast0("__currentArrayElement__")?, self.get_ast_for_1()])?;
                    filter_condition = replace_function_in_ast(&filter_condition, "__currentArrayIndex__", &index_replacement);

                    //array.map((x,i) => [x,i]).filter(x => filterCondition).map(x => mappingFunction)
                    let array = self.parse(&if_operands[0], None)?;
                    let element_and_index = self.ast_args("__array__", vec![self.ast0("__currentArrayElement__")?, self.ast0("__currentArrayIndex__")?])?;
                    let mapped_with_index = self.ast_args("__mappedArray__", vec![array, element_and_index])?;
                    let filtered = self.ast_args("__filteredArray__", vec![mapped_with_index, filter_condition])?;
                    return self.ast_args("__mappedArray__", vec![filtered, mapping_function]);
                }

                let array = self.parse(&if_operands[0], None)?;
                let filtered = self.ast_args("__filteredArray__", vec![array, filter_condition])?;
                self.ast_args("__mappedArray__", vec![filtered, mapping_function])
            } else {
                return Err(self.error(&format!("Expected 0 or 1 'if' after 'in', but found {}", if_operands.len() as i64 - 1), None));
            }
        } else if for_operands.len() == 1 {
            //Literal array with only values ([1,2,3])
            let mut args = self.split_tokens(&content[1..content.len() - 1], ",", true, false)?;
            //Allow trailing comma
            if args[args.len() - 1].is_empty() {
                args.pop();
            }

            let parsed_args: Vec<Ast> = args.iter().map(|x| self.parse(x, None)).collect::<OpyResult<Vec<_>>>()?;
            self.ast_args("__array__", parsed_args)
        } else {
            return Err(self.error(&format!("Expected 0 or 1 'for', but found {}", for_operands.len() as i64 - 1), None));
        }

        //throw this.error("This shouldn't happen"): unreachable.
    }

    //Parses a dictionary.
    pub fn parse_dictionary(&self, content: &[Token]) -> OpyResult<Ast> {
        let content = &content[1..content.len() - 1];
        let mut elems = self.split_tokens(content, ",", true, false)?;
        //support trailing comma
        if !elems.is_empty() && elems[elems.len() - 1].is_empty() {
            elems.pop();
        }

        let mut dict_keys: HashSet<String> = HashSet::default();

        let mut ast_elems: Vec<Ast> = Vec::new();
        for elem in elems.iter() {
            let key_value = self.split_tokens(elem, ":", true, false)?;
            if key_value.len() != 2 {
                return Err(self.error(&format!("Expected a value of the form 'key: value' but got '{}'", disp_tokens(elem, false)), None));
            }
            let key_str = disp_tokens(&key_value[0], false);
            if dict_keys.contains(&key_str) {
                return Err(self.error(&format!("Duplicate key '{}' in dictionary", key_str), None));
            } else {
                dict_keys.insert(key_str);
            }
            let key = self.parse(
                &key_value[0],
                Some(&ParseKwargs {
                    is_dict_key: true,
                    ..Default::default()
                }),
            )?;
            let value = self.parse(&key_value[1], None)?;
            ast_elems.push(self.ast_args("__dictElem__", vec![key, value])?);
        }
        self.ast_args("__dict__", ast_elems)
    }

    /// `parseStringTokens(string, isFormattedString = false)`
    pub fn parse_string_tokens(&self, string: &str, is_formatted_string: bool) -> Vec<StringToken> {
        //Tokenize the string
        let mut string_tokens: Vec<StringToken> = Vec::new();

        //The TS code uses sticky regexes:
        //- formatterPattern: isFormattedString ? "\{([^}]*)\}" : "\{(\d*)\}" (see match_formatter)
        //- formatterEscapeRegex: "\{" + formatterPattern + "\}" (see match_formatter_escape)
        //- tagRegex: "(<(tx\s*|fg\s*#?)([0-9a-fA-F]|(?<!\{)" + formatterPattern + ")+>)|(</fg>)", case-insensitive (see match_tag)
        //They are matched by hand at a byte index (all the delimiters are ASCII characters).
        let bytes = string.as_bytes();

        //Consecutive text characters are accumulated here instead of pushing one token per character
        let mut current_text = String::new();
        fn flush_text(current_text: &mut String, string_tokens: &mut Vec<StringToken>) {
            if !current_text.is_empty() {
                string_tokens.push(StringToken {
                    type_: StringTokenType::Text,
                    text: std::mem::take(current_text),
                    arg_index: None,
                });
            }
        }

        let mut i = 0;
        while i < bytes.len() {
            let char_ = bytes[i];
            if char_ != b'{' && char_ != b'<' {
                //Fast path: cannot be the start of a formatter or a tag. The whole run of such characters is copied at once (it ends on a char boundary, as '{' and '<' are ASCII).
                let run_start = i;
                while i < bytes.len() && bytes[i] != b'{' && bytes[i] != b'<' {
                    i += 1;
                }
                current_text.push_str(&string[run_start..i]);
                continue;
            }
            if let Some(end) = match_formatter_escape(bytes, i, is_formatted_string) {
                current_text.push_str(&string[i..end]);
                i = end;
                continue;
            }
            if let Some((end, group_start, group_end)) = match_formatter(bytes, i, is_formatted_string) {
                flush_text(&mut current_text, &mut string_tokens);
                string_tokens.push(StringToken {
                    type_: StringTokenType::Arg,
                    text: string[i..end].to_string(),
                    arg_index: formatter_arg_index(&string[group_start..group_end], is_formatted_string),
                });
                i = end;
                continue;
            }
            let tag_match_end = if self.enable_tags_setup.get() { match_tag(string, i, is_formatted_string) } else { None };
            if let Some(tag_end) = tag_match_end {
                flush_text(&mut current_text, &mut string_tokens);
                let tag_match = &string[i..tag_end];
                let tag_bytes = tag_match.as_bytes();
                //There can be formatters inside a tag, so we need to re-parse
                let mut j = 0;
                while j < tag_bytes.len() {
                    //Note: there cannot be escaped formatters inside a tag, as the regex would not match
                    if let Some((end, group_start, group_end)) = match_formatter(tag_bytes, j, is_formatted_string) {
                        string_tokens.push(StringToken {
                            type_: StringTokenType::Arg,
                            text: tag_match[j..end].to_string(),
                            arg_index: formatter_arg_index(&tag_match[group_start..group_end], is_formatted_string),
                        });
                        j = end;
                        continue;
                    }
                    let tag_char = tag_match[j..].chars().next().unwrap();
                    if tag_char == '<' {
                        string_tokens.push(StringToken {
                            type_: StringTokenType::Holygrail,
                            text: "<".to_string(),
                            arg_index: None,
                        });
                    } else {
                        string_tokens.push(StringToken {
                            type_: StringTokenType::Tag,
                            text: tag_char.to_string(),
                            arg_index: None,
                        });
                    }
                    j += tag_char.len_utf8();
                }
                i = tag_end;
                continue;
            }
            current_text.push(char_ as char);
            i += 1;
        }
        flush_text(&mut current_text, &mut string_tokens);
        //Concatenate consecutive tag tokens (text tokens are already concatenated)
        let mut merged_tokens: Vec<StringToken> = Vec::new();
        for token in string_tokens {
            if (token.type_ == StringTokenType::Text || token.type_ == StringTokenType::Tag) && !merged_tokens.is_empty() && merged_tokens[merged_tokens.len() - 1].type_ == token.type_ {
                let last_index = merged_tokens.len() - 1;
                merged_tokens[last_index].text += &token.text;
            } else {
                merged_tokens.push(token);
            }
        }

        merged_tokens
    }

    /// `parseString(content, kwargs = {})`
    pub fn parse_string(&self, content: &[Token], kwargs: Option<&ParseKwargs>) -> OpyResult<Ast> {
        let disable_translation = kwargs.map(|x| x.disable_translation).unwrap_or(false);

        let mut is_translated_string = false;
        let mut is_formatted_string = false;
        let mut is_fullwidth_string = false;
        let mut is_localized_string = false;
        let mut is_big_letters_string = false;
        let mut is_cased_string = false;
        let mut string = String::new();
        for i in (0..content.len()).rev() {
            self.set_file_stack(content[i].file_stack.clone());
            if content[i].text.starts_with('"') || content[i].text.starts_with('\'') {
                string = self.unescape_string(&content[i].text, true)? + &string;
            } else {
                if i != 0 {
                    return Err(self.error(&format!("Invalid content before string: '{}'", content[i].text), None));
                }
                //Parse string modifiers. Note that unlike Python, string modifiers can only be at the start of a concatenation chain (otherwise we run into issues with .format() and all).
                //console.log("string modifiers: "+content[0].text);
                let modifiers = content[0].text.as_str();
                //The modifiers are a word token (ASCII characters only), so the byte length is the JS length.
                if modifiers.contains('l') {
                    if modifiers.len() > 1 {
                        return Err(self.error("Cannot use other string modifiers with 'l'", None));
                    }
                    is_localized_string = true;
                }
                if modifiers.contains('b') {
                    is_big_letters_string = true;
                }
                if modifiers.contains('w') {
                    is_fullwidth_string = true;
                }
                if modifiers.contains('p') {
                    //legacy string modifier, unused
                }
                if modifiers.contains('c') {
                    is_cased_string = true;
                }
                if modifiers.contains('t') {
                    if modifiers.len() > 2 || (modifiers.len() == 2 && !modifiers.contains('f')) {
                        return Err(self.error("Cannot use other string modifiers with 't'", None));
                    }
                    is_translated_string = true;
                }
                if modifiers.contains('f') {
                    is_formatted_string = true;
                }
                for char_ in modifiers.chars() {
                    if !['l', 'b', 'c', 'w', 'p', 't', 'f'].contains(&char_) {
                        return Err(self.error(&format!("Invalid string modifier '{}', valid ones are 'f' (formatted), 'l' (localized), 'b' (big letters), 'c' (case-sensitive), 'w' (fullwidth) and 't' (translate)", char_), None));
                    }
                }
            }
        }
        self.set_file_stack(file_stack_range(self, content)?);

        let mut string_tokens = self.parse_string_tokens(&string, is_formatted_string);

        if DEBUG_MODE {
            debug(&format!("String tokens for '{}': {:?}", string, string_tokens));
        }

        let mut format_args: Vec<Ast> = Vec::new();

        if is_formatted_string {
            for token in string_tokens.iter_mut() {
                if token.type_ != StringTokenType::Arg {
                    continue;
                }
                if token.text == "{}" {
                    return Err(self.error("Cannot have empty formatters in a f-string", None));
                }
                let formatter = &token.text[1..token.text.len() - 1]; //Remove the curly braces
                let mut lines = self.tokenize(formatter)?;
                let ast_lines = parse_lines_in_place(self, &mut lines)?;
                if ast_lines.len() != 1 {
                    return Err(self.error(&format!("String formatter '{}' should only have one line", token.text), None));
                }
                let format_arg = ast_lines[0].clone();
                format_args.push(format_arg);
                token.text = "{}".to_string();
            }
            self.set_file_stack(file_stack_range(self, content)?);
        }

        if is_translated_string {
            if disable_translation {
                return Err(self.error("Translation is disabled in this context but the 't' string modifier was used, please report to Zezombye", None));
            }
            if !is_formatted_string {
                return self.get_translated_string(&string, None, &content[content.len() - 1].file_stack);
            } else {
                let joined = string_tokens.iter().map(|x| x.text.as_str()).collect::<Vec<_>>().join("");
                let translated = self.get_translated_string(&joined, None, &content[content.len() - 1].file_stack)?;
                let mut format_ast_args = vec![translated];
                format_ast_args.extend(format_args);
                let result = self.ast_args(".format", format_ast_args)?;
                result.set_file_stack(file_stack_range(self, content)?);
                return Ok(result);
            }
        }

        if is_big_letters_string {
            let mut is_converted_to_big_letters = false;
            //If big letters, try to map letters until we get one
            //We only need one letter to convert to big letters
            for token in string_tokens.iter_mut() {
                if token.type_ != StringTokenType::Text {
                    continue;
                }
                let mut replacement: Option<(usize, usize, &'static str)> = None;
                for (j, c) in token.text.char_indices() {
                    let mut buffer = [0u8; 4];
                    if let Some(mapping) = big_letters_mapping(c.encode_utf8(&mut buffer)) {
                        replacement = Some((j, c.len_utf8(), mapping));
                        break;
                    }
                }
                if let Some((j, char_length, mapping)) = replacement {
                    token.text.replace_range(j..j + char_length, mapping);
                    is_converted_to_big_letters = true;
                }
                if is_converted_to_big_letters {
                    break;
                }
            }
            if !is_converted_to_big_letters {
                let big_letters_keys: String = BIG_LETTERS_MAPPINGS.iter().map(|(k, _)| *k).collect::<Vec<_>>().join("");
                return Err(self.error(&format!("Could not convert the string {} to big letters. The string must have one of the following chars: '{}'", escape_string(&string, false), big_letters_keys), None));
            }
        }

        if is_fullwidth_string {
            let mut contains_non_fullwidth_char = false;
            for token in string_tokens.iter_mut() {
                if token.type_ != StringTokenType::Text {
                    continue;
                }
                let mut converted = String::with_capacity(token.text.len());
                for c in token.text.chars() {
                    let mut buffer = [0u8; 4];
                    match g().fullwidth_mappings.get(c.encode_utf8(&mut buffer)) {
                        Some(mapping) => converted.push_str(mapping),
                        None => {
                            converted.push(c);
                            contains_non_fullwidth_char = true;
                        }
                    }
                }
                token.text = converted;
            }
            if contains_non_fullwidth_char {
                self.warn("w_not_total_fullwidth", &format!("Could not fully convert the string {} to fullwidth characters", escape_string(&string, false)), None);
            }
        }
        if is_cased_string {
            for token in string_tokens.iter_mut() {
                if token.type_ != StringTokenType::Text {
                    continue;
                }
                //JS: token.text.replace(/e([0123456789!\?\/@"\&#\^\$\*%])/g, "\u{450}$1")
                token.text = replace_letter_before_special_char(&token.text, 'e', '\u{450}');
                //JS: token.text.replace(/n([0123456789!\?\/@"\&#\^\$\*%])/g, "\u{1f9}$1")
                token.text = replace_letter_before_special_char(&token.text, 'n', '\u{1f9}');
                for &(key, value) in CASE_SENSITIVE_REPLACEMENTS.iter() {
                    //JS: replace(new RegExp(key, "g"), value), the keys are plain strings
                    token.text = token.text.replace(key, value);
                }
            }
        }

        //This has the side effect that the converted string will be shown in errors/warnings, but it is worth it to avoid potential bugs by using the ast name instead of stringTokens.map() and not having the string modifiers apply.
        let string = string_tokens.iter().map(|x| x.text.as_str()).collect::<Vec<_>>().join("");

        let result = if is_localized_string {
            let mut string_args = vec![self.ast_typed(&string, "LocalizedStringLiteral")?];
            string_args.extend(format_args);
            self.ast_args("__localizedString__", string_args)?
        } else {
            let mut string_args = vec![self.ast_typed(&string, "CustomStringLiteral")?];
            string_args.extend(format_args);
            self.ast_args("__customString__", string_args)?
        };
        result.set_string_tokens(Some(string_tokens));
        Ok(result)
    }

    //This function cannot be in utils/compilation.ts, otherwise it causes import order issues
    pub fn custom_game_settings_ast_to_object(&self, custom_game_settings: &Ast) -> OpyResult<Json> {
        //console.log(customGameSettings);
        if custom_game_settings.is("__settings__") {
            let dict = custom_game_settings.arg(0);
            if !dict.is("__dict__") {
                return Err(self.error(&format!("Expected custom game settings to be a dictionary, but got {}", function_name_to_string(&dict)), Some(&dict.file_stack())));
            }
            return self.custom_game_settings_ast_to_object(&dict);
        }
        if custom_game_settings.is("__dict__") {
            let mut result = Json::new_object();
            for dict_elem in custom_game_settings.args() {
                if !dict_elem.is("__dictElem__") {
                    return Err(self.error(&format!("Expected dict element, but got {}", function_name_to_string(&dict_elem)), Some(&dict_elem.file_stack())));
                }
                let key = self.custom_game_settings_ast_to_object(&dict_elem.arg(0))?;
                let key = match key {
                    Json::String(s) => s,
                    other => return Err(self.error(&format!("Dictionary key must be a string literal, got '{}' of type {}", other.to_js_string(), js_typeof(&other)), None)),
                };
                if result.has(&key) {
                    return Err(self.error(&format!("Duplicate key '{}' in custom game settings", key), None));
                }
                let value = self.custom_game_settings_ast_to_object(&dict_elem.arg(1))?;
                result.set(key, value);
            }
            return Ok(result);
        }
        if custom_game_settings.is("__array__") {
            return Ok(Json::Array(custom_game_settings.args().iter().map(|x| self.custom_game_settings_ast_to_object(x)).collect::<OpyResult<Vec<_>>>()?));
        }
        if custom_game_settings.is("__customString__") {
            if custom_game_settings.nb_args() > 1 {
                return Err(self.error(&format!("Could not optimize string {} to be without formatters", escape_string(&custom_game_settings.arg(0).name(), false)), Some(&custom_game_settings.file_stack())));
            }
            return Ok(Json::String(custom_game_settings.arg(0).name().to_string()));
        }
        if custom_game_settings.is("__number__") {
            return Ok(Json::Number(custom_game_settings.arg(0).num_value()));
        }
        if custom_game_settings.is("true") {
            return Ok(Json::Bool(true));
        }
        if custom_game_settings.is("false") {
            return Ok(Json::Bool(false));
        }
        Err(self.error(
            &format!("Unhandled {} in custom game settings, expected dict, array, string, number or boolean", function_name_to_string(custom_game_settings)),
            Some(&custom_game_settings.file_stack()),
        ))
    }
}

/// `(\d*)` group of a formatter -> `argIndex` (`formatterMatch[1] === "" || isFormattedString ? null : parseInt(formatterMatch[1])`).
fn formatter_arg_index(group: &str, is_formatted_string: bool) -> Option<usize> {
    if group.is_empty() || is_formatted_string {
        None
    } else {
        //The group only contains ASCII digits here, so parseInt is a plain decimal conversion.
        Some(group.parse::<f64>().expect("formatter index is not a number") as usize)
    }
}

/// Sticky match of `\{(\d*)\}` (or `\{([^}]*)\}` for f-strings) at byte `pos`. Returns (end, group start, group end).
/// The match is deterministic: the repetition stops at the first character that is not a digit (resp. at the first '}').
fn match_formatter(bytes: &[u8], pos: usize, is_formatted_string: bool) -> Option<(usize, usize, usize)> {
    if bytes.get(pos) != Some(&b'{') {
        return None;
    }
    let mut j = pos + 1;
    if is_formatted_string {
        while j < bytes.len() && bytes[j] != b'}' {
            j += 1;
        }
    } else {
        while j < bytes.len() && bytes[j].is_ascii_digit() {
            j += 1;
        }
    }
    if j < bytes.len() && bytes[j] == b'}' {
        Some((j + 1, pos + 1, j))
    } else {
        None
    }
}

/// Sticky match of `\{` + formatterPattern + `\}` at byte `pos`. Returns the end of the match.
fn match_formatter_escape(bytes: &[u8], pos: usize, is_formatted_string: bool) -> Option<usize> {
    if bytes.get(pos) != Some(&b'{') {
        return None;
    }
    let (end, _, _) = match_formatter(bytes, pos + 1, is_formatted_string)?;
    if bytes.get(end) == Some(&b'}') {
        Some(end + 1)
    } else {
        None
    }
}

/// Sticky, case-insensitive match of `(<(tx\s*|fg\s*#?)([0-9a-fA-F]|(?<!\{)FORMATTER)+>)|(</fg>)` at byte `pos`. Returns the end of the match.
/// No backtracking is needed: `\s*` and `#?` cannot be given back (the repetition must start with a hex digit or '{'),
/// and the repetition cannot be given back either (it is followed by '>', which neither a hex digit nor '{' is).
fn match_tag(string: &str, pos: usize, is_formatted_string: bool) -> Option<usize> {
    let bytes = string.as_bytes();
    //First alternative
    if bytes.get(pos) == Some(&b'<') && pos + 3 <= bytes.len() {
        let is_tx = bytes[pos + 1].eq_ignore_ascii_case(&b't') && bytes[pos + 2].eq_ignore_ascii_case(&b'x');
        let is_fg = bytes[pos + 1].eq_ignore_ascii_case(&b'f') && bytes[pos + 2].eq_ignore_ascii_case(&b'g');
        if is_tx || is_fg {
            let mut j = pos + 3;
            //\s*
            while j < bytes.len() {
                let c = string[j..].chars().next().unwrap();
                if !js::is_js_whitespace(c) {
                    break;
                }
                j += c.len_utf8();
            }
            //#?
            if is_fg && j < bytes.len() && bytes[j] == b'#' {
                j += 1;
            }
            //([0-9a-fA-F]|(?<!\{)FORMATTER)+
            let mut nb_repetitions = 0;
            loop {
                if j < bytes.len() && bytes[j].is_ascii_hexdigit() {
                    j += 1;
                    nb_repetitions += 1;
                    continue;
                }
                if j < bytes.len() && bytes[j] == b'{' && (j == 0 || bytes[j - 1] != b'{') {
                    if let Some((end, _, _)) = match_formatter(bytes, j, is_formatted_string) {
                        j = end;
                        nb_repetitions += 1;
                        continue;
                    }
                }
                break;
            }
            if nb_repetitions > 0 && bytes.get(j) == Some(&b'>') {
                return Some(j + 1);
            }
        }
    }
    //Second alternative
    if pos + 5 <= bytes.len() && bytes[pos..pos + 5].eq_ignore_ascii_case(b"</fg>") {
        return Some(pos + 5);
    }
    None
}

/// `text.replace(/<letter>([0123456789!\?\/@"\&#\^\$\*%])/g, "<replacement>$1")`
fn replace_letter_before_special_char(text: &str, letter: char, replacement: char) -> String {
    const SPECIAL_CHARS: &str = "0123456789!?/@\"&#^$*%";
    let chars: Vec<char> = text.chars().collect();
    let mut result = String::with_capacity(text.len());
    let mut k = 0;
    while k < chars.len() {
        if chars[k] == letter && k + 1 < chars.len() && SPECIAL_CHARS.contains(chars[k + 1]) {
            result.push(replacement);
            result.push(chars[k + 1]);
            k += 2;
        } else {
            result.push(chars[k]);
            k += 1;
        }
    }
    result
}
