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

//! Port of src/utils/compilation.ts.

use std::cmp::Ordering;

use crate::prelude::*;
use crate::utils::ast::replace_function_in_ast;
use crate::utils::strings::{escape_bad_words, escape_string, get_utf8_byte_length, get_utf8_length};

/// JS `ToPrimitive` for JSON values (arrays and objects become their string conversion).
fn to_primitive(value: &Json) -> Json {
    match value {
        Json::Array(_) | Json::Object(_) => Json::String(value.to_js_string()),
        other => other.clone(),
    }
}

/// JS `ToNumber` for primitive JSON values (null is converted to 0).
fn to_number(value: &Json) -> f64 {
    match value {
        Json::Number(n) => *n,
        Json::String(s) => js::str_to_num(s),
        Json::Bool(b) => {
            if *b {
                1.0
            } else {
                0.0
            }
        }
        Json::Null => 0.0,
        Json::Array(_) | Json::Object(_) => js::str_to_num(&value.to_js_string()),
    }
}

/// JS `a > b` (abstract relational comparison) on JSON values.
fn js_greater_than(a: &Json, b: &Json) -> bool {
    let (a, b) = (to_primitive(a), to_primitive(b));
    if let (Json::String(x), Json::String(y)) = (&a, &b) {
        return js::compare_utf16(x, y) == Ordering::Greater;
    }
    //Comparisons with NaN are false
    to_number(&a) > to_number(&b)
}

impl OverPyCompiler {
    pub fn compile_custom_game_settings_dict(&self, provided_settings: &Json, ref_dict: &Json) -> OpyResult<Json> {
        let mut result = Json::new_object();
        for key_ in provided_settings.keys() {
            let provided_value = &provided_settings[key_.as_str()];
            let ws_key = match self.tows(&key_, ref_dict, None) {
                Ok(ws_key) => ws_key,
                Err(_) => {
                    result.set(key_.clone(), provided_value.clone());
                    continue;
                }
            };

            if !ref_dict.has(&key_) {
                return Err(self.error(&format!("Unknown setting '{}'", key_), None));
            }
            let key = key_.as_str();
            let ref_entry = &ref_dict[key];
            if !ref_entry.has("values") {
                return Err(self.error(&format!("Setting '{}' has no values", key), None));
            }
            let ref_values = &ref_entry["values"];

            if ref_values.is_object() || ref_values.is_array() || ref_values.is_null() {
                //typeof refValues === "object"
                //try { result[wsKey] = this.tows(providedSettings[key], refValues); } catch (e) { result[wsKey] = providedSettings[key]; }
                let translated = match provided_value {
                    //tows() treats objects (and arrays) as tokens, whose "text" member is undefined: no translation is ever found.
                    //(The TS code also sets this.fileStack to undefined in that case, which is not reproduced.)
                    //For null, reading null.fileStack throws a TypeError, caught by the catch block.
                    Json::Object(_) | Json::Array(_) | Json::Null => None,
                    other => self.tows(&other.to_js_string(), ref_values, None).ok(),
                };
                result.set(
                    ws_key,
                    match translated {
                        Some(translated) => Json::String(translated),
                        None => provided_value.clone(),
                    },
                );
            } else if ref_values.as_str() == Some("__string__") {
                //JS: getUtf8Length() returns 0 for non-strings, then escapeString() throws a TypeError ("content.replace is not a function").
                let provided_str = match provided_value.as_str() {
                    Some(s) => s,
                    None => panic!("TypeError: content.replace is not a function (the value of setting '{}' is not a string: {})", key, provided_value.stringify()),
                };
                if let Some(max_chars) = ref_entry.get_f64("maxChars") {
                    if get_utf8_length(provided_str) as f64 > max_chars {
                        return Err(self.error(&format!("String for '{}' must not have more than {} chars", key, js::num_to_str(max_chars)), None));
                    }
                } else if let Some(max_bytes) = ref_entry.get_f64("maxBytes") {
                    if get_utf8_byte_length(provided_str) as f64 > max_bytes {
                        return Err(self.error(&format!("String for '{}' must not have more than {} bytes", key, js::num_to_str(max_bytes)), None));
                    }
                }
                result.set(ws_key, Json::String(escape_bad_words(&escape_string(provided_str, true))));
            } else if matches!(ref_values.as_str(), Some("__percent__") | Some("__int__") | Some("__float__")) {
                //"max" in refEntry && refEntry.max !== undefined && providedSettings[key] > refEntry.max
                if let Some(max) = ref_entry.get("max") {
                    if js_greater_than(provided_value, max) {
                        return Err(self.error(&format!("Value for '{}' must not exceed {}%", key, max.to_js_string()), None));
                    }
                }
                if let Some(min) = ref_entry.get("min") {
                    //providedSettings[key] < refEntry.min
                    if js_greater_than(min, provided_value) {
                        return Err(self.error(&format!("Value for '{}' must be higher than {}%", key, min.to_js_string()), None));
                    }
                }
                if ref_entry["values"].as_str() == Some("__int__") {
                    //Number.isInteger(providedSettings[key])
                    if !matches!(provided_value, Json::Number(n) if js::is_integer(*n)) {
                        return Err(self.error(&format!("Value for '{}' must be an integer", key), None));
                    }
                }
                if ref_values.as_str() == Some("__percent__") {
                    result.set(ws_key, Json::String(format!("{}%", provided_value.to_js_string())));
                } else {
                    result.set(ws_key, provided_value.clone());
                }
            } else if ref_values.as_str() == Some("__boolYesNo__") {
                let value = if matches!(provided_value, Json::Bool(true)) { self.tows("__yes__", &g().custom_game_settings_kw, None)? } else { self.tows("__no__", &g().custom_game_settings_kw, None)? };
                result.set(ws_key, Json::String(value));
            } else if ref_values.as_str() == Some("__boolEnabled__") {
                let value = if matches!(provided_value, Json::Bool(true)) { self.tows("__enabled__", &g().custom_game_settings_kw, None)? } else { self.tows("__disabled__", &g().custom_game_settings_kw, None)? };
                result.set(ws_key, Json::String(value));
            } else if ref_values.as_str() == Some("__boolOnOff__") {
                let value = if matches!(provided_value, Json::Bool(true)) { self.tows("__on__", &g().custom_game_settings_kw, None)? } else { self.tows("__off__", &g().custom_game_settings_kw, None)? };
                result.set(ws_key, Json::String(value));
            } else if ref_values.as_str() == Some("__boolReverseEnabled__") {
                let value = if matches!(provided_value, Json::Bool(true)) { self.tows("__disabled__", &g().custom_game_settings_kw, None)? } else { self.tows("__enabled__", &g().custom_game_settings_kw, None)? };
                result.set(ws_key, Json::String(value));
            } else if ref_values.as_str() == Some("__boolReverseOnOff__") {
                let value = if matches!(provided_value, Json::Bool(true)) { self.tows("__off__", &g().custom_game_settings_kw, None)? } else { self.tows("__on__", &g().custom_game_settings_kw, None)? };
                result.set(ws_key, Json::String(value));
            } else {
                return Err(self.error(&format!("Unknown value type {}", ref_values.to_js_string()), None));
            }
        }
        Ok(result)
    }
}

/// As the workshop does not accept numbers that are too long (such as 0.22585181552505867),
/// trim all numbers to 15 decimal places.
pub fn trim_nb(x: &str) -> String {
    //Positions are in UTF-16 code units, as in JS (number literals are ASCII anyway).
    let x: Vec<u16> = x.encode_utf16().collect();
    let dot = '.' as u16;
    let e = 'e' as u16;
    let mut result = x.clone();
    if let Some(dot_pos) = result.iter().position(|&c| c == dot) {
        result.truncate((dot_pos + 16).min(result.len()));
    }
    //To not trim 1.2246467991473532e-16 into 1.2246467991473532.
    //Thanks MagicMan for reporting this.
    if let Some(e_pos) = x.iter().position(|&c| c == e) {
        if !result.contains(&e) {
            result.extend_from_slice(&x[e_pos..]);
        }
    }
    String::from_utf16_lossy(&result)
}

impl OverPyCompiler {
    pub fn parse_opy_macro_ast(&self, content: &Ast) -> OpyResult<Ast> {
        let name = content.name();
        if !g().opy_macros.has(&name) {
            return Err(self.error(&format!("Unknown macro '{}'", name), Some(&content.file_stack())));
        }
        let macro_def = &g().opy_macros[name.as_str()];
        //opyMacros[content.name].args || []
        let macro_args: &[Json] = match macro_def["args"].as_array() {
            Some(args) => args.as_slice(),
            None => &[],
        };

        for (i, arg) in macro_args.iter().enumerate() {
            if arg.get_truthy("isDuplicatedInMacro") && self.ast_contains_random(&content.arg(i))? {
                let arg_name = arg["name"].to_js_string();
                return Err(self.error(&format!("Cannot use random functions in argument '{}' of macro '{}', as it is duplicated within the macro", arg_name, name), Some(&content.arg(i).file_stack())));
            }
        }

        let macro_ = macro_def.get_str("macro").unwrap_or_else(|| panic!("Macro '{}' has no 'macro' field", name));

        let arg_names: Vec<String> = macro_args.iter().map(|arg| format!("${}", arg["name"].to_js_string())).collect();
        self.parse_opy_macro(macro_, &js::strs(&arg_names), &content.args(), MacroCacheScope::Global)
    }
}

thread_local! {
    /// Cache of the parsed ASTs of internal macros (the macros in data/opy/macros.ts, the constant macro strings used by the compiler, and argument defaults), keyed by the macro text.
    /// Those macros do not depend on the user's code, so they can be parsed once per process instead of being tokenized and parsed at every use.
    /// Macros built from user content (translated strings, rule prefix template...) must not use this cache.
    /// (Thread-local, as `Ast` is not thread-safe.)
    static INTERNAL_MACRO_AST_CACHE: RefCell<HashMap<String, Ast>> = RefCell::new(HashMap::default());
}

/// `setAstCompilerAndFileStack`: the Rust `Ast` has no compiler reference, so only the file stack is set.
fn set_ast_compiler_and_file_stack(ast: &Ast, file_stack: &FileStack) {
    ast.set_file_stack(file_stack.clone());
    for arg in ast.args() {
        set_ast_compiler_and_file_stack(&arg, file_stack);
    }
    for child in ast.children() {
        set_ast_compiler_and_file_stack(&child, file_stack);
    }
}

impl OverPyCompiler {
    /// @param cacheScope Whether the parsed AST of the macro text is cached:
    /// - `Global` (`true`): the macro text is independent from the user's code, so it is cached for the whole process;
    /// - `Compilation` (`"compilation"`): the macro text is user content that is used multiple times (eg the rule prefix template), so it is cached for this compilation only;
    /// - `NoCache` (`false`): no caching.
    pub fn parse_opy_macro(&self, macro_: &str, arg_names: &[&str], args: &[Ast], cache_scope: MacroCacheScope) -> OpyResult<Ast> {
        let mut result: Ast = match cache_scope {
            MacroCacheScope::Global => {
                //Do not hold the cache borrow while parsing: parsing may itself use the cache (argument defaults).
                let cached_ast = INTERNAL_MACRO_AST_CACHE.with(|cache| cache.borrow().get(macro_).cloned());
                let cached_ast = match cached_ast {
                    Some(cached_ast) => cached_ast,
                    None => {
                        //Parse with a fresh compiler so the cached AST does not depend on the state of the current compilation (user variables, macros, etc)
                        let cached_ast = OverPyCompiler::new().parse_opy_macro(macro_, &[], &[], MacroCacheScope::NoCache)?;
                        INTERNAL_MACRO_AST_CACHE.with(|cache| cache.borrow_mut().insert(macro_.to_string(), cached_ast.clone()));
                        cached_ast
                    }
                };
                let result = cached_ast.deep_clone();
                set_ast_compiler_and_file_stack(&result, &self.file_stack());
                result
            }
            MacroCacheScope::Compilation => {
                let cached_ast = self.compilation_macro_ast_cache.borrow().get(macro_).cloned();
                let cached_ast = match cached_ast {
                    Some(cached_ast) => cached_ast,
                    None => {
                        let cached_ast = self.parse_opy_macro(macro_, &[], &[], MacroCacheScope::NoCache)?;
                        self.compilation_macro_ast_cache.borrow_mut().insert(macro_.to_string(), cached_ast.clone());
                        cached_ast
                    }
                };
                let result = cached_ast.deep_clone();
                set_ast_compiler_and_file_stack(&result, &self.file_stack());
                result
            }
            MacroCacheScope::NoCache => {
                let lines = self.tokenize(macro_)?;
                let ast_lines = self.parse_lines(&lines)?;
                if ast_lines.len() != 1 {
                    return Err(self.error(&format!("Macro '{}' should only have one line", macro_), None));
                }
                ast_lines.into_iter().next().expect("one line")
            }
        };
        for (i, arg) in arg_names.iter().enumerate() {
            result = replace_function_in_ast(&result, arg, &args[i]);
        }
        Ok(result)
    }

    pub fn parse_ast_macro(&self, macro_: &Ast) -> OpyResult<Vec<Ast>> {
        let macro_name = macro_.name();
        if !self.ast_macros.borrow().contains_key(&macro_name) {
            return Err(self.error(&format!("Unknown macro '{}'", macro_name), Some(&macro_.file_stack())));
        }

        fn set_macro_filestack(ast: &Ast, file_stack: &FileStack) {
            let mut new_file_stack = file_stack.clone();
            //[...fileStack, ast.fileStack[ast.fileStack.length - 1]] (an AST always has a non-empty file stack)
            if let Some(last) = ast.b().file_stack.last() {
                new_file_stack.push(last.clone());
            }
            ast.set_file_stack(new_file_stack);
            for arg in ast.args() {
                set_macro_filestack(&arg, file_stack);
            }
            for child in ast.children() {
                set_macro_filestack(&child, file_stack);
            }
        }

        //console.log("ast macro", macro);
        //console.log("filestack", fileStack);
        let (lines, arg_names): (Vec<Ast>, Vec<String>) = {
            let ast_macros = self.ast_macros.borrow();
            let macro_data = ast_macros.get(&macro_name).expect("checked above");
            (macro_data.lines.clone(), macro_data.args.iter().map(|arg| arg.name.clone()).collect())
        };
        let mut result: Vec<Ast> = lines.iter().map(|line| line.deep_clone()).collect();
        let file_stack = self.file_stack();
        for i in 0..result.len() {
            for (j, arg) in arg_names.iter().enumerate() {
                let replacement = macro_.arg(j).deep_clone();
                result[i] = replace_function_in_ast(&result[i], &format!("${}", arg), &replacement);
            }
            set_macro_filestack(&result[i], &file_stack);
        }
        //console.log(result);
        Ok(result)
    }
}
