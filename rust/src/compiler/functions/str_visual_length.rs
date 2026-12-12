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

//! Port of src/compiler/functions/strVisualLength.ts.

use crate::prelude::*;

impl OverPyCompiler {
    pub fn get_str_visual_length(&self, text: &str) -> OpyResult<f64> {
        if text.contains('\n') {
            return Err(self.error("Text must not have newlines", None));
        }

        let mut result = 0.0;

        //JS: `for (let char of text)` iterates over code points
        let mut buf = [0u8; 4];
        for ch in text.chars() {
            let key: &str = ch.encode_utf8(&mut buf);
            match g().blizz_global_widths.get(key) {
                Some(width) => result += width.as_f64().expect("blizzGlobalWidths value is not a number"),
                None => result += g().blizz_global_default_width,
            }
        }
        Ok(result)
    }
}

pub fn str_visual_length(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if !content.arg(0).is("__customString__") {
        return Err(compiler.error("Text must be a literal custom string", Some(&content.arg(0).file_stack())));
    }
    if content.arg(0).nb_args() > 1 {
        return Err(compiler.error("Text must not have arguments", Some(&content.arg(0).file_stack())));
    }
    Ok(compiler.get_ast_for_number(compiler.get_str_visual_length(&content.arg(0).arg(0).name())?))
}
