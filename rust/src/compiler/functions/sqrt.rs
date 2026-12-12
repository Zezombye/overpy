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

//! Port of src/compiler/functions/sqrt.ts.

use crate::prelude::*;
use crate::utils::ast::are_asts_always_equal;

pub fn sqrt(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if compiler.enable_optimization.get() {
        if content.arg(0).is("__number__") {
            //Use ||0 to return 0 in case of NaN (if the number is negative)
            let result = content.arg(0).arg(0).num_value().sqrt();
            //JS: `x || 0` also turns -0 into 0
            return Ok(compiler.get_ast_for_number(if result.is_nan() || result == 0.0 { 0.0 } else { result }));
        }
        if content.arg(0).is("dotProduct") && are_asts_always_equal(&content.arg(0).arg(0), &content.arg(0).arg(1)) {
            //sqrt(dotProduct(A, A)) -> magnitude(A)
            return compiler.ast_args("magnitude", vec![content.arg(0).arg(0)]);
        }
    }

    Ok(content.clone())
}
