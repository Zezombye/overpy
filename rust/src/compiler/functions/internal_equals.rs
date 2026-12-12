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

//! Port of src/compiler/functions/__equals__.ts.

use crate::prelude::*;
use crate::utils::ast::{are_asts_always_equal, ast_is_literal, is_definitely_falsy};

pub fn internal_equals(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if compiler.enable_optimization.get() {
        //If both arguments are numbers, return their comparison.
        if content.arg(0).is("__number__") && content.arg(1).is("__number__") {
            return Ok(compiler.get_ast_for_bool(content.arg(0).arg(0).num_value() == content.arg(1).arg(0).num_value()));
        }

        //A == A -> true
        if are_asts_always_equal(&content.arg(0), &content.arg(1)) {
            return Ok(compiler.get_ast_for_true());
        }

        //literal == literal -> false (we already checked if they are equal)
        if ast_is_literal(&content.arg(0), compiler)? && ast_is_literal(&content.arg(1), compiler)? {
            return Ok(compiler.get_ast_for_false());
        }

        //A == falsy -> not A
        //Quick fix: only do that if A is bool, because of value restrictions
        if is_definitely_falsy(&content.arg(0)) && compiler.is_type_suitable(&Type::name("bool"), &content.arg(1).type_(), false)? {
            return compiler.ast_args("__not__", vec![content.arg(1)]);
        }
        if is_definitely_falsy(&content.arg(1)) && compiler.is_type_suitable(&Type::name("bool"), &content.arg(0).type_(), false)? {
            return compiler.ast_args("__not__", vec![content.arg(0)]);
        }

        //A == true -> A if A is bool
        if content.arg(1).is("true") && compiler.is_type_suitable(&Type::name("bool"), &content.arg(0).type_(), false)? {
            return Ok(content.arg(0));
        }
        if content.arg(0).is("true") && compiler.is_type_suitable(&Type::name("bool"), &content.arg(1).type_(), false)? {
            return Ok(content.arg(1));
        }
    }

    if content.arg(0).is("getCurrentMap") && content.arg(1).is("__map__") {
        let map_name = content.arg(1).arg(0).name();
        if ["COLOSSEO", "ESPERANCA", "SAMOA"].contains(&map_name.as_str()) {
            return compiler.parse_opy_macro(&format!("\"{{}}\".format(__getCurrentMap__()) == \"{{}}\".format(Map.{})", map_name), &[], &[], MacroCacheScope::NoCache);
        } else {
            content.arg(0).set_name("__getCurrentMap__");
        }
    }
    if content.arg(1).is("getCurrentMap") && content.arg(0).is("__map__") {
        let map_name = content.arg(0).arg(0).name();
        if ["COLOSSEO", "ESPERANCA", "SAMOA"].contains(&map_name.as_str()) {
            return compiler.parse_opy_macro(&format!("\"{{}}\".format(__getCurrentMap__()) == \"{{}}\".format(Map.{})", map_name), &[], &[], MacroCacheScope::NoCache);
        } else {
            content.arg(1).set_name("__getCurrentMap__");
        }
    }

    Ok(content.clone())
}
