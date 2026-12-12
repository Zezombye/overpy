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

//! Port of src/compiler/functions/wait.ts.

use crate::prelude::*;

pub fn wait(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if compiler.enable_optimization.get() && compiler.optimize_for_size.get() {
        if content.arg(0).is("__number__") && content.arg(0).arg(0).num_value() <= 0.016 {
            //Change to 0, as it will get casted to 0.016 anyway, but that way the optimizer can then replace it to false for that sweet element.
            content.set_arg(0, compiler.get_ast_for_0());
        }
    }

    if content.arg(0).is("__number__") && content.arg(0).arg(0).num_value() == 9999.0 {
        compiler.warn("w_wait_9999", "wait(9999) is not enough because a custom game can last up to 16200 seconds. Use Math.INFINITY or 99999.", Some(&content.arg(0).file_stack()));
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
