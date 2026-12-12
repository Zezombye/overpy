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

//! Port of src/compiler/functions/__valueInArray__.ts.

use crate::compiler::functions::internal_add::internal_add;
use crate::compiler::functions::member_index::member_index;
use crate::prelude::*;

pub fn internal_value_in_array(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if content.arg(0).is("__dict__") {
        let dict_entries = content.arg(0).args();
        let mut dict_keys: Vec<Ast> = dict_entries.iter().map(|x| x.arg(0)).collect();
        let mut dict_values: Vec<Ast> = dict_entries.iter().map(|x| x.arg(1)).collect();
        let index = content.arg(1);
        for k in dict_keys.iter() {
            if k.type_is("DictKey") {
                //Dictionaries that are directly accessed cannot have arbitrary key names
                return Err(compiler.error(&format!("Unknown function '{}'", k.name()), None));
            }
        }
        if dict_keys.iter().any(|x| x.is("__default__")) {
            if dict_keys.iter().filter(|x| x.is("__default__")).count() > 1 {
                return Err(compiler.error("Cannot have multiple default values in a dictionary", None));
            }
            let default_index = dict_keys.iter().position(|x| x.is("__default__")).expect("default key checked above");
            dict_keys.retain(|x| !x.is("__default__"));
            //Reorder dict values to put default first
            let mut reordered_values = vec![dict_values[default_index].clone()];
            reordered_values.extend(dict_values.iter().enumerate().filter(|(i, _)| *i != default_index).map(|(_, x)| x.clone()));
            dict_values = reordered_values;
            let values_array = compiler.ast_args("__array__", dict_values)?;
            let keys_array = compiler.ast_args("__array__", dict_keys)?;
            let key_index = member_index(&compiler.ast_args(".index", vec![keys_array, index])?, compiler)?;
            let value_index = internal_add(&compiler.ast_args("__add__", vec![compiler.get_ast_for_1(), key_index])?, compiler)?;
            return internal_value_in_array(&compiler.ast_args("__valueInArray__", vec![values_array, value_index])?, compiler);
        } else {
            let values_array = compiler.ast_args("__array__", dict_values)?;
            let keys_array = compiler.ast_args("__array__", dict_keys)?;
            let key_index = member_index(&compiler.ast_args(".index", vec![keys_array, index])?, compiler)?;
            return internal_value_in_array(&compiler.ast_args("__valueInArray__", vec![values_array, key_index])?, compiler);
        }
    }

    if content.arg(1).is("__number__") && content.arg(1).arg(0).num_value() < 0.0 {
        //This can also occur if a dictionary is accessed with a literal that isn't in the dictionary
        //It's been a while since [-1] was used instead of .last(), so no need to throw an error
        //compiler.error("Cannot access the negative index '" + content.args[1].args[0].numValue + "' of an array");
        if compiler.enable_optimization.get() {
            return Ok(compiler.get_ast_for_null());
        }
    }

    if compiler.enable_optimization.get() {
        if content.arg(1).is("__number__") {
            let array_index = js::round(content.arg(1).arg(0).num_value());

            if content.arg(0).is("__array__") {
                if array_index < content.arg(0).nb_args() as f64 {
                    //array_index is >= 0 here (negative indexes were handled above); -0 is index 0
                    return Ok(content.arg(0).arg(array_index as usize));
                } else if content.arg(0).nb_args() != 0 || !compiler.optimize_strict.get() {
                    return Ok(compiler.get_ast_for_null());
                }
            }
            if content.arg(0).is("__number__") {
                compiler.warn("w_array_index_number", "Accessing the index of a number always gives 0 (even using index 0)", None);
            }
        }
    }

    Ok(content.clone())
}
