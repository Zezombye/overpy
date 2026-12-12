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

//! Port of src/compiler/functions/len.ts.

use crate::prelude::*;

pub fn len(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    let array = content.arg(0);
    if array.is("__enumType__") {
        return Ok(compiler.get_ast_for_number(array.nb_args() as f64));
    } else if compiler.enable_optimization.get() {
        if array.is("__array__") {
            return Ok(compiler.get_ast_for_number(array.nb_args() as f64));
        }
        if array.is("__emptyArray__") {
            return Ok(compiler.get_ast_for_0());
        }
        //len(getPlayers(A)) -> getNumberOfPlayers(A)
        if array.is("getPlayers") {
            return compiler.ast_args("getNumberOfPlayers", vec![array.arg(0)]);
        }
        //len(getLivingPlayers(A)) -> getNumberOfLivingPlayers(A)
        if array.is("getLivingPlayers") {
            return compiler.ast_args("getNumberOfLivingPlayers", vec![array.arg(0)]);
        }
        //len(getDeadPlayers(A)) -> getNumberOfDeadPlayers(A)
        if array.is("getDeadPlayers") {
            return compiler.ast_args("getNumberOfDeadPlayers", vec![array.arg(0)]);
        }
        //len(getPlayersOnObjective(A)) -> getNumberOfPlayersOnObjective(A)
        if array.is("getPlayersOnObjective") {
            return compiler.ast_args("getNumberOfPlayersOnObjective", vec![array.arg(0)]);
        }
        //len(getPlayersOnHero(A,B)) -> getNumberOfHeroes(A,B)
        if array.is("getPlayersOnHero") {
            return compiler.ast_args("getNumberOfHeroes", vec![array.arg(0), array.arg(1)]);
        }
    }

    Ok(content.clone())
}
