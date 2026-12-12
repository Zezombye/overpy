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

//! Port of src/compiler/functions/.startForcingOutlineFor.ts.

use crate::prelude::*;
use crate::utils::ast::is_definitely_falsy;

pub fn member_start_forcing_outline_for(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if compiler.enable_optimization.get() {
        if is_definitely_falsy(&content.arg(2)) {
            content.set_arg(3, compiler.get_ast_for_null());
        }
    }
    Ok(content.clone())
}
