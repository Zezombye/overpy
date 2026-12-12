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

//! Port of src/compiler/functions/__switch__.ts.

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

pub fn internal_switch(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    let mut switch_case_args: Vec<Ast> = Vec::new();

    //A flattened array of all children of cases, plus any labels (either literal labels, or labels made from case/default statements).
    let mut cases_children: Vec<Ast> = Vec::new();

    let mut has_default = false;
    let switch_nb = compiler.get_unique_number();

    //Check if we have only cases or defaults
    for child in content.children() {
        if child.is("__case__") {
            cases_children.push(compiler.ast_typed(&format!("__label_switch_{}_{}__", switch_nb, switch_case_args.len()), "Label")?);
            cases_children.extend(child.children());
            switch_case_args.push(child.arg(0));
        } else if child.is("__default__") {
            cases_children.push(compiler.ast_typed(&format!("__label_switch_{}_default__", switch_nb), "Label")?);
            cases_children.extend(child.children());
            has_default = true;
        } else if child.type_is("Label") {
            cases_children.push(child);
        } else {
            return Err(compiler.error(&format!("Expected a 'case' or 'default' instruction, but got {}", function_name_to_string(&child)), Some(&child.file_stack())));
        }
    }

    if !has_default {
        cases_children.push(compiler.ast_typed(&format!("__label_switch_{}_default__", switch_nb), "Label")?);
    }

    cases_children.push(compiler.get_ast_for_end());

    //Build the cases arg array
    //[caseOffsets][[caseValues].index(switchValue)+1]
    let mut case_offsets: Vec<Ast> = Vec::new();
    let default_label = compiler.ast_typed(&format!("__label_switch_{}_default__", switch_nb), "Label")?;
    case_offsets.push(compiler.ast_args("__distanceTo__", vec![default_label])?);
    for i in 0..switch_case_args.len() {
        let case_label = compiler.ast_typed(&format!("__label_switch_{}_{}__", switch_nb, i), "Label")?;
        case_offsets.push(compiler.ast_args("__distanceTo__", vec![case_label])?);
    }

    //Insert the children of the cases in the parent
    let parent = content.parent();
    for child in cases_children.iter() {
        child.set_parent(parent.as_ref());
    }
    let parent = match parent {
        Some(p) => p,
        None => return Err(compiler.error("Parent is undefined in __switch__", None)),
    };
    insert_children(&parent, (parent.child_index() + 1) as usize, cases_children);

    let offsets_array = compiler.ast_args("__array__", case_offsets)?;
    let case_values_array = compiler.ast_args("__array__", switch_case_args)?;
    let index = compiler.ast_args(".index", vec![case_values_array, content.arg(0)])?;
    let offset_index = compiler.ast_args("__add__", vec![compiler.get_ast_for_1(), index])?;
    let value_in_array = compiler.ast_args("__valueInArray__", vec![offsets_array, offset_index])?;
    let skip = compiler.ast_args("__skip__", vec![value_in_array])?;
    skip.m().is_goto_in_same_scope = true;
    let result = compiler.ast("__if__", vec![compiler.get_ast_for_true()], vec![skip], None)?;
    result.m().is_switch_if = true;
    result.set_do_not_reparse(true);
    Ok(result)
}
