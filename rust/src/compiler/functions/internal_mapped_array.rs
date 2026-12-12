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

//! Port of src/compiler/functions/__mappedArray__.ts.

use crate::prelude::*;
use crate::utils::ast::ast_is_in_lambda_function;

pub fn internal_mapped_array(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if ast_is_in_lambda_function(content) {
        return Err(compiler.error("Cannot nest .filter() or .map()", None));
    }
    if compiler.enable_optimization.get() {
        //mapping to current array element -> do nothing to the array
        if content.arg(1).is("__currentArrayElement__") {
            return Ok(content.arg(0));
        }
    }
    Ok(content.clone())
}
