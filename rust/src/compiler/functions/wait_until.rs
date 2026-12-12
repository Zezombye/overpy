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

//! Port of src/compiler/functions/waitUntil.ts.

use crate::prelude::*;

pub fn wait_until(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if !compiler.is_type_suitable(&Type::name("bool"), &content.arg(0).type_(), false)? {
        compiler.warn("w_wait_until", "Wait Until does not consider non-zero numbers as true, which might cause unwanted behavior. It is recommended to explicitly compare to true.", Some(&content.arg(0).file_stack()));
        //Add a "== true" because nonzero numbers are not considered true
        //content.args[0] = compiler.Ast("__equals__", [content.args[0], compiler.getAstForTrue()]);
    }
    if content.arg(1).is("__number__") && content.arg(1).arg(0).num_value() == 9999.0 {
        compiler.warn("w_wait_9999", "waitUntil(..., 9999) is not enough because a custom game can last up to 16200 seconds. Use Math.INFINITY or 99999.", Some(&content.arg(1).file_stack()));
    }

    let current_rule_event = compiler.current_rule_event.borrow().clone();
    if current_rule_event == "__subroutine__" {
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
                let subroutine_name = parent.rule_attributes().subroutine_name.clone();
                if let Some(subroutine_name) = subroutine_name.filter(|x| !x.is_empty()) {
                    let mut subroutines = compiler.subroutines.borrow_mut();
                    //JS: the `!` non-null assertion, then a TypeError on the property assignment
                    let subroutine = subroutines.iter_mut().find(|x| x.name == subroutine_name).unwrap_or_else(|| panic!("TypeError: subroutine '{}' not found", subroutine_name));
                    subroutine.has_wait_function = true;
                }
            }
        }
    }

    Ok(content.clone())
}
