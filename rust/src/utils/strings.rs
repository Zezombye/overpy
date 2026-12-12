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

//! Port of src/utils/strings.ts.

use std::sync::OnceLock;

use crate::prelude::*;

/// The censored words of `escapeBadWords`, each regex being applied with the replacement "$1\u00ad$2" (flags "gi").
/// Compiled once, as escapeBadWords is called for every string.
fn bad_words_regexes() -> &'static Vec<Regex> {
    static BAD_WORDS_REGEXES: OnceLock<Vec<Regex>> = OnceLock::new();
    BAD_WORDS_REGEXES.get_or_init(|| {
        [
            r"(1)(488)",
            r"(a)(ccount)",
            r"(a)(dmin)",
            r"\b(a)(ss)\b",
            r"(b)(attlenet)",
            r"\b(b)(liz)\b",
            r"\b(b)(lizzaard)\b",
            r"(b)(lizzard)",
            r"\b(b)(low)\b",
            r"\b(bn)(et)\b",
            r"\b(b)(razil)\b",
            r"\b(c)(anada)\b",
            r"\b(d)(enmark)\b",
            r"\b(e)(ngland)\b",
            r"\b(f)(inland)\b",
            r"(f)(uck)",
            r"(g)(oddamn)",
            r"\b(i)(reland)\b",
            r"\b(n)(etherlands)\b",
            r"\b(n)(orway)\b",
            r"\b(p)(oland)\b",
            r"\b(p)(olish)\b",
            r"\b(s)(anctuary)\b",
            r"\b(s)(atan)\b",
            r"\b(s)(ingapore)\b",
            r"(s)(hit)",
            r"\b(s)(weden)\b",
            r"\b(s)(witzerland)\b",
            r"(r\s*i\s*)(gg\s*e\s*r)\b",
        ]
        .iter()
        .map(|pattern| Regex::new(pattern, "gi"))
        .collect()
    })
}

pub fn escape_bad_words(content: &str) -> String {
    //000000000057.07F
    //000000000058.07F - some words work but some don't? eg "nul" and "nephalem" work but not "orous" as of 2025-05-31
    //00000000005A.07F
    //Naturally, only words that aren't actually bad are here.
    //Insert a zero-width space inside the word.

    //Zero width spaces now trigger the censor. Remove them
    //content.replace(/[\u200B\u200E\u200F\uFEFF\u061C]/g, "")
    let mut content: String = content.chars().filter(|c| !matches!(*c, '\u{200B}' | '\u{200E}' | '\u{200F}' | '\u{FEFF}' | '\u{061C}')).collect();

    //https://invisible-characters.com/ goat

    for regex in bad_words_regexes().iter() {
        content = regex.replace(&content, "$1\u{00ad}$2");
    }

    content
}

impl OverPyCompiler {
    pub fn check_var_name_for_bad_words(&self, var_name: &str) {
        for word in ["shit", "rigger", "fuck", "bong", "puss"] {
            if var_name.to_lowercase().contains(word) {
                let message = format!(
                    "The variable or subroutine name '{}' will not be able to be pasted{}, as it contains the word '{}'.",
                    var_name,
                    if self.current_language() == "en-US" { "" } else { "by English players " },
                    word
                );
                self.warn("w_censored_var_name", &message, None);
            }
        }
    }
}

/// Returns the character at UTF-16 index `i` of `units` (the whole surrogate pair if `i` is a high surrogate followed by a low surrogate), for error messages.
fn char_at_for_display(units: &[u16], i: usize) -> String {
    let end = if (0xD800..0xDC00).contains(&units[i]) && i + 1 < units.len() && (0xDC00..0xE000).contains(&units[i + 1]) { i + 2 } else { i + 1 };
    String::from_utf16_lossy(&units[i..end])
}

fn is_ascii_hex_digit_unit(unit: u16) -> bool {
    unit < 0x80 && (unit as u8).is_ascii_hexdigit()
}

/// Appends `String.fromCodePoint(code_point)` to an UTF-16 buffer.
fn push_code_point(result: &mut Vec<u16>, code_point: u32) {
    if code_point <= 0xFFFF {
        //Includes lone surrogates, as in JS
        result.push(code_point as u16);
    } else {
        let c = char::from_u32(code_point).unwrap_or_else(|| panic!("RangeError: Invalid code point {}", code_point));
        let mut buf = [0u16; 2];
        result.extend_from_slice(c.encode_utf16(&mut buf));
    }
}

impl OverPyCompiler {
    pub fn unescape_string(&self, content: &str, tows: bool) -> OpyResult<String> {
        if content.encode_utf16().count() < 2 {
            return Err(self.error(&format!("Expected a string, but got '{}'", content), None));
        }
        //The first and last characters are ASCII quotes, so slicing at byte 1 and len-1 is safe.
        let content: String = if content.starts_with('\'') && content.ends_with('\'') {
            content[1..content.len() - 1].replace("\\'", "'")
        } else if content.starts_with('"') && content.ends_with('"') {
            content[1..content.len() - 1].replace("\\\"", "\"")
        } else {
            return Err(self.error(&format!("Expected a string, but got '{}'", content), None));
        };

        //The string is processed as UTF-16 code units, as in JS (\u escapes may produce surrogate pairs).
        let content: Vec<u16> = content.encode_utf16().collect();
        let len = content.len();
        let unit = |c: char| c as u16;
        let mut result: Vec<u16> = Vec::with_capacity(len);
        let mut i: usize = 0;
        while i < len {
            if content[i] == unit('\\') {
                if i == len - 1 {
                    return Err(self.error("Cannot unescape string: expected a character after the ending backslash (\\)", None));
                }
                let next = content[i + 1];
                if next == unit('"') {
                    result.push(unit('"'));
                } else if next == unit('\'') {
                    result.push(unit('\''));
                } else if next == unit('\\') {
                    result.push(unit('\\'));
                } else if next == unit('n') {
                    result.push(unit('\n'));
                } else if next == unit('r') {
                    result.push(unit('\r'));
                } else if !tows {
                    //Workshop accepts unknown escape sequences, so when decompiling, accept them
                    result.push(unit('\\'));
                    //JS `continue` in a for loop: the loop increment still runs
                    i += 1;
                    continue;
                } else if next == unit('b') {
                    result.push(0x08);
                } else if next == unit('f') {
                    result.push(0x0C);
                } else if next == unit('t') {
                    result.push(unit('\t'));
                } else if next == unit('z') {
                    result.push(0x00AD); //zero width space not censored
                } else if next == unit('x') {
                    if (i as i64) >= len as i64 - 1 - 2 {
                        return Err(self.error("Expected 2 hexadecimal digits after '\\x'", None));
                    }
                    let hex_digits = &content[i + 2..i + 2 + 2];
                    let hex_digits_str = String::from_utf16_lossy(hex_digits);
                    //hexDigits.match(/[A-Fa-f0-9]{2}/): hexDigits has exactly 2 code units, so both must be hex digits
                    if !hex_digits.iter().all(|&u| is_ascii_hex_digit_unit(u)) {
                        return Err(self.error(&format!("Expected 2 hexadecimal digits after '\\x', but found '{}'", hex_digits_str), None));
                    }

                    let code = u32::from_str_radix(&hex_digits_str, 16).expect("validated hexadecimal digits");
                    //String.fromCharCode
                    result.push(code as u16);
                    i += 2;
                } else if next == unit('u') {
                    if (i as i64) >= len as i64 - 1 - 4 {
                        return Err(self.error("Expected 4 hexadecimal digits after '\\u'", None));
                    }
                    let hex_digits = &content[i + 2..i + 2 + 4];
                    let hex_digits_str = String::from_utf16_lossy(hex_digits);
                    if !hex_digits.iter().all(|&u| is_ascii_hex_digit_unit(u)) {
                        return Err(self.error(&format!("Expected 4 hexadecimal digits after '\\u', but found '{}'", hex_digits_str), None));
                    }

                    let code = u32::from_str_radix(&hex_digits_str, 16).expect("validated hexadecimal digits");
                    push_code_point(&mut result, code);
                    i += 4;
                } else if next == unit('&') {
                    let mut j = i + 2;
                    let mut found_end = false;
                    while j < len {
                        if content[j] == unit(';') {
                            found_end = true;
                            break;
                        } else if !(content[j] < 0x80 && ((content[j] as u8).is_ascii_alphanumeric() || content[j] == unit('_'))) {
                            // !content[j].match(/\w/)
                            return Err(self.error(&format!("Invalid character '{}' in a string entity", char_at_for_display(&content, j)), None));
                        }
                        j += 1;
                    }
                    if !found_end {
                        return Err(self.error("Expected ';' to terminate the entity, but found end of string", None));
                    }
                    //Only ASCII word characters: the UTF-16 length is the byte length.
                    let entity_name = String::from_utf16_lossy(&content[i + 2..j]);
                    if !g().opy_string_entities.has(&entity_name) {
                        return Err(self.error(&format!("Unknown string entity '{}'", entity_name), None));
                    }
                    let codepoint = g().opy_string_entities[entity_name.as_str()]["codepoint"].as_f64().unwrap_or_else(|| panic!("String entity '{}' has no codepoint", entity_name));
                    push_code_point(&mut result, codepoint as u32);
                    i += entity_name.len() + 1;
                } else {
                    return Err(self.error(&format!("Unknown escape sequence '\\{}'", char_at_for_display(&content, i + 1)), None));
                }
                i += 1;
            } else if tows && content[i] == unit('\r') {
                //remove the literal \rs, but not the escaped ones
            } else {
                result.push(content[i]);
            }
            i += 1;
        }
        //Lone surrogates (only possible through \u escapes) cannot be represented in a Rust string and become U+FFFD.
        Ok(String::from_utf16_lossy(&result))
    }
}

/// `invisibleCharsRegex`. Note: with the "u" flag, the regex matches code points (an astral character in \p{Other} is escaped as a whole).
fn invisible_chars_regex() -> &'static Regex {
    static INVISIBLE_CHARS_REGEX: OnceLock<Regex> = OnceLock::new();
    INVISIBLE_CHARS_REGEX.get_or_init(|| {
        Regex::new(
            r"[\u00A0\u0E00\u2000\u2001\u2002\u2003\u2004\u2005\u2006\u2007\u2008\u2009\u200A\u200B\u200C\u200D\u200E\u200F\u2028\u2029\u202A\u202B\u202C\u202D\u202E\u202F\u205F\u206A\u206B\u206C\u206D\u206E\u206F\u3000\u3164]|\p{Other}",
            "gu",
        )
    })
}

pub fn escape_string(content: &str, tows: bool) -> String {
    let mut result = format!("\"{}\"", content.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n").replace('\r', "\\r"));
    if !tows {
        result = result.replace('\u{00AD}', "\\z");
        //Escape invisible characters. Note: this matches UTF-16 code units, like the previous split("") implementation (surrogate halves are in \p{Other} and are escaped individually).
        result = invisible_chars_regex().replace_fn(&result, |m| {
            let c = m.as_str().chars().next().expect("empty match for invisibleCharsRegex");
            format!("\\u{:04x}", c as u32)
        });
    }
    result
}

pub fn get_utf8_length(str: &str) -> usize {
    //returns the char length of an utf8 string
    //(the JS version counts the UTF-16 code units minus the trailing surrogates, i.e. the number of code points)
    str.chars().count()
}

pub fn get_utf8_byte_length(str: &str) -> usize {
    // returns the byte length of an utf8 string
    //(Rust strings are UTF-8, so this is the length in bytes)
    str.len()
}
