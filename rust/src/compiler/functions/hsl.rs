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

//! Port of src/compiler/functions/hsl.ts.

use crate::prelude::*;

pub fn hsl(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    //https://stackoverflow.com/a/64090995/4851350
    let h = "$h";
    let s = "$s";
    let l = "$l";
    let a = "$a";

    if content.arg(0).is("__number__") && (content.arg(0).arg(0).num_value() < 0.0 || content.arg(0).arg(0).num_value() > 360.0) {
        return Err(compiler.error("Hue must be between 0 and 360", Some(&content.arg(0).file_stack())));
    }
    if content.arg(1).is("__number__") && (content.arg(1).arg(0).num_value() < 0.0 || content.arg(1).arg(0).num_value() > 1.0) {
        return Err(compiler.error("Saturation must be between 0 and 1", Some(&content.arg(1).file_stack())));
    }
    if content.arg(2).is("__number__") && (content.arg(2).arg(0).num_value() < 0.0 || content.arg(2).arg(0).num_value() > 1.0) {
        return Err(compiler.error("Lightness must be between 0 and 1", Some(&content.arg(2).file_stack())));
    }
    if content.arg(3).is("__number__") && (content.arg(3).arg(0).num_value() < 0.0 || content.arg(3).arg(0).num_value() > 255.0) {
        return Err(compiler.error("Alpha must be between 0 and 255", Some(&content.arg(3).file_stack())));
    }

    for arg in content.args() {
        if compiler.ast_contains_random(&arg)? {
            return Err(compiler.error("Cannot use random functions in hsl() or hsla()", Some(&arg.file_stack())));
        }
    }

    let f = |n: i64| -> String { format!("({l} - {s}*min({l}, 1-{l}) * max(min(min(({n}+{h}/30)%12 - 3, 9 - (({n}+{h}/30)%12)), 1), -1))", l = l, s = s, n = n, h = h) };
    compiler.parse_opy_macro(&format!("rgba({}*255, {}*255, {}*255, {})", f(0), f(8), f(4), a), &["$h", "$s", "$l", "$a"], &content.args(), MacroCacheScope::Global)
}
