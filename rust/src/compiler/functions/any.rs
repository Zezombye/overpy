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

//! Port of src/compiler/functions/any.ts.

use crate::prelude::*;

pub fn any(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if content.arg(0).is("__mappedArray__") {
        compiler.ast_args("__any__", vec![content.arg(0).arg(0), content.arg(0).arg(1)])
    } else {
        compiler.ast_args("__any__", vec![content.arg(0), compiler.ast0("__currentArrayElement__")?])
    }
}
