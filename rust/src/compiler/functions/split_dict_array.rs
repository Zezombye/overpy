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

//! Port of src/compiler/functions/splitDictArray.ts (registered for both splitDictArray and tabular).

use crate::compiler::functions::compressed::compressed;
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

pub fn split_dict_array(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    let content_name = content.name();
    let variables: Vec<Ast>;
    let mut arrays: Vec<Ast>;

    if content_name == "splitDictArray" {
        if !content.arg(0).is("__dict__") {
            return Err(compiler.error(&format!("First argument of {}() must be a dictionary", content_name), Some(&content.arg(0).file_stack())));
        }
        if !content.arg(1).is("__array__") {
            return Err(compiler.error(&format!("Second argument of {}() must be a literal array", content_name), Some(&content.arg(1).file_stack())));
        }
        for elem in content.arg(1).args() {
            if !elem.is("__dict__") {
                return Err(compiler.error(&format!("Second argument of {}() must be a literal array of dictionaries", content_name), Some(&elem.file_stack())));
            }
        }

        variables = content.arg(0).args().iter().map(|x| x.arg(1)).collect();
        let variable_keys: Vec<String> = content.arg(0).args().iter().map(|x| x.arg(0).name().to_string()).collect();
        arrays = (0..variable_keys.len()).map(|_| compiler.get_ast_for_empty_array()).collect();

        //console.log(variableKeys);
        //console.log(variables);

        for dict in content.arg(1).args() {
            let dict_args = dict.args();
            let dict_keys: Vec<String> = dict_args.iter().map(|x| x.arg(0).name().to_string()).collect();
            let dict_values: Vec<Ast> = dict_args.iter().map(|x| x.arg(1)).collect();
            for (i, key) in variable_keys.iter().enumerate() {
                if !dict_args.iter().any(|x| x.arg(0).name() == *key) {
                    arrays[i].push_arg(compiler.get_ast_for_null());
                } else {
                    let key_index = dict_keys.iter().position(|x| x == key).expect("key not found in dictionary");
                    arrays[i].push_arg(dict_values[key_index].clone());
                }
            }
            for key in dict_keys.iter() {
                if !variable_keys.contains(key) {
                    return Err(compiler.error(&format!("Key '{}' in dictionary is not defined in the first argument of {}()", key, content_name), Some(&dict.file_stack())));
                }
            }
        }
    } else {
        //tabular
        if !content.arg(0).is("__array__") {
            return Err(compiler.error(&format!("First argument of {}() must be a literal array", content_name), Some(&content.arg(0).file_stack())));
        }
        if !content.arg(1).is("__array__") {
            return Err(compiler.error(&format!("Second argument of {}() must be a literal array", content_name), Some(&content.arg(1).file_stack())));
        }
        variables = content.arg(0).args();
        let values = content.arg(1).args();
        //JS: `length % 0` is NaN, which is !== 0
        if variables.is_empty() || values.len() % variables.len() != 0 {
            return Err(compiler.error(
                &format!("Second argument of {}() must have a length that is a multiple of {} (length is {})", content_name, variables.len(), values.len()),
                Some(&content.arg(1).file_stack()),
            ));
        }
        arrays = Vec::new();
        for (i, x) in values.into_iter().enumerate() {
            let array_index = i % variables.len();
            //The indexes are filled in order, so a missing acc[arrayIndex] is always the next one
            if arrays.len() <= array_index {
                arrays.push(compiler.get_ast_for_empty_array());
            }
            arrays[array_index].push_arg(x);
        }
    }

    if content.arg(2).is("true") {
        //Compress arrays. If we get an exception then the array isn't made of literal numbers/vectors
        arrays = arrays
            .into_iter()
            .map(|x| -> OpyResult<Ast> {
                let compressed_ast = compiler.ast_args("compressed", vec![x.clone()])?;
                Ok(match compressed(&compressed_ast, compiler) {
                    Ok(result) => result,
                    Err(_) => x,
                })
            })
            .collect::<OpyResult<Vec<_>>>()?;
    }

    let assignments: Vec<Ast> = arrays.iter().enumerate().map(|(i, x)| compiler.ast_args("__assignTo__", vec![variables[i].clone(), x.clone()])).collect::<OpyResult<Vec<_>>>()?;
    let parent = match content.parent() {
        Some(p) => p,
        None => return Err(compiler.error(&format!("Could not find parent of {}()", content_name), None)),
    };
    insert_children(&parent, parent.child_index() + 1, assignments.iter().skip(1).cloned().collect());
    //JS: returns undefined (and crashes later) if there are no assignments
    Ok(assignments.into_iter().next().unwrap_or_else(|| panic!("{}() produced no assignments (the TS code returns undefined)", content_name)))
}
