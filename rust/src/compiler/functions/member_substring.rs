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

//! Port of src/compiler/functions/.substring.ts.

use crate::prelude::*;

/// `Math.max(a, b)`: unlike `f64::max`, returns NaN if either value is NaN.
fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}

/// `str.substring(start, end)` with JS semantics: UTF-16 code units, ToIntegerOrInfinity on the bounds (NaN -> 0),
/// clamping to [0, length], and swapping of the bounds if start > end.
/// A lone surrogate (half of a non-BMP character) cannot be represented in a Rust string and becomes U+FFFD.
fn js_substring(str: &str, start: f64, end: f64) -> String {
    let units: Vec<u16> = str.encode_utf16().collect();
    let len = units.len() as f64;
    let clamp = |x: f64| -> usize {
        let x = if x.is_nan() { 0.0 } else { x.trunc() };
        x.max(0.0).min(len) as usize
    };
    let (a, b) = (clamp(start), clamp(end));
    let (from, to) = if a <= b { (a, b) } else { (b, a) };
    String::from_utf16_lossy(&units[from..to])
}

pub fn member_substring(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if compiler.enable_optimization.get() {
        if content.arg(0).is("__customString__") && content.arg(0).nb_args() == 1 && content.arg(1).is("__number__") && content.arg(2).is("__number__") {
            let str = content.arg(0).arg(0).name();
            let start = js_max(0.0, content.arg(1).arg(0).num_value());
            let length = js_max(0.0, content.arg(2).arg(0).num_value());
            return compiler.get_ast_for_custom_string(&js_substring(&str, start, start + length), Vec::new());
        }
    }

    Ok(content.clone())
}
