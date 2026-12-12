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

//! Port of src/utils/varNames.ts.

use crate::global_vars::{DEFAULT_VAR_NAMES, RESERVED_MEMBER_NAMES};
use crate::prelude::*;

impl OverPyCompiler {
    /// Translates a subroutine name from Overwatch to its OverPy version
    pub fn translate_subroutine_to_py(&self, content: &str, file_stack: &FileStack) -> OpyResult<String> {
        let content = js::trim(content).to_string();
        let content = self.translate_name_to_avoid_keywords(&content, "subroutine")?;

        if self.subroutines.borrow().iter().any(|x| x.name == content) {
            return Ok(content);
        }
        if let Some(index) = g().default_subroutine_names.iter().position(|x| *x == content) {
            //Add the subroutine as it doesn't already exist (else it would've been caught by the first if)
            self.add_subroutine(&content, Some(index as i64), file_stack, false)?;
            return Ok(content);
        }
        if self.declare_unknown_names.get() {
            self.add_subroutine(&content, Some(-1), file_stack, false)?;
            return Ok(content);
        }
        Err(self.error(&format!("Unknown subroutine '{}'", content), None))
    }

    pub fn translate_subroutine_to_ws(&self, content: &str, file_stack: &FileStack) -> OpyResult<String> {
        if self.subroutine_names.borrow().contains(content) {
            return Ok(content.to_string());
        }

        if g().default_subroutine_names_set.contains(content) {
            //Add the subroutine as it doesn't already exist (else it would've been caught by the for)
            //However, only do this if it is a default subroutine name
            let index = g().default_subroutine_names.iter().position(|x| x == content).expect("default subroutine name") as i64;
            self.add_subroutine(content, Some(index), file_stack, false)?;
            return Ok(content.to_string());
        }
        Err(self.error(&format!("Undeclared subroutine '{}'", content), None))
    }

    /// `addSubroutine(content, index, fileStack, isFromDefStatement = false)`. `index` None (null) = the number of declared subroutines.
    pub fn add_subroutine(&self, content: &str, index: Option<i64>, file_stack: &FileStack, is_from_def_statement: bool) -> OpyResult<()> {
        if g().reserved_subroutine_names.iter().any(|x| x == content) {
            return Err(self.error(&format!("Subroutine name '{}' is a built-in function or keyword", content), None));
        }
        if !self.is_decompiler {
            self.check_var_name_for_bad_words(content);
        }
        let index = match index {
            Some(index) => index,
            None => self.subroutines.borrow().len() as i64,
        };
        self.subroutines.borrow_mut().push(Subroutine {
            name: content.to_string(),
            index,
            file_stack: file_stack.clone(),
            is_from_def_statement,
            has_event_player_vars: false,
            has_event_damage_vars: false,
            has_event_healing_vars: false,
            has_event_damage_or_healing_vars: false,
            has_wait_function: false,
            calls_subroutines: Vec::new(),
        });
        self.subroutine_names.borrow_mut().insert(content.to_string());
        Ok(())
    }

    /// Transform an input name to a valid name which does not collide with other keywords.
    pub fn translate_name_to_avoid_keywords(&self, initial_name: &str, name_type: &str) -> OpyResult<String> {
        let mut initial_name = initial_name.to_string();
        //modify the name
        if initial_name.ends_with('_')
            || (name_type == "globalvar" && g().reserved_names.iter().any(|x| *x == initial_name))
            || (name_type == "playervar" && RESERVED_MEMBER_NAMES.contains(&initial_name.as_str()))
            || (name_type == "subroutine" && g().reserved_subroutine_names.iter().any(|x| *x == initial_name))
        {
            initial_name += "_";
        }
        // !/[A-Za-z_]\w*/.test(initialName): the regex is not anchored, so this only checks that the name contains a letter or an underscore.
        if !initial_name.chars().any(|c| c.is_ascii_alphabetic() || c == '_') {
            return Err(self.error(&format!("Unauthorized name for {}: '{}'", name_type, initial_name), None));
        }
        Ok(initial_name)
    }

    pub fn translate_var_to_py(&self, content: &str, is_global_variable: bool, file_stack: &FileStack) -> OpyResult<String> {
        let content = js::trim(content).to_string();
        let content = self.translate_name_to_avoid_keywords(&content, if is_global_variable { "globalvar" } else { "playervar" })?;

        let already_declared = {
            let var_array = if is_global_variable { self.global_variables.borrow() } else { self.player_variables.borrow() };
            var_array.iter().any(|x| x.name == content)
        };
        if already_declared {
            Ok(content)
        } else if let Some(index) = DEFAULT_VAR_NAMES.iter().position(|x| *x == content) {
            //Add the variable as it doesn't already exist (else it would've been caught by the first if)
            self.add_variable(&content, is_global_variable, index as i64, file_stack, None)?;
            Ok(content)
        } else if self.declare_unknown_names.get() {
            self.add_variable(&content, is_global_variable, -1, file_stack, None)?;
            Ok(content)
        } else {
            Err(self.error(&format!("Unknown variable '{}'", content), None))
        }
    }

    pub fn translate_var_to_ws(&self, content: &str, is_global_variable: bool, file_stack: &FileStack) -> OpyResult<String> {
        let already_declared = if is_global_variable { self.global_variable_names.borrow().contains(content) } else { self.player_variable_names.borrow().contains(content) };
        if already_declared {
            return Ok(content.to_string());
        }
        if g().default_var_names_set.contains(content) {
            //Add the variable as it doesn't already exist (else it would've been caught by the for)
            //However, only do this if it is a default variable name
            let index = DEFAULT_VAR_NAMES.iter().position(|x| *x == content).expect("default variable name") as i64;
            self.add_variable(content, is_global_variable, index, file_stack, None)?;
            return Ok(content.to_string());
        }
        Err(self.error(&format!("Undeclared {} variable '{}'", if is_global_variable { "global" } else { "player" }, content), None))
    }

    /// Adds a variable to the global/player variable arrays.
    /// `addVariable(content, isGlobalVariable, index, fileStack, initValue = null)`
    pub fn add_variable(&self, content: &str, is_global_variable: bool, index: i64, file_stack: &FileStack, init_value: Option<&[Token]>) -> OpyResult<()> {
        if (is_global_variable && g().reserved_names.iter().any(|x| x == content)) || (!is_global_variable && RESERVED_MEMBER_NAMES.contains(&content)) {
            return Err(self.error(&format!("Variable name '{}' is a reserved word", content), None));
        }
        if !self.is_decompiler {
            let macro_key = format!("{}{}", if is_global_variable { "" } else { "." }, content);
            if self.ast_constants.borrow().contains_key(&macro_key) {
                return Err(self.error(&format!("Variable name '{}' is already declared as a macro", content), None));
            }
            self.check_var_name_for_bad_words(content);
        }
        let mut init_value = init_value;
        if let Some(tokens) = init_value {
            if tokens.len() == 1 && (tokens[0].text == "null" || tokens[0].text == "0") {
                // Variables are initialized to null/0 by default
                init_value = None;
            }
        }
        let variable = Variable {
            name: content.to_string(),
            index,
            file_stack: file_stack.clone(),
            is_chased: false,
            is_used_in_for_loop: false,
            is_used_in_rule_condition: false,
        };
        if is_global_variable {
            self.global_variables.borrow_mut().push(variable);
            self.global_variable_names.borrow_mut().insert(content.to_string());
            if !self.is_decompiler {
                if let Some(tokens) = init_value {
                    let var_ast = self.ast("__globalVar__", vec![self.ast(content, Vec::new(), Vec::new(), Some(Type::name("GlobalVariable")))?], Vec::new(), None)?;
                    let value_ast = self.parse(tokens, None)?;
                    let directive = self.ast("__assignTo__", vec![var_ast, value_ast], Vec::new(), None)?;
                    self.global_init_directives.borrow_mut().push(directive);
                }
            }
        } else {
            self.player_variables.borrow_mut().push(variable);
            self.player_variable_names.borrow_mut().insert(content.to_string());
            if !self.is_decompiler {
                if let Some(tokens) = init_value {
                    let var_ast = self.ast("__playerVar__", vec![self.ast0("eventPlayer")?, self.ast(content, Vec::new(), Vec::new(), Some(Type::name("PlayerVariable")))?], Vec::new(), None)?;
                    let value_ast = self.parse(tokens, None)?;
                    let directive = self.ast("__assignTo__", vec![var_ast, value_ast], Vec::new(), None)?;
                    self.player_init_directives.borrow_mut().push(directive);
                }
            }
        }
        Ok(())
    }

    /// Checks if the given name is a variable name
    pub fn is_var_name(&self, name_to_check: &str, check_for_global_var: bool) -> bool {
        g().default_var_names_set.contains(name_to_check) || (if check_for_global_var { self.global_variable_names.borrow().contains(name_to_check) } else { self.player_variable_names.borrow().contains(name_to_check) })
    }

    /// Checks if the given name is a subroutine name
    pub fn is_subroutine_name(&self, name_to_check: &str) -> bool {
        g().default_subroutine_names_set.contains(name_to_check) || self.subroutine_names.borrow().contains(name_to_check)
    }
}
