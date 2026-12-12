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

//! Port of src/compiler/functions/__callSubroutine__.ts.

use crate::prelude::*;

pub fn internal_call_subroutine(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    let mut parent = content.parent();
    loop {
        let grandparent = match &parent {
            Some(p) => p.parent(),
            None => None,
        };
        match grandparent {
            Some(gp) => parent = Some(gp),
            None => break,
        }
    }

    if let Some(parent) = parent {
        if parent.is("__rule__") {
            //JS: truthiness check of parent.ruleAttributes?.subroutineName
            let subroutine_name = parent.rule_attributes().subroutine_name.clone().filter(|x| !x.is_empty());
            if let Some(subroutine_name) = subroutine_name {
                let called_subroutine = content.arg(0).name().to_string();
                let mut subroutines = compiler.subroutines.borrow_mut();
                let subroutine = subroutines.iter_mut().find(|x| x.name == subroutine_name).unwrap_or_else(|| panic!("Subroutine '{}' not found", subroutine_name));
                if !subroutine.calls_subroutines.contains(&called_subroutine) {
                    subroutine.calls_subroutines.push(called_subroutine);
                }
            }
        }
    }
    //console.log(parent);

    Ok(content.clone())
}
