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

//! Port of src/compiler/functions/.format.ts.

use crate::prelude::*;

pub fn member_format(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if content.arg(0).is("__translatedString__") {
        let args = content.args();
        return compiler.get_ast_for_translated_string(&args[0], &args[1..]);
    }
    Err(compiler.error(&format!("Unexpected function '{}' for custom string, please report to Zezombye", content.name()), None))
}
