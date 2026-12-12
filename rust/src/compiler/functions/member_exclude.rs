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

//! Port of src/compiler/functions/.exclude.ts.

use crate::prelude::*;
use crate::utils::ast::{are_asts_always_equal, ast_is_literal};

/// `asts.every(x => astIsLiteral(x))` (stops at the first non-literal, like the JS `every`).
fn all_asts_are_literals(asts: &[Ast], compiler: &OverPyCompiler) -> OpyResult<bool> {
    for x in asts {
        if !ast_is_literal(x, compiler)? {
            return Ok(false);
        }
    }
    Ok(true)
}

pub fn member_exclude(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if compiler.enable_optimization.get() {
        if content.arg(0).is("__array__") {
            if ast_is_literal(&content.arg(1), compiler)? {
                //If the second argument is a literal, we can just remove it from the array (literals cannot be arrays)
                let excluded = content.arg(1);
                let filtered: Vec<Ast> = content.arg(0).args().into_iter().filter(|x| !are_asts_always_equal(x, &excluded)).collect();
                content.arg(0).set_args(filtered);
                //However, we can only remove the .exclude if only literals are involved, as otherwise we cannot predict the result of all comparisons
                if all_asts_are_literals(&content.arg(0).args(), compiler)? {
                    return Ok(content.arg(0));
                }
            }
            if content.arg(1).is("__array__") {
                //If the second argument is an array, we can just remove its elements from the first array
                let excluded = content.arg(1).args();
                let filtered: Vec<Ast> = content.arg(0).args().into_iter().filter(|x| !excluded.iter().any(|y| are_asts_always_equal(x, y))).collect();
                content.arg(0).set_args(filtered);
                //However, we can only remove the .exclude if only literals are involved, as otherwise we cannot predict the result of all comparisons
                if all_asts_are_literals(&content.arg(0).args(), compiler)? && all_asts_are_literals(&content.arg(1).args(), compiler)? {
                    return Ok(content.arg(0));
                }
                //We can remove the literals from the second array, as we know that they are not in the first array
                let mut remaining: Vec<Ast> = Vec::new();
                for x in content.arg(1).args() {
                    if !ast_is_literal(&x, compiler)? {
                        remaining.push(x);
                    }
                }
                content.arg(1).set_args(remaining);
            }
        }
    }

    Ok(content.clone())
}
