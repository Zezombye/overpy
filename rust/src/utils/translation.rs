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

//! Port of src/utils/translation.ts.

use crate::prelude::*;
use crate::utils::logging::debug;

/// `keyword.replace(/\s/g, "")`
fn remove_whitespace(s: &str) -> String {
    s.chars().filter(|c| !js::is_js_whitespace(*c)).collect()
}

/// `(remove_ws ? candidate.toLowerCase().replace(/\s/g, "") : candidate.toLowerCase()) === keyword`, without allocating
/// for ASCII candidates (the common case; this comparison runs for every entry of a keyword table on every lookup).
fn normalized_eq(candidate: &str, keyword: &str, remove_ws: bool) -> bool {
    if candidate.is_ascii() {
        //ASCII whitespace of the JS \s class: \t \n \v \f \r and space
        let mut normalized = candidate.bytes().filter(|b| !(remove_ws && matches!(b, b'\t' | b'\n' | 0x0B | 0x0C | b'\r' | b' '))).map(|b| b.to_ascii_lowercase());
        let mut keyword_bytes = keyword.bytes();
        loop {
            match (normalized.next(), keyword_bytes.next()) {
                (None, None) => return true,
                (Some(a), Some(b)) if a == b => {}
                _ => return false,
            }
        }
    }
    let lower = candidate.to_lowercase();
    if remove_ws {
        remove_whitespace(&lower) == keyword
    } else {
        lower == keyword
    }
}

impl OverPyCompiler {
    /// Translates a keyword to Workshop from OverPy or vice versa.
    /// @param keyword Keyword to translate
    /// @param toWorkshop Whether to translate to Workshop output or Python output
    /// @param keywordObj Mapping from keyword to value
    /// @param options Additional options (None = {})
    /// @returns Translated keyword
    pub fn translate(&self, keyword: &str, to_workshop: bool, keyword_obj: &Json, options: Option<&Json>) -> OpyResult<String> {
        //keywordObj !== stringKw (identity check)
        let is_string_kw = std::ptr::eq(keyword_obj, &g().string_kw);
        let mut keyword = keyword.to_string();
        if !to_workshop {
            keyword = keyword.to_lowercase();
            if !is_string_kw {
                keyword = remove_whitespace(&keyword);
            }
            if keyword == "mccree" {
                keyword = "cassidy".to_string();
            } else if keyword == "mccreeflashbangstunnedeffect" {
                keyword = "cassidyflashbangstunnedeffect".to_string();
            } else if keyword == "mccreeflashbangexplosionsound" {
                keyword = "cassidyflashbangexplosionsound".to_string();
            } else if keyword == "mccreeflashbangexplosioneffect" {
                keyword = "cassidyflashbangexplosioneffect".to_string();
            }
        }
        if DEBUG_MODE {
            debug(&format!("Translating keyword '{}'", keyword));
        }

        if to_workshop {
            //try { ... } catch (e) { //continue }
            if let Some(result) = self.translate_to_workshop_entry(&keyword, keyword_obj, options) {
                return Ok(result);
            }
        } else {
            //Object.keys(keywordObj) (throws a TypeError for null/undefined)
            let entries = match keyword_obj.as_object() {
                Some(o) => o,
                None => panic!("translate(): the keyword object is not an object (keyword '{}')", keyword),
            };
            let current_language = self.current_language.borrow();
            let current_language: &str = &current_language;
            for (key, value) in entries.iter() {
                //typeof keywordObj[key] !== "object" (null is an "object")
                if !(value.is_object() || value.is_array() || value.is_null()) {
                    continue;
                }
                if value.is_null() {
                    panic!("TypeError: Cannot read properties of null (reading 'onlyInOverpy') (translate(), key '{}')", key);
                }
                if value.get_truthy("onlyInOverpy") {
                    continue;
                }

                //`lang in obj ? obj[lang] : obj["en-US"]` (a single lookup: a present key is never undefined in the data)
                let keyword_comparing = match value.get(current_language) {
                    Some(v) => Some(v),
                    None => value.get("en-US"),
                };
                let keyword_comparing = match keyword_comparing {
                    None => return Err(self.error(&format!("No language found for '{}'", key), None)),
                    Some(Json::String(s)) => s,
                    Some(other) => panic!("TypeError: keywordComparing.toLowerCase is not a function (translate(), key '{}', value {})", key, other.stringify()),
                };
                if normalized_eq(keyword_comparing, &keyword, !is_string_kw) {
                    let mut result = key.clone();
                    if value.has("args") {
                        //value.args !== null && value.args.length === 0
                        if let Some(args) = value["args"].as_array() {
                            if args.is_empty() {
                                result += "()";
                            }
                        }
                    }
                    return Ok(result);
                }
            }
        }

        Err(self.error(&format!("No match found for keyword '{}'", keyword), None))
    }

    /// Body of the try block of `translate` when translating to the workshop. Returns None where the TS code throws inside the try block,
    /// as the catch block swallows the error and execution continues to the "No match found" error:
    /// - `keywordObj[keyword]` is missing or is not an object (`in` throws a TypeError);
    /// - the number of arguments does not match (the "Function 'x' takes n arguments, received m" error is swallowed as well).
    fn translate_to_workshop_entry(&self, keyword: &str, keyword_obj: &Json, options: Option<&Json>) -> Option<String> {
        let entry = keyword_obj.get(keyword);
        let nb_args = options.and_then(|o| o.get("nbArgs"));

        //Check number of arguments
        if let Some(nb_args) = nb_args.filter(|n| n.truthy()) {
            let entry = match entry {
                Some(e) if e.is_object() || e.is_array() => e,
                _ => return None,
            };
            if entry.has("args") {
                let args = &entry["args"];
                let nb_args_num = nb_args.as_f64();
                //value.args?.length ?? -1
                let args_length = match args {
                    Json::Array(a) => a.len() as f64,
                    Json::String(s) => s.encode_utf16().count() as f64,
                    _ => -1.0,
                };
                if (args.is_null() && nb_args_num != Some(0.0)) || Some(args_length) != nb_args_num {
                    //this.error("Function '" + keyword + "' takes ... arguments, received ...") -> swallowed by the catch block
                    return None;
                }
            }
        }

        //Fallback to "en-US" if no entry for this language
        let entry = match entry {
            Some(e) if e.is_object() || e.is_array() => e,
            _ => return None,
        };
        let value = {
            let current_language = self.current_language.borrow();
            if entry.has(&current_language) { entry.get(&current_language) } else { entry.get("en-US") }
        };
        //keywordObj[keyword][language] ?? ""
        Some(match value {
            None | Some(Json::Null) => String::new(),
            Some(v) => v.to_js_string(),
        })
    }

    /// Translates an Overwatch Workshop keyword to OverPy
    /// @param keyword Keyword to translate to OverPy code
    /// @param keywordArray Record of all permissible keywords
    /// @param options Additional options to pass to translations (None = {})
    pub fn topy(&self, keyword: &str, keyword_array: &Json, options: Option<&Json>) -> OpyResult<String> {
        self.translate(keyword, false, keyword_array, options)
    }

    /// Translates OverPy strings to Workshop code
    /// @param keyword The keyword to translate to Workshop code
    /// @param keywordArray Record of all permissible keywords
    /// @param options Additional options to pass to translations (None = {})
    pub fn tows(&self, keyword: &str, keyword_array: &Json, options: Option<&Json>) -> OpyResult<String> {
        self.translate(keyword, true, keyword_array, options)
    }

    /// `tows(keyword)` when a token is passed: the file stack is set to the token's.
    pub fn tows_token(&self, keyword: &Token, keyword_array: &Json, options: Option<&Json>) -> OpyResult<String> {
        self.set_file_stack(keyword.file_stack.clone());
        self.translate(&keyword.text, true, keyword_array, options)
    }
}
