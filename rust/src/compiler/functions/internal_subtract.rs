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

//! Port of src/compiler/functions/__subtract__.ts.

use crate::prelude::*;
use crate::utils::ast::{are_asts_always_equal, num_value};

pub fn internal_subtract(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    //Check if we are subtracting both numbers, or both vectors.
    //If not, throw a type warning.
    /*if (!compiler.isTypeSuitable(content.args[0].type, content.args[1].type) && !compiler.isTypeSuitable(content.args[1].type, content.args[0].type)) {
        compiler.warn("w_type_check", compiler.getTypeCheckFailedMessage(content, 1, content.args[0].type, content.args[1]));
        //return content;
    }*/

    if compiler.enable_optimization.get() {
        //If both arguments are numbers, return their subtraction.
        if content.arg(0).is("__number__") && content.arg(1).is("__number__") {
            let result = content.arg(0).arg(0).num_value() - content.arg(1).arg(0).num_value();
            if result.abs() <= NUMBER_LIMIT {
                return Ok(compiler.get_ast_for_number(result));
            }
        }

        //A-0 -> A
        if content.arg(1).is("__number__") && content.arg(1).arg(0).num_value() == 0.0 {
            return Ok(content.arg(0));
        }

        //A - vect(0,0,0) -> A
        if content.arg(1).is("vect")
            && content.arg(1).arg(0).is("__number__")
            && content.arg(1).arg(0).arg(0).num_value() == 0.0
            && content.arg(1).arg(1).is("__number__")
            && content.arg(1).arg(1).arg(0).num_value() == 0.0
            && content.arg(1).arg(2).is("__number__")
            && content.arg(1).arg(2).arg(0).num_value() == 0.0
        {
            return Ok(content.arg(0));
        }

        //A-A -> A*0
        //We cannot convert that to 0 because it can be a vector
        if are_asts_always_equal(&content.arg(0), &content.arg(1)) {
            return compiler.ast_args("__multiply__", vec![content.arg(0), compiler.get_ast_for_0()]);
        }

        //Check if both arguments are vectors containing numbers.
        if content.arg(0).is("vect") && content.arg(0).args().iter().all(|arg| num_value(arg).is_some()) && content.arg(1).is("vect") && content.arg(1).args().iter().all(|arg| num_value(arg).is_some()) {
            let (a, b) = (content.arg(0), content.arg(1));
            return compiler.ast_args(
                "vect",
                vec![
                    compiler.get_ast_for_number(a.arg(0).arg(0).num_value() - b.arg(0).arg(0).num_value()),
                    compiler.get_ast_for_number(a.arg(1).arg(0).num_value() - b.arg(1).arg(0).num_value()),
                    compiler.get_ast_for_number(a.arg(2).arg(0).num_value() - b.arg(2).arg(0).num_value()),
                ],
            );
        }
    }

    Ok(content.clone())
}
