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

//! Port of src/compiler/functions/magnitude.ts.

use crate::prelude::*;
use crate::utils::ast::num_value;

pub fn magnitude(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if compiler.enable_optimization.get() {
        if content.arg(0).is("vect") {
            let values: Vec<Option<f64>> = content.arg(0).args().iter().map(num_value).collect();
            if let (Some(x), Some(y), Some(z)) = (values[0], values[1], values[2]) {
                return Ok(compiler.get_ast_for_number((x.powi(2) + y.powi(2) + z.powi(2)).sqrt()));
            }
        }
    }

    Ok(content.clone())
}
