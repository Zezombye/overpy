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

//! Port of src/compiler/functions/__elif__.ts.

use crate::prelude::*;

/// `parent.children.splice(index, 0, ...items)` (JS clamps the index to the array length).
fn insert_children(parent: &Ast, index: usize, items: Vec<Ast>) {
    let mut children = parent.children();
    let index = index.min(children.len());
    let tail = children.split_off(index);
    children.extend(items);
    children.extend(tail);
    parent.set_children(children);
}

pub fn internal_elif(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    let parent = match content.parent() {
        Some(p) => p,
        None => return Err(compiler.error("Found 'elif' in a context without a parent", None)),
    };

    //Check if the elif is directly preceded by an elif/if/else.
    //Do not raise an error because that is valid workshop syntax and can be used for gotos
    if parent.child_index() == 0 || !parent.child((parent.child_index() - 1) as usize).name_in(&["__if__", "__elif__", "__else__"]) {
        //Except if the parent is an if/elif/else because then the generated code will not work properly
        if parent.name_in(&["__if__", "__elif__", "__else__"]) {
            return Err(compiler.error("Found 'elif', but no 'if' or 'elif' before it", None));
        }
        compiler.warn("w_lone_else", "Found 'elif', but no 'if' or 'elif' before it", None);
    }
    if parent.child_index() == 0 || parent.child((parent.child_index() - 1) as usize).name_in(&["__else__"]) {
        compiler.warn("w_lone_elif", "Found 'elif' directly after an 'else'", None);
    }

    //Add the "end" function.
    let nb_children = parent.nb_children() as i64;
    if parent.child_index() == nb_children - 1 || (parent.child_index() < nb_children - 1 && !parent.child((parent.child_index() + 1) as usize).name_in(&["__elif__", "__else__"])) {
        //Optimization: do not include "end" if the "if" is at the end of the chain, but doesn't include a while/for loop as parent and is not in a subroutine.
        let mut include_end = true;
        if compiler.enable_optimization.get() && compiler.current_rule_event.borrow().as_str() != "__subroutine__" && parent.child_index() == parent.nb_children() as i64 - 1 {
            let mut root = content.clone();
            include_end = false;

            while !root.is("__rule__") {
                root = match root.parent() {
                    Some(p) => p,
                    None => return Err(compiler.error("Attempted to access parent of Ast with no parent", None)),
                };
                if root.is("__while__") || root.is("__for__") || root.is("__doWhile__") {
                    include_end = true;
                    break;
                } else if root.name_in(&["__if__", "__elif__", "__else__"]) && root.parent().map(|rp| rp.child_index() != rp.nb_children() as i64 - 1).unwrap_or(false) {
                    include_end = true;
                    break;
                }
            }
        }
        if include_end {
            let end = compiler.get_ast_for_end();
            insert_children(&parent, (parent.child_index() + 1) as usize, vec![end]);
        }
    }

    content.set_do_not_reparse(true); //prevent calling this function again, else it would add multiple "end"s

    Ok(content.clone())
}
