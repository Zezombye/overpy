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

//! Port of src/compiler/functions/compress.ts.

use crate::prelude::*;

pub fn compress(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    let compression_info = compiler.prepare_ast_for_compression(&content.arg(0), true)?;
    let compressed_string = compiler.compress_to_string(&compression_info)?;
    compiler.get_ast_for_custom_string(&compressed_string, Vec::new())
}
