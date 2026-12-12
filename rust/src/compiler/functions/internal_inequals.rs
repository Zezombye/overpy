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

//! Port of src/compiler/functions/__inequals__.ts.

use crate::prelude::*;
use crate::utils::ast::{are_asts_always_equal, ast_is_literal, is_definitely_falsy};

pub fn internal_inequals(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if compiler.enable_optimization.get() {
        //If both arguments are numbers, return their comparison.
        if content.arg(0).is("__number__") && content.arg(1).is("__number__") {
            return Ok(compiler.get_ast_for_bool(content.arg(0).arg(0).num_value() != content.arg(1).arg(0).num_value()));
        }

        //A != A -> true
        if are_asts_always_equal(&content.arg(0), &content.arg(1)) {
            return Ok(compiler.get_ast_for_false());
        }

        //literal != literal -> true (we already checked if they are equal)
        if ast_is_literal(&content.arg(0), compiler)? && ast_is_literal(&content.arg(1), compiler)? {
            return Ok(compiler.get_ast_for_true());
        }

        //A != falsy -> A if A is bool or if bool is expected
        if is_definitely_falsy(&content.arg(1)) && compiler.is_type_suitable(&Type::name("bool"), &content.arg(0).type_(), false)? /*|| compiler.isTypeSuitable("bool", content.expectedType)*/ {
            return Ok(content.arg(0));
        }
        if is_definitely_falsy(&content.arg(0)) && compiler.is_type_suitable(&Type::name("bool"), &content.arg(1).type_(), false)? /*|| compiler.isTypeSuitable("bool", content.expectedType)*/ {
            return Ok(content.arg(1));
        }

        //A != true -> not A if A is bool
        if content.arg(1).is("true") && compiler.is_type_suitable(&Type::name("bool"), &content.arg(0).type_(), false)? {
            return compiler.ast_args("__not__", vec![content.arg(0)]);
        }
        if content.arg(0).is("true") && compiler.is_type_suitable(&Type::name("bool"), &content.arg(1).type_(), false)? {
            return compiler.ast_args("__not__", vec![content.arg(1)]);
        }
    }
    Ok(content.clone())
}
