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

//! Port of src/compiler/functions/min.ts.

use crate::prelude::*;

/// `Math.min(...values)` (NaN if any value is NaN, -0 is smaller than +0, +Infinity for no values).
fn js_math_min(values: &[f64]) -> f64 {
    let mut result = f64::INFINITY;
    for &v in values {
        if v.is_nan() {
            return f64::NAN;
        }
        if v < result || (v == 0.0 && result == 0.0 && v.is_sign_negative()) {
            result = v;
        }
    }
    result
}

pub fn min(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if compiler.enable_optimization.get() {
        let numbers: Vec<f64> = content.args().iter().filter(|arg| arg.is("__number__")).map(|arg| arg.arg(0).num_value()).collect();
        if numbers.len() == content.nb_args() {
            return Ok(compiler.get_ast_for_number(js_math_min(&numbers)));
        }
        let min_number = js_math_min(&numbers);
        let filtered_args: Vec<Ast> = content.args().into_iter().filter(|x| !x.is("__number__") || x.arg(0).num_value() == min_number).collect();
        content.set_args(filtered_args);
    }

    if content.nb_args() > 2 {
        let first_arg = content.arg(0);
        let rest = compiler.ast_args("min", content.args()[1..].to_vec())?;
        let rest = min(&rest, compiler)?;
        return compiler.ast_args("min", vec![first_arg, rest]);
    }

    Ok(content.clone())
}
