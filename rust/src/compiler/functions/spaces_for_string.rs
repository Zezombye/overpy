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

//! Port of src/compiler/functions/spacesForString.ts.

use crate::compiler::functions::spaces_for_length::spaces_for_length;
use crate::compiler::functions::str_visual_length::str_visual_length;
use crate::prelude::*;

pub fn spaces_for_string(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if content.arg(0).is("__translatedString__") {
        return compiler.get_ast_for_translated_string(&content.arg(0), &[]);
    }
    let visual_length = str_visual_length(content, compiler)?;
    spaces_for_length(&compiler.ast_args("spacesForLength", vec![visual_length])?, compiler)
}
