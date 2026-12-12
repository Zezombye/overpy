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

//! Port of src/compiler/functions/__filteredArray__.ts.

use crate::prelude::*;
use crate::utils::ast::ast_is_in_lambda_function;

const LAMBDA_FUNCTIONS: [&str; 2] = ["__currentArrayElement__", "__currentArrayIndex__"];

pub fn internal_filtered_array(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if ast_is_in_lambda_function(content) {
        return Err(compiler.error("Cannot nest .filter() or .map()", None));
    }
    if compiler.enable_optimization.get() {
        //filtered array with no constant -> if/else
        if !compiler.optimize_for_size.get() {
            if !compiler.ast_contains_functions(&content.arg(1), &LAMBDA_FUNCTIONS, false, None)? {
                return compiler.ast_args("__ifThenElse__", vec![content.arg(1), content.arg(0), compiler.get_ast_for_empty_array()]);
            }
        }

        //filtered array with condition "currentArrayElement != A" -> remove from array(array, A)
        if content.arg(1).is("__inequals__") {
            if content.arg(1).arg(0).is("__currentArrayElement__") && !compiler.ast_contains_functions(&content.arg(1).arg(1), &LAMBDA_FUNCTIONS, false, None)? {
                return compiler.ast_args(".exclude", vec![content.arg(0), content.arg(1).arg(1)]);
            }
            if content.arg(1).arg(1).is("__currentArrayElement__") && !compiler.ast_contains_functions(&content.arg(1).arg(0), &LAMBDA_FUNCTIONS, false, None)? {
                return compiler.ast_args(".exclude", vec![content.arg(0), content.arg(1).arg(0)]);
            }
        }

        if content.arg(0).is("getPlayers") {
            //filter(getPlayers(A), is on objective(x)) -> getPlayersOnObjective(A)
            if content.arg(1).is(".isOnObjective") && content.arg(1).arg(0).is("__currentArrayElement__") {
                return compiler.ast_args("getPlayersOnObjective", vec![content.arg(0).arg(0)]);
            }
            //filter(getPlayers(A), not is on objective(x)) -> getPlayersNotOnObjective(A)
            if content.arg(1).is("__not__") && content.arg(1).arg(0).is(".isOnObjective") && content.arg(1).arg(0).arg(0).is("__currentArrayElement__") {
                return compiler.ast_args("getPlayersNotOnObjective", vec![content.arg(0).arg(0)]);
            }
            //filter(getPlayers(A), is alive(x)) -> getLivingPlayers(A)
            if content.arg(1).is(".isAlive") && content.arg(1).arg(0).is("__currentArrayElement__") {
                return compiler.ast_args("getLivingPlayers", vec![content.arg(0).arg(0)]);
            }
            //filter(getPlayers(A), is dead(x)) -> getDeadPlayers(A)
            if content.arg(1).is(".isDead") && content.arg(1).arg(0).is("__currentArrayElement__") {
                return compiler.ast_args("getDeadPlayers", vec![content.arg(0).arg(0)]);
            }
            //filter(getPlayers(A), x.getCurrentHero() == B) -> getPlayersOnHero(B, A)
            if content.arg(1).is("__equals__") {
                if content.arg(1).arg(0).is(".getHero") && content.arg(1).arg(0).arg(0).is("__currentArrayElement__") && !compiler.ast_contains_functions(&content.arg(1).arg(1), &LAMBDA_FUNCTIONS, false, None)? {
                    return compiler.ast_args("getPlayersOnHero", vec![content.arg(1).arg(1), content.arg(0).arg(0)]);
                }
                if content.arg(1).arg(1).is(".getHero") && content.arg(1).arg(1).arg(0).is("__currentArrayElement__") && !compiler.ast_contains_functions(&content.arg(1).arg(0), &LAMBDA_FUNCTIONS, false, None)? {
                    return compiler.ast_args("getPlayersOnHero", vec![content.arg(1).arg(0), content.arg(0).arg(0)]);
                }
            }
        }
    }
    Ok(content.clone())
}
