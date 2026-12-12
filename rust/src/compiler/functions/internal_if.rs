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

//! Port of src/compiler/functions/__if__.ts.

use crate::compiler::functions::internal_not::internal_not;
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

pub fn internal_if(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    let parent = match content.parent() {
        Some(p) => p,
        None => return Err(compiler.error("'if' AST lacks parent", None)),
    };

    //Check for "if (not) ruleCondition: return/continue/loop()".
    if content.arg(0).is("ruleCondition") || (content.arg(0).is("__not__") && content.arg(0).arg(0).is("ruleCondition")) {
        if compiler.current_rule_has_variable_goto.get() {
            //Keep the child and add a "pass" for the "end"
            let kept = if content.arg(0).is("ruleCondition") { compiler.get_ast_for_useless_instruction() } else { content.child(0) };
            let pass = compiler.get_ast_for_useless_instruction();
            insert_children(&parent, (parent.child_index() + 1) as usize, vec![kept, pass]);
        }

        if content.nb_children() == 1 {
            if content.child(0).is("loop") {
                if content.arg(0).is("ruleCondition") {
                    return compiler.ast0("__loopIfConditionIsTrue__");
                } else {
                    return compiler.ast0("__loopIfConditionIsFalse__");
                }
            } else if content.child(0).is("return") {
                if content.arg(0).is("ruleCondition") {
                    return compiler.ast0("__abortIfConditionIsTrue__");
                } else {
                    return compiler.ast0("__abortIfConditionIsFalse__");
                }
            }
        }
    }
    let is_lone_if = {
        let child_index = parent.child_index();
        let nb_children = parent.nb_children() as i64;
        child_index == nb_children - 1 || (child_index < nb_children - 1 && !parent.child((child_index + 1) as usize).name_in(&["__elif__", "__else__"]))
    };

    if compiler.enable_optimization.get() {
        //if/loop, if/abort, if/skip -> loop if/abort if/skip if
        //but only if no relative goto, 1 child, and no else/elif after the if

        if content.nb_children() == 1 && is_lone_if && content.child(0).name_in(&["return", "loop", "__skip__"]) {
            if compiler.current_rule_has_variable_goto.get() {
                //Keep the child and add a "pass" for the "end"
                let kept = content.child(0);
                let pass = compiler.get_ast_for_useless_instruction();
                insert_children(&parent, (parent.child_index() + 1) as usize, vec![kept, pass]);
            }

            if is_definitely_falsy(&content.arg(0)) {
                return Ok(compiler.get_ast_for_useless_instruction());
            }
            if is_definitely_truthy(&content.arg(0)) {
                return Ok(content.child(0));
            }

            if content.child(0).is("return") {
                return compiler.ast_args("__abortIf__", vec![content.arg(0)]);
            } else if content.child(0).is("loop") {
                return compiler.ast_args("__loopIf__", vec![content.arg(0)]);
            } else if content.child(0).is("__skip__") {
                return compiler.ast_args("__skipIf__", vec![content.arg(0), content.child(0).arg(0)]);
            }
        }

        //if false and no variable goto -> make the children useless
        if !compiler.current_rule_has_variable_goto.get() && is_definitely_falsy(&content.arg(0)) {
            compiler.make_children_useless(content);
        }
    }

    //Add the "end" function.
    if is_lone_if {
        //Optimization: do not include "end" if the "if" is at the end of the chain, but doesn't include a while/for loop as parent and is not in a subroutine.
        let mut include_end = true;
        if compiler.enable_optimization.get() && compiler.current_rule_event.borrow().as_str() != "__subroutine__" && parent.child_index() == parent.nb_children() as i64 - 1 {
            let mut root = content.clone();
            include_end = false;

            while !root.is("__rule__") {
                root = match root.parent() {
                    Some(p) => p,
                    None => return Err(compiler.error("Failed to find rule parent while moving up ancestor chain (starting at if)", None)),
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

        //if optimizing for size and replacing with skip if would save an element, do so (either "if not A", or "if A == B" with end and only one instruction)
        if compiler.optimize_for_size.get() && compiler.optimize_for_size_aggressive.get() && (content.arg(0).is("__not__") || content.nb_children() == 1 && include_end && content.arg(0).name_in(&["__equals__", "__inequals__", "__greaterThan__", "__greaterThanOrEquals__", "__lessThan__", "__lessThanOrEquals__"])) {
            let label = format!("__label_if_{}__", compiler.get_unique_number());
            let mut inserted = content.children();
            inserted.push(compiler.ast_typed(&label, "Label")?);
            inserted.push(compiler.get_ast_for_useless_instruction());
            insert_children(&parent, (parent.child_index() + 1) as usize, inserted);

            if content.arg(0).is("__not__") {
                content.set_arg(0, content.arg(0).arg(0));
            } else {
                let not = compiler.ast_args("__not__", vec![content.arg(0)])?;
                content.set_arg(0, internal_not(&not, compiler)?);
            }

            let label_ast = compiler.ast_typed(&label, "Label")?;
            let distance_to = compiler.ast_args("__distanceTo__", vec![label_ast])?;
            let skip = compiler.ast_args("__skipIf__", vec![content.arg(0), distance_to])?;
            skip.m().is_goto_in_same_scope = true;
            return Ok(skip);
        }

        if include_end {
            let end = compiler.get_ast_for_end();
            insert_children(&parent, (parent.child_index() + 1) as usize, vec![end]);
        }
    }

    content.set_do_not_reparse(true); //prevent calling this function again, else it would add multiple "end"s

    Ok(content.clone())
}
