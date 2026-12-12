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

//! Port of src/decompiler/astToOpy.ts.

use crate::global_vars::{ast_operator_precedence, AST_OPERATOR_PRECEDENCE};
use crate::prelude::*;
use crate::utils::ast::are_asts_always_equal;
use crate::utils::logging::debug;
use crate::utils::other::tab_level;
use crate::utils::strings::escape_string;

/// `Object.keys(astOperatorPrecedence)`
fn all_operator_names() -> Vec<&'static str> {
    AST_OPERATOR_PRECEDENCE.iter().map(|(name, _)| *name).collect()
}

/// `Object.keys(astOperatorPrecedence).filter((x) => predicate(astOperatorPrecedence[x]))`
fn operator_names_where(predicate: impl Fn(i64) -> bool) -> Vec<&'static str> {
    AST_OPERATOR_PRECEDENCE.iter().filter(|(_, precedence)| predicate(*precedence)).map(|(name, _)| *name).collect()
}

/// `astOperatorPrecedence[name]` for a name known to be an operator.
fn precedence_of(name: &str) -> i64 {
    match ast_operator_precedence(name) {
        Some(p) => p,
        None => panic!("'{}' is not in astOperatorPrecedence", name),
    }
}

/// `ast.isDisabled`
fn is_disabled(ast: &Ast) -> bool {
    ast.b().is_disabled
}

/// `ast.name === "__number__" && ast.args[0].name === value`
fn is_number_literal(ast: &Ast, value: &str) -> bool {
    ast.is("__number__") && ast.arg(0).is(value)
}

//Operator functions (astActionsToOpy)
fn modify_func_to_op_mapping(name: &str) -> Option<&'static str> {
    match name {
        "__add__" => Some("+="),
        "__subtract__" => Some("-="),
        "__multiply__" => Some("*="),
        "__divide__" => Some("/="),
        "__modulo__" => Some("%="),
        "__raiseToPower__" => Some("**="),
        _ => None,
    }
}

//Operator functions (astToOpy)
fn func_to_op_mapping(name: &str) -> Option<&'static str> {
    match name {
        "__add__" => Some("+"),
        "__subtract__" => Some("-"),
        "__multiply__" => Some("*"),
        "__divide__" => Some("/"),
        "__modulo__" => Some("%"),
        "__raiseToPower__" => Some("**"),
        "__and__" => Some("and"),
        "__or__" => Some("or"),

        "__equals__" => Some("=="),
        "__inequals__" => Some("!="),
        "__lessThanOrEquals__" => Some("<="),
        "__greaterThanOrEquals__" => Some(">="),
        "__lessThan__" => Some("<"),
        "__greaterThan__" => Some(">"),
        _ => None,
    }
}

fn name_to_keyword_mapping(name: &str) -> &'static str {
    match name {
        "__if__" => "if",
        "__elif__" => "elif",
        "__else__" => "else",
        "__while__" => "while",
        "__for__" => "for",
        _ => panic!("No keyword for '{}'", name),
    }
}

impl OverPyCompiler {
    pub fn ast_rules_to_opy(&self, rules: &[Ast]) -> OpyResult<String> {
        let mut result = String::new();

        for rule in rules {
            let decompiled_rule_result = (|| -> OpyResult<String> {
                let attributes = rule.rule_attributes().clone();
                let mut decompiled_rule = String::new();
                let mut decompiled_rule_attributes = String::new();
                self.nb_tabs.set(1);
                self.decompilation_label_number.set(0);
                self.current_rule_has_variable_goto.set(false);
                let tabs = || tab_level(self.nb_tabs.get() as usize, false);
                let rule_name = match &attributes.name {
                    Some(name) => name.clone(),
                    None => panic!("TypeError: rule has no name"),
                };

                if attributes.event.as_deref() == Some("__subroutine__") {
                    decompiled_rule += &format!("def {}():\n", attributes.subroutine_name.clone().unwrap_or_else(|| "undefined".to_string()));
                    decompiled_rule_attributes += &format!("{}@Name {}\n", tabs(), escape_string(&rule_name, false));
                } else {
                    decompiled_rule += &format!("rule {}:\n", escape_string(&rule_name, false));

                    //Decompile the rule attributes
                    if attributes.event.as_deref() != Some("global") {
                        decompiled_rule_attributes += &format!("{}@Event {}\n", tabs(), attributes.event.clone().unwrap_or_else(|| "undefined".to_string()));
                    }
                    if let Some(event_team) = attributes.event_team.as_deref() {
                        if !event_team.is_empty() && event_team != "all" {
                            decompiled_rule_attributes += &format!("{}@Team {}\n", tabs(), event_team);
                        }
                    }
                    if let Some(event_player) = attributes.event_player.as_deref() {
                        if !event_player.is_empty() && event_player != "all" {
                            if g().event_slot_kw.has(event_player) {
                                decompiled_rule_attributes += &format!("{}@Slot {}\n", tabs(), event_player);
                            } else {
                                decompiled_rule_attributes += &format!("{}@Hero {}\n", tabs(), event_player);
                            }
                        }
                    }
                    if let Some(conditions) = &attributes.conditions {
                        for condition in conditions.iter() {
                            if let Some(comment) = condition.comment() {
                                if !comment.is_empty() {
                                    decompiled_rule_attributes += &comment.split('\n').map(|x| format!("{}#{}\n", tabs(), x)).collect::<String>();
                                }
                            }
                            decompiled_rule_attributes += &tabs();
                            if is_disabled(condition) {
                                decompiled_rule_attributes += "#";
                            }
                            decompiled_rule_attributes += &format!("@Condition {}\n", self.ast_to_opy(condition)?);
                        }
                    }
                }
                if attributes.is_disabled() {
                    decompiled_rule_attributes += &format!("{}@Disabled\n", tabs());
                }
                //In most cases, empty rules are delimiters. Keep them in just in case the user still wants them in the output
                if rule.nb_children() == 0 {
                    decompiled_rule_attributes += &format!("{}@Delimiter\n", tabs());
                }
                if !decompiled_rule_attributes.is_empty() {
                    decompiled_rule_attributes += &format!("{}\n", tabs());
                }
                decompiled_rule += &decompiled_rule_attributes;

                //Decompile the rule actions
                decompiled_rule += &self.ast_actions_to_opy(&rule.children())?;

                //if (rule.ruleAttributes.isDisabled) {
                //    decompiledRule = "/*\n" + decompiledRule + "*\/";
                //}
                decompiled_rule += "\n\n";
                Ok(decompiled_rule)
            })();
            match decompiled_rule_result {
                Ok(decompiled_rule) => result += &decompiled_rule,
                Err(e) => {
                    let rule_name = rule.rule_attributes().name.clone().unwrap_or_else(|| "undefined".to_string());
                    //JS: "" + e gives "OpyError: <message>"
                    return Err(self.error(&format!("Error while decompiling rule '{}': OpyError: {}", rule_name, e.message), None));
                }
            }
        }

        if !result.is_empty() {
            result = format!("#Only remove the following directive if the gamemode does not use tricks such as A+0, A*0, A or \"\", \"am\" == \"**\", etc which would otherwise be optimized out.\n#!optimizeStrict\n\n{}", result);
        }

        Ok(result)
    }

    /// The TS function pops the default arguments from the array it receives; this version works on a copy
    /// (see `ast_node_args_to_opy` for the calls where the TS code passes the node's own args array).
    pub fn ast_args_to_opy(&self, func_name: &str, args: &[Ast]) -> OpyResult<String> {
        let mut args = args.to_vec();
        self.decompiler_pop_default_args(func_name, &mut args)?;
        Ok(args.iter().map(|x| self.ast_to_opy(x)).collect::<OpyResult<Vec<_>>>()?.join(", "))
    }

    /// `astArgsToOpy(funcName, node.args)`: the default arguments are popped from the node's own args, like the TS code does.
    fn ast_node_args_to_opy(&self, func_name: &str, node: &Ast) -> OpyResult<String> {
        let mut args = node.args();
        self.decompiler_pop_default_args(func_name, &mut args)?;
        node.set_args(args.clone());
        Ok(args.iter().map(|x| self.ast_to_opy(x)).collect::<OpyResult<Vec<_>>>()?.join(", "))
    }

    /// First part of astArgsToOpy: removes the trailing arguments that are equal to their default value.
    fn decompiler_pop_default_args(&self, func_name: &str, args: &mut Vec<Ast>) -> OpyResult<()> {
        let func = match g().func_kw.get(func_name) {
            Some(f) => f,
            None => panic!("TypeError: funcKw['{}'] is undefined", func_name),
        };
        //(funcKw[funcName].args || []).slice(funcName.startsWith(".") ? 1 : 0)
        let all_func_args: &[ArgDef] = match &func.args {
            Some(a) => a.as_slice(),
            None => &[],
        };
        let func_args: &[ArgDef] = if func_name.starts_with('.') && !all_func_args.is_empty() { &all_func_args[1..] } else { all_func_args };
        let mut i = func_args.len() as i64 - 1;
        while i >= 0 {
            let iu = i as usize;
            if iu + 1 > args.len() {
                return Err(self.error(&format!("Invalid number of arguments for function '{}', expected at least {}, received {}", func_name, i, args.len()), None));
            }
            //console.log(args);
            //console.log(i);
            //console.log(args[i]);
            if func_args[iu].default.is_some() && are_asts_always_equal(&args[iu], &self.get_ast_for_arg_default(&func_args[iu])?) {
                args.pop();
            } else {
                break;
            }
            i -= 1;
        }
        Ok(())
    }

    pub fn ast_actions_to_opy(&self, actions: &[Ast]) -> OpyResult<String> {
        //The TS code replaces elements of the array it receives (a for without end becomes an if); this is done on a copy.
        let mut actions: Vec<Ast> = actions.to_vec();
        let mut result = String::new();
        for i in 0..actions.len() {
            if DEBUG_MODE {
                debug(&format!("Parsing AST of action '{}'", actions[i].name()));
            }

            let comment = actions[i].comment();
            let mut result_comment = String::new();
            if let Some(comment) = &comment {
                result_comment += &comment.split('\n').map(|x| format!("#{}\n", x)).collect::<String>();
            }
            let mut decompiled_action = String::new();
            if actions[i].name_in(&["__elif__", "__else__", "__while__", "__for__"]) && !is_disabled(&actions[i]) {
                //Check if there is an "end" (or elif/else) and if we must modify the action
                let mut is_end_found = false;
                let mut depth = 0;
                for j in i + 1..actions.len() {
                    if is_disabled(&actions[j]) {
                        continue;
                    }
                    if actions[i].is("__elif__") && actions[j].name_in(&["__elif__", "__else__"]) {
                        is_end_found = true;
                        break;
                    }
                    //The workshop actually doesn't care about lone elif/else when matching them with ends.
                    if actions[j].name_in(&["__if__", "__while__", "__for__"]) {
                        depth += 1;
                    }
                    if actions[j].is("__end__") {
                        if depth == 0 {
                            is_end_found = true;
                            break;
                        } else {
                            depth -= 1;
                        }
                    }
                }

                //Check for a while/for without "end" and convert to "if", as overpy cannot represent those
                if !is_end_found && !actions[i].is("__elif__") && !actions[i].is("__else__") {
                    result_comment += &format!("#Note: this '{}' had no 'end' action.\n", actions[i].name());
                    if DEBUG_MODE {
                        debug(&format!("No end found for {}", actions[i].name()));
                    }

                    if actions[i].is("__while__") {
                        actions[i].set_name("__if__");
                    } else if actions[i].is("__for__") {
                        //args[0] = start, args[1] = end, args[2] = step
                        //step > 0 && start < end || step <= 0 && start > end
                        let for_args = actions[i].args();
                        let step_positive = self.ast_args("__greaterThan__", vec![for_args[2].clone(), self.get_ast_for_0()])?;
                        let start_less_than_end = self.ast_args("__lessThan__", vec![for_args[0].clone(), for_args[1].clone()])?;
                        let first_case = self.ast_args("__and__", vec![step_positive, start_less_than_end])?;
                        let step_negative = self.ast_args("__lessThanOrEquals__", vec![for_args[2].clone(), self.get_ast_for_0()])?;
                        let start_greater_than_end = self.ast_args("__greaterThan__", vec![for_args[0].clone(), for_args[1].clone()])?;
                        let second_case = self.ast_args("__and__", vec![step_negative, start_greater_than_end])?;
                        let condition = self.ast_args("__or__", vec![first_case, second_case])?;
                        actions[i] = self.ast_args("__if__", vec![condition])?;
                    } else {
                        return Err(self.error(&format!("Unexpected name '{}'", actions[i].name()), None));
                    }
                }
            }

            let action = actions[i].clone();
            let action_name = action.name();

            //Check for labels
            {
                let mut decompiler_gotos = self.decompiler_gotos.borrow_mut();
                let mut j = 0;
                while j < decompiler_gotos.len() {
                    if decompiler_gotos[j].remaining_actions <= 0 {
                        result += &format!("{}{}:\n", tab_level(self.nb_tabs.get() as usize, false), decompiler_gotos[j].label);
                        decompiler_gotos.remove(j);
                    } else {
                        decompiler_gotos[j].remaining_actions -= 1;
                        j += 1;
                    }
                }
            }

            let mut tab_level_for_this_action = self.nb_tabs.get();

            if action.name_in(&["__if__", "__elif__", "__else__", "__while__", "__for__"]) {
                if (action.is("__elif__") || action.is("__else__")) && !is_disabled(&action) {
                    if self.nb_tabs.get() > 1 {
                        //Properly check for lone elif/else chains. Go backwards and see if there is a if/elif/else without an end.
                        let mut depth = 0;
                        let mut found = false;
                        for j in (0..i).rev() {
                            if is_disabled(&actions[j]) {
                                continue;
                            }
                            if actions[j].name_in(&["__if__", "__elif__", "__else__"]) && depth == 0 {
                                found = true;
                                break;
                            }
                            if actions[j].name_in(&["__if__", "__while__", "__for__"]) {
                                depth -= 1;
                            }
                            if actions[j].is("__end__") {
                                depth += 1;
                            }
                            if depth < 0 {
                                break;
                            }
                        }
                        if found {
                            self.nb_tabs.set(self.nb_tabs.get() - 1);
                        }
                    }
                }
                tab_level_for_this_action = self.nb_tabs.get();
                decompiled_action = name_to_keyword_mapping(&action_name).to_string();
                if action.nb_args() > 0 {
                    decompiled_action += &format!(" {}", self.ast_to_opy(&action.arg(0))?);
                }
                if action.is("__for__") {
                    decompiled_action += " in range(";
                    let mut range_args: Vec<String> = Vec::new();
                    if !(is_number_literal(&action.arg(1), "0") && is_number_literal(&action.arg(3), "1")) {
                        range_args.push(self.ast_to_opy(&action.arg(1))?);
                    }
                    range_args.push(self.ast_to_opy(&action.arg(2))?);
                    if !is_number_literal(&action.arg(3), "1") {
                        range_args.push(self.ast_to_opy(&action.arg(3))?);
                    }
                    decompiled_action += &format!("{})", range_args.join(", "));
                }
                decompiled_action += ":";
                if !is_disabled(&action) {
                    self.nb_tabs.set(self.nb_tabs.get() + 1);
                }
            } else if action_name == "__abortIf__" && !self.current_rule_has_variable_goto.get() {
                decompiled_action += &format!("if {}:\n{}return", self.ast_to_opy(&action.arg(0))?, tab_level((tab_level_for_this_action + 1) as usize, false));
            } else if action_name == "__abortIfConditionIsFalse__" && !self.current_rule_has_variable_goto.get() {
                decompiled_action += &format!("if not ruleCondition:\n{}return", tab_level((tab_level_for_this_action + 1) as usize, false));
            } else if action_name == "__abortIfConditionIsTrue__" && !self.current_rule_has_variable_goto.get() {
                decompiled_action += &format!("if ruleCondition:\n{}return", tab_level((tab_level_for_this_action + 1) as usize, false));
            } else if action_name == "__assignTo__" {
                decompiled_action = format!("{} = {}", self.ast_to_opy(&action.arg(0))?, self.ast_to_opy(&action.arg(1))?);
            } else if action_name == "__callSubroutine__" {
                decompiled_action += &format!("{}()", action.arg(0).name());
            } else if action_name == "__chaseGlobalVariableAtRate__" {
                let reevaluation = if action.arg(3).is("DESTINATION_AND_RATE") { String::new() } else { format!(", {}", self.ast_to_opy(&action.arg(3))?) };
                decompiled_action += &format!("chaseAtRate({}, {}, {}{})", action.arg(0).name(), self.ast_to_opy(&action.arg(1))?, self.ast_to_opy(&action.arg(2))?, reevaluation);
            } else if action_name == "__chaseGlobalVariableOverTime__" {
                let reevaluation = if action.arg(3).is("DESTINATION_AND_DURATION") { String::new() } else { format!(", {}", self.ast_to_opy(&action.arg(3))?) };
                decompiled_action += &format!("chaseOverTime({}, {}, {}{})", action.arg(0).name(), self.ast_to_opy(&action.arg(1))?, self.ast_to_opy(&action.arg(2))?, reevaluation);
            } else if action_name == "__chasePlayerVariableAtRate__" {
                let player = self.ast_to_opy(&action.arg(0))?;
                let destination = self.ast_to_opy(&action.arg(2))?;
                let rate = self.ast_to_opy(&action.arg(3))?;
                let reevaluation = if action.arg(4).is("DESTINATION_AND_RATE") { String::new() } else { format!(", {}", self.ast_to_opy(&action.arg(4))?) };
                decompiled_action += &format!("chaseAtRate({}.{}, {}, {}{})", player, action.arg(1).name(), destination, rate, reevaluation);
            } else if action_name == "__chasePlayerVariableOverTime__" {
                let player = self.ast_to_opy(&action.arg(0))?;
                let destination = self.ast_to_opy(&action.arg(2))?;
                let duration = self.ast_to_opy(&action.arg(3))?;
                let reevaluation = if action.arg(4).is("DESTINATION_AND_DURATION") { String::new() } else { format!(", {}", self.ast_to_opy(&action.arg(4))?) };
                decompiled_action += &format!("chaseOverTime({}.{}, {}, {}{})", player, action.arg(1).name(), destination, duration, reevaluation);
            } else if action_name == "__end__" && !is_disabled(&action) {
                if self.nb_tabs.get() > 1 {
                    self.nb_tabs.set(self.nb_tabs.get() - 1);
                }
                continue;
            } else if action_name == "hudText" {
                let decompiled_action_name;
                let args_str;
                if action.arg(2).is("null") && action.arg(3).is("null") {
                    decompiled_action_name = "hudHeader";
                    let action_args: Vec<Ast> = [0, 1, 4, 5, 6, 9, 10].iter().map(|&x| action.arg(x)).collect();
                    args_str = self.ast_args_to_opy(decompiled_action_name, &action_args)?;
                } else if action.arg(1).is("null") && action.arg(3).is("null") {
                    decompiled_action_name = "hudSubheader";
                    let action_args: Vec<Ast> = [0, 2, 4, 5, 7, 9, 10].iter().map(|&x| action.arg(x)).collect();
                    args_str = self.ast_args_to_opy(decompiled_action_name, &action_args)?;
                } else if action.arg(1).is("null") && action.arg(2).is("null") {
                    decompiled_action_name = "hudSubtext";
                    let action_args: Vec<Ast> = [0, 3, 4, 5, 8, 9, 10].iter().map(|&x| action.arg(x)).collect();
                    args_str = self.ast_args_to_opy(decompiled_action_name, &action_args)?;
                } else {
                    decompiled_action_name = "hudText";
                    args_str = self.ast_node_args_to_opy(decompiled_action_name, &action)?;
                }
                decompiled_action += &format!("{}({})", decompiled_action_name, args_str);
            } else if action_name == "__loopIf__" && !self.current_rule_has_variable_goto.get() {
                decompiled_action += &format!("if {}:\n{}loop()", self.ast_to_opy(&action.arg(0))?, tab_level((tab_level_for_this_action + 1) as usize, false));
            } else if action_name == "__loopIfConditionIsFalse__" && !self.current_rule_has_variable_goto.get() {
                decompiled_action += &format!("if not ruleCondition:\n{}loop()", tab_level((tab_level_for_this_action + 1) as usize, false));
            } else if action_name == "__loopIfConditionIsTrue__" && !self.current_rule_has_variable_goto.get() {
                decompiled_action += &format!("if ruleCondition:\n{}loop()", tab_level((tab_level_for_this_action + 1) as usize, false));
            } else if action_name == "__modifyVar__" {
                let operation = action.arg(1);
                if let Some(op) = modify_func_to_op_mapping(&operation.name()) {
                    let value = action.arg(2);
                    if operation.name_in(&["__add__", "__subtract__"]) && (is_number_literal(&value, "1") || value.is("true")) {
                        decompiled_action += &format!("{}{}", self.ast_to_opy(&action.arg(0))?, if operation.is("__add__") { "++" } else { "--" });
                    } else {
                        decompiled_action += &format!("{} {} {}", self.ast_to_opy(&action.arg(0))?, op, self.ast_to_opy(&value)?);
                    }
                } else if operation.is("__min__") {
                    decompiled_action += &format!("{} min= {}", self.ast_to_opy(&action.arg(0))?, self.ast_to_opy(&action.arg(2))?);
                } else if operation.is("__max__") {
                    decompiled_action += &format!("{} max= {}", self.ast_to_opy(&action.arg(0))?, self.ast_to_opy(&action.arg(2))?);
                } else if operation.is("__appendToArray__") {
                    decompiled_action += &format!("{}.append({})", self.ast_to_opy(&action.arg(0))?, self.ast_to_opy(&action.arg(2))?);
                } else if operation.is("__removeFromArrayByValue__") {
                    decompiled_action += &format!("{}.remove({})", self.ast_to_opy(&action.arg(0))?, self.ast_to_opy(&action.arg(2))?);
                } else if operation.is("__removeFromArrayByIndex__") {
                    decompiled_action += &format!("del {}[{}]", self.ast_to_opy(&action.arg(0))?, self.ast_to_opy(&action.arg(2))?);
                }
            } else if action_name == "__setGlobalVariable__" {
                decompiled_action = format!("{} = {}", self.ast_to_opy(&action.arg(0))?, self.ast_to_opy(&action.arg(1))?);
            } else if action_name == "__setGlobalVariableAtIndex__" {
                decompiled_action = format!("{}[{}] = {}", self.ast_to_opy(&action.arg(0))?, self.ast_to_opy(&action.arg(1))?, self.ast_to_opy(&action.arg(2))?);
            } else if action_name == "__setPlayerVariable__" {
                let mut op1 = self.ast_to_opy(&action.arg(0))?;
                if self.ast_contains_functions(&action.arg(0), &all_operator_names(), false, None)? {
                    op1 = format!("({})", op1);
                }
                decompiled_action = format!("{}.{} = {}", op1, self.ast_to_opy(&action.arg(1))?, self.ast_to_opy(&action.arg(2))?);
            } else if action_name == "__setPlayerVariableAtIndex__" {
                let mut op1 = self.ast_to_opy(&action.arg(0))?;
                if self.ast_contains_functions(&action.arg(0), &all_operator_names(), false, None)? {
                    op1 = format!("({})", op1);
                }
                decompiled_action = format!("{}.{}[{}] = {}", op1, self.ast_to_opy(&action.arg(1))?, self.ast_to_opy(&action.arg(2))?, self.ast_to_opy(&action.arg(3))?);
            } else if action_name == "async" {
                decompiled_action += &format!("async({}, {})", action.arg(0).name(), self.ast_to_opy(&action.arg(1))?);
            } else if action_name == "__stopChasingGlobalVariable__" {
                decompiled_action += &format!("stopChasing({})", action.arg(0).name());
            } else if action_name == "__stopChasingPlayerVariable__" {
                decompiled_action += &format!("stopChasing({}.{})", self.ast_to_opy(&action.arg(0))?, action.arg(1).name());
            } else if action_name == "__skip__" {
                if action.arg(0).is("__number__") {
                    let label_name = format!("lbl_{}", self.decompilation_label_number.get());
                    self.decompilation_label_number.set(self.decompilation_label_number.get() + 1);
                    decompiled_action += &format!("goto {}", label_name);
                    let remaining_actions = action.arg(0).arg(0).num_value() as i64;
                    self.decompiler_gotos.borrow_mut().push(DecompilerGoto { remaining_actions, label: label_name });
                } else {
                    self.current_rule_has_variable_goto.set(true);
                    decompiled_action += &format!("goto loc+{}", self.ast_to_opy(&action.arg(0))?);
                }
            } else if action_name == "__skipIf__" && !self.current_rule_has_variable_goto.get() {
                if action.arg(1).is("__number__") {
                    decompiled_action += &format!("if {}:\n{}", self.ast_to_opy(&action.arg(0))?, tab_level((tab_level_for_this_action + 1) as usize, false));
                    let label_name = format!("lbl_{}", self.decompilation_label_number.get());
                    self.decompilation_label_number.set(self.decompilation_label_number.get() + 1);
                    decompiled_action += &format!("goto {}", label_name);
                    let remaining_actions = action.arg(1).arg(0).num_value() as i64;
                    self.decompiler_gotos.borrow_mut().push(DecompilerGoto { remaining_actions, label: label_name });
                } else {
                    self.current_rule_has_variable_goto.set(true);
                    decompiled_action += &format!("__skipIf__({}, {})", self.ast_to_opy(&action.arg(0))?, self.ast_to_opy(&action.arg(1))?);
                }
            } else {
                let func = match g().func_kw.get(&*action_name) {
                    Some(f) => f,
                    None => return Err(self.error(&format!("Unregistered function '{}'", action_name), None)),
                };

                if ["createEffect", "createBeam", "playEffect"].contains(&action_name.as_str()) {
                    //constantValues[actions[i].args[1].type as string][actions[i].args[1].name].extension
                    let effect = action.arg(1);
                    let effect_type = effect.type_().js_to_string();
                    let effect_name = effect.name();
                    let constant = match g().constant_values.get(&effect_type).and_then(|t| t.get(&effect_name)) {
                        Some(c) => c,
                        None => panic!("TypeError: constantValues['{}']['{}'] is undefined", effect_type, effect_name),
                    };
                    if constant.get_truthy("extension") {
                        let extension_name = constant["extension"].to_js_string();
                        self.activated_extensions.borrow_mut().push(extension_name);
                    }
                }

                if action_name.starts_with('.') {
                    let mut op1 = self.ast_to_opy(&action.arg(0))?;
                    if self.ast_contains_functions(&action.arg(0), &all_operator_names(), false, None)? {
                        op1 = format!("({})", op1);
                    }
                    decompiled_action = format!("{}{}", op1, action_name);
                    let action_args: Vec<Ast> = action.args().into_iter().skip(1).collect();
                    if func.args.is_some() {
                        decompiled_action += &format!("({})", self.ast_args_to_opy(&action_name, &action_args)?);
                    }
                } else {
                    decompiled_action = action_name.to_string();
                    if func.args.is_some() {
                        decompiled_action += &format!("({})", self.ast_node_args_to_opy(&action_name, &action)?);
                    }
                }
            }

            if is_disabled(&action) {
                if decompiled_action.contains('\n') {
                    let separator = format!("\n{}#", tab_level(tab_level_for_this_action as usize, false));
                    decompiled_action = format!("#{}", decompiled_action.split('\n').collect::<Vec<_>>().join(separator.as_str()));
                } else {
                    decompiled_action = format!("#{}", decompiled_action);
                }
                if self.current_rule_has_variable_goto.get() {
                    decompiled_action = format!("pass {}", decompiled_action);
                }
            }

            if !result_comment.is_empty() {
                //console.log(resultComment);
                result += &result_comment.split('\n').filter(|x| !js::trim(x).is_empty()).map(|x| format!("{}{}\n", tab_level(tab_level_for_this_action as usize, false), x)).collect::<String>();
            }
            result += &format!("{}{}\n", tab_level(tab_level_for_this_action as usize, false), decompiled_action);
        }

        //Add the remaining labels (if there was eg a skip(9999))
        for decompiler_goto in self.decompiler_gotos.borrow().iter() {
            result += &format!("{}{}:\n", tab_level(self.nb_tabs.get() as usize, false), decompiler_goto.label);
        }
        self.decompiler_gotos.borrow_mut().clear();

        Ok(result)
    }

    pub fn ast_to_opy(&self, content: &Ast) -> OpyResult<String> {
        let name = content.name();
        if DEBUG_MODE {
            debug(&format!("Parsing AST of '{}'", name));
        }
        let content_type = content.type_();

        if self.is_type_suitable(&Type::name("StringLiteral"), &content_type, false)? {
            return Ok(escape_string(&name, false));
        }

        if content_type.is("GlobalVariable") || content_type.is("PlayerVariable") || content_type.is("Subroutine") {
            return Ok(name.to_string());
        }
        if name == "__number__" {
            return Ok(content.arg(0).name().to_string());
        }

        if ["__globalVar__", "__hero__", "__gamemode__", "__map__", "__button__", "__color__"].contains(&name.as_str()) {
            return self.ast_to_opy(&content.arg(0));
        }
        if name == "__playerVar__" {
            let mut result = self.ast_to_opy(&content.arg(0))?;
            if self.ast_contains_functions(&content.arg(0), &all_operator_names(), false, None)? {
                result = format!("({})", result);
            }
            return Ok(format!("{}.{}", result, content.arg(1).name()));
        }

        //typeof content.type !== "object" && content.type in constantValues
        if let Type::Name(type_name) = &content_type {
            if g().constant_values.has(type_name) {
                if ["GamemodeLiteral", "TeamLiteral", "HeroLiteral", "MapLiteral", "ButtonLiteral", "ColorLiteral"].contains(&&**type_name) {
                    //content.type.replace(/Literal$/, "")
                    let enum_name = type_name.strip_suffix("Literal").unwrap_or(&**type_name);
                    return Ok(format!("{}.{}", enum_name, name));
                } else {
                    return Ok(format!("{}.{}", type_name, name));
                }
            }
        }

        //Operator functions
        if let Some(op) = func_to_op_mapping(&name) {
            let precedence = precedence_of(&name);
            let is_power = name == "__raiseToPower__";
            let mut op1 = self.ast_to_opy(&content.arg(0))?;
            if self.ast_contains_functions(&content.arg(0), &operator_names_where(|x| x < precedence + if is_power { 1 } else { 0 }), false, None)? {
                op1 = format!("({})", op1);
            }
            let mut op2 = self.ast_to_opy(&content.arg(1))?;

            if self.ast_contains_functions(&content.arg(1), &operator_names_where(|x| x <= precedence - if is_power { 1 } else { 0 }), false, None)? {
                op2 = format!("({})", op2);
            }
            return Ok(format!("{} {} {}", op1, op, op2));
        }

        if name == "__arrayContains__" {
            let precedence = precedence_of(&name);
            let mut op1 = self.ast_to_opy(&content.arg(0))?;
            if self.ast_contains_functions(&content.arg(0), &operator_names_where(|x| x <= precedence), false, None)? {
                op1 = format!("({})", op1);
            }
            let mut op2 = self.ast_to_opy(&content.arg(1))?;

            if self.ast_contains_functions(&content.arg(1), &operator_names_where(|x| x < precedence), false, None)? {
                op2 = format!("({})", op2);
            }
            return Ok(format!("{} in {}", op2, op1));
        }

        if name == "__ifThenElse__" {
            let precedence = precedence_of(&name);
            let mut op_then = self.ast_to_opy(&content.arg(1))?;
            if self.ast_contains_functions(&content.arg(1), &operator_names_where(|x| x <= precedence), false, None)? {
                op_then = format!("({})", op_then);
            }
            let mut op_if = self.ast_to_opy(&content.arg(0))?;
            if self.ast_contains_functions(&content.arg(0), &operator_names_where(|x| x <= precedence), false, None)? {
                op_if = format!("({})", op_if);
            }
            return Ok(format!("{} if {} else {}", op_then, op_if, self.ast_to_opy(&content.arg(2))?));
        }

        if name == "__negate__" || name == "__not__" {
            let precedence = precedence_of(&name);
            let mut op1 = self.ast_to_opy(&content.arg(0))?;
            if self.ast_contains_functions(&content.arg(0), &operator_names_where(|x| x < precedence), false, None)? {
                op1 = format!("({})", op1);
            }
            if name == "__negate__" {
                return Ok(format!("-{}", op1));
            } else {
                return Ok(format!("not {}", op1));
            }
        }

        //Array functions
        if name == "__emptyArray__" {
            return Ok("[]".to_string());
        }
        if name == "__array__" {
            return Ok(format!("[{}]", content.args().iter().map(|x| self.ast_to_opy(x)).collect::<OpyResult<Vec<_>>>()?.join(", ")));
        }

        //Functions with an index or with a member value that doesn't have parentheses
        if ["__firstOf__", "__valueInArray__", "__xComponentOf__", "__yComponentOf__", "__zComponentOf__"].contains(&name.as_str()) {
            let mut result = self.ast_to_opy(&content.arg(0))?;
            if self.ast_contains_functions(&content.arg(0), &all_operator_names(), false, None)? {
                result = format!("({})", result);
            }
            if name == "__firstOf__" {
                return Ok(format!("{}[0]", result));
            }
            if name == "__valueInArray__" {
                return Ok(format!("{}[{}]", result, self.ast_to_opy(&content.arg(1))?));
            }
            if name == "__xComponentOf__" {
                return Ok(format!("{}.x", result));
            }
            if name == "__yComponentOf__" {
                return Ok(format!("{}.y", result));
            }
            if name == "__zComponentOf__" {
                return Ok(format!("{}.z", result));
            }
        }

        //Array functions that use current array element
        if ["__all__", "__any__", "__filteredArray__", "__sortedArray__", "__mappedArray__"].contains(&name.as_str()) {
            let opy_array = self.ast_to_opy(&content.arg(0))?;
            let lambda = content.arg(1);

            //Determine the current array element / current array index name
            let mut current_array_element_name: String;
            if self.is_type_suitable(&Type::array_of(Type::name("Player")), &content.arg(0).type_(), false)? {
                current_array_element_name = "player".to_string();
            } else {
                current_array_element_name = "x".to_string();
            }

            if !self.ast_contains_functions(&lambda, &["__currentArrayElement__"], false, None)? {
                current_array_element_name = "_".to_string();
            }

            let mut current_array_index_name = "i".to_string();

            while self.is_var_name(&current_array_element_name, true) {
                current_array_element_name += "_";
            }

            while self.is_var_name(&current_array_index_name, true) {
                current_array_index_name += "_";
            }
            *self.current_array_element_name.borrow_mut() = current_array_element_name.clone();
            *self.current_array_index_name.borrow_mut() = current_array_index_name.clone();

            let mut result = String::new();
            if name == "__all__" || name == "__any__" {
                let func_name = name.replace('_', "");
                if lambda.is("__currentArrayElement__") {
                    //If there is just "current array element", no need to explicitly put it
                    result += &format!("{}.{}()", opy_array, func_name);
                } else {
                    result += &format!("{}.{}(lambda {}", opy_array, func_name, current_array_element_name);
                    if self.ast_contains_functions(&lambda, &["__currentArrayIndex__"], false, None)? {
                        result += &format!(", {}", current_array_index_name);
                    }
                    result += &format!(": {})", self.ast_to_opy(&lambda)?);
                }
            } else if name == "__mappedArray__" {
                result += &format!("{}.map(lambda {}", opy_array, current_array_element_name);
                if self.ast_contains_functions(&lambda, &["__currentArrayIndex__"], false, None)? {
                    result += &format!(", {}", current_array_index_name);
                }
                result += &format!(": {})", self.ast_to_opy(&lambda)?);
            } else if name == "__filteredArray__" {
                result += &format!("{}.filter(lambda {}", opy_array, current_array_element_name);
                if self.ast_contains_functions(&lambda, &["__currentArrayIndex__"], false, None)? {
                    result += &format!(", {}", current_array_index_name);
                }
                result += &format!(": {})", self.ast_to_opy(&lambda)?);
            } else if name == "__sortedArray__" {
                result += &format!("sorted({}", opy_array);
                //If there is just "current array element", no need to explicitly put it
                if !lambda.is("__currentArrayElement__") {
                    result += &format!(", lambda {}", current_array_element_name);
                    if self.ast_contains_functions(&lambda, &["__currentArrayIndex__"], false, None)? {
                        result += &format!(", {}", current_array_index_name);
                    }
                    result += &format!(": {}", self.ast_to_opy(&lambda)?);
                }
                result += ")";
            }

            self.current_array_element_name.borrow_mut().clear();
            self.current_array_index_name.borrow_mut().clear();
            return Ok(result);
        }

        if name == "__currentArrayElement__" {
            let current_array_element_name = self.current_array_element_name.borrow().clone();
            if current_array_element_name.is_empty() {
                return Err(self.error("currentArrayElementName not set", None));
            }
            return Ok(current_array_element_name);
        }

        if name == "__currentArrayIndex__" {
            let current_array_index_name = self.current_array_index_name.borrow().clone();
            if current_array_index_name.is_empty() {
                return Err(self.error("currentArrayIndexName not set", None));
            }
            return Ok(current_array_index_name);
        }

        //Other functions
        if name == "getPlayers" && content.arg(0).is("ALL") {
            return Ok("getAllPlayers()".to_string());
        }
        if name == "__customString__" || name == "__localizedString__" {
            let string_literal = content.arg(0).name();
            //undefined (None) if the argument does not exist
            let mut format_args: Vec<Option<Ast>> = Vec::new();
            //Take all arguments before the highest field
            let mut found_field = false;
            for i in (0..=2usize).rev() {
                if found_field || string_literal.contains(&format!("{{{}}}", i)) {
                    found_field = true;
                    let arg = content.b().args.get(i + 1).cloned();
                    format_args.insert(0, arg);
                }
            }
            let mut result = String::new();
            if name == "__localizedString__" {
                result += "l";
                result += &escape_string(&self.topy(&string_literal, &g().string_kw, None)?, false);
            } else {
                result += &escape_string(&string_literal, false);
            }
            if !format_args.is_empty() {
                let formatted_args: Vec<String> = format_args
                    .iter()
                    .map(|x| match x {
                        None => Ok("null".to_string()),
                        Some(arg) => self.ast_to_opy(arg),
                    })
                    .collect::<OpyResult<Vec<String>>>()?;
                result += &format!(".format({})", formatted_args.join(", "));
            }
            return Ok(result);
        }
        if name == "__round__" {
            let rounding = content.arg(1);
            if rounding.is("__roundUp__") {
                return Ok(format!("ceil({})", self.ast_to_opy(&content.arg(0))?));
            }
            if rounding.is("__roundDown__") {
                return Ok(format!("floor({})", self.ast_to_opy(&content.arg(0))?));
            }
            if rounding.is("__roundToNearest__") {
                return Ok(format!("round({})", self.ast_to_opy(&content.arg(0))?));
            }
        }

        let func = match g().func_kw.get(&*name) {
            Some(f) => f,
            None => return Err(self.error(&format!("Unregistered function '{}'", name), None)),
        };
        if func.args.is_none() {
            Ok(name.to_string())
        } else {
            let mut result = String::new();
            if name.starts_with('.') {
                result = self.ast_to_opy(&content.arg(0))?;
                if self.ast_contains_functions(&content.arg(0), &all_operator_names(), false, None)? {
                    result = format!("({})", result);
                }
                let ast_args: Vec<Ast> = content.args().into_iter().skip(1).collect();
                result += &format!("{}({})", name, self.ast_args_to_opy(&name, &ast_args)?);
            } else {
                result += &format!("{}({})", name, self.ast_node_args_to_opy(&name, content)?);
            }
            Ok(result)
        }
    }
}
