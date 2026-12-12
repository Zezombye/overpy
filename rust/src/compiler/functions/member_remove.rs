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

//! Port of src/compiler/functions/.remove.ts.

use crate::prelude::*;

pub fn member_remove(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    //That way we don't duplicate the code for 2d/3d array accesses
    if !compiler.ast_contains_random(&content.arg(0))? {
        let exclude = compiler.ast_args(".exclude", vec![content.arg(0), content.arg(1)])?;
        return compiler.ast_args("__assignTo__", vec![content.arg(0), exclude]);
    }
    let operation = compiler.ast_typed("__removeFromArrayByValue__", "__Operation__")?;
    compiler.ast_args("__modifyVar__", vec![content.arg(0), operation, content.arg(1)])
}
