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

//! Port of src/decompiler/workshopToAst.ts.

use crate::prelude::*;
use crate::utils::decompilation::{js_substring, js_trim};
use crate::utils::logging::{debug, get_internal_file_stack};
use crate::utils::other::is_number;

//Workshop operators, from lowest to highest precedence.
const WS_OPERATORS: &[&[&str]] = &[&["+=", "-=", "*=", "/=", "%=", "^=", "="], &["?"], &["||"], &["&&"], &["==", "!="], &["<=", ">=", ">", "<"], &["+", "-"], &["*", "/", "%"], &["^"]];

fn binary_op_to_func_mapping(operator: &str) -> Option<&'static str> {
    match operator {
        "=" => Some("__assignTo__"),
        "||" => Some("__or__"),
        "&&" => Some("__and__"),
        "==" => Some("__equals__"),
        "!=" => Some("__inequals__"),
        "<=" => Some("__lessThanOrEquals__"),
        ">=" => Some("__greaterThanOrEquals__"),
        "<" => Some("__lessThan__"),
        ">" => Some("__greaterThan__"),
        "+" => Some("__add__"),
        "-" => Some("__subtract__"),
        "*" => Some("__multiply__"),
        "/" => Some("__divide__"),
        "%" => Some("__modulo__"),
        "^" => Some("__raiseToPower__"),
        _ => None,
    }
}

fn modify_op_to_func_mapping(operator: &str) -> Option<&'static str> {
    match operator {
        "+=" => Some("__add__"),
        "-=" => Some("__subtract__"),
        "*=" => Some("__multiply__"),
        "/=" => Some("__divide__"),
        "%=" => Some("__modulo__"),
        "^=" => Some("__raiseToPower__"),
        _ => None,
    }
}

fn compare_func_to_op_mapping(operator: &str) -> Option<&'static str> {
    match operator {
        "==" => Some("__equals__"),
        "!=" => Some("__inequals__"),
        "<=" => Some("__lessThanOrEquals__"),
        ">=" => Some("__greaterThanOrEquals__"),
        "<" => Some("__lessThan__"),
        ">" => Some("__greaterThan__"),
        _ => None,
    }
}

/// `content.replace(/\n\t*/g, " ")`
fn replace_newlines_and_following_tabs(content: &str) -> String {
    let mut result = String::with_capacity(content.len());
    let mut chars = content.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\n' {
            result.push(' ');
            while chars.peek() == Some(&'\t') {
                chars.next();
            }
        } else {
            result.push(c);
        }
    }
    result
}

/// `str.substring(1)` (skips the first character).
fn skip_first_char(s: &str) -> &str {
    match s.chars().next() {
        Some(c) => &s[c.len_utf8()..],
        None => s,
    }
}

impl OverPyCompiler {
    pub fn decompile_rule_to_ast(&self, content: &str) -> OpyResult<Ast> {
        //Reset rule-specific global variables
        self.decompiler_gotos.borrow_mut().clear();
        self.nb_tabs.set(0);

        //Check for potential error
        if !self.current_array_element_name.borrow().is_empty() && !self.current_array_index_name.borrow().is_empty() {
            return Err(self.error("Current array element names weren't cleared", None));
        }

        let bracket_pos = self.get_bracket_positions(content, false, false)?;
        if bracket_pos.len() != 4 {
            return Err(self.error(&format!("Invalid rule (mismatched brackets): has {} top-level brackets, should be 4", bracket_pos.len()), None));
        }

        let mut rule_attributes = RuleAttributes::default();

        let rule_name = &content[bracket_pos[0] + 1..bracket_pos[1]];
        rule_attributes.name = Some(self.unescape_string(rule_name, false)?);

        let mut current_rule_is_disabled = false;
        if js::trim(content).starts_with(&self.tows("__disabled__", &g().rule_kw, None)?) {
            current_rule_is_disabled = true;
        }

        if DEBUG_MODE {
            debug(&format!("Decompiling rule {}", rule_name));
        }

        //The TS code wraps the rest in a try/catch that only rethrows the error (followed by an unreachable `throw this.error("In rule "+ruleName+": " + e)`).

        let rule_content = &content[bracket_pos[2] + 1..bracket_pos[3]];

        let mut bracket_pos2: Vec<i64> = vec![-1];
        bracket_pos2.extend(self.get_bracket_positions(rule_content, false, false)?.iter().map(|&x| x as i64));

        let mut event_inst: Vec<String> = Vec::new();
        let mut conditions = String::new();
        let mut actions = String::new();

        let mut i = 0;
        while i + 2 < bracket_pos2.len() {
            let field_name = self.topy(js_substring(rule_content, bracket_pos2[i] + 1, bracket_pos2[i + 1]), &g().rule_kw, None)?;
            let field_content = js_substring(rule_content, bracket_pos2[i + 1] + 1, bracket_pos2[i + 2]);
            if field_name == "__event__" {
                event_inst = self.split_instructions(field_content)?;
            } else if field_name == "__conditions__" {
                //conditions = splitInstructions(ruleContent.substring(bracketPos2[i+1]+1, bracketPos2[i+2]));
                conditions = format!("conditions {{{}}}", field_content);
            } else if field_name == "__actions__" {
                //actions = splitInstructions(ruleContent.substring(bracketPos2[i+1]+1, bracketPos2[i+2]));
                actions = format!("actions {{{}}}", field_content);
            } else {
                return Err(self.error(&format!("Unknown field name {} in rule {}", field_name, rule_name), None));
            }
            i += 2;
        }

        //Parse events
        if !event_inst.is_empty() {
            let event_name = self.topy(&event_inst[0], &g().event_kw, None)?;
            rule_attributes.event = Some(event_name.clone());

            if event_name == "__subroutine__" {
                if event_inst.len() != 2 {
                    return Err(self.error("Malformed subroutine event", None));
                }
                let subroutine_name = self.translate_subroutine_to_py(js::trim(&event_inst[1]), &get_internal_file_stack())?;
                rule_attributes.subroutine_name = Some(subroutine_name);
            } else {
                if event_inst.len() > 1 {
                    //There cannot be only 2 event instructions: it's either 1 (global) or 3 (every other event).
                    rule_attributes.event_team = Some(self.topy(&event_inst[1], &g().event_team_kw, None)?);
                    rule_attributes.event_player = Some(self.topy(&event_inst[2], &g().event_player_kw, None)?);
                }
            }
        }

        //Parse conditions
        if !conditions.is_empty() {
            rule_attributes.conditions = Some(self.decompile_conditions(&conditions)?);
        }

        //Parse actions
        let mut ast_actions: Vec<Ast> = Vec::new();
        if !actions.is_empty() {
            ast_actions = self.decompile_actions(&actions)?;
        }

        let ast_rule = self.ast("__rule__", Vec::new(), ast_actions, None)?;
        rule_attributes.is_disabled = Some(current_rule_is_disabled);
        ast_rule.set_rule_attributes(rule_attributes);

        Ok(ast_rule)
    }

    pub fn decompile_conditions(&self, content: &str) -> OpyResult<Vec<Ast>> {
        let start = content.find('{').map(|x| x as i64).unwrap_or(-1) + 1;
        let end = content.rfind('}').map(|x| x as i64).unwrap_or(-1);
        let conditions = self.split_instructions(js_substring(content, start, end))?;

        let mut ast_conditions = Vec::new();
        for condition in conditions.iter() {
            let mut condition = js_trim(condition);

            let mut current_condition_comment = String::new();
            let mut is_current_condition_disabled = false;
            //Check if there is a comment. Note: comments can be concatenated
            while condition.starts_with('"') {
                let condition_comment = self.get_prefix_string(&condition)?;
                condition = js_trim(&condition[condition_comment.len()..]);
                current_condition_comment += &self.unescape_string(&condition_comment, false)?;
            }

            //Check if the condition is disabled
            if condition.starts_with(&self.tows("__disabled__", &g().rule_kw, None)?) {
                is_current_condition_disabled = true;
                let disabled_len = self.tows("__disabled__", &g().rule_kw, None)?.len();
                condition = js_trim(&condition[disabled_len..]);
            }

            let ast_condition = self.decompile(&condition)?;
            if !current_condition_comment.is_empty() {
                ast_condition.set_comment(Some(current_condition_comment));
            }
            ast_condition.m().is_disabled = is_current_condition_disabled;
            ast_conditions.push(ast_condition);
        }

        Ok(ast_conditions)
    }

    pub fn decompile_actions(&self, content: &str) -> OpyResult<Vec<Ast>> {
        let mut ast_actions = Vec::new();
        let start = content.find('{').map(|x| x as i64).unwrap_or(-1) + 1;
        let end = content.rfind('}').map(|x| x as i64).unwrap_or(-1);
        let actions = self.split_instructions(js_substring(content, start, end))?;

        for action in actions.iter() {
            ast_actions.push(self.decompile_action(action)?);
        }

        Ok(ast_actions)
    }

    pub fn decompile_action(&self, content: &str) -> OpyResult<Ast> {
        let mut is_current_action_disabled = false;
        let mut current_action_comment = String::new();
        let mut content = js_trim(content);

        while content.starts_with('"') {
            let action_comment = self.get_prefix_string(&content)?;
            content = js_trim(&content[action_comment.len()..]);
            current_action_comment += &self.unescape_string(&action_comment, false)?;
        }
        let disabled_prefix = format!("{} ", self.tows("__disabled__", &g().rule_kw, None)?);
        if content.starts_with(&disabled_prefix) {
            is_current_action_disabled = true;
            content = content[disabled_prefix.len()..].to_string();
        }

        let decompiled_action = self.decompile(&content)?;
        decompiled_action.m().is_disabled = is_current_action_disabled;
        if !current_action_comment.is_empty() {
            decompiled_action.set_comment(Some(current_action_comment));
        }

        Ok(decompiled_action)
    }

    //Main parser function for workshop -> overpy.
    pub fn decompile(&self, content: &str) -> OpyResult<Ast> {
        let content = js_trim(content);
        let mut content = replace_newlines_and_following_tabs(&content);
        if DEBUG_MODE {
            debug(&format!("Decompiling '{}'", content));
        }

        //Split on operators
        for operator_group in WS_OPERATORS.iter() {
            let spaced_operators: Vec<String> = operator_group.iter().map(|x| format!(" {} ", x)).collect();
            let spaced_operators: Vec<&str> = spaced_operators.iter().map(|x| x.as_str()).collect();
            //The power operator is right to left, so split left to right
            let operator_check = if operator_group.contains(&"^") {
                self.get_operator_in_str(&content, &spaced_operators, true)?
            } else {
                self.get_operator_in_str(&content, &spaced_operators, false)?
            };

            if let Some(operator_found) = operator_check.operator_found {
                let operator = js_trim(&operator_found);
                if DEBUG_MODE {
                    debug(&format!("Handling operator '{}'", operator));
                }

                let operator_position = operator_check.operator_position as usize;
                let operands = [content[..operator_position].to_string(), content[operator_position + operator_found.len()..].to_string()];
                if let Some(func_name) = binary_op_to_func_mapping(&operator) {
                    let args = vec![self.decompile(&operands[0])?, self.decompile(&operands[1])?];
                    return self.ast_args(func_name, args);
                } else if let Some(func_name) = modify_op_to_func_mapping(&operator) {
                    let args = vec![self.decompile(&operands[0])?, self.ast(func_name, Vec::new(), Vec::new(), Some(Type::name("__Operation__")))?, self.decompile(&operands[1])?];
                    return self.ast_args("__modifyVar__", args);
                } else if operator == "?" {
                    let else_operands = self.split_str_on_delimiter(&operands[1], ":", false, false)?;
                    if else_operands.len() != 2 {
                        return Err(self.error("Found '?', but no ':'", None));
                    }
                    let args = vec![self.decompile(&operands[0])?, self.decompile(&else_operands[0])?, self.decompile(&else_operands[1])?];
                    return self.ast_args("__ifThenElse__", args);
                } else {
                    return Err(self.error(&format!("Unhandled operator '{}'", operator), None));
                }
            }
        }

        //Check for "!" operator
        if content.starts_with('!') {
            let arg = self.decompile(&content[1..])?;
            return self.ast_args("__not__", vec![arg]);
        }

        //Check for array index
        if content.ends_with(']') {
            let bracket_pos = self.get_bracket_positions(&content, false, false)?;
            let opening = bracket_pos[bracket_pos.len() - 2];
            let closing = bracket_pos[bracket_pos.len() - 1];
            let args = vec![self.decompile(&content[..opening])?, self.decompile(&content[opening + 1..closing])?];
            return self.ast_args("__valueInArray__", args);
        }

        //Check for the "." operator

        let mut dot_operands = self.split_str_on_delimiter(&content, ".", false, true)?;
        if dot_operands.len() == 2 {
            dot_operands = dot_operands.iter().map(|x| js_trim(x)).collect();
            if is_number(&Json::from(dot_operands[0].as_str())) {
                if dot_operands[0].starts_with('-') {
                    let number = self.get_ast_for_number(js::str_to_num(skip_first_char(&content)));
                    return self.ast_args("__negate__", vec![number]);
                } else {
                    return Ok(self.get_ast_for_number(js::str_to_num(&content)));
                }
            }
            if dot_operands[0] == self.tows("__global__", &g().value_func_kw, None)? {
                let var = self.ast(&self.translate_var_to_py(&dot_operands[1], true, &get_internal_file_stack())?, Vec::new(), Vec::new(), Some(Type::name("GlobalVariable")))?;
                return self.ast_args("__globalVar__", vec![var]);
            } else {
                let player = self.decompile(&dot_operands[0])?;
                let var = self.ast(&self.translate_var_to_py(&dot_operands[1], false, &get_internal_file_stack())?, Vec::new(), Vec::new(), Some(Type::name("PlayerVariable")))?;
                return self.ast_args("__playerVar__", vec![player, var]);
            }
        }

        let bracket_pos = self.get_bracket_positions(&content, false, false)?;

        let mut has_args = false;
        if bracket_pos.len() == 2 {
            has_args = true;
        } else if !bracket_pos.is_empty() {
            return Err(self.error(&format!("Mismatched top-level brackets in action {}: expected 0 or 2, found {}", content, bracket_pos.len()), None));
        }

        //Check if the whole string is in parentheses
        if bracket_pos.len() == 2 && bracket_pos[0] == 0 && bracket_pos[1] == content.len() - 1 {
            return self.decompile(&content[1..content.len() - 1]);
        }

        //Check if there are empty parentheses
        if bracket_pos.len() == 2 && js::trim(&content[bracket_pos[0] + 1..bracket_pos[1]]).is_empty() {
            has_args = false;
            content = content[..bracket_pos[0]].to_string();
        }

        let mut name: String = if bracket_pos.len() == 2 { content[..bracket_pos[0]].to_string() } else { content.clone() };

        //Check for string literals
        if name.starts_with('"') {
            return self.ast(&self.unescape_string(&name, false)?, Vec::new(), Vec::new(), Some(Type::name("CustomStringLiteral")));
        }

        //Check for numbers
        if is_number(&Json::from(name.as_str())) {
            if name.starts_with('-') {
                let number = self.get_ast_for_number(js::str_to_num(&name[1..]));
                return self.ast_args("__negate__", vec![number]);
            } else {
                return Ok(self.get_ast_for_number(js::str_to_num(&name)));
            }
        }
        let normalized_name: String = name.to_lowercase().chars().filter(|c| !js::is_js_whitespace(*c)).collect();
        match self.topy(&normalized_name, &g().ws_func_kw, None) {
            Ok(translated) => name = translated,
            Err(_) => {
                //Is it a constant instead of a function?
                let mut name = self.topy(&normalized_name, &g().constant_kw, None)?;
                if name == "ColorLiteral.TEAM_1" {
                    name = "TeamLiteral.1".to_string();
                } else if name == "ColorLiteral.TEAM_2" {
                    name = "TeamLiteral.2".to_string();
                }
                let dot_index = name.find('.').map(|x| x as i64).unwrap_or(-1);
                let type_ = js_substring(&name, 0, dot_index);
                let elem = js_substring(&name, dot_index + 1, name.len() as i64);
                return self.ast(elem, Vec::new(), Vec::new(), Some(Type::name(type_)));
            }
        }

        //var hasNoArgs = false; (unused)
        if name.ends_with("()") {
            name = name[..name.len() - 2].to_string();
        }

        let mut args: Vec<String> = Vec::new();
        if has_args {
            args = self.get_args(&content[bracket_pos[0] + 1..bracket_pos[1]])?;
        }
        if DEBUG_MODE {
            debug(&format!("Name: '{}', arguments: {}", name, args.join(",")));
        }

        //Special functions

        if name == "__modifyGlobalVariable__" {
            let var = self.ast(&self.translate_var_to_py(&args[0], true, &get_internal_file_stack())?, Vec::new(), Vec::new(), Some(Type::name("GlobalVariable")))?;
            let global_var = self.ast_args("__globalVar__", vec![var])?;
            let operation = self.ast(&self.topy(&args[1], &g().constant_values["__Operation__"], None)?, Vec::new(), Vec::new(), Some(Type::name("__Operation__")))?;
            let value = self.decompile(&args[2])?;
            return self.ast_args("__modifyVar__", vec![global_var, operation, value]);
        }
        if name == "__modifyGlobalVariableAtIndex__" {
            let var = self.ast(&self.translate_var_to_py(&args[0], true, &get_internal_file_stack())?, Vec::new(), Vec::new(), Some(Type::name("GlobalVariable")))?;
            let global_var = self.ast_args("__globalVar__", vec![var])?;
            let index = self.decompile(&args[1])?;
            let value_in_array = self.ast_args("__valueInArray__", vec![global_var, index])?;
            let operation = self.ast(&self.topy(&args[2], &g().constant_values["__Operation__"], None)?, Vec::new(), Vec::new(), Some(Type::name("__Operation__")))?;
            let value = self.decompile(&args[3])?;
            return self.ast_args("__modifyVar__", vec![value_in_array, operation, value]);
        }
        if name == "__modifyPlayerVariable__" {
            let player = self.decompile(&args[0])?;
            let var = self.ast(&self.translate_var_to_py(&args[1], false, &get_internal_file_stack())?, Vec::new(), Vec::new(), Some(Type::name("PlayerVariable")))?;
            let player_var = self.ast_args("__playerVar__", vec![player, var])?;
            let operation = self.ast(&self.topy(&args[2], &g().constant_values["__Operation__"], None)?, Vec::new(), Vec::new(), Some(Type::name("__Operation__")))?;
            let value = self.decompile(&args[3])?;
            return self.ast_args("__modifyVar__", vec![player_var, operation, value]);
        }
        if name == "__modifyPlayerVariableAtIndex__" {
            let player = self.decompile(&args[0])?;
            let var = self.ast(&self.translate_var_to_py(&args[1], false, &get_internal_file_stack())?, Vec::new(), Vec::new(), Some(Type::name("PlayerVariable")))?;
            let player_var = self.ast_args("__playerVar__", vec![player, var])?;
            let index = self.decompile(&args[2])?;
            let value_in_array = self.ast_args("__valueInArray__", vec![player_var, index])?;
            let operation = self.ast(&self.topy(&args[3], &g().constant_values["__Operation__"], None)?, Vec::new(), Vec::new(), Some(Type::name("__Operation__")))?;
            let value = self.decompile(&args[4])?;
            return self.ast_args("__modifyVar__", vec![value_in_array, operation, value]);
        }
        if name == "__compare__" {
            let func_name = match compare_func_to_op_mapping(&args[1]) {
                Some(f) => f,
                None => return Err(self.error(&format!("Unknown operator '{}'", args[1]), None)),
            };
            let operands = vec![self.decompile(&args[0])?, self.decompile(&args[2])?];
            return self.ast_args(func_name, operands);
        }
        if name == "__forGlobalVariable__" {
            let var = self.ast(&self.translate_var_to_py(&args[0], true, &get_internal_file_stack())?, Vec::new(), Vec::new(), Some(Type::name("GlobalVariable")))?;
            let global_var = self.ast_args("__globalVar__", vec![var])?;
            let for_args = vec![global_var, self.decompile(&args[1])?, self.decompile(&args[2])?, self.decompile(&args[3])?];
            return self.ast_args("__for__", for_args);
        }
        if name == "__forPlayerVariable__" {
            let player = self.decompile(&args[0])?;
            let var = self.ast(&self.translate_var_to_py(&args[1], false, &get_internal_file_stack())?, Vec::new(), Vec::new(), Some(Type::name("PlayerVariable")))?;
            let player_var = self.ast_args("__playerVar__", vec![player, var])?;
            let for_args = vec![player_var, self.decompile(&args[2])?, self.decompile(&args[3])?, self.decompile(&args[4])?];
            return self.ast_args("__for__", for_args);
        }
        if name == "__round__" {
            let value = self.decompile(&args[0])?;
            let rounding = self.ast(&self.topy(&args[1], &g().constant_values["__Rounding__"], None)?, Vec::new(), Vec::new(), Some(Type::name("__Rounding__")))?;
            return self.ast_args("__round__", vec![value, rounding]);
        }
        if name == "__localizedString__" && args.is_empty() {
            return self.ast("STRING", Vec::new(), Vec::new(), Some(Type::name("HudReeval")));
        }
        if name == ".setInvisibility" && args.len() == 2 && args[1] == "\u{65e0}" {
            //Fix Chinese translation issue
            args[1] = match g().constant_values["Invis"]["NONE"]["zh-CN"].as_str() {
                Some(s) => s.to_string(),
                None => panic!("constantValues.Invis.NONE['zh-CN'] is not a string"),
            };
        }
        if name == ".startForcingOutlineFor" && args.len() == 4 {
            args.push("DEFAULT".to_string());
        }
        if name == "createWorkshopSettingBool" && args.len() == 3 {
            args.push("0".to_string());
        }
        if name == "createWorkshopSettingInt" && args.len() == 5 {
            args.push("0".to_string());
        }
        if name == "createWorkshopSettingFloat" && args.len() == 5 {
            args.push("0".to_string());
        }

        if (name == "__map__" || name == "__gamemode__") && args.is_empty() {
            args.push("__removed_from_ow2__".to_string());
        }

        if name == "__team__" && args.len() == 1 {
            return self.ast(&self.topy(&args[0], &g().event_team_kw, None)?.to_uppercase(), Vec::new(), Vec::new(), Some(Type::name("TeamLiteral")));
        }

        let ws_func = match g().ws_func_kw.get(&name) {
            Some(f) => f,
            None => return Err(self.error(&format!("Function '{}' is not in the function list", name), None)),
        };
        let ws_func_args = ws_func.get("args");
        if matches!(ws_func_args, Some(Json::Null)) {
            if !args.is_empty() {
                return Err(self.error(&format!("Function '{}' has {}args, expected 0", name, args.len()), None));
            }
        } else {
            if name == "__localizedString__" || name == "__customString__" {
                if args.is_empty() {
                    return Err(self.error(&format!("Function '{}' has {}args, expected at least 1", name, args.len()), None));
                }
            } else if name != "__array__" {
                //wsFuncKw[name].args?.length
                let expected_nb_args = ws_func_args.and_then(|a| a.as_array()).map(|a| a.len());
                if Some(args.len()) != expected_nb_args {
                    let expected = match expected_nb_args {
                        Some(n) => n.to_string(),
                        None => "<ERR: UNDEFINED ARGS>".to_string(),
                    };
                    return Err(self.error(&format!("Function '{}' has {}args, expected {}", name, args.len(), expected), None));
                }
            }
        }
        let mut ast_args: Vec<Ast> = Vec::new();
        for i in 0..args.len() {
            if name != "__array__" {
                //wsFuncKw[name].args?.[i].type (undefined if args is null)
                let arg_type: Option<Json> = match ws_func_args {
                    Some(Json::Array(a)) => match a.get(i) {
                        Some(arg) => Some(arg["type"].clone()),
                        None => panic!("TypeError: wsFuncKw['{}'].args[{}] is undefined", name, i),
                    },
                    _ => None,
                };
                //`type in constantValues` converts the type to a string key
                let arg_type_key = match &arg_type {
                    Some(t) => t.to_js_string(),
                    None => "undefined".to_string(),
                };
                let arg_type_str: Option<&str> = arg_type.as_ref().and_then(|t| t.as_str());
                if g().constant_values.has(&arg_type_key) {
                    let type_ = Type::from_json(arg_type.as_ref().unwrap());
                    let attempt = (|| -> OpyResult<Ast> {
                        let literal = if args[i] == "__removed_from_ow2__" { args[i].clone() } else { self.topy(&args[i], &g().constant_values[arg_type_key.as_str()], None)? };
                        self.ast(&literal, Vec::new(), Vec::new(), Some(type_.clone()))
                    })();
                    match attempt {
                        Ok(ast) => ast_args.push(ast),
                        Err(e) => {
                            //Allow unknown heroes/maps/gamemodes
                            if matches!(arg_type_str, Some("HeroLiteral") | Some("MapLiteral") | Some("GamemodeLiteral")) {
                                ast_args.push(self.ast(&args[i].to_uppercase().replace(' ', "_"), Vec::new(), Vec::new(), Some(type_.clone()))?);
                            } else {
                                return Err(e);
                            }
                        }
                    }
                } else if arg_type_str == Some("GlobalVariable") {
                    ast_args.push(self.ast(&self.translate_var_to_py(&args[i], true, &get_internal_file_stack())?, Vec::new(), Vec::new(), Some(Type::name("GlobalVariable")))?);
                } else if arg_type_str == Some("PlayerVariable") {
                    ast_args.push(self.ast(&self.translate_var_to_py(&args[i], false, &get_internal_file_stack())?, Vec::new(), Vec::new(), Some(Type::name("PlayerVariable")))?);
                } else if arg_type_str == Some("Subroutine") {
                    ast_args.push(self.ast(&self.translate_subroutine_to_py(&args[i], &get_internal_file_stack())?, Vec::new(), Vec::new(), Some(Type::name("Subroutine")))?);
                } else {
                    ast_args.push(self.decompile(&args[i])?);
                }
            } else {
                ast_args.push(self.decompile(&args[i])?);
            }
        }

        if name == "__localizedString__" {
            ast_args[0].set_type("LocalizedStringLiteral");
        } else if name == "__customString__" {
            ast_args[0].set_type("CustomStringLiteral");
        }

        if name == "__localizedString__" || name == "__customString__" {
            while ast_args.len() < 4 {
                ast_args.push(self.get_ast_for_null());
            }
        }

        self.ast_args(&name, ast_args)
    }
}
