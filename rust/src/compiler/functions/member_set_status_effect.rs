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

//! Port of src/compiler/functions/.setStatusEffect.ts.

use crate::prelude::*;

pub fn member_set_status_effect(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if compiler.enable_optimization.get() {
        if content.arg(2).is("__number__") && content.arg(2).arg(0).num_value() == 0.0 {
            return Ok(compiler.get_ast_for_useless_instruction());
        }
    }
    if content.arg(2).is("__number__") && content.arg(2).arg(0).num_value() == 9999.0 {
        compiler.warn("w_9999", ".setStatusEffect(..., 9999) is not enough because a custom game can last up to 16200 seconds. Use Math.INFINITY or 99999.", None);
    }

    Ok(content.clone())
}
