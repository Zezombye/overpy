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

//! Port of src/compiler/functions/__localizedString__.ts.

use crate::prelude::*;

/// Localized strings that are the same in every language.
const LANGUAGE_INDEPENDENT_STRINGS: &[&str] = &[
    "", "*", "----------", "#{0}", "-> {0}", "<-> {0}", "<- {0}", "{0} ->", "{0} <->", "{0} <-", "{0} -> {1}", "{0} - {1}", "{0} != {1}", "{0} * {1}", "{0} / {1}", "{0} + {1}", "{0} <-> {1}", "{0} <- {1}", "{0} <= {1}", "{0} < {1}", "{0} == {1}", "{0} = {1}", "{0} >= {1}", "{0} > {1}", "{0} {1}", "{0} : {1} : {2}",
    "{0} {1} {2}", "({0})", "\u{a1}{0}!", "\u{bf}{0}?",
];

pub fn internal_localized_string(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if compiler.enable_optimization.get() {
        //Localized strings take one element more than custom strings.
        //Therefore, convert localized strings into custom strings if they are a localized string that is the same in every language.
        if LANGUAGE_INDEPENDENT_STRINGS.contains(&content.arg(0).name().as_str()) {
            content.set_name("__customString__");
            content.arg(0).set_type("CustomStringLiteral");
        }
    }
    if content.is("__localizedString__") {
        while content.nb_args() < 4 {
            content.push_arg(compiler.get_ast_for_null());
        }
    }
    Ok(content.clone())
}
