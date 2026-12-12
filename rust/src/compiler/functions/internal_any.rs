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

//! Port of src/compiler/functions/__any__.ts.

use crate::prelude::*;
use crate::utils::ast::{is_definitely_falsy, is_definitely_truthy};

pub fn internal_any(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if compiler.enable_optimization.get() {
        //[].any(...) -> false
        if content.arg(0).is("__array__") && content.arg(0).nb_args() == 0 {
            return Ok(compiler.get_ast_for_false());
        }
        //.any(falsy) -> false
        if !compiler.ast_contains_functions(&content.arg(1), &["__currentArrayElement__", "__currentArrayIndex__"], false, None)? && is_definitely_falsy(&content.arg(1)) {
            return Ok(compiler.get_ast_for_false());
        }
        //.any(truthy) -> len(array) > 0
        if !compiler.ast_contains_functions(&content.arg(1), &["__currentArrayElement__", "__currentArrayIndex__"], false, None)? && is_definitely_truthy(&content.arg(1)) {
            let len = compiler.ast_args("len", vec![content.arg(0)])?;
            return compiler.ast_args("__greaterThan__", vec![len, compiler.get_ast_for_0()]);
        }
    }
    content.set_name("__any__");
    Ok(content.clone())
}
