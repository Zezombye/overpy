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

//! Port of src/compiler/astToWorkshop.ts.

use crate::prelude::*;
use crate::utils::ast::{are_asts_always_equal, ast_is_in_lambda_function, num_value};
use crate::utils::compilation::trim_nb;
use crate::utils::logging::function_name_to_string;
use crate::utils::other::{get_rule_event_categories, tab_level, to_title_case};
use crate::utils::strings::{escape_bad_words, escape_string, get_utf8_length};

const COMPARISON_FUNC_TO_OP_MAPPING: &[(&str, &str)] = &[
    ("__equals__", "=="),
    ("__inequals__", "!="),
    ("__lessThanOrEquals__", "<="),
    ("__greaterThanOrEquals__", ">="),
    ("__lessThan__", "<"),
    ("__greaterThan__", ">"),
];

/// `comparisonFuncToOpMapping[name]`
fn comparison_func_to_op(name: &str) -> Option<&'static str> {
    COMPARISON_FUNC_TO_OP_MAPPING.iter().find(|(k, _)| *k == name).map(|(_, v)| *v)
}

//vect(1,1,0) -> Vector.LEFT + Vector.UP and same for other combinations of two 1s or -1s
const VECTOR_PAIR_MAPPING: &[(&str, (&str, &str))] = &[
    ("1,1,0", ("LEFT", "UP")),
    ("1,-1,0", ("LEFT", "DOWN")),
    ("1,0,1", ("LEFT", "FORWARD")),
    ("1,0,-1", ("LEFT", "BACKWARD")),
    ("-1,1,0", ("RIGHT", "UP")),
    ("-1,-1,0", ("RIGHT", "DOWN")),
    ("-1,0,1", ("RIGHT", "FORWARD")),
    ("-1,0,-1", ("RIGHT", "BACKWARD")),
    ("0,1,1", ("UP", "FORWARD")),
    ("0,1,-1", ("UP", "BACKWARD")),
    ("0,-1,1", ("DOWN", "FORWARD")),
    ("0,-1,-1", ("DOWN", "BACKWARD")),
];

/// `vectorPairMapping[vectorArgs]`
fn vector_pair_mapping(vector_args: &str) -> Option<(&'static str, &'static str)> {
    VECTOR_PAIR_MAPPING.iter().find(|(k, _)| *k == vector_args).map(|(_, v)| *v)
}

//Functions whose value can be used directly in .replace() (for translations). Other values must be wrapped with updateEveryFrame().
const FUNCTIONS_USABLE_IN_REPLACE: [&str; 48] = [
    "abilityIconString",
    "__add__",
    ".concat",
    "__array__",
    "__arrayContains__",
    ".slice",
    ".charAt",
    "__color__",
    "__currentArrayElement__",
    "__currentArrayIndex__",
    "rgb",
    "__customString__",
    "__divide__",
    "__emptyArray__",
    "evalOnce",
    "__filteredArray__",
    "__firstOf__",
    "__globalVar__",
    "healee",
    "healer",
    "heroIcon",
    "hostPlayer",
    "iconString",
    "__ifThenElse__",
    ".index",
    "inputBindingString",
    "__all__",
    "__any__",
    ".isUsingUltimate",
    ".last",
    "__mappedArray__",
    "__multiply__",
    ".getPlayerClosestToReticle",
    ".getHeroStatistic",
    "__playerVar__",
    ".getPlayersInViewAngle",
    "random.choice",
    "random.shuffle",
    ".exclude",
    "__sortedArray__",
    "getSpawnPoints",
    "__localizedString__",
    ".replace",
    ".substring",
    ".split",
    "__subtract__",
    "updateEveryFrame",
    "__valueInArray__",
];

const RAYCAST_MEMBER_TO_FUNCTION: &[(&str, &str)] = &[(".getHitPosition", "raycastHitPosition"), (".getPlayerHit", "raycastHitPlayer"), (".getNormal", "raycastHitNormal")];

/// `raycastMemberToFunction[name]`
fn raycast_member_to_function(name: &str) -> Option<&'static str> {
    RAYCAST_MEMBER_TO_FUNCTION.iter().find(|(k, _)| *k == name).map(|(_, v)| *v)
}

/// `["Object", "Array"]`
fn object_or_array_type() -> Type {
    Type::union(vec![Type::name("Object"), Type::name("Array")])
}

/// `this.nbElements += n`
fn add_elements(compiler: &OverPyCompiler, n: i64) {
    compiler.nb_elements.set(compiler.nb_elements.get() + n);
}

/// `Math.floor(this.nbHeroesInValue / 2)`
fn half_nb_heroes_in_value(compiler: &OverPyCompiler) -> i64 {
    compiler.nb_heroes_in_value.get().div_euclid(2)
}

/// `"" + value` for an optional string (JS undefined becomes "undefined").
fn js_str(value: &Option<String>) -> String {
    match value {
        Some(v) => v.clone(),
        None => "undefined".to_string(),
    }
}

/// `"" + x` for a `number | null`
fn opt_num_to_str(x: Option<f64>) -> String {
    match x {
        Some(n) => js::num_to_str(n),
        None => "null".to_string(),
    }
}

/// `str.padStart(targetLength, padString)` for a single-char pad string.
fn pad_start(s: &str, target_length: usize, pad: char) -> String {
    let len = s.encode_utf16().count();
    if len >= target_length {
        s.to_string()
    } else {
        let mut result = pad.to_string().repeat(target_length - len);
        result.push_str(s);
        result
    }
}

/// `str.replace(/\.opy$/i, "")`
fn remove_opy_extension(s: &str) -> String {
    let len = s.len();
    if len >= 4 && s.is_char_boundary(len - 4) && s[len - 4..].eq_ignore_ascii_case(".opy") {
        s[..len - 4].to_string()
    } else {
        s.to_string()
    }
}

/// `[arg0, ...].concat(content.args.slice(1))`
fn args_with_rest(first_args: Vec<Ast>, content: &Ast) -> Vec<Ast> {
    let mut result = first_args;
    result.extend(content.args().into_iter().skip(1));
    result
}

/// Element count of a rule, for the debugElementCount summary.
struct RuleElementCount {
    name: String,
    file: String,
    elements: i64,
}

impl OverPyCompiler {
    /// Same as isTypeSuitable(["Object", "Array"], type), but with a fast path for string types (this is checked for every emitted value).
    pub fn is_object_or_array_type(&self, type_: &Type) -> OpyResult<bool> {
        match type_ {
            Type::Name(type_name) => {
                if &**type_name == "Value" {
                    return self.is_type_suitable(&object_or_array_type(), type_, true);
                }
                let type_matrix_sets = &g().type_matrix_sets;
                Ok(type_matrix_sets["Object"].contains(&**type_name) || type_matrix_sets["Array"].contains(&**type_name))
            }
            Type::Union(types) => {
                for x in types.iter() {
                    if !self.is_object_or_array_type(x)? {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            Type::Obj(_, _) => self.is_type_suitable(&object_or_array_type(), type_, true),
        }
    }

    /// Returns `(compiledRules, elementCountSummary)`.
    pub fn ast_rules_to_ws(&self, rules: &[Ast]) -> OpyResult<(Vec<String>, String)> {
        let mut compiled_rules: Vec<String> = Vec::new();
        let mut rule_element_counts: Vec<RuleElementCount> = Vec::new();

        for rule in rules.iter() {
            *self.current_rule_conditions.borrow_mut() = Vec::new();
            let mut result = String::new();

            let rule_name = rule.name();
            if rule_name == "pass" {
                continue;
            }

            match rule_name.as_str() {
                "__disableOptimizations__" => {
                    self.enable_optimization.set(false);
                    compiled_rules.push("//Optimizations disabled\n".to_string());
                    continue;
                }
                "__enableOptimizations__" => {
                    self.enable_optimization.set(true);
                    compiled_rules.push("//Optimizations enabled\n".to_string());
                    continue;
                }
                "__disableOptimizeForSize__" => {
                    self.optimize_for_size.set(false);
                    compiled_rules.push("//Optimize for size disabled\n".to_string());
                    continue;
                }
                "__enableOptimizeForSize__" => {
                    self.optimize_for_size.set(true);
                    compiled_rules.push("//Optimize for size enabled\n".to_string());
                    continue;
                }
                "__disableOptimizeStrict__" => {
                    self.optimize_strict.set(false);
                    compiled_rules.push("//Strict optimizations disabled\n".to_string());
                    continue;
                }
                "__enableOptimizeStrict__" => {
                    self.optimize_strict.set(true);
                    compiled_rules.push("//Strict optimizations enabled\n".to_string());
                    continue;
                }
                "__rulePrefix__" => {
                    let prefix = rule.arg(0).arg(0).name();
                    *self.current_rule_prefix.borrow_mut() = prefix.to_string();
                    continue;
                }
                "__pushRulePrefixStack__" => {
                    let prefix = self.current_rule_prefix.borrow().clone();
                    self.rule_prefix_stack.borrow_mut().push(prefix);
                    continue;
                }
                "__popRulePrefixStack__" => {
                    //this.rulePrefixStack.pop() ?? ""
                    let prefix = self.rule_prefix_stack.borrow_mut().pop().unwrap_or_else(String::new);
                    *self.current_rule_prefix.borrow_mut() = prefix;
                    continue;
                }
                _ => {}
            }

            let elements_before = self.nb_elements.get();

            let is_disabled = rule.rule_attributes().is_disabled();
            if is_disabled {
                result += &self.tows("__disabled__", &g().rule_kw, None)?;
                result += " ";
            }

            //Apply rule prefix template to the rule name
            let old_rule_name = js_str(&rule.rule_attributes().name.clone());
            let final_rule_name = self.apply_rule_prefix_template(rule)?;

            result += &self.tows("__rule__", &g().rule_kw, None)?;
            result += " (";
            result += &escape_bad_words(&escape_string(&final_rule_name, true));
            result += ") {\n";

            //Rule event
            result += &format!("{}{} {{\n", tab_level(1, false), self.tows("__event__", &g().rule_kw, None)?);
            let event = js_str(&rule.rule_attributes().event.clone());
            result += &format!("{}{};\n", tab_level(2, false), self.tows(&event, &g().event_kw, None)?);
            *self.current_rule_event.borrow_mut() = event;
            let event_team = rule.rule_attributes().event_team.clone();
            if let Some(event_team) = event_team.filter(|x| !x.is_empty()) {
                result += &format!("{}{};\n", tab_level(2, false), self.tows(&event_team, &g().event_team_kw, None)?);
            }
            let event_player = rule.rule_attributes().event_player.clone();
            if let Some(event_player) = event_player.filter(|x| !x.is_empty()) {
                result += &format!("{}{};\n", tab_level(2, false), self.tows(&event_player, &g().event_player_kw, None)?);
            }
            let subroutine_name = rule.rule_attributes().subroutine_name.clone();
            if let Some(subroutine_name) = subroutine_name.filter(|x| !x.is_empty()) {
                result += &format!("{}{};\n", tab_level(2, false), self.translate_subroutine_to_ws(&subroutine_name, &rule.file_stack())?);
            }
            result += &format!("{}}}\n", tab_level(1, false));

            //Rule conditions
            let conditions = rule.rule_attributes().conditions.clone();
            if let Some(conditions) = conditions.filter(|x| !x.is_empty()) {
                result += &format!("{}{} {{\n", tab_level(1, false), self.tows("__conditions__", &g().rule_kw, None)?);
                for condition in conditions.iter() {
                    let condition_clone = condition.deep_clone();
                    self.current_rule_conditions.borrow_mut().push(condition_clone);
                    result += &self.ast_rule_condition_to_ws(condition)?;
                }
                result += &format!("{}}}\n", tab_level(1, false));
            }

            //Rule actions
            let children = rule.children();
            if !children.is_empty() {
                result += &format!("{}{} {{\n", tab_level(1, false), self.tows("__actions__", &g().rule_kw, None)?);
                let old_enable_optimization = self.enable_optimization.get();
                let old_optimize_for_size = self.optimize_for_size.get();
                let old_optimize_strict = self.optimize_strict.get();
                for child in children.iter() {
                    result += &self.ast_action_to_ws(child, 2)?;
                }
                self.enable_optimization.set(old_enable_optimization);
                self.optimize_for_size.set(old_optimize_for_size);
                self.optimize_strict.set(old_optimize_strict);
                result += &format!("{}}}\n", tab_level(1, false));
            }

            result += "}\n\n";
            add_elements(self, 1);

            let rule_elements = self.nb_elements.get() - elements_before;
            if self.debug_element_count.get() && rule_elements > 1 {
                let (_, file_path) = self.get_rule_file_path(&rule.file_stack());
                rule_element_counts.push(RuleElementCount { name: old_rule_name, file: file_path, elements: rule_elements });
                result = format!("//{} element{}\n{}", rule_elements, if rule_elements != 1 { "s" } else { "" }, result);
            }

            compiled_rules.push(result);
        }

        let mut element_count_summary = String::new();
        if self.debug_element_count.get() && !rule_element_counts.is_empty() {
            rule_element_counts.sort_by(|a, b| b.elements.cmp(&a.elements));
            element_count_summary = format!(
                "/* Element count: (total {})\n\n{}\n\n*/\n\n",
                self.nb_elements.get(),
                rule_element_counts
                    .iter()
                    .map(|r| format!("{}: rule {}{}", pad_start(&r.elements.to_string(), 5, ' '), escape_string(&r.name, false), if !r.file.is_empty() { format!(" ({})", r.file) } else { String::new() }))
                    .collect::<Vec<_>>()
                    .join("\n")
            );
        }
        Ok((compiled_rules, element_count_summary))
    }

    pub fn ast_rule_condition_to_ws(&self, condition: &Ast) -> OpyResult<String> {
        let mut result = String::new();
        let nb_elements_before = self.nb_elements.get();
        if let Some(comment) = condition.comment().filter(|x| !x.is_empty()) {
            result += &format!("{}{}\n", tab_level(2, false), escape_string(&js::trim(&comment).to_string(), true));
        }

        if condition.type_is("void") {
            return Err(self.error(&format!("Expected a value, but got {} which is an action", function_name_to_string(condition)), Some(&condition.file_stack())));
        }

        let condition_name = condition.name();
        if let Some(op) = comparison_func_to_op(&condition_name) {
            //Check for replacements
            if self.enable_optimization.get() && self.optimize_for_size.get() {
                for i in 0..=1 {
                    let arg = condition.arg(i);
                    if arg.nb_args() > 0 && arg.is("__number__") {
                        let value = arg.arg(0).num_value();
                        if value == 0.0 {
                            condition.set_arg(i, self.get_ast_for_null());
                        } else if value == 1.0 {
                            let replacement_for_1 = self.replacement_for_1.borrow().clone();
                            if !replacement_for_1.is_empty() {
                                condition.set_arg(i, self.ast0(&replacement_for_1)?);
                            }
                        }
                    } else {
                        let replacement_for_team_1 = self.replacement_for_team_1.borrow().clone();
                        if !replacement_for_team_1.is_empty() && arg.is("__team__") && arg.arg(0).is("1") {
                            condition.set_arg(i, self.ast0(&replacement_for_team_1)?);
                        }
                    }
                }
            }
            for i in 0..condition.nb_args() {
                let arg = condition.arg(i);
                if arg.type_is("void") {
                    return Err(self.error(&format!("Expected a value, but got {} which is an action", function_name_to_string(&arg)), Some(&arg.file_stack())));
                }
            }
            self.nb_heroes_in_value.set(0);
            result += &format!("{}{}", tab_level(2, false), self.ast_to_ws(&condition.arg(0))?);
            add_elements(self, half_nb_heroes_in_value(self));

            result += &format!(" {} ", op);

            self.nb_heroes_in_value.set(0);
            result += &format!("{};", self.ast_to_ws(&condition.arg(1))?);
            add_elements(self, half_nb_heroes_in_value(self));
        } else {
            self.nb_heroes_in_value.set(0);
            add_elements(self, 1);
            if condition_name == "__not__" {
                result += &format!("{}{} == {};", tab_level(2, false), self.ast_to_ws(&condition.arg(0))?, self.tows("false", &g().value_func_kw, None)?);
            } else if condition.type_is("bool") {
                result += &format!("{}{} == {};", tab_level(2, false), self.ast_to_ws(condition)?, self.tows("true", &g().value_func_kw, None)?);
            } else {
                result += &format!("{}{} != {};", tab_level(2, false), self.ast_to_ws(condition)?, self.tows("false", &g().value_func_kw, None)?);
            }
            add_elements(self, half_nb_heroes_in_value(self));
        }
        // nbElements += 1 - 2;
        add_elements(self, -1);
        if self.debug_element_count.get() {
            let nb = self.nb_elements.get() - nb_elements_before;
            result += &format!(" // {} element{}", nb, if nb != 1 { "s" } else { "" });
        }
        result += "\n";
        Ok(result)
    }

    /// Converts an abstract syntax tree (Ast) action to a Workshop string representation.
    ///
    /// @param action - The abstract syntax tree action to convert.
    /// @param nbTabs - The number of tabs to use for indentation.
    /// @return The Workshop string representation of the action.
    pub fn ast_action_to_ws(&self, action: &Ast, nb_tabs: usize) -> OpyResult<String> {
        if action.type_is("Label") {
            return Ok(format!("{}//{}:\n", tab_level(nb_tabs, false), action.name()));
        }
        match action.name().as_str() {
            "__disableOptimizations__" => {
                self.enable_optimization.set(false);
                return Ok(format!("{}//Optimizations disabled\n", tab_level(nb_tabs, false)));
            }
            "__enableOptimizations__" => {
                self.enable_optimization.set(true);
                return Ok(format!("{}//Optimizations enabled\n", tab_level(nb_tabs, false)));
            }
            "__disableOptimizeForSize__" => {
                self.optimize_for_size.set(false);
                return Ok(format!("{}//Optimize for size disabled\n", tab_level(nb_tabs, false)));
            }
            "__enableOptimizeForSize__" => {
                self.optimize_for_size.set(true);
                return Ok(format!("{}//Optimize for size enabled\n", tab_level(nb_tabs, false)));
            }
            "__disableOptimizeStrict__" => {
                self.optimize_strict.set(false);
                return Ok(format!("{}//Strict optimizations disabled\n", tab_level(nb_tabs, false)));
            }
            "__enableOptimizeStrict__" => {
                self.optimize_strict.set(true);
                return Ok(format!("{}//Strict optimizations enabled\n", tab_level(nb_tabs, false)));
            }
            _ => {}
        }

        if !action.type_is("void") {
            return Err(self.error(&format!("Expected an action, but got {} which is a value", function_name_to_string(action)), Some(&action.file_stack())));
        }
        let nb_elements_before = self.nb_elements.get();
        let mut result = String::new();
        if action.is("pass") && action.comment().map(|x| x.is_empty()).unwrap_or(true) {
            action.set_comment(Some("pass".to_string()));
        }

        if let Some(comment) = action.comment().filter(|x| !x.is_empty()) {
            result += &format!("{}{}\n", tab_level(nb_tabs, false), escape_string(&js::trim(&comment).to_string(), true));
        }

        result += &format!("{}{};", tab_level(nb_tabs, false), self.ast_to_ws(action)?);
        if self.debug_element_count.get() {
            let nb = self.nb_elements.get() - nb_elements_before;
            result += &format!(" // {} element{}", nb, if nb != 1 { "s" } else { "" });
        }
        result += "\n";

        let old_enable_optimization = self.enable_optimization.get();
        let old_optimize_for_size = self.optimize_for_size.get();
        let old_optimize_strict = self.optimize_strict.get();
        for child in action.children().iter() {
            result += &self.ast_action_to_ws(child, nb_tabs + 1)?;
        }
        self.enable_optimization.set(old_enable_optimization);
        self.optimize_for_size.set(old_optimize_for_size);
        self.optimize_strict.set(old_optimize_strict);
        Ok(result)
    }

    pub fn ast_to_ws(&self, content: &Ast) -> OpyResult<String> {
        let mut content = content.clone();

        //debug("astToWs: "+content.name);
        self.set_file_stack(content.file_stack());

        let content_type = content.type_();
        if content_type.is("GlobalVariable") {
            add_elements(self, 1);
            return self.translate_var_to_ws(&content.name(), true, &content.file_stack());
        } else if content_type.is("PlayerVariable") {
            add_elements(self, 1);
            return self.translate_var_to_ws(&content.name(), false, &content.file_stack());
        } else if content_type.is("Subroutine") {
            add_elements(self, 1);
            return self.translate_subroutine_to_ws(&content.name(), &content.file_stack());
        } else if content_type.is("CustomStringLiteral") {
            add_elements(self, 1);
            return Ok(escape_string(&content.name(), true));
        } else if content_type.is("LocalizedStringLiteral") {
            add_elements(self, 2);
            return Ok(escape_string(&self.tows(&content.name(), &g().string_kw, None)?, true));
        }

        let mut result = String::new();
        if content.is("__valueInArray__") && self.enable_optimization.get() && content.arg(1).is("__number__") && content.arg(1).arg(0).num_value() == 0.0 {
            content = self.ast_args("__firstOf__", vec![content.arg(0)])?;
        }

        if content.is("vect") {
            //Check that before size optimizations as otherwise we check vect(false, true, false)
            if self.enable_optimization.get() {
                //Check for each of the 6 vector constants
                let x = num_value(&content.arg(0));
                let y = num_value(&content.arg(1));
                let z = num_value(&content.arg(2));
                if x == Some(1.0) && y == Some(0.0) && z == Some(0.0) {
                    return self.ast_to_ws(&self.ast0("Vector.LEFT")?);
                }
                if x == Some(-1.0) && y == Some(0.0) && z == Some(0.0) {
                    return self.ast_to_ws(&self.ast0("Vector.RIGHT")?);
                }
                if x == Some(0.0) && y == Some(1.0) && z == Some(0.0) {
                    return self.ast_to_ws(&self.ast0("Vector.UP")?);
                }
                if x == Some(0.0) && y == Some(-1.0) && z == Some(0.0) {
                    return self.ast_to_ws(&self.ast0("Vector.DOWN")?);
                }
                if x == Some(0.0) && y == Some(0.0) && z == Some(1.0) {
                    return self.ast_to_ws(&self.ast0("Vector.FORWARD")?);
                }
                if x == Some(0.0) && y == Some(0.0) && z == Some(-1.0) {
                    return self.ast_to_ws(&self.ast0("Vector.BACKWARD")?);
                }

                if self.optimize_for_size.get() && !(x == Some(0.0) && y == Some(0.0) && z == Some(0.0)) {
                    let vector_args = format!("{},{},{}", opt_num_to_str(x), opt_num_to_str(y), opt_num_to_str(z));
                    if let Some((first, second)) = vector_pair_mapping(&vector_args) {
                        let sum = self.ast_args("__add__", vec![self.ast0(&format!("Vector.{}", first))?, self.ast0(&format!("Vector.{}", second))?])?;
                        return self.ast_to_ws(&sum);
                    }

                    //vect(0,A,0) -> A * Vector.UP and same for other vector constants
                    //We already checked for null vector, so we can just check for zeroes
                    if y == Some(0.0) && z == Some(0.0) {
                        let product = self.ast_args("__multiply__", vec![content.arg(0), self.ast0("Vector.LEFT")?])?;
                        return self.ast_to_ws(&product);
                    }
                    if x == Some(0.0) && z == Some(0.0) {
                        let product = self.ast_args("__multiply__", vec![content.arg(1), self.ast0("Vector.UP")?])?;
                        return self.ast_to_ws(&product);
                    }
                    if x == Some(0.0) && y == Some(0.0) {
                        let product = self.ast_args("__multiply__", vec![content.arg(2), self.ast0("Vector.FORWARD")?])?;
                        return self.ast_to_ws(&product);
                    }
                }
            }
        }

        if self.enable_optimization.get() && self.optimize_for_size.get() {
            //Replace 0 by false/null, 1 by true, and null vector by null or left+right
            let content_name = content.name();
            let mut i = 0;
            while i < content.nb_args() {
                let func = g().func_kw.get(&*content_name).unwrap_or_else(|| panic!("TypeError: Cannot read properties of undefined (reading 'args'): '{}' is not in funcKw", content_name));
                let arg_info_index = if content_name == "__array__" {
                    0
                } else if content_name == "__customString__" {
                    1
                } else {
                    i
                };
                let arg_info = match func.args.as_ref().and_then(|args| args.get(arg_info_index)) {
                    Some(arg_info) => arg_info,
                    None => return Err(self.error(&format!("Could not find info about argument {} of {}", if content_name == "__array__" { 0 } else { i }, content_name), None)),
                };
                let arg = content.arg(i);
                if arg.is("__number__") {
                    let value = arg.arg(0).num_value();
                    if arg_info.can_replace_0_by_false && value == 0.0 {
                        content.set_arg(i, self.get_ast_for_false());
                    } else if arg_info.can_replace_0_by_null && value == 0.0 {
                        content.set_arg(i, self.get_ast_for_null());
                    } else if arg_info.can_replace_1_by_true && value == 1.0 {
                        content.set_arg(i, self.get_ast_for_true());
                    } else {
                        if !["createWorkshopSettingFloat", "createWorkshopSettingInt", "createWorkshopSettingBool", "createWorkshopSettingHero", "createWorkshopSettingEnum"].contains(&content_name.as_str()) {
                            let replacement_for_0 = self.replacement_for_0.borrow().clone();
                            let replacement_for_1 = self.replacement_for_1.borrow().clone();
                            if value == 0.0 && !replacement_for_0.is_empty() {
                                content.set_arg(i, self.ast0(&replacement_for_0)?);
                            } else if value == 1.0 && !replacement_for_1.is_empty() {
                                content.set_arg(i, self.ast0(&replacement_for_1)?);
                            }
                        }
                    }
                } else if arg.is("vect")
                    && arg.arg(0).is("__number__")
                    && arg.arg(0).arg(0).num_value() == 0.0
                    && arg.arg(1).is("__number__")
                    && arg.arg(1).arg(0).num_value() == 0.0
                    && arg.arg(2).is("__number__")
                    && arg.arg(2).arg(0).num_value() == 0.0
                {
                    if arg_info.can_replace_null_vector_by_null {
                        content.set_arg(i, self.get_ast_for_null());
                    } else {
                        content.set_arg(i, self.ast_args("__add__", vec![self.ast0("Vector.LEFT")?, self.ast0("Vector.RIGHT")?])?);
                    }
                } else {
                    let replacement_for_team_1 = self.replacement_for_team_1.borrow().clone();
                    if !replacement_for_team_1.is_empty() && arg.is("__team__") && arg.arg(0).is("1") {
                        content.set_arg(i, self.ast0(&replacement_for_team_1)?);
                    } else if arg.is("__customString__") && arg.arg(0).is("") {
                        let replacement_for_empty_string = self.replacement_for_empty_string.borrow().clone();
                        if arg_info.can_replace_empty_string_by_empty_array || replacement_for_empty_string == "emptyArray" {
                            content.set_arg(i, self.get_ast_for_empty_array());
                        } else if replacement_for_empty_string == "variable" {
                            content.set_arg(i, self.ast_args("__globalVar__", vec![self.ast_typed("__emptyString__", "GlobalVariable")?])?);
                        } else {
                            content.set_arg(i, self.ast_args(".charAt", vec![self.get_ast_for_empty_array(), self.get_ast_for_false()])?);
                        }
                    }
                }
                i += 1;
            }
        }

        //Do literal limit bypassing
        let content_name = content.name();
        if let Some(func) = g().func_kw.get(&*content_name) {
            if func.has_literal_limit {
                for i in 0..content.nb_args() {
                    let literal_max = match func.args.as_ref().and_then(|args| args.get(i)).and_then(|arg| arg.literal_max) {
                        Some(literal_max) => literal_max,
                        None => continue,
                    };
                    let arg = content.arg(i);
                    if literal_max > 0.0 && arg.is("__number__") && arg.arg(0).num_value() > literal_max {
                        content.set_arg(i, self.ast_args("abs", vec![arg])?);
                    }
                }
            }
        }

        //Check for subroutine event mismatching
        if content.is("startRule") || content.is("__callSubroutine__") {
            let subroutine_name = content.arg(0).name();
            let subroutine = self.subroutines.borrow().iter().find(|s| s.name == subroutine_name).cloned();
            if let Some(subroutine) = subroutine {
                let current_rule_event = self.current_rule_event.borrow().clone();
                let categories = get_rule_event_categories(&current_rule_event);
                if subroutine.has_event_player_vars && !categories.contains(&"player") {
                    self.warn("w_mismatched_subroutine_event", &format!("Calling subroutine {}, which uses event player variables, from a {} rule", subroutine_name, current_rule_event), Some(&content.file_stack()));
                } else if subroutine.has_event_damage_or_healing_vars && !categories.contains(&"damageOrHealing") {
                    self.warn("w_mismatched_subroutine_event", &format!("Calling subroutine {}, which uses event damage or healing variables, from a {} rule", subroutine_name, current_rule_event), Some(&content.file_stack()));
                } else if subroutine.has_event_damage_vars && !categories.contains(&"damage") {
                    self.warn("w_mismatched_subroutine_event", &format!("Calling subroutine {}, which uses event damage variables, from a {} rule", subroutine_name, current_rule_event), Some(&content.file_stack()));
                } else if subroutine.has_event_healing_vars && !categories.contains(&"healing") {
                    self.warn("w_mismatched_subroutine_event", &format!("Calling subroutine {}, which uses event healing variables, from a {} rule", subroutine_name, current_rule_event), Some(&content.file_stack()));
                } else if subroutine.has_wait_function && content.is("startRule") && content.arg(1).is("RESTART") {
                    self.warn(
                        "w_start_rule_crash",
                        &format!("The subroutine {} uses wait functions, which can cause crashes when repeatedly called with startRule(..., StartRuleBehavior.RESTART).", subroutine_name),
                        Some(&content.file_stack()),
                    );
                }
            }
        }

        let content_name = content.name();
        if let Some(op) = comparison_func_to_op(&content_name) {
            //Convert functions such as __equals__(1,2) to __compare__(1, ==, 2).
            let operator = self.ast_typed(op, "__Operator__")?;
            let mut args = content.args();
            let insert_index = 1.min(args.len());
            args.insert(insert_index, operator);
            content.set_args(args);
            content.set_name("__compare__");
        } else if content_name == "__assignTo__" || content_name == "__modifyVar__" {
            if content_name == "__modifyVar__" && self.enable_optimization.get() && self.optimize_for_size.get() && content.arg(2).is("__number__") {
                //Manually do the 0/1->false/true/null replacements.
                let operation = content.arg(1).name();
                let value = content.arg(2).arg(0).num_value();
                if ["__add__", "__subtract__", "__modulo__", "__max__", "__min__", "__removeFromArrayByIndex__"].contains(&operation.as_str()) {
                    if value == 0.0 {
                        content.set_arg(2, self.get_ast_for_false());
                    } else if value == 1.0 {
                        content.set_arg(2, self.get_ast_for_true());
                    }
                } else if ["__appendToArray__", "__removeFromArrayByValue__"].contains(&operation.as_str()) {
                    if value == 0.0 {
                        content.set_arg(2, self.get_ast_for_null());
                    }
                }
            }
            //Workaround for the japanese language bug where "add" and "append" are the same for the modify variable actions.
            if content_name == "__modifyVar__" && content.arg(1).is("__add__") && self.current_language() == "ja-JP" {
                let tmp_enable_optimization = self.enable_optimization.get();
                self.enable_optimization.set(false);
                result += &self.ast_to_ws(&content.arg(0))?;
                result += " += ";
                self.enable_optimization.set(tmp_enable_optimization);
                result += &self.ast_to_ws(&content.arg(2))?;
                // nbElements += 1 - 3;
                add_elements(self, -2);
                return Ok(result);
            }

            let mut new_name = (if content_name == "__assignTo__" { "__set" } else { "__modify" }).to_string();
            let target = content.arg(0);
            if target.is("__globalVar__") {
                //A = 3 -> __setGlobalVariable__(A, 3)
                new_name += "GlobalVariable__";
                content.set_args(args_with_rest(vec![target.arg(0)], &content));
            } else if target.is("__playerVar__") {
                //eventPlayer.A = 3 -> __setPlayerVariable__(eventPlayer, A, 3)
                new_name += "PlayerVariable__";
                content.set_args(args_with_rest(vec![target.arg(0), target.arg(1)], &content));
            } else if target.is("__valueInArray__") {
                let array = target.arg(0);
                if array.is("__globalVar__") {
                    //A[0] = 3 -> __setGlobalVariableAtIndex__(A, 0, 3)
                    new_name += "GlobalVariableAtIndex__";
                    content.set_args(args_with_rest(vec![array.arg(0), target.arg(1)], &content));

                    if self.enable_optimization.get() && self.optimize_for_size.get() {
                        //We must manually do the 0/1 -> false/true replacement, as the "value in array" isn't actually parsed.
                        let index = content.arg(1);
                        if index.is("__number__") && index.arg(0).num_value() == 0.0 {
                            content.set_arg(1, self.get_ast_for_false());
                        } else if index.is("__number__") && index.arg(0).num_value() == 1.0 {
                            content.set_arg(1, self.get_ast_for_true());
                        }
                    }
                } else if array.is("__playerVar__") {
                    //eventPlayer.A[0] = 3 -> __setPlayerVariableAtIndex__(eventPlayer, A, 0, 3)
                    new_name += "PlayerVariableAtIndex__";
                    content.set_args(args_with_rest(vec![array.arg(0), array.arg(1), target.arg(1)], &content));

                    if self.enable_optimization.get() && self.optimize_for_size.get() {
                        let index = content.arg(2);
                        if index.is("__number__") && index.arg(0).num_value() == 0.0 {
                            content.set_arg(2, self.get_ast_for_false());
                        } else if index.is("__number__") && index.arg(0).num_value() == 1.0 {
                            content.set_arg(2, self.get_ast_for_true());
                        }
                    }
                } else {
                    return Err(self.error(&format!("Cannot modify or assign to {}", function_name_to_string(&array)), Some(&array.file_stack())));
                }
            } else {
                return Err(self.error(&format!("Cannot modify or assign to {}", function_name_to_string(&target)), Some(&target.file_stack())));
            }
            content.set_name(new_name);
        } else if content_name == "__array__" {
            let is_parent_workshop_setting_enum = content.parent().map(|p| p.is("createWorkshopSettingEnum")).unwrap_or(false);
            if content.nb_args() == 0 {
                add_elements(self, 1);
                return self.tows("__emptyArray__", &g().value_kw, None);
            } else if self.optimize_for_size.get() && self.optimize_for_size_aggressive.get() && !is_parent_workshop_setting_enum {
                let args = content.args();
                if args.iter().all(|x| x.is("__customString__") && x.nb_args() == 1) {
                    //An array of string literals without args can be optimized to one string with string split
                    //["a", "b"] -> "a|b".split("|")
                    let mut separator = "\u{EC51}".to_string();
                    let mut separator_ast = self.get_ast_for_custom_string(&separator, Vec::new())?;
                    let mut str = args.iter().map(|x| x.arg(0).name()).collect::<Vec<_>>().join(&separator);
                    //"(1.00, 0.00, 0.00)".length - "\uEC51".length = 18 - 1
                    if !str.contains('0') {
                        separator = "0".to_string();
                        separator_ast = self.ast_args("__firstOf__", vec![self.get_ast_for_null()])?;
                    } else if !str.contains("(1.00, 0.00, 0.00)") && (get_utf8_length(&str) % (STR_MAX_LENGTH - "{0}".len())) + args.len() * ("(1.00, 0.00, 0.00)".len() - 1) <= STR_MAX_LENGTH {
                        separator = "(1.00, 0.00, 0.00)".to_string();
                        separator_ast = self.ast_args("__firstOf__", vec![self.ast0("Vector.LEFT")?])?;
                    }
                    str = str.replace('\u{EC51}', &separator);
                    let split = self.ast_args(".split", vec![self.get_ast_for_custom_string(&str, Vec::new())?, separator_ast])?;
                    return self.ast_to_ws(&split);

                //Check if all elements of the array are equal
                } else if !ast_is_in_lambda_function(&content) && args.len() >= 3 && args.iter().all(|x| are_asts_always_equal(x, &args[0])) {
                    let estimated_element_count = 1 + if args[0].is("__customString__") { 4 } else { args[0].nb_args() };
                    //Optimization is worth it if the array length is at least: 11 for 1 element, 5 for 2 elements, 4 for 3 elements, 3 for 4-7 elements, 2 for 8+ elements. Since vectors are 4-7 elements with literal numbers, we can assume a min length of 3, as we aren't calculating the exact length anyway.
                    if estimated_element_count == 1 && args.len() >= 11 || estimated_element_count == 2 && args.len() >= 5 || estimated_element_count == 3 && args.len() >= 4 || estimated_element_count >= 4 {
                        let split = self.ast_args(".split", vec![self.get_ast_for_custom_string(&"0".repeat(args.len() - 1), Vec::new())?, self.ast_args("__firstOf__", vec![self.get_ast_for_null()])?])?;
                        let mapped_array = self.ast_args("__mappedArray__", vec![split, args[0].clone()])?;
                        return self.ast_to_ws(&mapped_array);
                    }
                }
            }
        } else if content_name == "chaseAtRate" || content_name == "chaseOverTime" {
            let mut new_name = (if content_name == "chaseAtRate" { "AtRate__" } else { "OverTime__" }).to_string();

            let variable = content.arg(0);
            if variable.is("__globalVar__") {
                new_name = format!("GlobalVariable{}", new_name);
                content.set_args(args_with_rest(vec![variable.arg(0)], &content));
            } else if variable.is("__playerVar__") {
                new_name = format!("PlayerVariable{}", new_name);
                content.set_args(args_with_rest(vec![variable.arg(0), variable.arg(1)], &content));
            } else {
                return Err(self.error(&format!("Expected a variable for 1st argument of {}, but got {}", function_name_to_string(&content), function_name_to_string(&variable)), Some(&variable.file_stack())));
            }
            new_name = format!("__chase{}", new_name);
            content.set_name(new_name);
        } else if content_name == "__customString__" || content_name == "__localizedString__" {
            if content_name == "__customString__" {
                if let Some(mut string_tokens) = content.string_tokens() {
                    //This string wasn't split yet
                    let format_args: Vec<Ast> = content.args().into_iter().skip(1).collect();
                    let split_string = self.split_custom_string(&mut string_tokens, &format_args);
                    //The TS code modifies the token objects of content.stringTokens in place
                    content.set_string_tokens(Some(string_tokens));
                    content = split_string?;
                }
            }

            if content.nb_args() != 4 {
                //console.log(content);
                eprintln!("{:?}", content);
                return Err(self.error(&format!("Expected 4 arguments for {}, but got {}, please report to Zezombye", function_name_to_string(&content), content.nb_args()), None));
            }

            //Remove the additional nulls to get cleaner output
            for i in (1..=3).rev() {
                if content.arg(i).is("null") {
                    add_elements(self, 1);
                    let mut args = content.args();
                    args.pop();
                    content.set_args(args);
                } else {
                    break;
                }
            }
        } else if let Some(function_name) = raycast_member_to_function(&content_name) {
            if !content.arg(0).is("raycast") {
                return Err(self.error(&format!("Cannot use {} with {}", function_name_to_string(&content), function_name_to_string(&content.arg(0))), None));
            }
            let raycast_args = content.arg(0).args();
            content.set_args(raycast_args);
            content.set_name(function_name);
        } else if content_name == "__for__" {
            //var newName = "" (assigned in every branch that does not throw)
            let mut new_name: String;
            let variable = content.arg(0);
            if variable.is("__globalVar__") {
                new_name = "GlobalVariable".to_string();
                content.set_args(args_with_rest(vec![variable.arg(0)], &content));
            } else if variable.is("__playerVar__") {
                new_name = "PlayerVariable".to_string();
                content.set_args(args_with_rest(vec![variable.arg(0), variable.arg(1)], &content));
            } else {
                return Err(self.error(&format!("Expected a variable for 1st argument of {}, but got {}", function_name_to_string(&content), function_name_to_string(&variable)), Some(&variable.file_stack())));
            }
            new_name = format!("__for{}__", new_name);
            content.set_name(new_name);
        } else if content_name == "__globalVar__" {
            add_elements(self, 1);
            content.set_arg_index(0);
            let global = self.tows("__global__", &g().value_kw, None)?;
            return Ok(format!("{}.{}", global, self.ast_to_ws(&content.arg(0))?));
        } else if content_name == "__number__" {
            add_elements(self, 2);
            return Ok(trim_nb(&content.arg(0).name()));
        } else if content_name == "__playerVar__" {
            add_elements(self, 1);
            content.set_arg_index(0);
            let result = format!("({}).", self.ast_to_ws(&content.arg(0))?);
            content.set_arg_index(1);
            return Ok(result + &self.ast_to_ws(&content.arg(1))?);
        } else if content_name == "ceil" {
            content.set_name("__round__");
            content.set_args(vec![content.arg(0), self.ast_typed("__roundUp__", "__Rounding__")?]);
        } else if content_name == "floor" {
            content.set_name("__round__");
            content.set_args(vec![content.arg(0), self.ast_typed("__roundDown__", "__Rounding__")?]);
        } else if content_name == "pass" {
            content.set_name("return");
            content.m().is_disabled = true;
        } else if content_name == "round" {
            content.set_name("__round__");
            content.set_args(vec![content.arg(0), self.ast_typed("__roundToNearest__", "__Rounding__")?]);
        } else if content_name == ".replace" {
            //For translations, we use that as a workaround for .format(), except not all values can be used in .replace().
            //If they cannot be used, wrap them with updateEveryFrame(), as evalOnce() adds another element (and can cause side effects), and firstOf() returns 0 for some objects such as numbers
            if !FUNCTIONS_USABLE_IN_REPLACE.contains(&content.arg(2).name().as_str()) {
                content.set_arg(2, self.ast_args("updateEveryFrame", vec![content.arg(2)])?);
            }
        } else if content_name == "RULE_START" {
            //If we encounter that keyword here, it means it hasn't been converted to "loop if condition is true" or similar.
            return Err(self.error(&format!("Cannot use '{}' in that context", content_name), None));
        } else if content_name == "ruleCondition" {
            //If we encounter that keyword here, it means it hasn't been converted to "loop if condition is true" or similar.
            //Convert it to the rule conditions joined with "and".
            let current_rule_conditions = self.current_rule_conditions.borrow().clone();
            if current_rule_conditions.is_empty() {
                content.set_name("true");
            } else {
                result += "(";
                for (i, condition) in current_rule_conditions.iter().enumerate() {
                    if i > 0 {
                        result += " && ";
                    }
                    result += &format!("({})", self.ast_to_ws(condition)?);
                }
                result += ")";
                add_elements(self, current_rule_conditions.len() as i64 - 1);
                return Ok(result);
            }
        } else if content_name == "stopChasing" {
            //var newName = "" (assigned in every branch that does not throw)
            let mut new_name: String;
            let variable = content.arg(0);
            if variable.is("__globalVar__") {
                new_name = "GlobalVariable".to_string();
                content.set_args(args_with_rest(vec![variable.arg(0)], &content));
            } else if variable.is("__playerVar__") {
                new_name = "PlayerVariable".to_string();
                content.set_args(args_with_rest(vec![variable.arg(0), variable.arg(1)], &content));
            } else {
                return Err(self.error(&format!("Expected a variable for 1st argument of {}, but got {}", function_name_to_string(&content), function_name_to_string(&variable)), Some(&variable.file_stack())));
            }
            new_name = format!("__stopChasing{}__", new_name);
            content.set_name(new_name);
        } else if content_name == "__team__" {
            add_elements(self, 1);
            return self.ast_to_ws(&content.arg(0));
        }

        //if (content.type === undefined) this.error("Type of '" + content.name + "' is undefined"): the type is always defined in the Rust port.

        let content_type = content.type_();
        let content_name = content.name();
        if content_type.is("void") {
            result += &self.tows(&content_name, &g().action_kw, None)?;
        } else if self.is_object_or_array_type(&content_type)? {
            result += &self.tows(&content_name, &g().value_kw, None)?;
        } else if let Some(type_name) = content_type.as_name().filter(|t| g().constant_values.has(t)) {
            if type_name == "HeroLiteral" {
                self.nb_heroes_in_value.set(self.nb_heroes_in_value.get() + 1);
            }
            if !g().constant_values[type_name].has(&content_name) {
                if ["HeroLiteral", "MapLiteral", "GamemodeLiteral"].contains(&type_name) {
                    //Allow unknown heroes/maps/gamemodes to not have to update instantly with every new ow patch
                    result += &content_name.to_lowercase().replace('_', " ");
                } else {
                    return Err(self.error(&format!("Unknown {} '{}'", type_name.replacen("Literal", "", 1).to_lowercase(), content_name), None));
                }
            } else {
                result += &self.tows(&content_name, &g().constant_values[type_name], None)?;
            }
        } else {
            return Err(self.error(&format!("Unknown type '{}' of '{}'", content_type.js_to_string(), content_name), None));
        }

        if content.nb_args() > 0 {
            result += "(";
            let mut i = 0;
            while i < content.nb_args() {
                if content.type_is("void") {
                    self.nb_heroes_in_value.set(0);
                }
                if i > 0 {
                    result += ", ";
                }
                let arg = content.arg(i);
                if arg.type_is("void") {
                    return Err(self.error(&format!("Expected a value, but got {} which is an action", function_name_to_string(&arg)), Some(&arg.file_stack())));
                }
                content.set_arg_index(i as i64);
                result += &self.ast_to_ws(&arg)?;
                if content.type_is("void") {
                    add_elements(self, half_nb_heroes_in_value(self));
                }
                i += 1;
            }
            result += ")";
        }

        let is_disabled = content.b().is_disabled;
        if is_disabled {
            result = format!("{} {}", self.tows("__disabled__", &g().rule_kw, None)?, result);
        }

        add_elements(self, 1);

        //Apply workaround for booleans not accepting all functions such as Vector.UP
        //"First Of" keeps the truthiness of all functions (even those which return an array, as it takes the first element anyway)
        let content_name = content.name();
        if content.expected_type().map(|t| t.is("bool")).unwrap_or(false) {
            let func = g().func_kw.get(&*content_name).unwrap_or_else(|| panic!("TypeError: Cannot read properties of undefined (reading 'canBePutInBoolean'): '{}' is not in funcKw", content_name));
            //canBePutInBoolean === false (undefined does not count)
            if func.raw.get("canBePutInBoolean") == Some(&Json::Bool(false)) {
                result = format!("{}({})", self.tows("__firstOf__", &g().value_func_kw, None)?, result);
                add_elements(self, 1);
            }
        }

        //Actions remove elements for top-level values
        if content.type_is("void") {
            add_elements(self, -(content.nb_args() as i64));
        } else if ["__array__", "evalOnce"].contains(&content_name.as_str()) {
            //Those functions take one more element than they're supposed to for some reason
            add_elements(self, 1);
        } else if ["createWorkshopSettingInt", "createWorkshopSettingFloat"].contains(&content_name.as_str()) {
            // nbElements += 1 - 4; //remove elements because of number literals
            add_elements(self, -3);
        } else if ["createWorkshopSettingBool", "createWorkshopSettingHero"].contains(&content_name.as_str()) {
            // For your consideration, the original code is:
            // nbElements++;
            // nbElements -= 1; //remove elements because of number literals
        } else if ["createWorkshopSettingEnum"].contains(&content_name.as_str()) {
            // For your consideration, the original code is:
            // nbElements++;
            // nbElements -= 2; //remove elements because of number literals
            add_elements(self, -2);
        }

        Ok(result)
    }

    //Splits a custom string according to the 128 char limit and 3 args limit.
    //This should be in utils/strings.ts but if I put it there it messes up the import order.
    /// The TS code modifies the text of the tokens in place (they are the token objects of the string AST), hence `&mut`.
    pub fn split_custom_string(&self, tokens: &mut [StringToken], args: &[Ast]) -> OpyResult<Ast> {
        let mut result = String::new();
        let mut result_args: Vec<Ast> = Vec::new();
        let mut arg_index: usize = 0;
        let mut string_length: usize = 0;

        if tokens.iter().any(|token| token.type_ != StringTokenType::Text && token.type_ != StringTokenType::Arg) {
            //Tag/holygrail tokens should be converted in the __customString__ function
            return Err(self.error("Custom string parser received a token that is not a text or arg token, please report to Zezombye", None));
        }
        if tokens.iter().any(|token| token.type_ == StringTokenType::Arg && token.arg_index.is_some()) {
            //All arg tokens should be unnumbered in the __customString__ function
            return Err(self.error("Custom string parser received an arg token with an argIndex, please report to Zezombye", None));
        }
        let nb_arg_tokens = tokens.iter().filter(|t| t.type_ == StringTokenType::Arg).count();
        if nb_arg_tokens != args.len() {
            //The number of arg tokens and args should always be equal, as they are duplicated in the __customString__ function
            eprintln!("{:?}", tokens);
            eprintln!("{:?}", args);
            return Err(self.error(&format!("Custom string parser received {} arg tokens but {} args, please report to Zezombye", nb_arg_tokens, args.len()), None));
        }

        //console.log("Parsing string tokens: ", structuredClone(tokens));
        //console.log("Args: ", args);

        //Compilation optimization: check if the string is "simple" (aka one token that doesn't need to be split)
        if tokens.len() == 1 && tokens[0].type_ == StringTokenType::Text && get_utf8_length(&tokens[0].text) <= STR_MAX_LENGTH {
            let literal = self.ast_typed(&tokens[0].text, "CustomStringLiteral")?;
            return self.ast_args("__customString__", vec![literal, self.get_ast_for_null(), self.get_ast_for_null(), self.get_ast_for_null()]);
        }

        let nb_tokens = tokens.len();
        for i in 0..nb_tokens {
            let mut should_split_string = false;
            //console.log("Token: ", token);

            //Check text tokens

            //Check if the string would overflow if we add the token (adding a buffer for a potential "{0}" if there are more tokens remaining).
            //If the string would overflow, then add to the result the text of the token up to the overflow point, and remove that from the token text.
            if tokens[i].type_ == StringTokenType::Text && string_length + get_utf8_length(&tokens[i].text) > STR_MAX_LENGTH - (if i == nb_tokens - 1 { 0 } else { "{0}".len() }) {
                should_split_string = true;
                let token_text: Vec<char> = tokens[i].text.chars().collect();
                //console.log(tokenText);
                let mut token_slice_length = 0;
                let mut slice_index = 0;
                let mut j = 0;
                while string_length + token_slice_length < STR_MAX_LENGTH - "{0}".len() {
                    //tokenText[j] + "" ("undefined" past the end of the array)
                    let char_str = match token_text.get(j) {
                        Some(c) => c.to_string(),
                        None => "undefined".to_string(),
                    };
                    token_slice_length += get_utf8_length(&char_str);
                    slice_index += 1;
                    j += 1;
                }
                let slice_index = slice_index.min(token_text.len());
                result += &token_text[..slice_index].iter().collect::<String>();
                tokens[i].text = token_text[slice_index..].iter().collect();
            }

            //Check arg tokens

            //Check if the string would overflow if there are tokens remaining and adding the arg + an additional arg would make the string overflow.
            //For maximum optimization, check if there is only 1 string token remaining and its length wouldn't make the string overflow.
            if tokens[i].type_ == StringTokenType::Arg
                && i < nb_tokens - 1
                && string_length + "{0}{0}".len() > STR_MAX_LENGTH
                && !(i == nb_tokens - 2 && tokens[nb_tokens - 1].type_ == StringTokenType::Text && string_length + "{0}".len() + get_utf8_length(&tokens[nb_tokens - 1].text) <= STR_MAX_LENGTH)
            {
                should_split_string = true;
            }

            //Check if the string would overflow if we add the arg + an additional arg (if there are more tokens remaining).
            //Also check if the current arg is already in the resultArgs, in which case it will be reused and not go beyond the arg limit.
            if tokens[i].type_ == StringTokenType::Arg && result_args.len() >= STR_MAX_ARGS - 1 && !result_args.iter().any(|x| are_asts_always_equal(x, &args[arg_index])) {
                //resultArgs.length === 2. We've got {0} {1} already, and the current token would be {2} if not string splitting.

                let mut remaining_unique_args: Vec<Ast> = Vec::new();
                for j in arg_index..args.len() {
                    if result_args.iter().all(|x| !are_asts_always_equal(x, &args[j])) && remaining_unique_args.iter().all(|x| !are_asts_always_equal(x, &args[j])) {
                        remaining_unique_args.push(args[j].clone());
                        if remaining_unique_args.len() >= 2 {
                            //More than one unique arg is incoming, so we have to split
                            should_split_string = true;
                            break;
                        }
                    }
                }
                if !should_split_string {
                    //Check if the string would overflow if we add all remaining tokens (in which case it would need an additional format arg, so split now)
                    let mut remaining_string_length = 0;
                    for token2 in tokens[i..].iter() {
                        if token2.type_ == StringTokenType::Arg {
                            remaining_string_length += "{0}".len();
                        } else {
                            remaining_string_length += get_utf8_length(&token2.text);
                        }
                    }
                    if string_length + remaining_string_length > STR_MAX_LENGTH {
                        should_split_string = true;
                    }
                }
            }

            if should_split_string {
                result += &format!("{{{}}}", result_args.len());
                if result_args.len() > STR_MAX_ARGS - 1 {
                    return Err(self.error(&format!("Custom string parser returned '{{{}}}' when deciding to split the string, please report to Zezombye", result_args.len()), None));
                }
                let split_string = self.split_custom_string(&mut tokens[i..], &args[arg_index..])?;
                result_args.push(split_string);
                break;
            }

            if tokens[i].type_ == StringTokenType::Text {
                result += &tokens[i].text;
                string_length += get_utf8_length(&tokens[i].text);
            } else {
                let arg_to_add = args[arg_index].clone();
                let mut is_arg_reused = false;
                for j in 0..result_args.len() {
                    if are_asts_always_equal(&result_args[j], &arg_to_add) {
                        //We already have that arg, so just reuse it
                        result += &format!("{{{}}}", j);
                        if j > STR_MAX_ARGS - 1 {
                            return Err(self.error(&format!("Custom string parser returned '{{{}}}' when reusing an argument, please report to Zezombye", j), None));
                        }
                        is_arg_reused = true;
                        break;
                    }
                }
                if !is_arg_reused {
                    result += &format!("{{{}}}", result_args.len());
                    if result_args.len() > STR_MAX_ARGS - 1 {
                        return Err(self.error(&format!("Custom string parser returned '{{{}}}' when adding an argument, please report to Zezombye", result_args.len()), None));
                    }
                    result_args.push(arg_to_add);
                }
                string_length += "{0}".len();
                arg_index += 1;
            }
        }

        while result_args.len() < STR_MAX_ARGS {
            result_args.push(self.get_ast_for_null());
        }

        if result_args.len() != STR_MAX_ARGS {
            return Err(self.error(&format!("Custom string parser broke (string args length is {}), please report to Zezombye", result_args.len()), None));
        }

        if get_utf8_length(&result) > STR_MAX_LENGTH {
            return Err(self.error(&format!("Custom string parser broke (string char length is {}), please report to Zezombye", get_utf8_length(&result)), None));
        }

        let mut string_args = vec![self.ast_typed(&result, "CustomStringLiteral")?];
        string_args.extend(result_args);
        self.ast_args("__customString__", string_args)
    }

    /// Extracts the file name and relative file path (including file name) from a rule's fileStack.
    /// Returns `(fileName, filePath)`.
    pub fn get_rule_file_path(&self, file_stack_for_rule: &FileStack) -> (String, String) {
        let mut file_name = String::new();
        let mut file_path = String::new();
        for member in file_stack_for_rule.iter().rev() {
            if let Some(path) = member.path.as_ref().filter(|p| !p.is_empty()) {
                let full_path = path.replace('\\', "/");
                file_name = full_path[full_path.rfind('/').map(|i| i + 1).unwrap_or(0)..].to_string();
                let root_path = self.root_path.borrow().clone();
                file_path = if full_path.starts_with(&root_path) { full_path[root_path.len()..].to_string() } else { full_path.clone() };
                break;
            }
        }
        //Resolve path /../
        let mut resolved_path_parts: Vec<&str> = Vec::new();
        for part in file_path.split('/') {
            if part == ".." {
                resolved_path_parts.pop();
            } else if part != "." {
                resolved_path_parts.push(part);
            }
        }
        let file_path = resolved_path_parts.join("/");
        (file_name, file_path)
    }

    pub fn apply_rule_prefix_template(&self, rule: &Ast) -> OpyResult<String> {
        let (rule_name, is_delimiter) = {
            let rule_attributes = rule.rule_attributes();
            (js_str(&rule_attributes.name), rule_attributes.is_delimiter())
        };
        let prefix = self.current_rule_prefix.borrow().clone();
        let rule_prefix_template = self.rule_prefix_template.borrow().clone();
        if prefix.is_empty() && rule_prefix_template.is_empty() {
            return Ok(rule_name);
        }

        let (file_name, file_path) = self.get_rule_file_path(&rule.file_stack());
        let file_name = remove_opy_extension(&file_name);
        let file_path = remove_opy_extension(&file_path);

        let template = if rule_prefix_template.is_empty() { "f\"[{$prefix}] {$rule}\" if $prefix and $rule and not $isDelimiter else $rule".to_string() } else { rule_prefix_template };

        let arg_names: [&str; 14] = ["$rule", "$prefix", "$file", "$path", "$isDelimiter", "$prefixTitle", "$prefixUpper", "$prefixLower", "$fileTitle", "$fileUpper", "$fileLower", "$pathTitle", "$pathUpper", "$pathLower"];

        let arg_asts: Vec<Ast> = vec![
            self.get_ast_for_custom_string(&rule_name, Vec::new())?,
            self.get_ast_for_custom_string(&prefix, Vec::new())?,
            self.get_ast_for_custom_string(&file_name, Vec::new())?,
            self.get_ast_for_custom_string(&file_path, Vec::new())?,
            self.get_ast_for_bool(is_delimiter),
            self.get_ast_for_custom_string(&to_title_case(&prefix), Vec::new())?,
            self.get_ast_for_custom_string(&prefix.to_uppercase(), Vec::new())?,
            self.get_ast_for_custom_string(&prefix.to_lowercase(), Vec::new())?,
            self.get_ast_for_custom_string(&to_title_case(&file_name), Vec::new())?,
            self.get_ast_for_custom_string(&file_name.to_uppercase(), Vec::new())?,
            self.get_ast_for_custom_string(&file_name.to_lowercase(), Vec::new())?,
            self.get_ast_for_custom_string(&to_title_case(&file_path), Vec::new())?,
            self.get_ast_for_custom_string(&file_path.to_uppercase(), Vec::new())?,
            self.get_ast_for_custom_string(&file_path.to_lowercase(), Vec::new())?,
        ];

        let old_file_stack = self.get_file_stack_copy();
        let mut file_stack = self.file_stack();
        file_stack.extend(self.rule_prefix_template_filestack.borrow().iter().cloned());
        self.set_file_stack(file_stack);
        //The template is user content, so it is only parsed once per compilation
        let result_ast = self.parse_opy_macro(&template, &arg_names, &arg_asts, MacroCacheScope::Compilation)?;
        //The parent is a weak reference in the Rust port, so keep the parent node alive while parsing.
        let rule_prefix_parent = self.ast0("__rulePrefix__")?;
        result_ast.set_parent(Some(&rule_prefix_parent));
        let result_ast = self.parse_ast(&result_ast)?;
        self.set_file_stack(old_file_stack);
        drop(rule_prefix_parent);
        if !result_ast.is("__customString__") || result_ast.nb_args() > 1 {
            return Err(self.error("Could not resolve rule prefix template to a plain string", None));
        }
        Ok(result_ast.arg(0).name().to_string())
    }
}
