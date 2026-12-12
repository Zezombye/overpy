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

//! Port of src/compiler/functions/createBeam.ts.

use crate::prelude::*;

pub fn create_beam(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    let beam = content.arg(1);
    //content.args[1].type as string
    let beam_type = beam.type_().js_to_string();
    let beam_name = beam.name();
    //JS: `name in undefined` throws a TypeError
    let beam_constants = g().constant_values.get(&beam_type).unwrap_or_else(|| panic!("TypeError: constantValues['{}'] is undefined", beam_type));
    if !beam_constants.has(&beam_name) {
        return Err(compiler.error(&format!("Unknown beam '{}'", beam_name), Some(&beam.file_stack())));
    }
    let extension = &beam_constants[beam_name.as_str()]["extension"];
    //The `?? compiler.error("Check for workshop extension while creating beam failed")` of the TS code cannot trigger, as the extension is truthy.
    if extension.truthy() {
        let extension_str = extension.to_js_string();
        let is_activated = compiler.activated_extensions.borrow().iter().any(|x| *x == extension_str);
        if !is_activated {
            return Err(compiler.error(&format!("You must activate the extension '{}' to use '{}.{}'", extension_str, beam_type, beam_name), Some(&beam.file_stack())));
        }
    }
    if compiler.enable_optimization.get() && compiler.optimize_for_size.get() {
        if beam.is("GRAPPLE") {
            content.set_arg(4, compiler.get_ast_for_null());
        }
    }

    Ok(content.clone())
}
