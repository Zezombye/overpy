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

//! Port of src/compiler/functions/break.ts.

use crate::prelude::*;

/// `parent.children.splice(index, 0, ...items)` (JS clamps the index to the array length).
fn insert_children(parent: &Ast, index: i64, items: Vec<Ast>) {
    let mut children = parent.children();
    let index = (index.max(0) as usize).min(children.len());
    let tail = children.split_off(index);
    children.extend(items);
    children.extend(tail);
    parent.set_children(children);
}

pub fn break_(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    //Determine the innermost loop or switch
    let mut innermost_structure = match content.parent() {
        Some(p) => p,
        None => return Err(compiler.error("immediate parent of break statement is undefined?", None)),
    };
    while let Some(parent) = innermost_structure.parent() {
        if innermost_structure.name_in(&["__while__", "__for__", "__switch__", "__doWhile__"]) {
            break;
        } else {
            innermost_structure = parent;
        }
    }

    if innermost_structure.is("__doWhile__") {
        let do_while_parent = match innermost_structure.parent() {
            Some(p) => p,
            None => return Err(compiler.error("Do/While loop has no parent?", None)),
        };

        //Place a label at the end
        let label_name = format!("__label_break_{}__", compiler.get_unique_number());
        let label = compiler.ast_typed(&label_name, "Label")?;
        label.set_parent(Some(&do_while_parent));
        insert_children(&do_while_parent, do_while_parent.child_index() + 1, vec![label]);

        //Convert the break to a goto
        let label_ref = compiler.ast_typed(&label_name, "Label")?;
        let distance_to = compiler.ast_args("__distanceTo__", vec![label_ref])?;
        compiler.ast_args("__skip__", vec![distance_to])
    } else if innermost_structure.is("__switch__") {
        let result = compiler.ast0("__else__")?;
        result.set_do_not_reparse(true);
        Ok(result)
    } else if innermost_structure.is("__while__") || innermost_structure.is("__for__") {
        Ok(content.clone())
    } else {
        compiler.warn("w_break_outside_loop", "Found 'break' instruction, but not within a loop", None);
        //breaks outside loops act like aborts
        compiler.ast0("return")
    }
}
