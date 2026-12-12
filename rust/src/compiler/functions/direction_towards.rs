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

//! Port of src/compiler/functions/directionTowards.ts.

use crate::prelude::*;
use crate::utils::ast::num_value;

pub fn direction_towards(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if compiler.enable_optimization.get() {
        let a = content.arg(0);
        let b = content.arg(1);
        if a.is("vect") && a.args().iter().all(|arg| num_value(arg).is_some()) && b.is("vect") && b.args().iter().all(|arg| num_value(arg).is_some()) {
            let v1: Vec<f64> = a.args().iter().map(|arg| num_value(arg).unwrap()).collect();
            let v2: Vec<f64> = b.args().iter().map(|arg| num_value(arg).unwrap()).collect();
            let (x1, y1, z1) = (v1[0], v1[1], v1[2]);
            let (x2, y2, z2) = (v2[0], v2[1], v2[2]);
            return compiler.ast_args("normalize", vec![compiler.get_ast_for_vector(x2 - x1, y2 - y1, z2 - z1)]);
        }
    }

    Ok(content.clone())
}
