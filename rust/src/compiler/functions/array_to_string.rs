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

//! Port of src/compiler/functions/arrayToString.ts.

use crate::prelude::*;
use crate::utils::strings::escape_string;

/// The macro of the TS template literal, with its `${...}` substitutions kept verbatim (they are replaced in
/// `array_to_string`). The backslashes are the ones of the evaluated JS template literal.
/// As escapes cannot be used in a raw string, the ellipsis character (U+2026) of the TS template is written `<U+2026>`
/// and replaced in `array_to_string`.
const MACRO_TEMPLATE: &str = r##"[
        "[{}{}]".format(
            ${escapeString(displayStr, false)}.format(${formatArgs}).replace(
                ${escapeString(placeholderStr, false)}.substring(
                    ${placeholderStr.length - 4 - 3 * maxLength} + x[1],
                    ${maxLength * 3 + 4} - x[1]
                ),
                []
            ),
            "+{}".format(x[1]/3 - ${maxLength}) if x[1] > ${maxLength*3} else []
        ) if x[0] else x[2].split([])
        #x[0] is whether it is actually an array
        #x[1] is the length * 3 for the substring calculations
        #x[2] and onwards is the actual array
        for x in
        [

            (len(a) or (a == [] and a != null)) #true if it is actually an array, else we don't display the brackets
            .concat(3 if not len(a) and a != [] else len(a)*3)
            .concat(a)
            for a in [
                [
                    #Make elements suitable for display.
                    #Display strings with quotes and escaped backslashes/newlines
                    #Note: there are twice the backslashes because we are in a JS template string
                    #'"{}"'.format(elem.replace("\\", "\\\\").replace('"', '\\"')) if strLen(elem) or ("{}".format(elem) == "" and elem != []) else

                    #If the elem is itself an array, display the first element and the length
                    "[{}]".format(elem) if len(elem) == 1 or (elem == [] and elem != null)
                    else "[{}, <U+2026>+{}]".format(elem, len(elem)-1) if len(elem)

                    #Default to the element which will naturally be casted to string
                    else elem

                    for elem in $array
                ]
            ]
        ]
    ]"##;

pub fn array_to_string(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if !content.arg(1).is("__number__") {
        return Err(compiler.error("Max length of arrayToString must be a literal number", Some(&content.arg(1).file_stack())));
    }

    //Math.min(1000, numValue) (NaN is propagated)
    let max_length_value = content.arg(1).arg(0).num_value();
    let max_length_value = if max_length_value.is_nan() { max_length_value } else { max_length_value.min(1000.0) };
    //JS: Array(maxLength) throws a RangeError if maxLength is not a non-negative integer
    if !(max_length_value >= 0.0 && js::is_integer(max_length_value)) {
        panic!("RangeError: Invalid array length ({})", js::num_to_str(max_length_value));
    }
    let max_length = max_length_value as usize;
    let separator = if max_length > 0 { ", " } else { "" };

    //The \u0001 is a special character for our replace to only match our array and not the values inside. It needs to be a zero-width space.
    let display_str = format!("{}{}\u{2026}\u{1}", vec!["{}"; max_length].join(", "), separator);

    //If an array index doesn't exist, the value will be 0
    let placeholder_str = format!("{}{}\u{2026}\u{1}", vec!["0"; max_length].join(", "), separator);

    let format_args = (0..max_length).map(|i| format!("x[{}]", i + 2)).collect::<Vec<_>>().join(", ");

    let max_length_i = max_length as i64;
    //The template is filled in the order of the TS substitutions; none of the substituted values contains "${".
    let macro_ = MACRO_TEMPLATE
        .replace("<U+2026>", "\u{2026}")
        .replace("${escapeString(displayStr, false)}", &escape_string(&display_str, false))
        .replace("${formatArgs}", &format_args)
        .replace("${escapeString(placeholderStr, false)}", &escape_string(&placeholder_str, false))
        .replace("${placeholderStr.length - 4 - 3 * maxLength}", &(js::utf16_len(&placeholder_str) as i64 - 4 - 3 * max_length_i).to_string())
        .replace("${maxLength * 3 + 4}", &(max_length_i * 3 + 4).to_string())
        .replace("${maxLength}", &max_length_i.to_string())
        .replace("${maxLength*3}", &(max_length_i * 3).to_string());

    //console.log(macro);

    //The macro text only depends on maxLength, so it is cacheable
    compiler.parse_opy_macro(&macro_, &["$array"], &content.args(), MacroCacheScope::Global)
}
