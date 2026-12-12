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

//! Port of src/compiler/functions/__negate__.ts.

use crate::prelude::*;

pub fn internal_negate(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if compiler.enable_optimization.get() {
        if content.arg(0).name_in(&["__multiply__", "__divide__"]) {
            //Apply the negate on a number if that number is literal.
            //Eg: "-3*5" is will be "(-3)*5".
            if content.arg(0).arg(0).is("__number__") {
                content.arg(0).set_arg(0, compiler.get_ast_for_number(-content.arg(0).arg(0).arg(0).num_value()));
                return Ok(content.arg(0));
            } else if content.arg(0).arg(1).is("__number__") {
                //Note: the TS code accesses content.args[1], which does not exist (__negate__ has a single argument), so it throws a TypeError. Kept as is (panics).
                content.arg(1).set_arg(0, compiler.get_ast_for_number(-content.arg(1).arg(0).arg(0).num_value()));
                return Ok(content.arg(0));
            }
        } else if content.arg(0).is("__modulo__") && content.arg(0).arg(0).is("__number__") {
            content.arg(0).set_arg(0, compiler.get_ast_for_number(-content.arg(0).arg(0).arg(0).num_value()));
            return Ok(content.arg(0));
        } else if content.arg(0).is("vect") {
            //Check if it is a vector containing only numbers.
            if content.arg(0).arg(0).is("__number__") && content.arg(0).arg(1).is("__number__") && content.arg(0).arg(2).is("__number__") {
                let vector = content.arg(0);
                return compiler.ast_args(
                    "vect",
                    vec![
                        compiler.get_ast_for_number(-vector.arg(0).arg(0).num_value()),
                        compiler.get_ast_for_number(-vector.arg(1).arg(0).num_value()),
                        compiler.get_ast_for_number(-vector.arg(2).arg(0).num_value()),
                    ],
                );
            }
        }
    }

    //Do that even if optimization is disabled, so that negative numbers are still able to be generated. It's not really an "optimization" anyway because there is no negate function in the workshop
    if content.arg(0).is("__number__") {
        return Ok(compiler.get_ast_for_number(-content.arg(0).arg(0).num_value()));
    }

    compiler.ast_args("__multiply__", vec![compiler.get_ast_for_minus_1(), content.arg(0)])
}
