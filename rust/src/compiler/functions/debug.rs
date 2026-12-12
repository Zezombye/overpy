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

//! Port of src/compiler/functions/debug.ts.

use crate::prelude::*;
use crate::utils::strings::escape_string;

pub fn debug(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    let token_args_str = content.b().token_args_str.clone();
    let mut content_str = match token_args_str {
        Some(s) if !s.is_empty() => s,
        _ => return Err(compiler.error("Could not get token content of debug function", None)),
    };

    //Prevent formatters in the source code from being taken as actual formatters
    content_str = content_str.replace('{', "\u{E007B}");
    content_str = content_str.replace('}', "\u{E007D}");

    if !content_str.starts_with("arrayToString(") && compiler.is_type_suitable(&Type::name("Array"), &content.arg(0).type_(), true)? {
        //Automatically display arrays. Keep the max length low to not take too many elements
        let array_to_string_ast = compiler.ast_args("arrayToString", vec![content.arg(0), compiler.get_ast_for_number(6.0)])?;
        let displayed_array = crate::compiler::functions::array_to_string::array_to_string(&array_to_string_ast, compiler)?;
        content.set_arg(0, displayed_array);
    }

    let mut content_str_trimmed = String::new();
    for ch in content_str.chars() {
        if compiler.get_str_visual_length(&format!("{}{}", content_str_trimmed, ch))? <= 20000.0 {
            content_str_trimmed.push(ch);
        } else {
            break;
        }
    }
    //contentStrTrimmed is a prefix of contentStr (by code points), so comparing the byte lengths is equivalent to comparing the UTF-16 lengths
    if content_str_trimmed.len() < content_str.len() {
        content_str_trimmed += if compiler.enable_tags_setup.get() { "</FG>" } else { "" };
        content_str_trimmed += "\u{2026}";
    }
    content_str = content_str_trimmed;
    if compiler.enable_tags_setup.get() {
        content_str = "<FGD0FF00FF>".to_string() + &content_str + "\u{2028}<FG99F3FFFF>= <FGFFFF00FF>{}" + &"\u{2003}".repeat(170);
    } else {
        content_str = content_str + "\u{2028}= {}" + &"\u{2003}".repeat(170);
    }

    //console.log(contentStr);
    compiler.parse_opy_macro(
        &format!("hudSubheader(getAllPlayers(), c{}.format($debugContent), HudPosition.LEFT, -9999, Color.WHITE)", escape_string(&content_str, false)),
        &["$debugContent"],
        &[content.arg(0)],
        MacroCacheScope::NoCache,
    )
}
