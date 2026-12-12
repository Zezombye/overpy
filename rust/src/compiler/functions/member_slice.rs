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

//! Port of src/compiler/functions/.slice.ts.

use crate::prelude::*;

/// Resolves a relative index of `Array.prototype.slice` (ToIntegerOrInfinity, negative values count from the end, clamped to [0, len]).
fn js_relative_index(x: f64, len: usize) -> usize {
    let len_f = len as f64;
    let relative = if x.is_nan() { 0.0 } else { x.trunc() };
    let k = if relative < 0.0 { (len_f + relative).max(0.0) } else { relative.min(len_f) };
    k as usize
}

/// `array.slice(start, end)`
fn js_slice(array: &[Ast], start: f64, end: f64) -> Vec<Ast> {
    let from = js_relative_index(start, array.len());
    let to = js_relative_index(end, array.len());
    if to <= from {
        Vec::new()
    } else {
        array[from..to].to_vec()
    }
}

pub fn member_slice(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if compiler.enable_optimization.get() {
        //var sliceStart = null;
        let mut slice_length: Option<f64> = None;

        if content.arg(2).is("__number__") {
            let length = js::round(content.arg(2).arg(0).num_value());
            slice_length = Some(length);
            if length <= 0.0 {
                return Ok(compiler.get_ast_for_empty_array());
            }
        }

        if content.arg(0).is("__array__") && content.arg(1).is("__number__") && slice_length.is_some() {
            let mut slice_length = slice_length.unwrap();
            let mut slice_start = js::round(content.arg(1).arg(0).num_value());
            if slice_start < 0.0 {
                slice_length += slice_start;
                slice_start = 0.0;
            }
            return compiler.ast_args("__array__", js_slice(&content.arg(0).args(), slice_start, slice_start + slice_length));
        }
    }

    Ok(content.clone())
}
