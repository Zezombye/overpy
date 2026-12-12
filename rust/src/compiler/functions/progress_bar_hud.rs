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

//! Port of src/compiler/functions/progressBarHud.ts.

use crate::prelude::*;
use crate::utils::ast::is_definitely_falsy;

pub fn progress_bar_hud(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if content.arg(4).is("ACTUALLY_LEFT") {
        if !content.arg(2).is("null") {
            let text = compiler.get_ast_for_custom_string("{}{}", vec![content.arg(2), compiler.get_ast_for_fuckton_of_spaces()?])?;
            content.set_arg(2, text);
        }
    }
    if compiler.enable_optimization.get() && compiler.optimize_for_size.get() {
        //Set color to null if empty progress bar or empty text
        if is_definitely_falsy(&content.arg(1)) {
            content.set_arg(5, compiler.get_ast_for_null());
        }
        if is_definitely_falsy(&content.arg(2)) {
            content.set_arg(6, compiler.get_ast_for_null());
        }
    }

    compiler.warn_on_dark_color(&content.arg(5))?;
    compiler.warn_on_dark_color(&content.arg(6))?;
    Ok(content.clone())
}
