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

//! Port of src/compiler/functions/spacesForLength.ts.

use crate::compiler::functions::create_cased_progress_bar_iwt::{get_best_spaces, get_space_coins};
use crate::prelude::*;

pub fn spaces_for_length(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if !content.arg(0).is("__number__") {
        return Err(compiler.error("Length must be a literal number", Some(&content.arg(0).file_stack())));
    }
    let length = content.arg(0).arg(0).num_value();

    compiler.get_ast_for_custom_string(
        &get_best_spaces(&get_space_coins(), length)
            .iter()
            //spaces[j]: a missing entry is undefined, which join() turns into ""
            .map(|j| g().spaces.get_str(&js::num_to_str(*j)).unwrap_or(""))
            .collect::<Vec<_>>()
            .join(""),
        Vec::new(),
    )
}
