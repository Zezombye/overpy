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

//! Port of src/compiler/functions/__modulo__.ts.

use crate::prelude::*;
use crate::utils::ast::are_asts_always_equal;

pub fn internal_modulo(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if compiler.enable_optimization.get() {
        //If both arguments are numbers, return their modulo.
        if content.arg(0).is("__number__") && content.arg(1).is("__number__") {
            //The f64 remainder has the same semantics as the JS % operator (sign of the dividend).
            return Ok(compiler.get_ast_for_number(content.arg(0).arg(0).num_value() % content.arg(1).arg(0).num_value().abs()));
        }

        //A%A -> 0
        if are_asts_always_equal(&content.arg(0), &content.arg(1)) {
            return Ok(compiler.get_ast_for_0());
        }

        //A%0 = 0%A = 0
        if (content.arg(0).is("__number__") && content.arg(0).arg(0).num_value() == 0.0) || (content.arg(1).is("__number__") && content.arg(1).arg(0).num_value() == 0.0) {
            return Ok(compiler.get_ast_for_0());
        }
    }

    Ok(content.clone())
}
