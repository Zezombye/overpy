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

//! Port of src/compiler/functions/__while__.ts.

use crate::prelude::*;
use crate::utils::ast::is_definitely_falsy;

/// `parent.children.splice(index, 0, ...items)` (JS clamps the index to the array length).
fn insert_children(parent: &Ast, index: i64, items: Vec<Ast>) {
    let mut children = parent.children();
    let index = (index.max(0) as usize).min(children.len());
    let tail = children.split_off(index);
    children.extend(items);
    children.extend(tail);
    parent.set_children(children);
}

pub fn internal_while(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    let parent = match content.parent() {
        Some(p) => p,
        None => return Err(compiler.error("__while__'s parent is undefined", None)),
    };
    if compiler.enable_optimization.get() {
        //if false -> remove the instruction, but only if no variable goto
        //TODO: this will fail with non-variable gotos but I'm sick of handling shit code caused by gotos. If an issue is raised I'll add a `astContainsLabel` function
        if !compiler.current_rule_has_variable_goto.get() && is_definitely_falsy(&content.arg(0)) {
            return Ok(compiler.get_ast_for_useless_instruction());
        }
    }

    //Add the "end" function.
    let end = compiler.get_ast_for_end();
    insert_children(&parent, parent.child_index() + 1, vec![end]);

    content.set_do_not_reparse(true); //prevent calling this function again, else it would add multiple "end"s

    Ok(content.clone())
}
