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

//! Port of src/compiler/functions/.applyImpulse.ts.

use crate::prelude::*;

pub fn member_apply_impulse(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if content.arg(4).is("CANCEL_CONTRARY_MOTION") {
        compiler.warn("w_cancel_contrary_motion", "Impulse.CANCEL_CONTRARY_MOTION is legacy and should not be used. Use CANCEL_CONTRARY_MOTION_XYZ instead.", Some(&content.arg(3).file_stack()));
    }
    Ok(content.clone())
}
