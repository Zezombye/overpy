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

//! Port of src/compiler/functions/__del__.ts.

use crate::prelude::*;
use crate::utils::logging::function_name_to_string;

pub fn internal_del(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if !content.arg(0).is("__valueInArray__") {
        return Err(compiler.error(&format!("Expected an array access for the 'del' operator, but got {}", function_name_to_string(&content.arg(0))), Some(&content.arg(0).file_stack())));
    }
    let array = content.arg(0).arg(0);
    let operation = compiler.ast_typed("__removeFromArrayByIndex__", "__Operation__")?;
    let index = content.arg(0).arg(1);
    let content = compiler.ast_args("__modifyVar__", vec![array, operation, index])?;
    content.set_original_name(Some("__del__".to_string()));

    if content.arg(0).is("__valueInArray__") && content.arg(0).arg(0).is("__valueInArray__") {
        if content.arg(0).arg(0).arg(0).is("__valueInArray__") {
            if content.arg(0).arg(0).arg(0).arg(0).is("__valueInArray__") {
                return Err(compiler.error("Cannot delete index of 4d array", None));
            }
            //this hurts my brain
            let index3 = content.arg(0).arg(1);
            let index2 = content.arg(0).arg(0).arg(1);
            content.set_arg(0, content.arg(0).arg(0).arg(0)); //array[index1]
            let value = content.arg(2);

            if compiler.ast_contains_random(&index3)? || compiler.ast_contains_random(&index2)? || compiler.ast_contains_random(&content.arg(0))? {
                return Err(compiler.error("Cannot delete from 3d array with a random index", None));
            }

            let array_idx1 = content.arg(0);
            let new_value = compiler.parse_opy_macro(
                "(
                $arrayIdx1.slice(0, $idx2)
                .concat([
                    $arrayIdx1[$idx2].slice(0, $idx3)
                    .concat([[elem for elem, i in $arrayIdx1[$idx2][$idx3] if i != $value]])
                    .concat($arrayIdx1[$idx2].slice($idx3+1))
                ])
                .concat($arrayIdx1.slice($idx2+1))
            )",
                &["$arrayIdx1", "$idx2", "$idx3", "$value"],
                &[content.arg(0), index2, index3, value],
                MacroCacheScope::Global,
            )?;
            return compiler.ast_args("__assignTo__", vec![array_idx1, new_value]);
        } else {
            //2d array. Unfortunately we have to duplicate the code from __assignTo__ because there is no value equivalent for del
            //array[index1][index2] = array[index1][index2].__excludeArrayAtIndex__(value)
            let index2 = content.arg(0).arg(1);
            content.set_arg(0, content.arg(0).arg(0)); //array[index1]
            let value = content.arg(2);

            if compiler.ast_contains_random(&index2)? || compiler.ast_contains_random(&content.arg(0))? {
                return Err(compiler.error("Cannot delete from 2d array with a random index", None));
            }

            let array_idx1 = content.arg(0);
            let new_value = compiler.parse_opy_macro("$arrayIdx1.slice(0, $idx2).concat([[elem for elem, i in $arrayIdx1[$idx2] if i != $value]]).concat($arrayIdx1.slice($idx2+1))", &["$arrayIdx1", "$idx2", "$value"], &[content.arg(0), index2, value], MacroCacheScope::Global)?;
            return compiler.ast_args("__assignTo__", vec![array_idx1, new_value]);
        }
    }
    Ok(content)
}
