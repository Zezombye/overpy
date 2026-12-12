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

//! Port of src/compiler/functions/.concat.ts.

use crate::prelude::*;
use crate::utils::ast::ast_is_literal;

pub fn member_concat(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if compiler.enable_optimization.get() {
        if content.arg(0).is("__array__") {
            if ast_is_literal(&content.arg(1), compiler)? {
                //If the second argument is a literal, we can just append it to the array (literals cannot be arrays)
                let array = content.arg(0);
                array.push_arg(content.arg(1));
                return Ok(array);
            }
            if content.arg(1).is("__array__") {
                //If the second argument is an array, we can just append its elements to the first array
                let array = content.arg(0);
                let elements = content.arg(1).args();
                for element in elements {
                    array.push_arg(element);
                }
                return Ok(array);
            }
        }
    }

    Ok(content.clone())
}
