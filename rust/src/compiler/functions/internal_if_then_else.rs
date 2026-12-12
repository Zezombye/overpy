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

//! Port of src/compiler/functions/__ifThenElse__.ts.

use crate::prelude::*;
use crate::utils::ast::{are_asts_always_equal, is_definitely_falsy, is_definitely_truthy};

pub fn internal_if_then_else(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if compiler.enable_optimization.get() {
        //ifThenElse(true, A, B) -> A
        if is_definitely_truthy(&content.arg(0)) {
            return Ok(content.arg(1));
        }
        //ifThenElse(false, A, B) -> B
        if is_definitely_falsy(&content.arg(0)) {
            return Ok(content.arg(2));
        }
        //ifThenElse(A, B, B) -> B
        if are_asts_always_equal(&content.arg(1), &content.arg(2)) {
            return Ok(content.arg(1));
        }
        //ifThenElse(not A, B, C) -> ifThenElse(A, C, B)
        if content.arg(0).is("__not__") {
            let tmp = content.arg(1);
            content.set_arg(1, content.arg(2));
            content.set_arg(2, tmp);
            content.set_arg(0, content.arg(0).arg(0));
        }
    }
    Ok(content.clone())
}
