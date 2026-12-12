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

//! Port of src/compiler/functions/chaseAtRate.ts.

use crate::global_vars::DEFAULT_VAR_NAMES;
use crate::prelude::*;
use crate::utils::logging::function_name_to_string;

pub fn chase_at_rate(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    //Warning: this function is duplicated with chaseOverTime.

    let arg0 = content.arg(0);
    let (is_global_variable, variable_ast) = if arg0.is("__playerVar__") {
        (false, arg0.arg(1))
    } else if arg0.is("__globalVar__") {
        (true, arg0.arg(0))
    } else {
        return Err(compiler.error(&format!("Expected variable for 1st argument of function '{}', but got {}", content.name(), function_name_to_string(&arg0)), Some(&arg0.file_stack())));
    };
    let var_name = variable_ast.name();

    if content.is("chaseAtRate") && content.arg(1).is("__number__") && content.arg(1).arg(0).num_value() == 9999.0 {
        compiler.warn("w_chase_9999", "Chasing a variable to 9999 is not enough because a custom game can last up to 16200 seconds. Use Math.INFINITY or 99999.", Some(&content.arg(1).file_stack()));
    }

    let var_array = if is_global_variable { &compiler.global_variables } else { &compiler.player_variables };
    let var_kind = if is_global_variable { "global" } else { "player" };
    let mut is_found = false;
    //isChased is set while the variable array is borrowed; the flags are copied out so that the borrow is released before warning.
    let found_flags = {
        let mut variables = var_array.borrow_mut();
        match variables.iter_mut().find(|variable| variable.name == var_name) {
            Some(variable) => {
                variable.is_chased = true;
                Some((variable.is_used_in_for_loop, variable.is_used_in_rule_condition))
            }
            None => None,
        }
    };
    if let Some((is_used_in_for_loop, is_used_in_rule_condition)) = found_flags {
        if is_used_in_for_loop {
            compiler.warn("w_chased_var_in_for", &format!("The {} variable '{}' is chased, but also used in a for loop, making the for loop not run.", var_kind, var_name), Some(&arg0.file_stack()));
        }
        if is_used_in_rule_condition {
            compiler.warn("w_ow2_rule_condition_chase", &format!("The {} variable '{}' is chased, but also used in a rule condition, making the rule condition possibly not trigger properly due to a workshop bug.", var_kind, var_name), Some(&arg0.file_stack()));
        }
        is_found = true;
    }
    if !is_found {
        if let Some(index) = DEFAULT_VAR_NAMES.iter().position(|x| *x == var_name) {
            //Add the variable as it doesn't already exist (else it would've been caught by the for)
            //However, only do this if it is a default variable name
            compiler.add_variable(&var_name, is_global_variable, index as i64, &variable_ast.file_stack(), None)?;
        } else {
            return Err(compiler.error(&format!("Undeclared {} variable '{}'", var_kind, var_name), Some(&arg0.file_stack())));
        }
        let mut variables = var_array.borrow_mut();
        if let Some(variable) = variables.iter_mut().find(|variable| variable.name == var_name) {
            variable.is_chased = true;
        }
    }

    Ok(content.clone())
}
