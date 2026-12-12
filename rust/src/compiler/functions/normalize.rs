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

//! Port of src/compiler/functions/normalize.ts.

use crate::prelude::*;
use crate::utils::ast::num_value;

pub fn normalize(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if compiler.enable_optimization.get() {
        if content.arg(0).is("vect") {
            let values: Vec<Option<f64>> = content.arg(0).args().iter().map(num_value).collect();
            if let (Some(x), Some(y), Some(z)) = (values[0], values[1], values[2]) {
                let magnitude = (x.powi(2) + y.powi(2) + z.powi(2)).sqrt();
                if magnitude == 0.0 {
                    return Ok(compiler.get_ast_for_null_vector());
                }
                return Ok(compiler.get_ast_for_vector(x / magnitude, y / magnitude, z / magnitude));
            }
        } else if content.arg(0).is("vectorTowards") {
            return compiler.ast_args("directionTowards", vec![content.arg(0).arg(0), content.arg(0).arg(1)]);
        }
    }

    Ok(content.clone())
}
