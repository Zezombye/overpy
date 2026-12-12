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

//! Port of src/compiler/functions/hudText.ts.

use crate::prelude::*;

pub fn hud_text(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if content.arg(4).is("ACTUALLY_LEFT") {
        if !content.arg(2).is("null") {
            let header = compiler.get_ast_for_custom_string("{}{}", vec![content.arg(2), compiler.get_ast_for_fuckton_of_spaces()?])?;
            content.set_arg(2, header);
        } else if !content.arg(3).is("null") {
            let subheader = compiler.get_ast_for_custom_string("{}{}", vec![content.arg(3), compiler.get_ast_for_fuckton_of_spaces()?])?;
            content.set_arg(3, subheader);
        } else {
            //hud header only, so don't put spaces in the header
            content.set_arg(3, compiler.get_ast_for_fuckton_of_spaces()?);
        }
        content.arg(4).set_name("LEFT");
    }

    if compiler.enable_optimization.get() {
        //Empty strings are equivalent to null
        for i in 1..=3 {
            if content.arg(i).is("__customString__") && content.arg(i).arg(0).is("") {
                content.set_arg(i, compiler.get_ast_for_null());
            }
        }

        if content.arg(1).is("null") && content.arg(2).is("null") && content.arg(3).is("null") {
            //Hud texts with all null texts do nothing (not even empty space)
            return Ok(compiler.get_ast_for_useless_instruction());
        }

        if compiler.optimize_for_size.get() {
            //Nullify the colors for null texts
            if content.arg(1).is("null") {
                content.set_arg(6, compiler.get_ast_for_null());
            }
            if content.arg(2).is("null") {
                content.set_arg(7, compiler.get_ast_for_null());
            }
            if content.arg(3).is("null") {
                content.set_arg(8, compiler.get_ast_for_null());
            }
        }
    }
    //console.log(compiler)
    compiler.warn_on_dark_color(&content.arg(6))?;
    compiler.warn_on_dark_color(&content.arg(7))?;
    compiler.warn_on_dark_color(&content.arg(8))?;
    Ok(content.clone())
}
