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

//! Port of src/compiler/functions/__doWhile__.ts.

use crate::prelude::*;
use crate::utils::ast::{is_definitely_falsy, is_definitely_truthy};

/// `parent.children.splice(index, 0, ...items)` (JS clamps the index to the array length).
fn insert_children(parent: &Ast, index: usize, items: Vec<Ast>) {
    let mut children = parent.children();
    let index = index.min(children.len());
    let tail = children.split_off(index);
    children.extend(items);
    children.extend(tail);
    parent.set_children(children);
}

pub fn internal_do_while(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    let parent = match content.parent() {
        Some(p) => p,
        None => return Err(compiler.error("Cannot use 'do while' without a parent context.", None)),
    };

    if !parent.is("__rule__") && !parent.is("__def__") && !parent.is("__doWhile__") {
        return Err(compiler.error(&format!("Do/While loops can only be at the beginning of a rule: parent is '{}' and childIndex is {}", parent.name(), parent.child_index()), None));
    }

    let mut i: i64 = 0;
    while i < parent.child_index() {
        if !parent.child(i as usize).is("pass") {
            return Err(compiler.error(&format!("Do/While loops can only be at the beginning of a rule: parent is '{}' and childIndex is {}", parent.name(), parent.child_index()), None));
        }
        i += 1;
    }

    let loop_func: Ast = if compiler.enable_optimization.get() && is_definitely_falsy(&content.arg(0)) {
        compiler.get_ast_for_useless_instruction()
    } else if compiler.enable_optimization.get() && is_definitely_truthy(&content.arg(0)) {
        compiler.ast0("loop")?
    } else if content.arg(0).is("ruleCondition") {
        compiler.ast0("__loopIfConditionIsTrue__")?
    } else if content.arg(0).is("__not__") && content.arg(0).arg(0).is("ruleCondition") {
        compiler.ast0("__loopIfConditionIsFalse__")?
    } else {
        compiler.ast_args("__loopIf__", content.args())?
    };
    loop_func.set_original_name(Some("__doWhile__".to_string()));
    loop_func.set_comment(content.comment());

    //Insert the children in the parent
    let children = content.children();
    for child in children.iter() {
        child.set_parent(Some(&parent));
    }
    let mut inserted = children;
    inserted.push(loop_func);
    insert_children(&parent, (parent.child_index() + 1) as usize, inserted);

    Ok(compiler.get_ast_for_useless_instruction())
}
