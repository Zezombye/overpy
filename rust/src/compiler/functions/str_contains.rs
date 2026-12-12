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

//! Port of src/compiler/functions/strContains.ts.

use crate::prelude::*;

pub fn str_contains(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if compiler.enable_optimization.get() {
        let a = content.arg(0);
        let b = content.arg(1);
        if a.is("__customString__") && b.is("__customString__") && a.nb_args() == 1 && b.nb_args() == 1 {
            // If both strings are static and do not contain formatters, we can optimize
            let str1 = a.arg(0).name();
            let str2 = b.arg(0).name();
            return Ok(compiler.get_ast_for_bool(str1.contains(str2.as_str())));
        }
    }

    Ok(content.clone())
}
