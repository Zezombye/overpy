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

//! Port of src/compiler/functions/__distanceTo__.ts.

use crate::prelude::*;

pub fn internal_distance_to(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    //Increment the number of times this label is accessed.
    let label = content.arg(0).name();
    compiler.current_rule_label_access.borrow_mut().entry(label.to_string()).or_insert(0);
    let parent_name = content.parent().map(|p| p.name());
    if parent_name.as_deref() == Some("__skip__") || parent_name.as_deref() == Some("__skipIf__") {
        *compiler.current_rule_label_access.borrow_mut().entry(label.to_string()).or_insert(0) += 1;
    }
    Ok(content.clone())
}
