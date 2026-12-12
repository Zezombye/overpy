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

//! Port of src/compiler/functions/log.ts.

use crate::prelude::*;

pub fn log(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    //log(x) = (10000 * (x ** (0.0001) - 1))
    if content.arg(1).is("__number__") && content.arg(1).arg(0).num_value() == std::f64::consts::E {
        //log(e) = 1
        if compiler.enable_optimization.get() && content.arg(0).is("__number__") {
            return Ok(compiler.get_ast_for_number(content.arg(0).arg(0).num_value().ln()));
        }
        compiler.parse_opy_macro("10000 * ($nb1 ** 0.0001 - 1)", &["$nb1"], &content.args(), MacroCacheScope::Global)
    } else {
        compiler.parse_opy_macro("log($nb1) / log($nb2)", &["$nb1", "$nb2"], &content.args(), MacroCacheScope::Global)
    }
}
