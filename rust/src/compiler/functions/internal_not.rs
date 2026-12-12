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

//! Port of src/compiler/functions/__not__.ts.

use crate::prelude::*;
use crate::utils::ast::{is_definitely_falsy, is_definitely_truthy};

const INVERSE_COMPARISON_MAPPING: &[(&str, &str)] = &[
    ("__equals__", "__inequals__"),
    ("__inequals__", "__equals__"),
    ("__greaterThan__", "__lessThanOrEquals__"),
    ("__greaterThanOrEquals__", "__lessThan__"),
    ("__lessThan__", "__greaterThanOrEquals__"),
    ("__lessThanOrEquals__", "__greaterThan__"),
];

/// `inverseComparisonMapping[name]`
fn inverse_comparison_mapping(name: &str) -> Option<&'static str> {
    INVERSE_COMPARISON_MAPPING.iter().find(|(k, _)| *k == name).map(|(_, v)| *v)
}

pub fn internal_not(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if compiler.enable_optimization.get() {
        //not false -> true
        if is_definitely_falsy(&content.arg(0)) {
            return Ok(compiler.get_ast_for_true());
        }
        //not true -> false
        if is_definitely_truthy(&content.arg(0)) {
            return Ok(compiler.get_ast_for_false());
        }
        //not not A -> A
        if content.arg(0).is("__not__") && compiler.is_type_suitable(&Type::name("bool"), &content.arg(0).arg(0).type_(), false)? {
            return Ok(content.arg(0).arg(0));
        }
        //not is alive -> is dead
        if content.arg(0).is(".isAlive") {
            return compiler.ast_args(".isDead", vec![content.arg(0).arg(0)]);
        }
        //not is dead -> is alive
        if content.arg(0).is(".isDead") {
            return compiler.ast_args(".isAlive", vec![content.arg(0).arg(0)]);
        }
        //not(A == B) -> A != B and same for other comparisons
        if let Some(inverse) = inverse_comparison_mapping(&content.arg(0).name()) {
            return compiler.ast_args(inverse, content.arg(0).args());
        }
    }
    Ok(content.clone())
}
