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

//! Port of src/utils/decompilation.ts.
//!
//! The scanning functions (getBracketPositions, splitStrOnDelimiter, getOperatorInStr, getPrefixString) work on
//! bytes: every character they look for is ASCII, and UTF-8 continuation bytes are never ASCII, so byte indices
//! of those characters are always char boundaries. Returned positions are byte indices.
//!
//! This file also holds a few small helpers shared by the decompiler files (decompiler/*.rs).

use std::cmp::Ordering;
use std::sync::OnceLock;

use crate::prelude::*;

fn setting_with_string_value_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"^.+?(:)\s+".*"$"#, "d"))
}

/// The French function names ending with "i" or "i.a" (IA = AI), whose "." must not be considered as a delimiter.
const FR_AI_SUFFIXES: [&str; 12] = [
    "cr\u{e9}er une i",
    "cr\u{e9}er une i.a",
    "est une i",
    "est une i.a",
    "d\u{e9}truire une i",
    "d\u{e9}truire une i.a",
    "forcer le nom de l\u{2019}i",
    "forcer le nom de l\u{2019}i.a",
    "arr\u{ea}ter de forcer le nom de l\u{2019}i",
    "arr\u{ea}ter de forcer le nom de l\u{2019}i.a",
    "d\u{e9}truire toutes les i",
    "d\u{e9}truire toutes les i.a",
];

impl OverPyCompiler {
    // TODO: further restrict parameter types
    /// `decompileCustomGameSettingsDict(dict, kwObj, options = {})`. `options` None = `{}`.
    pub fn decompile_custom_game_settings_dict(&self, dict: &[String], kw_obj: &Json, options: Option<&Json>) -> OpyResult<Json> {
        let mut result = Json::new_object();
        //if (!("invalidButAcceptedProperties" in options)) options.invalidButAcceptedProperties = {};
        let empty_object = Json::new_object();
        let invalid_but_accepted_properties: &Json = match options.and_then(|o| o.get("invalidButAcceptedProperties")) {
            Some(x) => x,
            None => &empty_object,
        };
        let current_language = self.current_language();
        //The TS code sorts the keys again for each element. The sort does not depend on the element, so the sorted
        //keys are computed once, at the point where the TS code would sort them for the first time.
        let mut sorted_obj_keys: Option<Vec<String>> = None;
        let mut sorted_invalid_but_accepted_properties_obj_keys: Option<Vec<String>> = None;

        for elem in dict {
            let elem = js_trim(elem);
            if elem.is_empty() {
                continue;
            }

            // Some setting keys such as "Ultimate Generation - Combat Configuration: Artillery: 200%" can contain colons, so we need to split on the last colon
            let mut key_value_split_location: i64 = match elem.rfind(':') {
                Some(p) => p as i64,
                None => -1,
            };

            if key_value_split_location == -1 {
                return Err(self.error(&format!("No ':' found in element '{}'", elem), None));
            }

            // Fix for string values that contain colons
            let regex = setting_with_string_value_regex();
            if regex.test(&elem) {
                let regex_match = match regex.find(&elem) {
                    Some(m) => m,
                    None => return Err(self.error(&format!("Thought '{}' matched custom game setting string value regex, but it didn't. This shouldn't happen!", elem), None)),
                };
                key_value_split_location = match regex_match.group_range(1) {
                    Some((start, _)) => start as i64,
                    None => return Err(self.error(&format!("Failed to get indices for element '{}'. This shouldn't happen!", elem), None)),
                };
            }

            let potential_key = js_trim(js_substring(&elem, 0, key_value_split_location));
            let potential_value = js_trim(js_substring(&elem, key_value_split_location + 1, elem.len() as i64));

            let mut key_name: Option<String> = None;
            let mut value: Option<String> = None;
            if sorted_obj_keys.is_none() {
                let mut keys = object_keys(kw_obj);
                keys.sort_by(|a, b| locale_compare(localized_name(&kw_obj[a.as_str()], &current_language), localized_name(&kw_obj[b.as_str()], &current_language)));
                keys.reverse();
                sorted_obj_keys = Some(keys);
            }
            if sorted_invalid_but_accepted_properties_obj_keys.is_none() {
                let mut keys = object_keys(invalid_but_accepted_properties);
                keys.sort_by(|a, b| locale_compare(localized_name(&invalid_but_accepted_properties[a.as_str()], &current_language), localized_name(&invalid_but_accepted_properties[b.as_str()], &current_language)));
                keys.reverse();
                sorted_invalid_but_accepted_properties_obj_keys = Some(keys);
            }
            let obj_keys = sorted_obj_keys.as_ref().unwrap();
            let invalid_but_accepted_properties_obj_keys = sorted_invalid_but_accepted_properties_obj_keys.as_ref().unwrap();

            let mut is_invalid_but_accepted_property = false;
            let potential_key_lower = potential_key.to_lowercase();
            for key in obj_keys.iter() {
                //if (this.currentLanguage in kwObj[key]) compare with kwObj[key][this.currentLanguage], else with kwObj[key]["en-US"]
                if potential_key_lower == localized_name(&kw_obj[key.as_str()], &current_language).to_lowercase() {
                    key_name = Some(key.clone());
                    value = Some(potential_value.clone());
                    break;
                }
            }
            if key_name.is_none() {
                let elem_lower = elem.to_lowercase();
                for key in invalid_but_accepted_properties_obj_keys.iter() {
                    let localized = localized_name(&invalid_but_accepted_properties[key.as_str()], &current_language);
                    if elem_lower.starts_with(&localized.to_lowercase()) {
                        key_name = Some(key.clone());
                        //elem.substring(localized.length)
                        value = Some(substring_from_utf16_offset(&elem, localized.encode_utf16().count()).to_string());
                        is_invalid_but_accepted_property = true;
                        break;
                    }
                }
            }

            let (key_name, value) = match (key_name, value) {
                (Some(k), Some(v)) => (k, v),
                _ => {
                    //throw this.error("No translation found for key of element '" + (options.parent ? options.parent + " > " : "") + potentialKey + "'");
                    result.set(potential_key.clone(), Json::String(potential_value.clone()));
                    continue;
                }
            };

            if is_invalid_but_accepted_property {
                continue;
            }

            let kw_entry = &kw_obj[key_name.as_str()];
            let values = kw_entry.get("values");
            let final_value: Json = match values {
                //typeof kwObj[keyName].values === "object" (true for null as well)
                Some(values_obj) if values_obj.is_object() || values_obj.is_array() || values_obj.is_null() => match self.topy(&value, values_obj, None) {
                    Ok(translated) => Json::String(translated),
                    Err(_) => Json::String(value.clone()),
                },
                Some(Json::String(s)) if s == "__string__" => Json::String(self.unescape_string(&value, false)?),
                Some(Json::String(s)) if s == "__percent__" => {
                    if !value.ends_with('%') {
                        let en_name = kw_entry["en-US"].as_str();
                        if en_name == Some("Glide Boost Duration Scalar") && key_name == "ability1Duration%" {
                            self.warn("w_dead_workshop", "Juno's 'Glide Boost Duration Scalar' cannot be copied from text settings and has been reset to defaults.", None);
                            continue;
                        }
                        if en_name == Some("Katashiro Return Duration Scalar") && key_name == "ability1Duration%" {
                            self.warn("w_dead_workshop", "Mizuki's 'Katashiro Return Duration Scalar' cannot be copied from text settings and has been reset to defaults.", None);
                            continue;
                        }
                        if en_name == Some("Soaring Slice Distance") && key_name == "ability2Distance%" {
                            self.warn("w_dead_workshop", "Vendetta's 'Soaring Slice Distance' cannot be copied from text settings and has been reset to defaults.", None);
                            continue;
                        }
                        return Err(self.error(&format!("Expected a percentage for value of elem '{}'", elem), None));
                    }
                    Json::Number(js::parse_int(&value[..value.len() - 1], 10))
                }
                Some(Json::String(s)) if s == "__int__" => Json::Number(js::parse_int(&value, 10)),
                Some(Json::String(s)) if s == "__float__" => Json::Number(js::parse_float(&value)),
                Some(Json::String(s)) if ["__boolYesNo__", "__boolOnOff__", "__boolEnabled__"].contains(&s.as_str()) => {
                    let translated = self.topy(&value, &g().custom_game_settings_kw, None)?;
                    if ["__yes__", "__enabled__", "__on__"].contains(&translated.as_str()) {
                        Json::Bool(true)
                    } else if ["__no__", "__disabled__", "__off__"].contains(&translated.as_str()) {
                        Json::Bool(false)
                    } else {
                        return Err(self.error(&format!("Unknown value '{}'", translated), None));
                    }
                }
                Some(Json::String(s)) if ["__boolReverseYesNo__", "__boolReverseOnOff__", "__boolReverseEnabled__"].contains(&s.as_str()) => {
                    let translated = self.topy(&value, &g().custom_game_settings_kw, None)?;
                    if ["__yes__", "__enabled__", "__on__"].contains(&translated.as_str()) {
                        Json::Bool(false)
                    } else if ["__no__", "__disabled__", "__off__"].contains(&translated.as_str()) {
                        Json::Bool(true)
                    } else {
                        return Err(self.error(&format!("Unknown value '{}'", translated), None));
                    }
                }
                _ => {
                    //"" + kwObj[keyName].values
                    let values_str = match values {
                        Some(v) => v.to_js_string(),
                        None => "undefined".to_string(),
                    };
                    return Err(self.error(&format!("Unknown value type '{}' for '{}'", values_str, key_name), None));
                }
            };

            result.set(key_name, final_value);
        }
        Ok(result)
    }

    //Returns an array of workshop instructions (delimited by a semicolon).
    pub fn split_instructions(&self, content: &str) -> OpyResult<Vec<String>> {
        self.split_str_on_delimiter(content, ";", true, false)
    }

    //Returns an array of arguments (delimited by a comma).
    pub fn get_args(&self, content: &str) -> OpyResult<Vec<String>> {
        Ok(self.split_str_on_delimiter(content, ",", true, false)?.iter().map(|x| js_trim(x)).collect())
    }

    //Returns the prefix string (used for condition/action comments).
    pub fn get_prefix_string(&self, content: &str) -> OpyResult<String> {
        let content = js_trim(content);
        if !content.starts_with('"') {
            return Err(self.error(&format!("Expected a string at the start of '{}'", content), None));
        }
        let bytes = content.as_bytes();
        let mut i = 1;
        let mut end_of_string_found = false;
        while i < bytes.len() {
            if bytes[i] == b'\\' {
                i += 1;
            } else if bytes[i] == b'"' {
                i += 1;
                end_of_string_found = true;
                break;
            }
            i += 1;
        }
        if !end_of_string_found {
            return Err(self.error(&format!("Could not find end of string for '{}'", content), None));
        }
        Ok(content[..i].to_string())
    }

    /// Returns an array of strings that are delimited by the given string(s).
    /// The delimiter is only taken into account if it is not within parentheses and not within a string.
    /// Example: "azer(1,2), reaz(',,,,')" will return ["azer(1,2)","reaz(',,,,')"] for a comma separator.
    /// TS defaults: getAllMembers = true, rtl = false.
    pub fn split_str_on_delimiter(&self, content: &str, delimiter: &str, get_all_members: bool, rtl: bool) -> OpyResult<Vec<String>> {
        let content = js_trim(content);
        let bytes = content.as_bytes();
        let delimiter_bytes = delimiter.as_bytes();
        let bracket_pos = self.get_bracket_positions(&content, false, false)?;
        let mut bracket_pos_check_index = 0;
        let mut delimiter_pos: Vec<i64> = vec![-(delimiter.len() as i64)];
        let mut current_position_is_string = false;
        let mut current_str_delimiter: Option<u8> = None;

        let mut i = 0usize;
        while i < bytes.len() {
            //Check if the current index is in parentheses
            if bracket_pos_check_index < bracket_pos.len() && i >= bracket_pos[bracket_pos_check_index] {
                i = bracket_pos[bracket_pos_check_index + 1];
                bracket_pos_check_index += 2;
            } else if !current_position_is_string && bytes[i] == b'"' {
                current_position_is_string = !current_position_is_string;
                current_str_delimiter = Some(bytes[i]);
            } else if Some(bytes[i]) == current_str_delimiter {
                current_position_is_string = !current_position_is_string;
            } else if bytes[i] == b'\\' {
                i += 1;
            } else if !current_position_is_string && bytes[i..].starts_with(delimiter_bytes) {
                //fix for baguette
                let is_french_ai_function = delimiter == "." && self.current_language.borrow().as_str() == "fr-FR" && ends_with_french_ai_function(&content[..i]);
                if !is_french_ai_function {
                    delimiter_pos.push(i as i64);
                }
            }
            i += 1;
        }
        delimiter_pos.push(content.len() as i64);

        let mut result: Vec<String> = Vec::new();
        for i in 0..delimiter_pos.len() - 1 {
            let current_str = js_trim(js_substring(&content, delimiter_pos[i] + delimiter.len() as i64, delimiter_pos[i + 1]));
            if !current_str.is_empty() {
                result.push(current_str);
            }
        }

        if !get_all_members && result.len() > 2 {
            if rtl {
                let last = result[result.len() - 1].clone();
                result = vec![result[..result.len() - 1].join(delimiter), last];
            } else {
                let first = result[0].clone();
                result = vec![first, result[1..].join(delimiter)];
            }
        }

        Ok(result)
    }

    /// `getOperatorInStr(content, operators, rtlPrecedence = false)`. The operator position is a byte index.
    pub fn get_operator_in_str(&self, content: &str, operators: &[&str], rtl_precedence: bool) -> OpyResult<OperatorSearchResult> {
        let bytes = content.as_bytes();
        let mut operator_found: Option<String> = None;
        let mut operator_position: i64 = -1;
        let mut brackets_level: i64 = 0;
        let mut current_position_is_string = false;

        let mut i = 0usize;
        'outer_loop: while i < bytes.len() {
            let c = bytes[i];
            if !current_position_is_string && (c == b'(' || c == b'[' || c == b'{') {
                brackets_level += 1;
            } else if !current_position_is_string && (c == b')' || c == b']' || c == b'}') {
                brackets_level -= 1;
            } else if c == b'"' {
                current_position_is_string = !current_position_is_string;
            } else if c == b'\\' {
                i += 1;
            } else if brackets_level == 0 && !current_position_is_string {
                for operator in operators {
                    if bytes[i..].starts_with(operator.as_bytes()) {
                        operator_found = Some(operator.to_string());
                        operator_position = i as i64;
                        //If right to left, return the first operator (as we need to split left to right)
                        if rtl_precedence {
                            break 'outer_loop;
                        }
                        break;
                    }
                }
            }
            i += 1;
        }

        if brackets_level != 0 {
            return Err(self.error(&format!("Decompiler broke (bracket level is {})", brackets_level), None));
        }

        Ok(OperatorSearchResult { operator_found, operator_position })
    }

    //This function returns the index of each first-level opening and closing brackets/parentheses.
    //Example: the string "3*(4*(')'))+(4*5)" will return [2, 10, 12, 16].
    /// TS defaults: returnFirstPair = false, stringIncludesApos = false. Positions are byte indices.
    pub fn get_bracket_positions(&self, content: &str, return_first_pair: bool, string_includes_apos: bool) -> OpyResult<Vec<usize>> {
        let bytes = content.as_bytes();
        let mut brackets_pos: Vec<usize> = Vec::new();
        let mut brackets_level: i64 = 0;
        let mut current_position_is_string = false;
        let mut current_str_delimiter: Option<u8> = None;
        let mut i = 0usize;
        while i < bytes.len() {
            let c = bytes[i];
            //startsWithParenthesis(content.charAt(i)), inlined on bytes
            if !current_position_is_string && (c == b'(' || c == b'[' || c == b'{') {
                brackets_level += 1;
                if brackets_level == 1 {
                    brackets_pos.push(i);
                }
            } else if (c == b')' || c == b']' || c == b'}') && !current_position_is_string {
                brackets_level -= 1;
                if brackets_level == 0 {
                    brackets_pos.push(i);
                    if return_first_pair {
                        break;
                    }
                } else if brackets_level < 0 {
                    return Err(self.error("Brackets level below 0! (missing opening bracket)", None));
                }
            } else if !current_position_is_string && (c == b'"' || (c == b'\'' && string_includes_apos)) {
                current_position_is_string = !current_position_is_string;
                current_str_delimiter = Some(c);
            } else if Some(c) == current_str_delimiter {
                current_position_is_string = !current_position_is_string;
            } else if c == b'\\' {
                i += 1;
            }
            i += 1;
        }
        if brackets_level > 0 {
            return Err(self.error("Brackets level above 0! (missing closing bracket)", None));
        }

        Ok(brackets_pos)
    }

    /// Gets the name of a function.
    pub fn get_name(&self, content: &str) -> OpyResult<String> {
        //if (content === undefined) this.error("Trying to get name of undefined function"); (cannot happen in Rust)

        let bracket_pos = self.get_bracket_positions(content, false, false)?;

        let name = if bracket_pos.len() == 2 { &content[..bracket_pos[0]] } else { content };

        Ok(name.chars().filter(|c| !js::is_js_whitespace(*c)).collect())
    }
}

/// `content.substring(0, i).toLowerCase().endsWith(...)` for the French AI function names (see splitStrOnDelimiter).
/// Only the end of the prefix matters, so only its last characters are lowercased (each character lowercases to
/// at least one character, so the last 64 characters are enough for the longest suffix), to keep this linear.
fn ends_with_french_ai_function(prefix: &str) -> bool {
    let start = prefix.char_indices().rev().nth(63).map(|(idx, _)| idx).unwrap_or(0);
    let tail = prefix[start..].to_lowercase();
    FR_AI_SUFFIXES.iter().any(|suffix| tail.ends_with(suffix))
}

/// `kwObj[key][currentLanguage]` if the language is in the object, else `kwObj[key]["en-US"]`.
/// Panics if the value is not a string (the TS code would throw a TypeError when calling toLowerCase/localeCompare).
fn localized_name<'a>(entry: &'a Json, language: &str) -> &'a str {
    let value = if entry.has(language) { &entry[language] } else { &entry["en-US"] };
    match value.as_str() {
        Some(s) => s,
        None => panic!("TypeError: expected a localized string, got {} in {}", value.stringify(), entry.stringify()),
    }
}

/// Approximation of `a.localeCompare(b)` (ICU root collation) without ICU: compares case-insensitively first
/// (so that a string sorts right before the strings it is a prefix of, regardless of case), then lowercase before
/// uppercase, then by code points. Built from comparisons of derived keys, so it is a total order (required by sort_by).
fn locale_compare(a: &str, b: &str) -> Ordering {
    a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| swap_case(a).cmp(&swap_case(b))).then_with(|| a.cmp(b))
}

fn swap_case(s: &str) -> String {
    let mut result = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_lowercase() {
            result.extend(c.to_uppercase());
        } else if c.is_uppercase() {
            result.extend(c.to_lowercase());
        } else {
            result.push(c);
        }
    }
    result
}

/// `str.substring(n)` where n is a number of UTF-16 code units. If n falls in the middle of a surrogate pair, the
/// whole character is skipped.
fn substring_from_utf16_offset(s: &str, nb_units: usize) -> &str {
    let mut units = 0;
    for (idx, c) in s.char_indices() {
        if units >= nb_units {
            return &s[idx..];
        }
        units += c.len_utf16();
    }
    ""
}

/// `str.trim()` (JS whitespace set), as an owned string.
pub(crate) fn js_trim(s: &str) -> String {
    js::trim(s).to_string()
}

/// JS `str.substring(start, end)` on byte indices: clamps both to [0, length] and swaps them if start > end.
/// The callers only pass positions of ASCII characters (or the string bounds), which are always char boundaries.
pub(crate) fn js_substring(s: &str, start: i64, end: i64) -> &str {
    let len = s.len() as i64;
    let mut a = start.clamp(0, len);
    let mut b = end.clamp(0, len);
    if a > b {
        std::mem::swap(&mut a, &mut b);
    }
    &s[a as usize..b as usize]
}

/// `content.substring(i, i + nbUnits)` where i is a byte index (at a char boundary) and nbUnits a number of UTF-16
/// code units. Used for the excerpts in error messages. A surrogate pair straddling the limit is not included.
pub(crate) fn excerpt_utf16(s: &str, byte_start: usize, nb_units: usize) -> &str {
    let rest = &s[byte_start.min(s.len())..];
    let mut units = 0;
    let mut end = 0;
    for (idx, c) in rest.char_indices() {
        let l = c.len_utf16();
        if units + l > nb_units {
            break;
        }
        units += l;
        end = idx + c.len_utf8();
    }
    &rest[..end]
}

/// `Object.keys(obj)`, throwing like JS on null/undefined.
pub(crate) fn object_keys(obj: &Json) -> Vec<String> {
    if obj.is_null() {
        panic!("TypeError: Cannot convert undefined or null to object");
    }
    obj.keys()
}
