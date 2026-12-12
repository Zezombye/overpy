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

//! Port of src/compiler/functions/crossProduct.ts.

use crate::prelude::*;
use crate::utils::ast::num_value;

pub fn cross_product(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if compiler.enable_optimization.get() {
        let a = content.arg(0);
        let b = content.arg(1);
        if a.is("vect") && a.args().iter().all(|arg| num_value(arg).is_some()) && b.is("vect") && b.args().iter().all(|arg| num_value(arg).is_some()) {
            let ax = a.arg(0).arg(0).num_value();
            let ay = a.arg(1).arg(0).num_value();
            let az = a.arg(2).arg(0).num_value();
            let bx = b.arg(0).arg(0).num_value();
            let by = b.arg(1).arg(0).num_value();
            let bz = b.arg(2).arg(0).num_value();

            return Ok(compiler.get_ast_for_vector(ay * bz - az * by, az * bx - ax * bz, ax * by - ay * bx));
        }
    }

    Ok(content.clone())
}
