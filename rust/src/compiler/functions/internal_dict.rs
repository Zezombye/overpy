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

//! Port of src/compiler/functions/__dict__.ts.

use crate::prelude::*;

pub fn internal_dict(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    let parent_name = content.parent().map(|p| p.name());
    let grandparent_name = content.parent().and_then(|p| p.parent()).map(|gp| gp.name());
    if parent_name.as_deref() == Some("splitDictArray") || grandparent_name.as_deref() == Some("splitDictArray") {
        return Ok(content.clone());
    }
    let mut parent = content.parent();
    while let Some(p) = parent {
        if p.is("__settings__") {
            return Ok(content.clone());
        }
        parent = p.parent();
    }
    if parent_name.as_deref() != Some("__valueInArray__") {
        return Err(compiler.error("Cannot use a dictionary without accessing it", None));
    }

    //The processing happens in the __valueInArray__ function

    Ok(content.clone())
}
