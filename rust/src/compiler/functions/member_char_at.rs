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

//! Port of src/compiler/functions/.charAt.ts.

use crate::prelude::*;

/// `Math.max(a, b)`: unlike `f64::max`, returns NaN if either value is NaN.
fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}

/// `str.charAt(index)` on the UTF-16 code units of the string, for an index known to be in bounds.
/// A lone surrogate (half of a non-BMP character) cannot be represented in a Rust string and becomes U+FFFD.
fn js_char_at(units: &[u16], index: f64) -> String {
    //ToIntegerOrInfinity
    let pos = index.trunc() as usize;
    String::from_utf16_lossy(&units[pos..pos + 1])
}

pub fn member_char_at(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if compiler.enable_optimization.get() {
        if content.arg(0).is("__customString__") && content.arg(0).nb_args() == 1 && content.arg(1).is("__number__") {
            let str = content.arg(0).arg(0).name();
            let index = js_max(0.0, content.arg(1).arg(0).num_value()); //"a".charAt(-1) is cast to "a".charAt(0), but only if -1 is a literal number

            // Check if index is within bounds
            let units: Vec<u16> = str.encode_utf16().collect();
            if index >= 0.0 && index < units.len() as f64 {
                return compiler.get_ast_for_custom_string(&js_char_at(&units, index), Vec::new());
            } else {
                // Return an empty string if index is out of bounds
                return compiler.get_ast_for_custom_string("", Vec::new());
            }
        }
    }

    Ok(content.clone())
}
