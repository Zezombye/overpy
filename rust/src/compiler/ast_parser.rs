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

//! Port of src/compiler/astParser.ts.
//!
//! The TS file imports every file of ./functions to register the astParsingFunctions; in the Rust port they are
//! reached through `crate::compiler::functions::get_ast_parsing_function`.
//! (Note from the TS code: eventPlayer MUST be before the other event-related functions otherwise the overrides don't work.)

use std::rc::Rc;

use crate::prelude::*;
use crate::compiler::functions::get_ast_parsing_function;
use crate::utils::ast::get_literal_types;
use crate::utils::logging::{debug, function_name_to_string};
use crate::utils::other::upper_case_to_camel_case;

/// `name in this.astMacros`
fn is_ast_macro(compiler: &OverPyCompiler, name: &str) -> bool {
    compiler.ast_macros.borrow().contains_key(name)
}

/// `annotationToPropMap[name]`: (prop, display)
fn annotation_to_prop(name: &str) -> (&'static str, &'static str) {
    match name {
        "@Name" => ("name", "name"),
        "@Event" => ("event", "event"),
        "@Team" => ("eventTeam", "event team"),
        "@Slot" => ("eventPlayer", "event player (@Hero/@Slot)"),
        "@Hero" => ("eventPlayer", "event player (@Hero/@Slot)"),
        _ => panic!("No annotation prop for '{}'", name),
    }
}

impl OverPyCompiler {
    pub fn parse_ast_rules(&self, rules: &[Ast]) -> OpyResult<Vec<Ast>> {
        let mut rules_result: Vec<Ast> = Vec::new();
        for rule in rules.iter() {
            self.set_file_stack(rule.file_stack());

            match rule.name().as_str() {
                "__disableOptimizations__" => {
                    self.enable_optimization.set(false);
                    rules_result.push(rule.clone());
                    continue;
                }
                "__enableOptimizations__" => {
                    self.enable_optimization.set(true);
                    rules_result.push(rule.clone());
                    continue;
                }
                "__disableOptimizeForSize__" => {
                    self.optimize_for_size.set(false);
                    rules_result.push(rule.clone());
                    continue;
                }
                "__enableOptimizeForSize__" => {
                    self.optimize_for_size.set(true);
                    rules_result.push(rule.clone());
                    continue;
                }
                "__disableOptimizeStrict__" => {
                    self.optimize_strict.set(false);
                    rules_result.push(rule.clone());
                    continue;
                }
                "__enableOptimizeStrict__" => {
                    self.optimize_strict.set(true);
                    rules_result.push(rule.clone());
                    continue;
                }
                "__rulePrefix__" | "__pushRulePrefixStack__" | "__popRulePrefixStack__" => {
                    rules_result.push(rule.clone());
                    continue;
                }
                _ => {}
            }

            //Resolve macros in case macros have annotations
            let mut i = 0;
            while i < rule.nb_children() {
                let child = rule.child(i);
                self.set_file_stack(child.file_stack());
                if is_ast_macro(self, &child.name()) {
                    let macro_lines = self.parse_ast_macro(&child)?;
                    for line in macro_lines.iter() {
                        line.set_file_stack(child.file_stack());
                        line.set_comment(child.comment());
                        line.set_parent(Some(rule));
                    }
                    let mut children = rule.children();
                    children.splice(i..i + 1, macro_lines);
                    rule.set_children(children);
                    //i-- then i++: check the first line of the macro again
                    continue;
                }
                i += 1;
            }

            //Parse annotations
            let mut i = 0;
            while i < rule.nb_children() {
                let child = rule.child(i);
                let child_name = child.name();
                if !child_name.starts_with('@') {
                    break;
                }
                self.set_file_stack(child.file_stack());

                if ["@Name", "@Event", "@Team", "@Slot", "@Hero"].contains(&child_name.as_str()) {
                    let (prop, display) = annotation_to_prop(&child_name);

                    if child.nb_args() == 3 && (child.arg(0).is("Team") || child.arg(0).is("Hero")) && child.arg(1).is(".") {
                        child.set_args(vec![child.arg(2)]);
                        let arg0 = child.arg(0);
                        arg0.set_name(upper_case_to_camel_case(&arg0.name()));
                    }

                    if child_name == "@Hero" {
                        //legacy hero names
                        if child.arg(0).is("mccree") {
                            child.arg(0).set_name("cassidy");
                        }
                        if child.arg(0).is("hammond") {
                            child.arg(0).set_name("wreckingBall");
                        }
                    }

                    if child.nb_args() != 1 {
                        return Err(self.error(&format!("Annotation '{}' takes 1 argument, received {}", child_name, child.nb_args()), None));
                    }
                    let already_declared = {
                        let rule_attributes = rule.rule_attributes();
                        match prop {
                            "name" => rule_attributes.name.is_some(),
                            "event" => rule_attributes.event.is_some(),
                            "eventTeam" => rule_attributes.event_team.is_some(),
                            _ => rule_attributes.event_player.is_some(),
                        }
                    };
                    if already_declared {
                        return Err(self.error(&format!("Rule {} was already declared", display), None));
                    }

                    let value = if child_name == "@Name" {
                        if !child.arg(0).is("__customString__") {
                            return Err(self.error("Expected a string as argument of '@Name'", None));
                        }
                        if child.arg(0).nb_args() != 1 {
                            return Err(self.error("Argument of '@Name' must be a string literal without formatters", None));
                        }
                        child.arg(0).arg(0).name()
                    } else {
                        child.arg(0).name()
                    };
                    let mut rule_attributes = rule.rule_attributes();
                    match prop {
                        "name" => rule_attributes.name = Some(value.to_string()),
                        "event" => rule_attributes.event = Some(value.to_string()),
                        "eventTeam" => rule_attributes.event_team = Some(value.to_string()),
                        _ => rule_attributes.event_player = Some(value.to_string()),
                    }
                } else if child_name == "@SuppressWarnings" {
                    if child.nb_args() < 1 {
                        return Err(self.error(&format!("Annotation '{}' takes at least 1 argument, received {}", child_name, child.nb_args()), None));
                    }
                    for arg in child.args() {
                        let arg_name = arg.name();
                        self.suppressed_warning_types.borrow_mut().push(arg_name.to_string());
                    }
                } else if child_name == "@Disabled" {
                    rule.rule_attributes().is_disabled = Some(true);
                } else if child_name == "@Delimiter" {
                    rule.rule_attributes().is_delimiter = Some(true);
                } else if child_name == "@NewPage" {
                    if child.nb_args() > 1 {
                        return Err(self.error(&format!("Annotation '@NewPage' takes at most 1 argument, received {}", child.nb_args()), None));
                    }
                    let mut filler_name = String::new();
                    if child.nb_args() > 0 {
                        if !child.arg(0).is("__customString__") {
                            return Err(self.error("Expected a string as argument of '@NewPage'", None));
                        }
                        if child.arg(0).nb_args() != 1 {
                            return Err(self.error("Argument of '@NewPage' must be a string literal without formatters", None));
                        }
                        filler_name = child.arg(0).arg(0).name().to_string();
                    }
                    loop {
                        let nb_rules = rules_result.iter().filter(|x| x.is("__rule__")).count();
                        if !(nb_rules % 100 != 0 || nb_rules == 0) {
                            break;
                        }
                        let empty_rule = self.ast0("__rule__")?;
                        empty_rule.set_rule_attributes(RuleAttributes {
                            is_delimiter: Some(true),
                            is_disabled: Some(filler_name.is_empty()),
                            name: Some(filler_name.clone()),
                            event: Some("global".to_string()),
                            ..Default::default()
                        });
                        rules_result.push(empty_rule);
                    }
                } else if child_name == "@Condition" {
                    let condition = child.arg(0);
                    let comment = child.comment();
                    let mut rule_attributes = rule.rule_attributes();
                    rule_attributes.conditions.get_or_insert_with(Vec::new).push(condition);
                    rule_attributes.condition_comments.get_or_insert_with(Vec::new).push(comment);
                } else {
                    return Err(self.error(&format!("Unknown annotation '{}'", child_name), None));
                }
                i += 1;
            }
            //Remove the annotations from the children
            let remaining_children: Vec<Ast> = rule.children().into_iter().skip(i).collect();
            rule.set_children(remaining_children);
            self.set_file_stack(rule.file_stack());

            let rule_name = rule.name();
            if rule_name == "__rule__" {
                let mut rule_attributes = rule.rule_attributes();
                if rule_attributes.event.is_none() {
                    rule_attributes.event = Some("global".to_string());
                }
                if rule_attributes.event.as_deref() == Some("global") {
                    if rule_attributes.event_team.is_some() || rule_attributes.event_player.is_some() {
                        let event = rule_attributes.event.clone().unwrap();
                        drop(rule_attributes);
                        return Err(self.error(&format!("Cannot declare event team or event player with event type '{}'", event), None));
                    }
                } else {
                    if rule_attributes.event_team.is_none() {
                        rule_attributes.event_team = Some("all".to_string());
                    }
                    if rule_attributes.event_player.is_none() {
                        rule_attributes.event_player = Some("all".to_string());
                    }
                }
            } else if rule_name == "__def__" {
                let (has_event, has_conditions) = {
                    let rule_attributes = rule.rule_attributes();
                    (rule_attributes.event.is_some(), rule_attributes.conditions.is_some())
                };
                if has_event {
                    return Err(self.error("Cannot declare event for a subroutine", None));
                }
                if has_conditions {
                    return Err(self.error("Cannot declare rule conditions for a subroutine", None));
                }
                let (has_event_team_or_player, subroutine_name) = {
                    let mut rule_attributes = rule.rule_attributes();
                    rule_attributes.event = Some("__subroutine__".to_string());
                    (rule_attributes.event_team.is_some() || rule_attributes.event_player.is_some(), rule_attributes.subroutine_name.clone())
                };
                if has_event_team_or_player {
                    return Err(self.error("Cannot declare event team or event player for a subroutine", None));
                }
                {
                    let mut rule_attributes = rule.rule_attributes();
                    if rule_attributes.name.is_none() {
                        //JS: "Subroutine " + undefined
                        rule_attributes.name = Some(format!("Subroutine {}", subroutine_name.clone().unwrap_or_else(|| "undefined".to_string())));
                    }
                }

                if let Some(subroutine_name) = &subroutine_name {
                    if let Some(index) = g().default_subroutine_names.iter().position(|x| x == subroutine_name) {
                        //Add the subroutine as it doesn't already exist (else it would've been caught by the for)
                        //However, only do this if it is a default subroutine name
                        self.add_subroutine(subroutine_name, Some(index as i64), &rule.file_stack(), false)?;
                    }
                }
                rule.set_name("__rule__");
                rule.set_original_name(Some("__def__".to_string()));
            } else if is_ast_macro(self, &rule_name) {
                let macro_rules = self.parse_ast_macro(rule)?;
                rules_result.extend(self.parse_ast_rules(&macro_rules)?);
                continue;
            } else if rule_name == "pass" {
                continue;
            } else {
                let rule_file_stack = rule.file_stack();
                let usage_frame = rule_file_stack.iter().find(|frame| frame.static_member).cloned();
                let file_stack = match usage_frame {
                    Some(frame) => FileStack::from(vec![frame]),
                    None => rule_file_stack,
                };
                return Err(self.error(&format!("Unexpected function '{}' outside a rule", rule_name), Some(&file_stack)));
            }

            let (current_rule_name, current_rule_event) = {
                let rule_attributes = rule.rule_attributes();
                (rule_attributes.name.clone(), rule_attributes.event.clone())
            };
            //JS would store undefined (which becomes "undefined" in string concatenations)
            *self.current_rule_name.borrow_mut() = current_rule_name.unwrap_or_else(|| "undefined".to_string());
            *self.current_rule_event.borrow_mut() = current_rule_event.unwrap_or_else(|| "undefined".to_string());
            *self.current_rule_label_access.borrow_mut() = HashMap::default();
            self.current_rule_has_variable_goto.set(false);

            //Parse conditions now that we extracted the event (so we yield a proper error with event-related values)
            let has_conditions = rule.rule_attributes().conditions.is_some();
            if has_conditions {
                let mut i = 0;
                loop {
                    let condition = {
                        let rule_attributes = rule.rule_attributes();
                        let conditions = rule_attributes.conditions.as_ref().unwrap();
                        if i >= conditions.len() {
                            break;
                        }
                        conditions[i].clone()
                    };
                    let parsed_condition = self.parse_ast(&condition)?;
                    let comment = {
                        let mut rule_attributes = rule.rule_attributes();
                        rule_attributes.conditions.as_mut().unwrap()[i] = parsed_condition.clone();
                        match rule_attributes.condition_comments.as_ref() {
                            Some(comments) => comments.get(i).cloned().flatten(),
                            None => panic!("TypeError: Cannot read properties of undefined (reading '{}') (rule conditionComments)", i),
                        }
                    };
                    parsed_condition.set_comment(comment);
                    i += 1;
                }
            }

            rules_result.push(self.parse_ast(rule)?);
        }
        Ok(rules_result)
    }

    #[allow(unused_assignments)]
    pub fn parse_ast(&self, content: &Ast) -> OpyResult<Ast> {
        let mut content = content.clone();
        self.set_file_stack(content.file_stack());
        if DEBUG_MODE {
            debug(&format!("Parsing AST of '{}'", content.name()));
        }

        content.set_was_parsed(true);

        //The TS code checks that args and children are arrays; they always are in the Rust port.
        let name = content.name();
        if name.starts_with('@') && !self.is_type_suitable(&Type::name("CustomStringLiteral"), &content.type_(), true)? {
            //Annotations are processed in the parseAstRules function. If we encounter an annotation here, then it wasn't at the beginning of a rule.
            return Err(self.error("Annotations must be at the beginning of the rule", None));
        }

        let type_ = content.type_();
        //Skip if it's a literal, a type literal, or a constant
        if let Type::Name(type_name) = &type_ {
            if get_literal_types().contains(&**type_name) {
                return Ok(content);
            }
        }

        //Skip if it's a type (but not an enum as we need to parse those ASTs)
        if type_.is("Type") && name != "__enumType__" {
            return Ok(content);
        }

        //For labels and dict keys, do nothing.
        if type_.is("Label") || type_.is("DictKey") {
            return Ok(content);
        }

        if !g().func_kw.contains_key(&*name) && !is_ast_macro(self, &name) {
            return Err(self.error(&format!("Unknown function '{}'", name), None));
        }

        //Normalize arguments
        if name == "__for__" && content.nb_args() != 4 {
            if content.nb_args() != 1 {
                return Err(self.error(&format!("Function '{}' takes 1 argument, received {}", name, content.nb_args()), None));
            }
            //Check for right arguments.
            let in_operator = content.arg(0);
            if !in_operator.is("__arrayContains__") {
                return Err(self.error(&format!("Expected the 'in' operator within 'for' directive, but got {}", function_name_to_string(&in_operator)), Some(&in_operator.file_stack())));
            }
            if in_operator.nb_args() != 2 {
                return Err(self.error(&format!("Operator 'in' takes 2 operands, received {}", in_operator.nb_args()), Some(&in_operator.file_stack())));
            }
            let range = in_operator.arg(0);
            if !range.is("range") {
                return Err(self.error(&format!("Expected the 'range' function for the 2nd operand of the 'in' operator, but got {}", function_name_to_string(&range)), Some(&range.file_stack())));
            }

            if range.nb_args() < 1 || range.nb_args() > 3 {
                return Err(self.error(&format!("Function 'range' takes 1 to 3 arguments, received {}", range.nb_args()), Some(&range.file_stack())));
            }
            if range.nb_args() == 1 {
                let mut range_args = range.args();
                range_args.insert(0, self.get_ast_for_0());
                range.set_args(range_args);
            }
            if range.nb_args() == 2 {
                range.push_arg(self.get_ast_for_1());
            }
            //for (i in range(1,2,3)) -> for(i, 1, 2, 3)
            content.set_args(vec![in_operator.arg(1), range.arg(0), range.arg(1), range.arg(2)]);
        }

        if !VARIADIC_FUNCTIONS.contains(&name.as_str()) {
            let macro_nb_args = self.ast_macros.borrow().get(&name).map(|m| m.args.len());
            if let Some(nb_expected_args) = macro_nb_args {
                if content.nb_args() != nb_expected_args {
                    return Err(self.error(&format!("Macro '{}' takes {} arguments, received {}", name, nb_expected_args, content.nb_args()), None));
                }
            } else {
                let nb_expected_args = g().func_kw.get(&*name).map(|f| f.nb_args()).unwrap_or(0);
                if content.nb_args() != nb_expected_args {
                    return Err(self.error(&format!("Function '{}' takes {} arguments, received {}", name, nb_expected_args, content.nb_args()), None));
                }
            }
        }

        set_client_side_reevaluated_arg_indexes(&content, self)?;

        //Parse args
        let mut i = 0;
        while i < content.nb_args() {
            content.set_arg_index(i as i64);
            let arg = content.arg(i);
            arg.set_parent(Some(&content));
            if !arg.was_parsed() {
                let parsed_arg = self.parse_ast(&arg)?;
                content.set_arg(i, parsed_arg);
            }
            i += 1;
        }
        content.set_arg_index(0);

        //Manually check types and arguments for the functions that can take an infinite number of arguments.
        let name = content.name();
        if name == ".format" {
            /*if (content.args.length < 1) {
                this.error("Function '.format' takes at least 1 argument, received " + content.args.length);
            }
            //Check types
            if (!this.isTypeSuitable(funcKw[content.name]?.args?.[0].type ?? "", content.args[0].type)) {
                this.warn("w_type_check", this.getTypeCheckFailedMessage(content, 0, funcKw[content.name]?.args?.[0].type, content.args[0]), content.args[0].fileStack);
            }
            for (var i = 1; i < content.args.length; i++) {
                if (!this.isTypeSuitable(funcKw[content.name]?.args?.[1].type, content.args[i].type)) {
                    this.warn("w_type_check", this.getTypeCheckFailedMessage(content, i, funcKw[content.name]?.args?.[1].type, content.args[i]), content.args[i].fileStack);
                }
            }*/
        } else if VARIADIC_FUNCTIONS_WITH_FIRST_ARG_TYPE.contains(&name.as_str()) {
            //Check types
            /*for (var i = 0; i < content.args.length; i++) {
                if (!this.isTypeSuitable(funcKw[content.name]?.args?.[0].type, content.args[i].type)) {
                    this.warn("w_type_check", this.getTypeCheckFailedMessage(content, i, funcKw[content.name]?.args?.[0].type, content.args[i]), content.args[i].fileStack);
                }
            }*/
        } else if is_ast_macro(self, &name) {
            //Do nothing, we cannot check types of a user-defined macro
        } else {
            let func = g().func_kw.get(&*name).unwrap_or_else(|| panic!("TypeError: Cannot read properties of undefined (reading 'args'): '{}' is not in funcKw", name));
            if let Some(args) = &func.args {
                //Generic type check
                for i in 0..content.nb_args() {
                    let arg = content.arg(i);
                    if !self.is_type_suitable(&args[i].type_, &arg.type_(), true)? {
                        //Throw an error for when a literal is expected
                        if let Type::Name(expected_type_name) = &args[i].type_ {
                            if g().constant_values.has(expected_type_name) {
                                return Err(self.error(&self.get_type_check_failed_message(&content, i, &args[i].type_, &arg)?, Some(&arg.file_stack())));
                            }
                        }
                        //else {
                        //this.warn("w_type_check", getTypeCheckFailedMessage(content, i, funcKw[content.name].args[i].type, content.args[i]));
                        //}
                    }
                }
            }
        }

        //Set expected type
        let parent = content.parent();
        if parent.is_none() && !["__rule__", "__settings__", "pass"].contains(&name.as_str()) {
            return Err(self.error(&format!("No parent found for '{}'", name), None));
        }
        if name != "__rule__" {
            if let Some(parent) = &parent {
                let parent_arg_index = parent.arg_index();
                if parent_arg_index != -1 {
                    let parent_name = parent.name();
                    let expected_type = if parent_name == ".format" && parent_arg_index > 0 {
                        func_arg_type_or_invalid(&parent_name, 1)
                    } else if VARIADIC_FUNCTIONS_WITH_FIRST_ARG_TYPE.contains(&parent_name.as_str()) {
                        func_arg_type_or_invalid(&parent_name, 0)
                    } else if parent_name == "@Condition" {
                        Type::name("bool")
                    } else if g().func_kw.contains_key(&*parent_name) {
                        func_arg_type_or_invalid(&parent_name, parent_arg_index as usize)
                    } else {
                        let macro_arg_type = self.ast_macros.borrow().get(&parent_name).map(|m| m.args[parent_arg_index as usize].type_.clone());
                        match macro_arg_type {
                            Some(t) => t,
                            None => return Err(self.error(&format!("Unknown parent name '{}'", parent_name), None)),
                        }
                    };
                    content.set_expected_type(Some(expected_type));
                }
            }
        }

        content.set_arg_index(-1);

        let old_enable_optimization = self.enable_optimization.get();
        let old_optimize_for_size = self.optimize_for_size.get();
        let old_optimize_strict = self.optimize_strict.get();

        let mut i = 0;
        while i < content.nb_children() {
            let child = content.child(i);
            match child.name().as_str() {
                "__disableOptimizations__" => {
                    self.enable_optimization.set(false);
                    i += 1;
                    continue;
                }
                "__enableOptimizations__" => {
                    self.enable_optimization.set(true);
                    i += 1;
                    continue;
                }
                "__disableOptimizeForSize__" => {
                    self.optimize_for_size.set(false);
                    i += 1;
                    continue;
                }
                "__enableOptimizeForSize__" => {
                    self.optimize_for_size.set(true);
                    i += 1;
                    continue;
                }
                "__disableOptimizeStrict__" => {
                    self.optimize_strict.set(false);
                    i += 1;
                    continue;
                }
                "__enableOptimizeStrict__" => {
                    self.optimize_strict.set(true);
                    i += 1;
                    continue;
                }
                _ => {}
            }
            content.set_child_index(i as i64);
            let mut child_comment: Option<String> = None;
            if content.is("__rule__") {
                child_comment = child.comment();
            }
            child.set_parent(Some(&content));

            //Safeguard to prevent parsing the same thing twice (and eg ending up with 3 ends for an "if" if the instruction was parsed then moved by a parent instruction).
            if !child.was_parsed() {
                let parsed_child = self.parse_ast(&child)?;
                content.set_child(i, parsed_child.clone());
                parsed_child.set_parent(Some(&content));
                parsed_child.set_was_parsed(true);
            }
            if let Some(comment) = child_comment.filter(|c| !c.is_empty()) {
                content.child(i).set_comment(Some(comment));
            }
            i += 1;
        }
        self.enable_optimization.set(old_enable_optimization);
        self.optimize_for_size.set(old_optimize_for_size);
        self.optimize_strict.set(old_optimize_strict);
        content.set_child_index(0);

        self.set_file_stack(content.file_stack());

        //Optimize, and re-optimize if the function name changed
        let mut old_content_name = content.name();
        let old_original_name = match content.original_name() {
            Some(original_name) if !original_name.is_empty() => original_name,
            _ => content.name().to_string(),
        };
        //console.log("original name: "+oldOriginalName);
        let parent = content.parent();
        let current_name = content.name();
        let ast_parsing_function = get_ast_parsing_function(&current_name);
        if !content.do_not_reparse() && (ast_parsing_function.is_some() || g().opy_macros.has(&current_name) || is_ast_macro(self, &current_name)) {
            if let Some(ast_parsing_function) = ast_parsing_function {
                content = ast_parsing_function(&content, self)?;
            } else if is_ast_macro(self, &current_name) {
                let macro_lines = self.parse_ast_macro(&content)?;
                let content_parent = match content.parent() {
                    Some(p) => p,
                    None => return Err(self.error("Parent is undefined in ast macro", None)),
                };
                let mut parent_children = content_parent.children();
                let insert_index = ((content_parent.child_index() + 1).max(0) as usize).min(parent_children.len());
                parent_children.splice(insert_index..insert_index, macro_lines.iter().skip(1).cloned());
                content_parent.set_children(parent_children);
                content = macro_lines[0].clone();
            } else {
                content = self.parse_opy_macro_ast(&content)?;
            }
            if content.name() != old_content_name {
                old_content_name = content.name();
                content.set_parent(parent.as_ref());
                if !content.do_not_reparse() {
                    content = self.parse_ast(&content)?; //re-optimize in depth
                }
                //console.log("Setting original name of '" + content.name + "' to '" + oldOriginalName+"'");
                content.set_original_name(Some(old_original_name));
            }
        }

        Ok(content)
    }
}

/// `funcKw[name].args?.[index].type ?? "__INVALID__"`
fn func_arg_type_or_invalid(name: &str, index: usize) -> Type {
    let func = g().func_kw.get(name).unwrap_or_else(|| panic!("TypeError: Cannot read properties of undefined (reading 'args'): '{}' is not in funcKw", name));
    match &func.args {
        None => Type::name("__INVALID__"),
        Some(args) => match args.get(index) {
            Some(arg) => arg.type_.clone(),
            None => panic!("TypeError: Cannot read properties of undefined (reading 'type'): function '{}' has no argument {}", name, index),
        },
    }
}

//Functions that take a variable number of arguments, and for which the type of each argument is checked against the first (or second for .format) declared argument.
const VARIADIC_FUNCTIONS: [&str; 9] = [".format", "__customString__", "__localizedString__", "__array__", "__dict__", "__enumType__", "__translatedString__", "min", "max"];
const VARIADIC_FUNCTIONS_WITH_FIRST_ARG_TYPE: [&str; 8] = ["__array__", "__dict__", "__enumType__", "__customString__", "__localizedString__", "__translatedString__", "min", "max"];

//This is not fully accurate, for now I only tested the string functions. Other reevaluated functions must be tested to check if they are reevaluated client side.
const REEVALUATION_TO_ARG_NAMES: &[(&str, &[&str])] = &[
    ("none", &[]),
    ("position_and_radius", &["startPosition", "endPosition", "position", "radius"]),
    ("position_radius_and_color", &["startPosition", "endPosition", "position", "radius", "color"]),
    ("visibility_position_and_radius", &["visibleTo", "startPosition", "endPosition", "position", "radius"]),
    ("visibility_position_radius_and_color", &["visibleTo", "startPosition", "endPosition", "position", "radius", "color"]),
    ("direction_and_turn_rate", &["direction", "turnRate"]),
    ("visibility_sort_order_and_string", &["visibleTo", "sortOrder", "text", "header", "subheader"]),
    ("color", &["color", "textColor", "headerColor", "subheaderColor", "progressBarColor"]),
    ("sort_order", &["sortOrder"]),
    ("sort_order_and_color", &["sortOrder", "color", "textColor", "headerColor", "subheaderColor"]),
    ("sort_order_and_string", &["sortOrder", "text", "header", "subheader"]),
    ("sort_order_string_and_color", &["sortOrder", "text", "header", "subheader", "color", "textColor", "headerColor", "subheaderColor"]),
    ("string", &["text", "header", "subheader"]),
    ("string_and_color", &["text", "header", "subheader", "color", "textColor", "headerColor", "subheaderColor"]),
    ("visibility", &["visibleTo"]),
    ("visibility_and_color", &["visibleTo", "color", "textColor", "headerColor", "subheaderColor", "progressBarColor"]),
    ("visibility_and_sort_order", &["visibleTo", "sortOrder"]),
    ("visibility_and_string", &["visibleTo", "text", "header", "subheader"]),
    ("visibility_sort_order_and_color", &["visibleTo", "sortOrder", "color", "textColor", "headerColor", "subheaderColor"]),
    ("visibility_sort_order_string_and_color", &["visibleTo", "sortOrder", "text", "header", "subheader", "color", "textColor", "headerColor", "subheaderColor"]),
    ("visibility_string_and_color", &["visibleTo", "text", "header", "subheader", "color", "textColor", "headerColor", "subheaderColor"]),
    ("position_and_color", &["startPosition", "endPosition", "position", "color", "textColor", "progressBarColor"]),
    ("visibility_and_position", &["visibleTo", "startPosition", "endPosition", "position"]),
    ("visibility_position_and_color", &["visibleTo", "startPosition", "endPosition", "position", "color", "textColor", "progressBarColor"]),
    ("values", &["value", "text"]),
    ("values_and_color", &["value", "text", "progressBarColor", "textColor"]),
    ("visibility_and_values", &["visibleTo", "value", "text"]),
    ("visibility_values_and_color", &["visibleTo", "value", "text", "progressBarColor", "textColor"]),
    ("position", &["position"]),
    ("position_and_values", &["position", "values", "text"]),
    ("position_values_and_color", &["position", "values", "text", "progressBarColor", "textColor"]),
    ("visibility_position_and_values", &["visibleTo", "position", "values", "text"]),
    ("visibility_position_values_and_color", &["visibleTo", "position", "values", "text", "progressBarColor", "textColor"]),
    ("direction_and_magnitude", &["direction", "magnitude"]),
    ("visibility_position_and_string", &["visibleTo", "position", "text"]),
    ("visibility_position_string_and_color", &["visibleTo", "position", "text", "color"]),
    ("visibility_position_direction_and_size", &["visibleTo", "position", "direction", "oversize"]),
    ("position_direction_and_size", &["position", "direction", "oversize"]),
    ("visibility_friendliness_position_direction_and_size", &["visibleTo", "friendlyTo", "position", "direction", "oversize"]),
    ("friendliness_position_direction_and_size", &["friendlyTo", "position", "direction", "oversize"]),
    ("visibility_and_friendliness", &["visibleTo", "friendlyTo"]),
    ("friendliness", &["friendlyTo"]),
];

/// `reevaluationToArgNames[value]`
fn reevaluation_to_arg_names(value: &str) -> Option<&'static [&'static str]> {
    REEVALUATION_TO_ARG_NAMES.iter().find(|(k, _)| *k == value).map(|(_, v)| *v)
}

//Functions which have args that always reeval
const REEVALUATED_FUNCTION_ARGS: &[(&str, &[&str])] = &[("debug", &["value"]), ("print", &["text"]), ("bigMessage", &["text"]), ("smallMessage", &["text"])];

/// `reevaluatedFunctionArgs[name]`
fn reevaluated_function_args(name: &str) -> Option<&'static [&'static str]> {
    REEVALUATED_FUNCTION_ARGS.iter().find(|(k, _)| *k == name).map(|(_, v)| *v)
}

//Functions which have an argument for reevaluation
const REEVALUATED_FUNCTIONS: [&str; 15] = [
    "createCasedProgressBarIwt",
    "hudHeader",
    "hudSubtext",
    "hudSubheader",
    "hudText",
    "createBeam",
    "createEffect",
    "createIcon",
    "createInWorldText",
    "createProgressBarInWorldText",
    "progressBarHud",
    "setObjectiveDescription",
    "createProjectileEffect",
    ".startFacing",
    ".startThrottleInDirection",
];

thread_local! {
    //Computed arg indexes, keyed by function name (and reevaluation value). This only depends on the built-in function definitions.
    static REEVALUATED_ARG_INDEXES_CACHE: RefCell<HashMap<String, Rc<[usize]>>> = RefCell::new(HashMap::default());
}

/// The TS version uses `content.compiler`; the Rust version takes the compiler explicitly.
pub fn set_client_side_reevaluated_arg_indexes(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<()> {
    //All the functions concerned are actions
    if !content.type_is("void") {
        return Ok(());
    }

    let name = content.name();
    if let Some(arg_names) = reevaluated_function_args(&name) {
        let cached = REEVALUATED_ARG_INDEXES_CACHE.with(|cache| cache.borrow().get(&*name).cloned());
        let arg_indexes = match cached {
            Some(arg_indexes) => arg_indexes,
            None => {
                let func_args = g().func_kw.get(&*name).unwrap_or_else(|| panic!("TypeError: Cannot read properties of undefined (reading 'args'): '{}' is not in funcKw", name)).args.as_ref();
                let arg_indexes: Rc<[usize]> = arg_names
                    .iter()
                    .map(|x| match func_args.and_then(|args| args.iter().position(|y| y.name == *x)) {
                        Some(arg_index) => Ok(arg_index),
                        None => Err(compiler.error(&format!("Could not find argument '{}' in function '{}'", x, name), None)),
                    })
                    .collect::<OpyResult<Vec<usize>>>()?.into();
                REEVALUATED_ARG_INDEXES_CACHE.with(|cache| cache.borrow_mut().insert(name.to_string(), arg_indexes.clone()));
                arg_indexes
            }
        };
        content.m().client_side_reevaluated_arg_indexes = Some(arg_indexes);
        //console.log("Setting reevaluated args for '" + content.name + "' to " + content.clientSideReevaluatedArgIndexes);
    } else if REEVALUATED_FUNCTIONS.contains(&name.as_str()) {
        let func = g().func_kw.get(&*name).unwrap_or_else(|| panic!("TypeError: Cannot read properties of undefined (reading 'args'): '{}' is not in funcKw", name));
        let reevaluation_arg_index = match &func.args {
            Some(args) => args.iter().position(|x| x.name == "reevaluation"),
            None => return Err(compiler.error(&format!("Could not find reevaluation argument in function '{}'", name), None)),
        };
        //findIndex returns -1 if not found, and content.args[-1] is undefined
        let reevaluation_value = match reevaluation_arg_index {
            Some(index) => content.arg(index).name().to_lowercase(),
            None => panic!("TypeError: Cannot read properties of undefined (reading 'name'): no 'reevaluation' argument in function '{}'", name),
        };
        let arg_names = match reevaluation_to_arg_names(&reevaluation_value) {
            Some(arg_names) => arg_names,
            None => return Err(compiler.error(&format!("Unknown reevaluation value '{}' in function '{}'", reevaluation_value, name), None)),
        };
        let cache_key = format!("{}|{}", name, reevaluation_value);
        let cached = REEVALUATED_ARG_INDEXES_CACHE.with(|cache| cache.borrow().get(&cache_key).cloned());
        let arg_indexes = match cached {
            Some(arg_indexes) => arg_indexes,
            None => {
                //Do not throw error if we cannot find the argument name, as for convenience the reevaluation args are merged among the different types, so some arg names may not exist
                let arg_indexes: Rc<[usize]> = arg_names.iter().filter_map(|x| func.args.as_ref().and_then(|args| args.iter().position(|y| y.name == *x))).collect();
                REEVALUATED_ARG_INDEXES_CACHE.with(|cache| cache.borrow_mut().insert(cache_key.clone(), arg_indexes.clone()));
                arg_indexes
            }
        };
        content.m().client_side_reevaluated_arg_indexes = Some(arg_indexes);
        //console.log("Setting reevaluated args for '" + content.name + "' to " + content.clientSideReevaluatedArgIndexes);
    }
    Ok(())
}
