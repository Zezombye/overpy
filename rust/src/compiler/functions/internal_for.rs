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

//! Port of src/compiler/functions/__for__.ts.

use crate::global_vars::DEFAULT_VAR_NAMES;
use crate::prelude::*;
use crate::utils::logging::function_name_to_string;

/// `parent.children.splice(index, 0, ...items)` (JS clamps the index to the array length).
fn insert_children(parent: &Ast, index: usize, items: Vec<Ast>) {
    let mut children = parent.children();
    let index = index.min(children.len());
    let tail = children.split_off(index);
    children.extend(items);
    children.extend(tail);
    parent.set_children(children);
}

pub fn internal_for(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    let parent = match content.parent() {
        Some(p) => p,
        None => return Err(compiler.error("Attempted to use 'for' in a context with no parent.", None)),
    };

    let (is_global_variable, var_ast) = if content.arg(0).is("__playerVar__") {
        (false, content.arg(0).arg(1))
    } else if content.arg(0).is("__globalVar__") {
        (true, content.arg(0).arg(0))
    } else {
        return Err(compiler.error(&format!("Expected variable for 1st argument of function 'for', but got {}", function_name_to_string(&content.arg(0))), Some(&content.arg(0).file_stack())));
    };
    let var_name = var_ast.name();

    let var_array = if is_global_variable { &compiler.global_variables } else { &compiler.player_variables };
    let mut is_found = false;
    let mut is_chased = false;
    {
        let mut variables = var_array.borrow_mut();
        for variable in variables.iter_mut() {
            if variable.name == var_name {
                variable.is_used_in_for_loop = true;
                is_chased = variable.is_chased;
                is_found = true;
                break;
            }
        }
    }
    if is_found && is_chased {
        compiler.warn(
            "w_chased_var_in_for",
            &format!("The {} variable '{}' is used in a for loop, but also chased, making the for loop not run.", if is_global_variable { "global" } else { "player" }, var_name),
            Some(&content.arg(0).file_stack()),
        );
    }
    if !is_found {
        if let Some(index) = DEFAULT_VAR_NAMES.iter().position(|x| *x == var_name) {
            //Add the variable as it doesn't already exist (else it would've been caught by the for)
            //However, only do this if it is a default variable name
            compiler.add_variable(&var_name, is_global_variable, index as i64, &var_ast.file_stack(), None)?;
        } else {
            return Err(compiler.error(&format!("Undeclared {} variable '{}'", if is_global_variable { "global" } else { "player" }, var_name), Some(&content.arg(0).file_stack())));
        }
        let mut variables = var_array.borrow_mut();
        for variable in variables.iter_mut() {
            if variable.name == var_name {
                variable.is_used_in_for_loop = true;
                break;
            }
        }
    }

    //Add the "end" function.
    let end = compiler.get_ast_for_end();
    insert_children(&parent, (parent.child_index() + 1) as usize, vec![end]);
    content.set_do_not_reparse(true); //prevent calling this function again, else it would add multiple "end"s

    Ok(content.clone())
}
