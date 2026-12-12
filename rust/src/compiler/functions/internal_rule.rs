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

//! Port of src/compiler/functions/__rule__.ts.
//!
//! The inner functions of the TS code operate on `children` arrays that they mutate in place (splice);
//! the Rust versions take the node owning the array and replace its children.

use crate::prelude::*;
use crate::utils::ast::{is_definitely_falsy, is_definitely_truthy};
use crate::utils::logging::debug;

/// The variables of the TS function that are captured by `iterateOnRuleActions`.
struct RuleIterationState {
    //Iterate forward on each action, then remove all useless instructions, unless a relative goto is encountered.
    is_relative_goto_encountered: bool,
    //Some control flow optimizations with if/elif/else cannot be made safely at all if any goto is encountered, unless it is confirmed to be in the same scope.
    is_goto_encountered: bool,
    //To check that there is no duplicate label.
    declared_labels: Vec<String>,
}

/// `children.splice(index, 1)` (no-op if out of range, like JS).
fn remove_child(parent: &Ast, index: usize) {
    let mut children = parent.children();
    if index < children.len() {
        children.remove(index);
    }
    parent.set_children(children);
}

/// `children.splice(index, 1, ...replacement)`
fn replace_child(parent: &Ast, index: usize, replacement: Vec<Ast>) {
    let mut children = parent.children();
    let index = index.min(children.len());
    let tail_start = (index + 1).min(children.len());
    let tail = children.split_off(tail_start);
    children.truncate(index);
    children.extend(replacement);
    children.extend(tail);
    parent.set_children(children);
}

fn is_goto_in_same_scope(ast: &Ast) -> bool {
    ast.b().is_goto_in_same_scope
}

fn is_switch_if(ast: &Ast) -> bool {
    ast.b().is_switch_if
}

/// `iterateOnRuleActions(children)`, where `children` is `parent.children`.
fn iterate_on_rule_actions(compiler: &OverPyCompiler, content: &Ast, parent: &Ast, state: &mut RuleIterationState) -> OpyResult<()> {
    //Remove useless instructions and optimize if/elif/else structure.

    //"i--; continue;" in the TS code is "continue" without incrementing i.
    let mut i: usize = 0;
    while i < parent.nb_children() {
        compiler.set_file_stack(content.file_stack());

        let child = parent.child(i);

        //Check for a dynamic goto.
        if ((child.is("__skip__") && !child.arg(0).is("__distanceTo__")) || (child.is("__skipIf__") && !child.arg(1).is("__distanceTo__"))) && !is_goto_in_same_scope(&child) {
            state.is_relative_goto_encountered = true;
        }
        if (child.is("__skip__") || child.is("__skipIf__")) && !is_goto_in_same_scope(&child) {
            state.is_goto_encountered = true;
        }

        //Check that the label isn't already declared.
        if content.type_is("Label") {
            let name = content.name().to_string();
            if state.declared_labels.contains(&name) {
                return Err(compiler.error(&format!("Label '{}' is already declared in this rule", name), None));
            }
            state.declared_labels.push(name);
        }

        iterate_on_rule_actions(compiler, content, &child, state)?;

        if !state.is_relative_goto_encountered && !is_switch_if(&child) {
            //Remove useless instructions
            if child.is("pass") {
                remove_child(parent, i);
                continue;
            }
            if child.is("__if__") {
                if child.nb_children() == 0 {
                    if i == parent.nb_children() - 1 || (!parent.child(i + 1).is("__else__") && !parent.child(i + 1).is("__elif__")) {
                        //Remove empty "If" statements, if not followed by an "Else" or "Else If".
                        remove_child(parent, i);

                        if i < parent.nb_children() && parent.child(i).is("__end__") {
                            remove_child(parent, i);
                        }
                        continue;
                    }
                }
                //Note: if there is a goto we also have to check if the children's length is 0, because otherwise there might be a label inside the if that we shouldn't remove. The optimization in __if__.ts should correctly optimize out all children if the if is falsy and can be removed.
                if is_definitely_falsy(&child.arg(0)) && (child.nb_children() == 0 || !state.is_goto_encountered) {
                    if i == parent.nb_children() - 1 || parent.child(i + 1).is("__end__") {
                        //Remove the current if
                        remove_child(parent, i);

                        if i < parent.nb_children() && parent.child(i).is("__end__") {
                            remove_child(parent, i);
                        }
                        continue;
                    } else if parent.child(i + 1).is("__else__") {
                        //Remove the current if and replace else by if true (easier then to optimize for further else/elifs)
                        let next = parent.child(i + 1);
                        next.set_name("__if__");
                        next.set_args(vec![compiler.get_ast_for_true()]);
                        remove_child(parent, i);
                        continue;
                    } else if parent.child(i + 1).is("__elif__") {
                        //Replace the "elif" by an "if", and remove the current "if"
                        parent.child(i + 1).set_name("__if__");
                        remove_child(parent, i);
                        continue;
                    }
                }
            }
            if child.is("__elif__") {
                if is_definitely_falsy(&child.arg(0)) && (child.nb_children() == 0 || !state.is_goto_encountered) {
                    if i > 0 && (parent.child(i - 1).is("__if__") || parent.child(i - 1).is("__elif__")) {
                        //Don't deal with lone elifs, idk how they work and I'm too lazy to figure it out
                        //Since the elif is part of an if/elif/else/end chain, just removing the elif is enough
                        remove_child(parent, i);
                        continue;
                    }
                }
            }
            if child.is("__if__") || child.is("__elif__") {
                if is_definitely_truthy(&child.arg(0)) && !state.is_goto_encountered {
                    //Replace "If/Elif" statements with a condition that is always true by their children or by an "Else".
                    //We need to check that no goto was encountered, otherwise the label might be in the else/elifs that we will be removing.
                    //First, remove the rest of the elif/else chain
                    while i < parent.nb_children() - 1 && (parent.child(i + 1).is("__else__") || parent.child(i + 1).is("__elif__") || parent.child(i + 1).is("__end__")) {
                        if parent.child(i + 1).is("__end__") {
                            break;
                        } else {
                            remove_child(parent, i + 1);
                        }
                    }

                    if child.is("__if__") {
                        //Replace the "if" by its children, and remove the "end" if present
                        if i < parent.nb_children() - 1 && parent.child(i + 1).is("__end__") {
                            remove_child(parent, i + 1);
                        }

                        replace_child(parent, i, child.children());
                        continue;
                    } else if child.is("__elif__") {
                        //Replace the elif by an else
                        child.set_name("__else__");
                        child.set_args(Vec::new());
                        i += 1;
                        continue;
                    }
                }
            }
        }
        i += 1;
    }
    Ok(())
}

fn check_for_meaningful_instructions(content: &Ast, instructions: &[Ast]) -> bool {
    //Check if an instruction other than a control flow statement has been encountered.
    for instruction in instructions {
        if !instruction.name_in(&[
            "__abortIf__",
            "__abortIfConditionIsFalse__",
            "__abortIfConditionIsTrue__",
            "break",
            "continue",
            "__disableOptimizations__",
            "__disablecompiler.optimizeForSize__",
            "__disablecompiler.optimizeStrict__",
            "__compiler.enableOptimizations__",
            "__enablecompiler.optimizeForSize__",
            "__enablecompiler.optimizeStrict__",
            "__else__",
            "__elif__",
            "__end__",
            //"__for__", //meaningful because it modifies the loop variable
            //"__forGlobalVariable__",
            //"__forPlayerVariable__",
            "__if__",
            "loop",
            "__loopIf__",
            "__loopIfConditionIsFalse__",
            "__loopIfConditionIsTrue__",
            "pass",
            "return",
            "__skip__",
            "__skipIf__",
            //"wait",
            "__while__",
        ]) && !instruction.type_is("Label")
            && !(instruction.is("wait") && content.rule_attributes().event.as_deref() != Some("__subroutine__"))
        {
            debug(&format!("meaningful instruction :{}", instruction.name()));
            return true;
        }
        if check_for_meaningful_instructions(content, &instruction.children()) {
            return true;
        }
    }
    false
}

/// `computeDistanceTo(content)`, with the captured `count`, `label` and `foundLabel` variables passed explicitly.
fn compute_distance_to(content: &Ast, label: &str, count: &mut i64, found_label: &mut bool) {
    let start = usize::try_from(content.child_index()).unwrap_or_else(|_| panic!("Negative childIndex {} for '{}'", content.child_index(), content.name()));
    let mut i = start;
    while i < content.nb_children() {
        let child = content.child(i);
        if child.type_is("Label") && child.is(label) {
            *found_label = true;
        }
        compute_distance_to(&child, label, count, found_label);
        if !child.type_is("Label")
            && !child.name_in(&[
                "__compiler.enableOptimizations__",
                "__disableOptimizations__",
                "__enablecompiler.optimizeForSize__",
                "__disablecompiler.optimizeForSize__",
                "__enablecompiler.optimizeStrict__",
                "__disablecompiler.optimizeStrict__",
                "__rulePrefix__",
                "__pushRulePrefixStack__",
                "__popRulePrefixStack__",
            ])
        {
            debug(&format!("Increasing distanceTo count for label {}: function '{}'", label, child.name()));
            *count += 1;
        }
        if *found_label {
            break;
        }
        i += 1;
    }
}

//Now that we have removed all useless instructions, compute each __distanceTo__ function.
fn resolve_distance_to(compiler: &OverPyCompiler, content: &Ast) -> OpyResult<Ast> {
    compiler.set_file_stack(content.file_stack());

    let mut i = 0;
    while i < content.nb_args() {
        let resolved = resolve_distance_to(compiler, &content.arg(i))?;
        content.set_arg(i, resolved);
        i += 1;
    }
    let mut i = 0;
    while i < content.nb_children() {
        content.set_child_index(i as i64);
        let resolved = resolve_distance_to(compiler, &content.child(i))?;
        content.set_child(i, resolved);
        i += 1;
    }
    content.set_child_index(0);
    if content.is("__distanceTo__") {
        let mut count: i64 = 0;
        let label = content.arg(0).name();
        let mut found_label = false;

        //Get the root of the tree.
        //Remove 1 from the count each time, because the parents will get counted in the count.
        let mut root = content.clone();
        while !root.is("__rule__") {
            if root.type_is("void") {
                count -= 1;
            }
            root = match root.parent() {
                Some(p) => p,
                None => return Err(compiler.error(&format!("Could not find root of tree while processing distance to label '{}'", label), None)),
            };
        }
        count += 1; //account for "__rule__"
        count -= 1; //account for the action in which the __distanceTo__ is

        compute_distance_to(&root, &label, &mut count, &mut found_label);
        if !found_label {
            return Err(compiler.error(&format!("Could not find label '{}'", label), None));
        }

        if count < 0 {
            return Err(compiler.error(&format!("Error while calculating distance to label '{}': count is {}", label, count), None));
        }

        Ok(compiler.get_ast_for_number(count as f64))
    } else {
        //optimize out skip(0)
        if compiler.enable_optimization.get() {
            if (content.is("__skip__") && content.arg(0).is("__number__") && content.arg(0).arg(0).num_value() == 0.0) || (content.is("__skipIf__") && content.arg(1).is("__number__") && content.arg(1).arg(0).num_value() == 0.0) {
                return Ok(compiler.get_ast_for_useless_instruction());
            }
        }
        Ok(content.clone())
    }
}

pub fn internal_rule(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    let mut state = RuleIterationState { is_relative_goto_encountered: false, is_goto_encountered: false, declared_labels: Vec::new() };

    if compiler.enable_optimization.get() {
        iterate_on_rule_actions(compiler, content, content, &mut state)?;
    }

    if compiler.enable_optimization.get() && !check_for_meaningful_instructions(content, &content.children()) && !content.rule_attributes().is_delimiter() {
        return Ok(compiler.get_ast_for_useless_instruction());
    }

    resolve_distance_to(compiler, content)?;

    //Optimize rule conditions
    if compiler.enable_optimization.get() && content.rule_attributes().conditions.is_some() {
        //The TS code mutates the conditions array in place; it is written back before returning.
        let mut conditions: Vec<Ast> = content.rule_attributes().conditions.clone().expect("conditions checked above");
        let mut i: usize = 0;
        while i < conditions.len() {
            if is_definitely_falsy(&conditions[i]) {
                debug("rule has false condition");
                if !content.rule_attributes().is_delimiter() {
                    content.rule_attributes().conditions = Some(conditions);
                    return Ok(compiler.get_ast_for_useless_instruction());
                }
            } else if is_definitely_truthy(&conditions[i]) {
                conditions.remove(i);
                continue;
            } else if conditions[i].is("__and__") {
                //insert the 2nd argument of "and" into the array
                let second = conditions[i].arg(1);
                conditions.insert(i + 1, second);
                //replace by 1st argument of "and"
                let first = conditions[i].arg(0);
                conditions[i] = first;
                continue;
            }
            i += 1;
        }
        content.rule_attributes().conditions = Some(conditions);
    }

    Ok(content.clone())
}
