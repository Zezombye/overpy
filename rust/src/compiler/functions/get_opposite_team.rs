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

//! Port of src/compiler/functions/getOppositeTeam.ts.

use crate::prelude::*;

pub fn get_opposite_team(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if compiler.enable_optimization.get() {
        let team = content.arg(0);
        if team.is("__team__") {
            let team_literal = team.arg(0);
            if team_literal.is("1") {
                team_literal.set_name("2");
                return Ok(team);
            } else if team_literal.is("2") {
                team_literal.set_name("1");
                return Ok(team);
            } else if team_literal.is("ALL") {
                //content.args[0].args[0].name = "ALL";
                return Ok(team);
            } else {
                return Err(compiler.error(&format!("Unknown team '{}'", team_literal.name()), Some(&team.file_stack())));
            }
        }
    }

    Ok(content.clone())
}
