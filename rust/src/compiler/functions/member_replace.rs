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

//! Port of src/compiler/functions/.replace.ts.

use crate::prelude::*;

/// `GetSubstitution` of the JS spec for a string pattern (no capture groups): handles `$$`, `$&`, `` $` `` and `$'`.
/// Any other `$` sequence (including `$1` and `$<`, as there are no captures) is kept literally.
fn js_get_substitution(matched: &str, str: &str, position: usize, replacement: &str) -> String {
    let mut result = String::new();
    let mut chars = replacement.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '$' {
            result.push(c);
            continue;
        }
        match chars.peek() {
            Some('$') => {
                result.push('$');
                chars.next();
            }
            Some('&') => {
                result.push_str(matched);
                chars.next();
            }
            Some('`') => {
                result.push_str(&str[..position]);
                chars.next();
            }
            Some('\'') => {
                let tail_start = (position + matched.len()).min(str.len());
                result.push_str(&str[tail_start..]);
                chars.next();
            }
            _ => result.push('$'),
        }
    }
    result
}

/// `str.replaceAll(searchString, replaceString)` with a string pattern (JS semantics, including the `$` patterns of the replacement).
/// An empty search string matches at every character boundary (JS: every UTF-16 code unit boundary).
fn js_replace_all(str: &str, search: &str, replacement: &str) -> String {
    let positions: Vec<usize> = if search.is_empty() {
        str.char_indices().map(|(i, _)| i).chain(std::iter::once(str.len())).collect()
    } else {
        str.match_indices(search).map(|(i, _)| i).collect()
    };
    let mut result = String::new();
    let mut end_of_last_match = 0;
    for position in positions {
        result.push_str(&str[end_of_last_match..position]);
        result.push_str(&js_get_substitution(search, str, position, replacement));
        end_of_last_match = position + search.len();
    }
    if end_of_last_match < str.len() {
        result.push_str(&str[end_of_last_match..]);
    }
    result
}

pub fn member_replace(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if compiler.enable_optimization.get() {
        if content.arg(0).is("__customString__") && content.arg(1).is("__customString__") && content.arg(2).is("__customString__") && content.arg(0).nb_args() == 1 && content.arg(1).nb_args() == 1 && content.arg(2).nb_args() == 1 {
            let original_string = content.arg(0).arg(0).name();
            let search_string = content.arg(1).arg(0).name();
            let replace_string = content.arg(2).arg(0).name();

            // Perform the replacement
            let replaced_string = js_replace_all(&original_string, &search_string, &replace_string);
            return compiler.get_ast_for_custom_string(&replaced_string, Vec::new());
        }
    }

    Ok(content.clone())
}
