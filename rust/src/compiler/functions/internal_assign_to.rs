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

//! Port of src/compiler/functions/__assignTo__.ts.

use crate::prelude::*;
use crate::utils::ast::are_asts_always_equal;

pub fn internal_assign_to(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if content.arg(0).is("__valueInArray__") && content.arg(0).arg(0).is("__valueInArray__") {
        if content.arg(0).arg(0).arg(0).is("__valueInArray__") {
            if content.arg(0).arg(0).arg(0).arg(0).is("__valueInArray__") {
                return Err(compiler.error("Cannot assign to 4d array", None));
            }
            //3d array
            //array[index1][index2][index3] = value
            let index3 = content.arg(0).arg(1);
            let index2 = content.arg(0).arg(0).arg(1);
            content.set_arg(0, content.arg(0).arg(0).arg(0)); //array[index1]
            let value = content.arg(1);

            if compiler.ast_contains_random(&index3)? || compiler.ast_contains_random(&index2)? || compiler.ast_contains_random(&content.arg(0))? {
                return Err(compiler.error("Cannot assign to 3d array with a random index", None));
            }

            let new_value = compiler.parse_opy_macro(
                "(
                $arrayIdx1.slice(0, $idx2)
                .concat([
                    $arrayIdx1[$idx2].slice(0, $idx3)
                    .concat([$value])
                    .concat($arrayIdx1[$idx2].slice($idx3+1))
                ])
                .concat($arrayIdx1.slice($idx2+1))
            )",
                &["$arrayIdx1", "$idx2", "$idx3", "$value"],
                &[content.arg(0), index2, index3, value],
                MacroCacheScope::Global,
            )?;
            content.set_arg(1, new_value);
        } else {
            //2d array
            //array[index1][index2] = value
            let index2 = content.arg(0).arg(1);
            content.set_arg(0, content.arg(0).arg(0)); //array[index1]
            let value = content.arg(1);

            if compiler.ast_contains_random(&index2)? || compiler.ast_contains_random(&content.arg(0))? {
                return Err(compiler.error("Cannot assign to 2d array with a random index", None));
            }

            //Thanks to Mira for the formula
            let new_value = compiler.parse_opy_macro("$arrayIdx1.slice(0, $idx2).concat([$value]).concat($arrayIdx1.slice($idx2+1))", &["$arrayIdx1", "$idx2", "$value"], &[content.arg(0), index2, value], MacroCacheScope::Global)?;
            content.set_arg(1, new_value);
        }
    }

    if compiler.enable_optimization.get() {
        if content.arg(1).name_in(&["__add__", "__subtract__", "__multiply__", "__divide__", "__modulo__", "__raiseToPower__", "min", "max", ".concat", ".exclude"]) && are_asts_always_equal(&content.arg(0), &content.arg(1).arg(0)) {
            let mut op_name = content.arg(1).name().to_string();
            if op_name == "min" || op_name == "max" {
                op_name = format!("__{}__", op_name);
            } else if op_name == ".concat" {
                op_name = "__appendToArray__".to_string();
            } else if op_name == ".exclude" {
                op_name = "__removeFromArrayByValue__".to_string();
            }
            let operation = compiler.ast_typed(&op_name, "__Operation__")?;
            return compiler.ast_args("__modifyVar__", vec![content.arg(0), operation, content.arg(1).arg(1)]);
        }

        if are_asts_always_equal(&content.arg(0), &content.arg(1)) {
            return Ok(compiler.get_ast_for_useless_instruction());
        }
    }

    Ok(content.clone())
}
