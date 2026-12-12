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

//! Port of src/compiler/functions/__add__.ts.

use crate::prelude::*;
use crate::utils::ast::{are_asts_always_equal, num_value};

pub fn internal_add(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    //Check if we are adding both numbers, or both vectors.
    //If not, throw a type warning.
    /*if (!compiler.isTypeSuitable(content.args[0].type, content.args[1].type) && !compiler.isTypeSuitable(content.args[1].type, content.args[0].type)) {
        compiler.warn("w_type_check", compiler.getTypeCheckFailedMessage(content, 1, content.args[0].type, content.args[1]));
        //return content;
    }*/
    //The w_type_check warning is suppressed for now, so throw another warning if the user is attempting to concatenate strings with "+".
    if compiler.is_type_suitable(&Type::name("String"), &content.arg(0).type_(), false)? || compiler.is_type_suitable(&Type::name("String"), &content.arg(1).type_(), false)? {
        compiler.warn("w_string_concat", "The '+' operator cannot be used to concatenate strings. Use the .format() function or f-strings.", None);
    }

    if compiler.enable_optimization.get() {
        //If both arguments are numbers, return their addition.
        if content.arg(0).is("__number__") && content.arg(1).is("__number__") {
            let result = content.arg(0).arg(0).num_value() + content.arg(1).arg(0).num_value();
            if result.abs() <= NUMBER_LIMIT {
                return Ok(compiler.get_ast_for_number(result));
            }
        }

        //If one of the arguments is 0, return the other argument.
        //Non-strict optimization, as it could be used to cast to number.
        if !compiler.optimize_strict.get() {
            if content.arg(0).is("__number__") && content.arg(0).arg(0).num_value() == 0.0 {
                return Ok(content.arg(1));
            }
            if content.arg(1).is("__number__") && content.arg(1).arg(0).num_value() == 0.0 {
                return Ok(content.arg(0));
            }
        }

        //If one of the argument is vect(0,0,0), return the other argument.
        if !compiler.optimize_strict.get() {
            if content.arg(0).is("vect") && content.arg(0).args().iter().all(|arg| num_value(arg) == Some(0.0)) {
                return Ok(content.arg(1));
            }
            if content.arg(1).is("vect") && content.arg(1).args().iter().all(|arg| num_value(arg) == Some(0.0)) {
                return Ok(content.arg(0));
            }
        }

        //A+A -> 2*A
        if are_asts_always_equal(&content.arg(0), &content.arg(1)) {
            return compiler.ast_args("__multiply__", vec![compiler.get_ast_for_2(), content.arg(0)]);
        }

        //Check if both arguments are vectors containing numbers.
        if content.arg(0).is("vect") && content.arg(0).args().iter().all(|arg| num_value(arg).is_some()) && content.arg(1).is("vect") && content.arg(1).args().iter().all(|arg| num_value(arg).is_some()) {
            let (a, b) = (content.arg(0), content.arg(1));
            return compiler.ast_args(
                "vect",
                vec![
                    compiler.get_ast_for_number(a.arg(0).arg(0).num_value() + b.arg(0).arg(0).num_value()),
                    compiler.get_ast_for_number(a.arg(1).arg(0).num_value() + b.arg(1).arg(0).num_value()),
                    compiler.get_ast_for_number(a.arg(2).arg(0).num_value() + b.arg(2).arg(0).num_value()),
                ],
            );
        }
    }

    Ok(content.clone())
}
