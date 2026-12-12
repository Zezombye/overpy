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

//! Port of src/compiler/functions/createProgressBarInWorldText.ts.

use crate::prelude::*;
use crate::utils::ast::is_definitely_falsy;

pub fn create_progress_bar_in_world_text(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if compiler.enable_optimization.get() && compiler.optimize_for_size.get() {
        //Set color to null if empty progress bar or empty text
        if is_definitely_falsy(&content.arg(1)) {
            content.set_arg(6, compiler.get_ast_for_null());
        }
        if is_definitely_falsy(&content.arg(2)) {
            content.set_arg(7, compiler.get_ast_for_null());
        }
    }

    compiler.warn_on_dark_color(&content.arg(6))?;
    compiler.warn_on_dark_color(&content.arg(7))?;

    Ok(content.clone())
}
