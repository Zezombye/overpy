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

//! Port of src/compiler/functions/playEffect.ts.

use crate::prelude::*;

pub fn play_effect(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    let effect = content.arg(1);
    //content.args[1].type as string
    let effect_type = effect.type_().js_to_string();
    let effect_name = effect.name();
    //JS: `name in undefined` throws a TypeError
    let effect_constants = g().constant_values.get(&effect_type).unwrap_or_else(|| panic!("TypeError: constantValues['{}'] is undefined", effect_type));
    if !effect_constants.has(&effect_name) {
        return Err(compiler.error(&format!("Unknown dynamic effect '{}'", effect_name), Some(&effect.file_stack())));
    }
    let extension = &effect_constants[effect_name.as_str()]["extension"];
    //The `?? compiler.error("Check for workshop extension while playing effect failed")` of the TS code cannot trigger, as the extension is truthy.
    if extension.truthy() {
        let extension_str = extension.to_js_string();
        let is_activated = compiler.activated_extensions.borrow().iter().any(|x| *x == extension_str);
        if !is_activated {
            return Err(compiler.error(&format!("You must activate the extension '{}' to use '{}.{}'", extension_str, effect_type, effect_name), Some(&effect.file_stack())));
        }
    }

    Ok(content.clone())
}
