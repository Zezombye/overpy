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

//! Port of src/compiler/functions/__globalVar__.ts.
//! Also used for `__playerVar__` (see __playerVar__.ts / internal_player_var.rs).

use crate::global_vars::DEFAULT_VAR_NAMES;
use crate::prelude::*;
use crate::utils::logging::function_name_to_string;

pub fn internal_global_var(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    let mut is_in_rule_condition = false;
    let mut content_parent = content.parent();
    while let Some(p) = content_parent {
        if p.is("@Condition") {
            is_in_rule_condition = true;
            break;
        }
        content_parent = p.parent();
    }

    if is_in_rule_condition {
        let (is_global_variable, var_name) = if content.is("__playerVar__") {
            (false, content.arg(1).name())
        } else if content.is("__globalVar__") {
            (true, content.arg(0).name())
        } else {
            return Err(compiler.error(&format!("Expected variable, but got {}", function_name_to_string(content)), None));
        };

        let var_array = if is_global_variable { &compiler.global_variables } else { &compiler.player_variables };
        let mut is_found = false;
        let mut is_chased = false;
        {
            let mut variables = var_array.borrow_mut();
            for variable in variables.iter_mut() {
                if variable.name == var_name {
                    variable.is_used_in_rule_condition = true;
                    is_chased = variable.is_chased;
                    is_found = true;
                    break;
                }
            }
        }
        if is_found && is_chased {
            compiler.warn(
                "w_ow2_rule_condition_chase",
                &format!("This rule condition will possibly not trigger properly due to a workshop bug, because the {} variable '{}' is chased.", if is_global_variable { "global" } else { "player" }, var_name),
                None,
            );
        }
        if !is_found {
            if let Some(index) = DEFAULT_VAR_NAMES.iter().position(|x| *x == var_name) {
                //Add the variable as it doesn't already exist (else it would've been caught by the for)
                //However, only do this if it is a default variable name
                compiler.add_variable(&var_name, is_global_variable, index as i64, &content.file_stack(), None)?;
            } else {
                return Err(compiler.error(&format!("Undeclared {} variable '{}'", if is_global_variable { "global" } else { "player" }, var_name), None));
            }
            let mut variables = var_array.borrow_mut();
            for variable in variables.iter_mut() {
                if variable.name == var_name {
                    variable.is_used_in_rule_condition = true;
                    break;
                }
            }
        }
    }

    Ok(content.clone())
}
