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

//! Port of src/compiler/functions/acosDeg.ts.

use crate::prelude::*;

/// `Math.max(-1, Math.min(1, x))` (NaN is propagated, unlike f64::min/max).
fn js_clamp_to_unit(x: f64) -> f64 {
    if x.is_nan() {
        return x;
    }
    x.min(1.0).max(-1.0)
}

pub fn acos_deg(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if compiler.enable_optimization.get() {
        if content.arg(0).is("__number__") {
            let v = content.arg(0).arg(0).num_value();
            return Ok(compiler.get_ast_for_number(js_clamp_to_unit(v).acos() * (std::f64::consts::PI / 180.0)));
        }
    }

    Ok(content.clone())
}
