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

//! Port of src/compiler/functions/__all__.ts.

use crate::prelude::*;
use crate::utils::ast::{is_definitely_falsy, is_definitely_truthy};

pub fn internal_all(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if compiler.enable_optimization.get() {
        //[].all(...) -> true
        if content.arg(0).is("__array__") && content.arg(0).nb_args() == 0 {
            return Ok(compiler.get_ast_for_true());
        }
        //.all(truthy) -> true
        if !compiler.ast_contains_functions(&content.arg(1), &["__currentArrayElement__", "__currentArrayIndex__"], false, None)? && is_definitely_truthy(&content.arg(1)) {
            return Ok(compiler.get_ast_for_true());
        }
        //.all(falsy) -> not len(array)
        if !compiler.ast_contains_functions(&content.arg(1), &["__currentArrayElement__", "__currentArrayIndex__"], false, None)? && is_definitely_falsy(&content.arg(1)) {
            let len = compiler.ast_args("len", vec![content.arg(0)])?;
            return compiler.ast_args("__not__", vec![len]);
        }
    }
    Ok(content.clone())
}
