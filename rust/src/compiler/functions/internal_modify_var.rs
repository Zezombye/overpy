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

//! Port of src/compiler/functions/__modifyVar__.ts.

use crate::prelude::*;

pub fn internal_modify_var(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    let op_name = content.arg(1).name();
    if op_name == "min" || op_name == "max" {
        content.arg(1).set_name(format!("__{}__", op_name));
    }

    if compiler.enable_optimization.get() {
        match op_name.as_str() {
            "__add__" | "__subtract__" => {
                if !compiler.optimize_strict.get() {
                    if content.arg(2).is("__number__") && content.arg(2).arg(0).num_value() == 0.0 {
                        return Ok(compiler.get_ast_for_useless_instruction());
                    }
                }
            }
            "__multiply__" | "__divide__" | "__raiseToPower__" => {
                if !compiler.optimize_strict.get() {
                    if content.arg(2).is("__number__") && content.arg(2).arg(0).num_value() == 1.0 {
                        return Ok(compiler.get_ast_for_useless_instruction());
                    }
                }
            }
            _ => {}
        }
    }

    Ok(content.clone())
}
