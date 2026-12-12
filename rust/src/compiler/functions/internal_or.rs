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

//! Port of src/compiler/functions/__or__.ts.

use crate::prelude::*;
use crate::utils::ast::{are_asts_always_equal, is_definitely_falsy, is_definitely_truthy};

pub fn internal_or(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if compiler.enable_optimization.get() {
        //falsy or A -> A
        if is_definitely_falsy(&content.arg(0)) {
            return Ok(content.arg(1));
        }
        //A or falsy -> A (only if non-strict optimization, as A could be falsy too, in which case the second argument must be returned)
        if !compiler.optimize_strict.get() && is_definitely_falsy(&content.arg(1)) {
            return Ok(content.arg(0));
        }
        //truthy or A -> truthy
        if is_definitely_truthy(&content.arg(0)) {
            return Ok(content.arg(0));
        }
        //A or truthy -> truthy, but only if non-strict optimization, as A could be truthy too, in which case A must be returned
        if !compiler.optimize_strict.get() && is_definitely_truthy(&content.arg(1)) {
            return Ok(content.arg(1));
        }
        //A or A -> A
        if are_asts_always_equal(&content.arg(0), &content.arg(1)) {
            return Ok(content.arg(0));
        }
        //A or not A -> true
        if !compiler.optimize_strict.get() && content.arg(1).is("__not__") && are_asts_always_equal(&content.arg(0), &content.arg(1).arg(0)) {
            return Ok(compiler.get_ast_for_true());
        }
        //(not A) or A -> true
        if !compiler.optimize_strict.get() && content.arg(0).is("__not__") && are_asts_always_equal(&content.arg(0).arg(0), &content.arg(1)) {
            return Ok(compiler.get_ast_for_true());
        }
        //not A or not B -> not (A and B)
        if content.arg(0).is("__not__") && content.arg(1).is("__not__") {
            let and = compiler.ast_args("__and__", vec![content.arg(0).arg(0), content.arg(1).arg(0)])?;
            return compiler.ast_args("__not__", vec![and]);
        }
    }
    Ok(content.clone())
}
