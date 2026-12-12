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

//! Port of src/compiler/functions/continue.ts.

use crate::prelude::*;

pub fn continue_(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    //Determine the innermost loop
    let mut innermost_structure = match content.parent() {
        Some(p) => p,
        None => return Err(compiler.error("continue has no parent?", None)),
    };
    while let Some(parent) = innermost_structure.parent() {
        if innermost_structure.name_in(&["__while__", "__for__", "__doWhile__"]) {
            break;
        } else {
            innermost_structure = parent;
        }
    }

    if innermost_structure.is("__doWhile__") {
        //Return a loop instruction
        compiler.ast0("loop")
    } else if innermost_structure.is("__while__") || innermost_structure.is("__for__") {
        //Do not use the "continue" action because of a workshop bug where it will abort the rule if an "if" is above it.
        //return content;

        //Place a label at the end
        let label_name = format!("__label_continue_{}__", compiler.get_unique_number());
        let label = compiler.ast_typed(&label_name, "Label")?;
        label.set_parent(Some(&innermost_structure));
        //innermostStructure.children.splice(innermostStructure.children.length, 0, label)
        innermost_structure.push_child(label);

        //Convert the continue to a goto
        let label_ref = compiler.ast_typed(&label_name, "Label")?;
        let distance_to = compiler.ast_args("__distanceTo__", vec![label_ref])?;
        compiler.ast_args("__skip__", vec![distance_to])
    } else {
        compiler.warn("w_continue_outside_loop", "Found 'continue' instruction, but not within a loop", None);
        //continues outside loops act like aborts
        compiler.ast0("return")
    }
}
