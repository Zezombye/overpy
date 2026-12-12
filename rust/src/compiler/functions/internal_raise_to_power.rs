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

//! Port of src/compiler/functions/__raiseToPower__.ts.

use crate::prelude::*;

/// `Math.pow(x, y)`: differs from `f64::powf` for a NaN exponent and for (+-1) ** (+-Infinity), which are NaN in JS.
fn js_pow(x: f64, y: f64) -> f64 {
    if y.is_nan() {
        return f64::NAN;
    }
    if y.is_infinite() && x.abs() == 1.0 {
        return f64::NAN;
    }
    x.powf(y)
}

pub fn internal_raise_to_power(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if compiler.enable_optimization.get() {
        //If both arguments are numbers, return their power.
        if content.arg(0).is("__number__") && content.arg(1).is("__number__") {
            if content.arg(0).arg(0).num_value() < 0.0 {
                return Ok(compiler.get_ast_for_0());
            }
            let result = js_pow(content.arg(0).arg(0).num_value(), content.arg(1).arg(0).num_value());
            if result.abs() <= NUMBER_LIMIT {
                return Ok(compiler.get_ast_for_number(result));
            }
        }

        //A**1 -> A
        if content.arg(1).is("__number__") && content.arg(1).arg(0).num_value() == 1.0 {
            return Ok(content.arg(0));
        }

        //0**A -> 0
        if content.arg(0).is("__number__") && content.arg(0).arg(0).num_value() == 0.0 {
            return Ok(compiler.get_ast_for_0());
        }

        //1**A -> 1
        if content.arg(0).is("__number__") && content.arg(0).arg(0).num_value() == 1.0 {
            return Ok(content.arg(0));
        }

        //negative number ** A -> 0
        if !content.arg(0).type_is("Value") && compiler.is_type_suitable(&Type::name("signed float"), &content.arg(0).type_(), true)? {
            return Ok(compiler.get_ast_for_0());
        }
    }

    Ok(content.clone())
}
