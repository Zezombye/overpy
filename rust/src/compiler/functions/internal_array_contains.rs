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

//! Port of src/compiler/functions/__arrayContains__.ts.

use crate::prelude::*;
use crate::utils::ast::{are_asts_always_equal, ast_is_literal};

pub fn internal_array_contains(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if compiler.enable_optimization.get() {
        if content.arg(0).is("__array__") {
            //Check if the value is in the array
            let value = content.arg(1);
            if content.arg(0).args().iter().any(|x| are_asts_always_equal(x, &value)) {
                return Ok(compiler.get_ast_for_true());
            }
            if ast_is_literal(&content.arg(1), compiler)? {
                //Remove the literal values, as we know that they are not equal to the compared value
                let mut remaining: Vec<Ast> = Vec::new();
                for x in content.arg(0).args() {
                    if !ast_is_literal(&x, compiler)? {
                        remaining.push(x);
                    }
                }
                content.arg(0).set_args(remaining);
            }

            if content.arg(0).nb_args() == 0 {
                return Ok(compiler.get_ast_for_false());
            }
            if content.arg(0).nb_args() == 1 {
                //If the array has only one element, we can just return a comparison
                //Note that A in B -> A == B and not B == A. This is checked because vect(0,0,0) == [][0], [][0] != vect(0,0,0), and vect(0,0,0) in [[][0]] is true.
                //And note that __arrayContains__ has the array first.
                return compiler.ast_args("__equals__", vec![content.arg(1), content.arg(0).arg(0)]);
            }
        }
    }

    Ok(content.clone())
}
