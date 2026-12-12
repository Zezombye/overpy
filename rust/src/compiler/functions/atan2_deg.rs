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

//! Port of src/compiler/functions/atan2Deg.ts.

use crate::prelude::*;

pub fn atan2_deg(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if compiler.enable_optimization.get() {
        if content.arg(0).is("__number__") && content.arg(1).is("__number__") {
            //Math.atan2(y, x)
            let a = content.arg(0).arg(0).num_value();
            let b = content.arg(1).arg(0).num_value();
            return Ok(compiler.get_ast_for_number(a.atan2(b) * (std::f64::consts::PI / 180.0)));
        }
    }

    Ok(content.clone())
}
