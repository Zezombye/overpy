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

//! Port of src/compiler/functions/__gamemode__.ts.

use crate::prelude::*;

pub fn internal_gamemode(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    let gamemode = content.arg(0).name();
    if g().constant_values["GamemodeLiteral"][gamemode.as_str()].get_truthy("onlyInOw1") {
        return Err(compiler.error(&format!("The gamemode '{}' is not available in OW2", gamemode), Some(&content.arg(0).file_stack())));
    }

    Ok(content.clone())
}
