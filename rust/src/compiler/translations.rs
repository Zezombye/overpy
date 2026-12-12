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

//! Port of src/compiler/translations.ts.
//!
//! The TS code uses the npm package `pofile` (1.1.4) to parse and serialize the .po files. The parts it relies on
//! (`PO.parse`, `PO.prototype.toString`, `PO.Item.prototype.toString`) are ported at the end of this file
//! (`PoFile`, `PoItem`), so that the generated .po files are identical.
//!
//! `TranslationLanguage` ("de" | "en" | "es" | ...) is a plain string in the Rust port, and `TranslatedString` is in
//! types.rs (the per-language fields are in `translations`).

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::path::Path;

use crate::prelude::*;
use crate::utils::strings::escape_string;

/*export function isStringSuitableForTranslation(str: string) {
    return str.match(/[[\p{Letter}]&&[^\u303C\u0840]]/v);
}*/

/// Returns `(leadingWhitespace, actualString, trailingWhitespace)`.
pub fn get_leading_and_trailing_whitespace(str: &str) -> (String, String, String) {
    //str.match(/^([\p{Separator}\p{Other}\u00AD\u3164\u0001-\u001F]*)([\s\S]*?)([\p{Separator}\p{Other}\u00AD\u3164\u0001-\u001F]*)$/u)
    //The leading group is greedy and the middle group is lazy, so the leading whitespace is the longest whitespace prefix,
    //and the trailing whitespace is the longest whitespace suffix of the rest.
    let leading_end = str.char_indices().find(|(_, c)| !is_separator_or_other(*c)).map(|(i, _)| i).unwrap_or(str.len());
    let rest = &str[leading_end..];
    let trailing_start = rest.char_indices().rev().find(|(_, c)| !is_separator_or_other(*c)).map(|(i, c)| i + c.len_utf8()).unwrap_or(0);
    (str[..leading_end].to_string(), rest[..trailing_start].to_string(), rest[trailing_start..].to_string())
}

/// `/[\p{Separator}\p{Other}\u00AD\u3164\u0001-\u001F]/u.test(c)`
fn is_separator_or_other(c: char) -> bool {
    let cp = c as u32;
    SEPARATOR_OR_OTHER_RANGES
        .binary_search_by(|&(start, end)| {
            if end < cp {
                Ordering::Less
            } else if start > cp {
                Ordering::Greater
            } else {
                Ordering::Equal
            }
        })
        .is_ok()
}

/// `str.replaceAll(/\{\}/g, () => "{" + (currentFormatterIndex++) + "}")`
fn number_formatters(s: &str) -> String {
    let mut current_formatter_index = 0;
    let mut result = String::new();
    let mut rest = s;
    while let Some(pos) = rest.find("{}") {
        result.push_str(&rest[..pos]);
        result.push_str(&format!("{{{}}}", current_formatter_index));
        current_formatter_index += 1;
        rest = &rest[pos + 2..];
    }
    result.push_str(rest);
    result
}

/// `(str.match(/\{\d+\}/g) || []).length`
fn count_numbered_formatters(s: &str) -> usize {
    let bytes = s.as_bytes();
    let mut count = 0;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'{' {
            let mut j = i + 1;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            if j > i + 1 && j < bytes.len() && bytes[j] == b'}' {
                count += 1;
                i = j + 1;
                continue;
            }
        }
        i += 1;
    }
    count
}

/// `str.padStart(targetLength, padString)` for a single-char pad string.
fn pad_start(s: &str, target_length: usize, pad: char) -> String {
    let len = s.encode_utf16().count();
    if len >= target_length {
        s.to_string()
    } else {
        let mut result = pad.to_string().repeat(target_length - len);
        result.push_str(s);
        result
    }
}

/// `x.replace(/line 0+/, "line ")`
fn remove_line_leading_zeros(s: &str) -> String {
    match s.find("line 0") {
        Some(pos) => {
            let bytes = s.as_bytes();
            let mut end = pos + "line ".len();
            while end < bytes.len() && bytes[end] == b'0' {
                end += 1;
            }
            format!("{}line {}", &s[..pos], &s[end..])
        }
        None => s.to_string(),
    }
}

/// `fs.readFileSync(path, { encoding: "utf-8" })` (invalid UTF-8 sequences are replaced, like Node does).
fn read_file_utf8(path: &str) -> std::io::Result<String> {
    std::fs::read(path).map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// JS `String.prototype.trim` / `/^\s+|\s+$/g` removal.
fn js_trim(s: &str) -> String {
    s.trim_matches(is_js_whitespace).to_string()
}

/// JS `\s` (WhiteSpace and LineTerminator).
fn is_js_whitespace(c: char) -> bool {
    matches!(
        c,
        '\u{9}' | '\u{A}' | '\u{B}' | '\u{C}' | '\u{D}' | '\u{20}' | '\u{A0}' | '\u{1680}' | '\u{2000}'..='\u{200A}' | '\u{2028}' | '\u{2029}' | '\u{202F}' | '\u{205F}' | '\u{3000}' | '\u{FEFF}'
    )
}

impl OverPyCompiler {
    pub fn get_translated_string(&self, str: &str, context: Option<&str>, file_stack: &FileStack) -> OpyResult<Ast> {
        let mut line_nb: Option<i64> = None;
        let mut file_name: Option<String> = None;

        if self.translation_languages.borrow().is_empty() {
            return Err(self.error("Translations must be setup with the #!translations directive", None));
        }

        //console.log(str);

        //Convert formatters to numbered formatters
        let str = number_formatters(str);

        //I mean I can increase the limit of course but is it really necessary?
        if count_numbered_formatters(&str) > 16 {
            return Err(self.error(&format!("Cannot translate string {} with more than 16 formatters", escape_string(&str, false)), None));
        }

        if str.contains('\u{EC48}') {
            return Err(self.error("Cannot have the \\uEC48 character in a translated string, as it is used as a separator", None));
        }

        let (leading_whitespace, actual_string_with_newlines, trailing_whitespace) = get_leading_and_trailing_whitespace(&str);
        //Get leading and trailing whitespace for each line of the string so we can add it back after getting the translation
        let lines: Vec<(String, String, String)> = actual_string_with_newlines.split('\n').map(get_leading_and_trailing_whitespace).collect();
        let actual_string = lines.iter().map(|x| x.1.clone()).collect::<Vec<_>>().join("\n");
        //console.log("lines: ", lines);
        //console.log("actualString: ", actualString);

        for member in file_stack.iter().rev() {
            if member.name.ends_with(".opy") {
                line_nb = member.start_line;
                file_name = member.name.replace('\\', "/").split('/').last().map(|x| x.to_string());
                break;
            }
        }
        let file_name = match file_name {
            Some(f) if !f.is_empty() => f,
            _ => "<unknown>".to_string(),
        };
        //(""+lineNb).padStart(4, "0") is never empty, so the "<unknown>" fallback of the TS code is never used
        let line_str = match line_nb {
            Some(n) => n.to_string(),
            None => "null".to_string(),
        };
        let current_rule_name = self.current_rule_name.borrow().clone();
        let occurrence = format!(
            "file {}{}, rule {}",
            file_name,
            if self.disable_translation_source_lines.get() { String::new() } else { format!(", line {}", pad_start(&line_str, 4, '0')) },
            escape_string(&current_rule_name, true)
        );

        let (default, translations) = {
            let mut translated_strings = self.translated_strings.borrow_mut();
            let mut found: Option<usize> = None;
            for (i, ts) in translated_strings.iter_mut().enumerate() {
                if ts.default == actual_string && ts.context.as_deref() == context {
                    ts.occurrences.push(occurrence.clone());
                    found = Some(i);
                    break;
                }
            }
            let index = match found {
                Some(i) => i,
                None => {
                    //new string we haven't seen yet
                    //console.log("It is a new string");
                    translated_strings.push(TranslatedString {
                        default: actual_string.clone(),
                        occurrences: vec![occurrence.clone()],
                        context: context.map(|x| x.to_string()),
                        comments: None,
                        has_multiple_occurrences_notification: false,
                        translations: OrderedMap::new(),
                    });
                    translated_strings.len() - 1
                }
            };
            (translated_strings[index].default.clone(), translated_strings[index].translations.clone())
        };

        let languages = self.translation_languages.borrow().clone();
        let translated_string_literals: Vec<String> = languages
            .iter()
            .map(|language| {
                //translatedString[language] || translatedString.default
                let text = match translations.get(language) {
                    Some(t) if !t.is_empty() => t.clone(),
                    _ => default.clone(),
                };
                let inner = text.split('\n').enumerate().map(|(j, line)| format!("{}{}{}", lines[j].0, line, lines[j].2)).collect::<Vec<_>>().join("\n");
                format!("{}{}{}", leading_whitespace, inner, trailing_whitespace)
            })
            .collect();
        //console.log(translatedStringLiterals);

        let args: Vec<Ast> = translated_string_literals.iter().map(|x| self.ast_typed(x, "CustomStringLiteral")).collect::<OpyResult<Vec<Ast>>>()?;
        self.ast_args("__translatedString__", args)
    }

    /// The TS function receives the TranslatedString objects of `this.translatedStrings` and mutates their `comments`
    /// array (shared with the generated PO items), so the Rust version takes them mutably.
    pub fn export_to_po_files(&self, translated_strings: &mut [TranslatedString]) -> OpyResult<()> {
        //try { var fs = require("fs"); } catch (e) { ... this.error("Cannot do translations in browsers (fs not found)"); }
        //The file system is always available in the Rust port.

        //Intl.Collator().compare gives the same ordering as localeCompare() with default options, but is much faster for sorting
        let keep_unused_translations = self.keep_unused_translations.get();
        let mut order: Vec<usize> = (0..translated_strings.len()).filter(|&i| !translated_strings[i].occurrences.is_empty() || keep_unused_translations).collect();
        order.sort_by(|&a, &b| {
            let (ts_a, ts_b) = (&translated_strings[a], &translated_strings[b]);
            let used_diff = (!ts_b.occurrences.is_empty()) as i32 - (!ts_a.occurrences.is_empty()) as i32;
            if used_diff != 0 {
                return used_diff.cmp(&0);
            }
            collator_compare(ts_a.occurrences.first().map(|x| x.as_str()).unwrap_or("zzzzz"), ts_b.occurrences.first().map(|x| x.as_str()).unwrap_or("zzzzz"))
        });

        let languages = self.translation_languages.borrow().clone();
        for language in languages.iter().skip(1) {
            //first language is default language

            let mut po = PoFile::new();
            let po_file_path = format!("{}/{}", self.root_path.borrow(), self.main_file_name.borrow().replacen(".opy", &format!(".{}.po", language), 1));

            //Keep the headers that other tools (such as Weblate or Poedit) added to the existing file, in their order
            let mut existing_po_file = self.existing_po_files.borrow().get(language).cloned();
            if existing_po_file.is_none() && Path::new(&po_file_path).exists() {
                let existing_content = read_file_utf8(&po_file_path).unwrap_or_else(|e| panic!("Could not read file '{}': {}", po_file_path, e));
                let existing_po = PoFile::parse(&existing_content);
                existing_po_file = Some(ExistingPoFile {
                    content: existing_content,
                    header_order: existing_po.header_order.clone(),
                    headers: existing_po.headers.clone(),
                });
            }
            let mut existing_headers: OrderedMap<String> = OrderedMap::new();
            if let Some(existing) = &existing_po_file {
                for key in existing.header_order.iter() {
                    //existingPoFile.headers[key] ?? ""
                    existing_headers.insert(key.clone(), existing.headers.get(key).cloned().unwrap_or_else(String::new));
                }
            }

            po.headers = existing_headers;
            po.headers.insert("Content-Type", "text/plain; charset=UTF-8".to_string());
            po.headers.insert("Language", language.clone());
            po.headers.insert("X-Generator", "OverPy".to_string());
            po.items = Vec::new();
            for &index in order.iter() {
                let translated_string = &mut translated_strings[index];
                let mut item = PoItem::new(None);
                item.msgid = translated_string.default.clone();
                //translatedString[language] || ""
                let msgstr = match translated_string.translations.get(language) {
                    Some(t) if !t.is_empty() => t.clone(),
                    _ => String::new(),
                };
                item.msgstr.insert(0, msgstr.clone());
                if let Some(context) = &translated_string.context {
                    if !context.is_empty() {
                        item.msgctxt = Some(context.clone());
                    }
                }
                //item.comments = translatedString.comments || [];
                //When translatedString.comments exists, the array is shared with the item, so the push below also modifies translatedString.comments.
                let mut local_comments: Vec<String> = Vec::new();
                let mut has_put_multiple_occurrences_notification = false;
                let nb_occurrences = translated_string.occurrences.len();
                if nb_occurrences > 1 {
                    item.extracted_comments.push(format!("{} occurrences:", nb_occurrences));
                    if !translated_string.has_multiple_occurrences_notification && translated_string.context.is_none() && msgstr.is_empty() {
                        let todo = "TODO: check if all occurrences have the same translation".to_string();
                        match translated_string.comments.as_mut() {
                            Some(comments) => comments.push(todo),
                            None => local_comments.push(todo),
                        }
                        has_put_multiple_occurrences_notification = true;
                    }
                }
                item.comments = match &translated_string.comments {
                    Some(comments) => comments.clone(),
                    None => local_comments,
                };
                item.flags = OrderedMap::new();
                item.flags.insert("hasMultipleOccurrencesNotification", translated_string.has_multiple_occurrences_notification || has_put_multiple_occurrences_notification);
                if nb_occurrences > 0 {
                    for occurrence in translated_string.occurrences.iter() {
                        item.extracted_comments.push(format!("{}{}", if nb_occurrences > 1 { " - " } else { "" }, remove_line_leading_zeros(occurrence)));
                    }
                } else {
                    item.extracted_comments.push("Unused translation".to_string());
                }
                po.items.push(item);
            }

            let new_content = po.serialize();
            //Don't rewrite the file if nothing changed (the writes are synchronous and are a noticeable part of the compilation time)
            let should_write = match &existing_po_file {
                None => true,
                Some(existing) => existing.content != new_content,
            };
            if should_write {
                //fs.writeFileSync throws a Node error in the TS code, which also aborts the compilation.
                if let Err(e) = std::fs::write(&po_file_path, new_content.as_bytes()) {
                    return Err(self.error(&crate::utils::file::node_fs_error_message(&e, "open", &po_file_path), None));
                }
            }
        }
        Ok(())
    }

    pub fn import_from_po_files(&self) -> OpyResult<Vec<TranslatedString>> {
        //try { var fs = require("fs"); } catch (e) { if (DEBUG_MODE) return []; this.error("Cannot do translations in browsers (fs not found)"); }
        //The file system is always available in the Rust port.

        let mut result: Vec<TranslatedString> = Vec::new();
        let languages = self.translation_languages.borrow().clone();
        for language in languages.iter().skip(1) {
            //first language is default language

            let po_file_path = format!("{}/{}", self.root_path.borrow(), self.main_file_name.borrow().replacen(".opy", &format!(".{}.po", language), 1));
            if !Path::new(&po_file_path).exists() {
                continue;
            }
            let po_file_content = match read_file_utf8(&po_file_path) {
                Ok(content) => content,
                Err(_) => return Err(self.error(&format!("Could not read .po file at '{}'", po_file_path), None)),
            };
            let po = PoFile::parse(&po_file_content);
            self.existing_po_files.borrow_mut().insert(
                language.clone(),
                ExistingPoFile {
                    content: po_file_content.clone(),
                    header_order: po.header_order.clone(),
                    headers: po.headers.clone(),
                },
            );

            if po.headers.get("Language").map(|x| x.as_str()) != Some(language.as_str()) {
                return Err(self.error(&format!("Language in PO file '{}' does not match expected language '{}'", po_file_path, language), None));
            }

            for item in po.items.iter() {
                let mut found: Option<usize> = None;
                for (i, ts) in result.iter().enumerate() {
                    //ts.context === item.msgctxt (ts.context is null when item.msgctxt is "")
                    if ts.default == item.msgid && ts.context == item.msgctxt {
                        found = Some(i);
                        break;
                    }
                }
                let index = match found {
                    Some(i) => i,
                    None => {
                        result.push(TranslatedString {
                            default: item.msgid.clone(),
                            occurrences: Vec::new(),
                            context: item.msgctxt.clone().filter(|x| !x.is_empty()),
                            comments: Some(item.comments.clone()),
                            has_multiple_occurrences_notification: item.flags.get("hasMultipleOccurrencesNotification").copied().unwrap_or(false),
                            translations: OrderedMap::new(),
                        });
                        result.len() - 1
                    }
                };
                //item.msgstr.length > 0 && item.msgstr[0] !== ""
                if item.msgstr_length() > 0 && item.msgstr.get(&0).map(|x| x.as_str()) != Some("") {
                    let msgstr = match item.msgstr.get(&0) {
                        Some(m) => m.clone(),
                        None => panic!("TypeError: Cannot read properties of undefined (reading 'match') (msgstr[0] of '{}' in '{}')", item.msgid, po_file_path),
                    };
                    if msgstr.matches('\n').count() != item.msgid.matches('\n').count() {
                        return Err(self.error(&format!("Invalid number of lines for translation of {}' in '{}' ({})", escape_string(&item.msgid, true), language, escape_string(&msgstr, true)), None));
                    }
                    result[index].translations.insert(language.clone(), msgstr);
                }
            }
        }
        Ok(result)
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Intl.Collator().compare
// ---------------------------------------------------------------------------------------------------------------

/// Whitespace and punctuation/symbols of ASCII, in the order of the ICU root collation (CLDR, non-ignorable punctuation),
/// as given by `new Intl.Collator().compare`. Digits and letters come after.
const ASCII_COLLATION_ORDER: &str = "\t\n\u{B}\u{C}\r _-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$";

/// (base letter, accent) for the precomposed Latin-1 letters. Accents are ordered as in the DUCET secondary weights.
fn latin1_decompose(c: char) -> Option<(char, u32)> {
    const ACUTE: u32 = 1;
    const GRAVE: u32 = 2;
    const CIRCUMFLEX: u32 = 3;
    const RING: u32 = 4;
    const DIAERESIS: u32 = 5;
    const TILDE: u32 = 6;
    const CEDILLA: u32 = 7;
    const STROKE: u32 = 8;
    Some(match c {
        '\u{C0}' => ('A', GRAVE),
        '\u{C1}' => ('A', ACUTE),
        '\u{C2}' => ('A', CIRCUMFLEX),
        '\u{C3}' => ('A', TILDE),
        '\u{C4}' => ('A', DIAERESIS),
        '\u{C5}' => ('A', RING),
        '\u{C7}' => ('C', CEDILLA),
        '\u{C8}' => ('E', GRAVE),
        '\u{C9}' => ('E', ACUTE),
        '\u{CA}' => ('E', CIRCUMFLEX),
        '\u{CB}' => ('E', DIAERESIS),
        '\u{CC}' => ('I', GRAVE),
        '\u{CD}' => ('I', ACUTE),
        '\u{CE}' => ('I', CIRCUMFLEX),
        '\u{CF}' => ('I', DIAERESIS),
        '\u{D1}' => ('N', TILDE),
        '\u{D2}' => ('O', GRAVE),
        '\u{D3}' => ('O', ACUTE),
        '\u{D4}' => ('O', CIRCUMFLEX),
        '\u{D5}' => ('O', TILDE),
        '\u{D6}' => ('O', DIAERESIS),
        '\u{D8}' => ('O', STROKE),
        '\u{D9}' => ('U', GRAVE),
        '\u{DA}' => ('U', ACUTE),
        '\u{DB}' => ('U', CIRCUMFLEX),
        '\u{DC}' => ('U', DIAERESIS),
        '\u{DD}' => ('Y', ACUTE),
        '\u{E0}' => ('a', GRAVE),
        '\u{E1}' => ('a', ACUTE),
        '\u{E2}' => ('a', CIRCUMFLEX),
        '\u{E3}' => ('a', TILDE),
        '\u{E4}' => ('a', DIAERESIS),
        '\u{E5}' => ('a', RING),
        '\u{E7}' => ('c', CEDILLA),
        '\u{E8}' => ('e', GRAVE),
        '\u{E9}' => ('e', ACUTE),
        '\u{EA}' => ('e', CIRCUMFLEX),
        '\u{EB}' => ('e', DIAERESIS),
        '\u{EC}' => ('i', GRAVE),
        '\u{ED}' => ('i', ACUTE),
        '\u{EE}' => ('i', CIRCUMFLEX),
        '\u{EF}' => ('i', DIAERESIS),
        '\u{F1}' => ('n', TILDE),
        '\u{F2}' => ('o', GRAVE),
        '\u{F3}' => ('o', ACUTE),
        '\u{F4}' => ('o', CIRCUMFLEX),
        '\u{F5}' => ('o', TILDE),
        '\u{F6}' => ('o', DIAERESIS),
        '\u{F8}' => ('o', STROKE),
        '\u{F9}' => ('u', GRAVE),
        '\u{FA}' => ('u', ACUTE),
        '\u{FB}' => ('u', CIRCUMFLEX),
        '\u{FC}' => ('u', DIAERESIS),
        '\u{FD}' => ('y', ACUTE),
        '\u{FF}' => ('y', DIAERESIS),
        _ => return None,
    })
}

/// (primary, secondary, tertiary) collation weights of a character; None if the character is ignorable.
/// Exact for ASCII; an approximation of the ICU root collation for other characters.
fn collation_weights(c: char) -> Option<(u32, u32, u32)> {
    if c.is_ascii() {
        if let Some(pos) = ASCII_COLLATION_ORDER.find(c) {
            return Some((1 + pos as u32, 0, 0));
        }
        if c.is_ascii_digit() {
            return Some((0x20_0000 + (c as u32 - '0' as u32), 0, 0));
        }
        if c.is_ascii_alphabetic() {
            let lower = c.to_ascii_lowercase();
            return Some((0x30_0000 + (lower as u32 - 'a' as u32), 0, if c.is_ascii_uppercase() { 1 } else { 0 }));
        }
        //Other control characters are ignorable
        return None;
    }
    if let Some((base, accent)) = latin1_decompose(c) {
        let (primary, _, tertiary) = collation_weights(base)?;
        return Some((primary, accent, tertiary));
    }
    if c.is_control() || is_format_char(c) {
        return None;
    }
    if c.is_whitespace() {
        //Same primary weight as the space, with a tertiary difference
        let space = 1 + ASCII_COLLATION_ORDER.find(' ').unwrap() as u32;
        return Some((space, 0, 1));
    }
    if c.is_alphanumeric() {
        let lower = c.to_lowercase().next().unwrap_or(c);
        return Some((0x40_0000 + lower as u32, 0, if c.is_uppercase() { 1 } else { 0 }));
    }
    //Other punctuation and symbols: after the ASCII ones, before the digits
    Some((0x100 + c as u32, 0, 0))
}

/// Unicode general category Cf (format characters), for the most common ones.
fn is_format_char(c: char) -> bool {
    matches!(c, '\u{AD}' | '\u{600}'..='\u{605}' | '\u{61C}' | '\u{6DD}' | '\u{70F}' | '\u{180E}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{206F}' | '\u{FEFF}' | '\u{FFF9}'..='\u{FFFB}')
}

/// `new Intl.Collator().compare(a, b)`: compares the primary weights, then the secondary weights, then the tertiary weights.
fn collator_compare(a: &str, b: &str) -> Ordering {
    let weights_a: Vec<(u32, u32, u32)> = a.chars().filter_map(collation_weights).collect();
    let weights_b: Vec<(u32, u32, u32)> = b.chars().filter_map(collation_weights).collect();
    let primary = weights_a.iter().map(|w| w.0).cmp(weights_b.iter().map(|w| w.0));
    if primary != Ordering::Equal {
        return primary;
    }
    let secondary = weights_a.iter().map(|w| w.1).cmp(weights_b.iter().map(|w| w.1));
    if secondary != Ordering::Equal {
        return secondary;
    }
    weights_a.iter().map(|w| w.2).cmp(weights_b.iter().map(|w| w.2))
}

// ---------------------------------------------------------------------------------------------------------------
// Port of the npm package `pofile` (lib/po.js, version 1.1.4), limited to what translations.ts uses.
// ---------------------------------------------------------------------------------------------------------------

/// Port of the `PO` class.
#[derive(Clone, Debug)]
struct PoFile {
    comments: Vec<String>,
    extracted_comments: Vec<String>,
    headers: OrderedMap<String>,
    header_order: Vec<String>,
    items: Vec<PoItem>,
}

/// Port of the `PO.Item` class.
#[derive(Clone, Debug)]
struct PoItem {
    msgid: String,
    msgctxt: Option<String>,
    references: Vec<String>,
    msgid_plural: Option<String>,
    /// JS (possibly sparse) array, keyed by plural index.
    msgstr: BTreeMap<usize, String>,
    /// translator comments
    comments: Vec<String>,
    extracted_comments: Vec<String>,
    flags: OrderedMap<bool>,
    obsolete: bool,
    nplurals: f64,
}

impl PoItem {
    /// `new PO.Item({ nplurals })`
    fn new(nplurals: Option<&str>) -> PoItem {
        let nplurals_number = match nplurals {
            Some(n) => js::str_to_num(n),
            None => f64::NAN,
        };
        PoItem {
            msgid: String::new(),
            msgctxt: None,
            references: Vec::new(),
            msgid_plural: None,
            msgstr: BTreeMap::new(),
            comments: Vec::new(),
            extracted_comments: Vec::new(),
            flags: OrderedMap::new(),
            obsolete: false,
            nplurals: if nplurals_number.is_nan() { 2.0 } else { nplurals_number },
        }
    }

    /// `msgstr.length`
    fn msgstr_length(&self) -> usize {
        self.msgstr.keys().next_back().map(|k| k + 1).unwrap_or(0)
    }

    /// `PO.Item.prototype.toString`
    fn serialize(&self) -> String {
        let mut lines: Vec<String> = Vec::new();

        // https://www.gnu.org/software/gettext/manual/html_node/PO-Files.html
        // says order is translator-comments, extracted-comments, references, flags

        for c in self.comments.iter() {
            lines.push(format!("# {}", c));
        }

        for c in self.extracted_comments.iter() {
            lines.push(format!("#. {}", c));
        }

        for reference in self.references.iter() {
            lines.push(format!("#: {}", reference));
        }

        let flags: Vec<&str> = self.flags.iter().filter(|(_, v)| **v).map(|(k, _)| k.as_str()).collect();
        if !flags.is_empty() {
            lines.push(format!("#, {}", flags.join(",")));
        }
        let mk_obsolete = if self.obsolete { "#~ " } else { "" };
        let join_separator = format!("\n{}", mk_obsolete);

        if let Some(text) = &self.msgctxt {
            let processed = process_line_break("msgctxt", text, None);
            lines.push(format!("{}{}", mk_obsolete, processed.join(&join_separator)));
        }
        {
            let processed = process_line_break("msgid", &self.msgid, None);
            lines.push(format!("{}{}", mk_obsolete, processed.join(&join_separator)));
        }
        if let Some(text) = &self.msgid_plural {
            let processed = process_line_break("msgid_plural", text, None);
            lines.push(format!("{}{}", mk_obsolete, processed.join(&join_separator)));
        }
        {
            //msgstr is an array
            let has_translation = self.msgstr.values().any(|t| !t.is_empty());
            let has_msgid_plural = self.msgid_plural.as_ref().map(|p| !p.is_empty()).unwrap_or(false);

            if self.msgstr_length() > 1 {
                //forEach skips the holes of the array
                for (i, t) in self.msgstr.iter() {
                    let processed = process_line_break("msgstr", t, Some(*i));
                    lines.push(format!("{}{}", mk_obsolete, processed.join(&join_separator)));
                }
            } else if has_msgid_plural && !has_translation {
                let mut plural_index: usize = 0;
                while (plural_index as f64) < self.nplurals {
                    //mkObsolete + array: the array is converted to a string with join(",")
                    lines.push(format!("{}{}", mk_obsolete, process("msgstr", "", Some(plural_index)).join(",")));
                    plural_index += 1;
                }
            } else {
                let index = if has_msgid_plural { Some(0) } else { None };
                //text.join() of an array of at most 1 element
                let text = self.msgstr.get(&0).cloned().unwrap_or_else(String::new);
                let processed = process_line_break("msgstr", &text, index);
                lines.push(format!("{}{}", mk_obsolete, processed.join(&join_separator)));
            }
        }

        lines.join("\n")
    }
}

/// reverse what extract(string) method during PO.parse does
fn po_escape(string: &str) -> String {
    // don't unescape \n, since string can never contain it
    // since split('\n') is called on it
    let mut result = String::with_capacity(string.len());
    for c in string.chars() {
        match c {
            '\u{7}' => result.push_str("\\a"),
            '\u{8}' => result.push_str("\\b"),
            '\t' => result.push_str("\\t"),
            '\u{B}' => result.push_str("\\v"),
            '\u{C}' => result.push_str("\\f"),
            '\r' => result.push_str("\\r"),
            '"' => result.push_str("\\\""),
            '\\' => result.push_str("\\\\"),
            _ => result.push(c),
        }
    }
    result
}

/// `_process(keyword, text, i)`
fn process(keyword: &str, text: &str, i: Option<usize>) -> Vec<String> {
    let mut lines = Vec::new();
    let parts: Vec<&str> = text.split('\n').collect();
    let index = match i {
        Some(i) => format!("[{}]", i),
        None => String::new(),
    };
    if parts.len() > 1 {
        lines.push(format!("{}{} \"\"", keyword, index));
        for part in parts.iter() {
            lines.push(format!("\"{}\"", po_escape(part)));
        }
    } else {
        lines.push(format!("{}{} \"{}\"", keyword, index, po_escape(text)));
    }
    lines
}

/// handle \n in single-line texts (can not be handled in _escape)
fn process_line_break(keyword: &str, text: &str, index: Option<usize>) -> Vec<String> {
    let mut processed = process(keyword, text, index);
    for i in 1..processed.len() - 1 {
        let line = &processed[i];
        processed[i] = format!("{}\\n\"", &line[..line.len() - 1]);
    }
    processed
}

/// `/msgid\s+"[^"]/.test(s)`
fn has_real_msgid(s: &str) -> bool {
    for (pos, _) in s.match_indices("msgid") {
        let rest = &s[pos + "msgid".len()..];
        let after_whitespace = rest.trim_start_matches(is_js_whitespace);
        if after_whitespace.len() == rest.len() {
            continue;
        }
        let mut chars = after_whitespace.chars();
        if chars.next() == Some('"') {
            if let Some(c) = chars.next() {
                if c != '"' {
                    return true;
                }
            }
        }
    }
    false
}

/// `/^".*"$/.test(line)` (`.` does not match line terminators)
fn is_quoted_line(line: &str) -> bool {
    line.len() >= 2 && line.starts_with('"') && line.ends_with('"') && !line[1..line.len() - 1].contains(['\r', '\u{2028}', '\u{2029}'])
}

/// `/^".*\\n"$/.test(line)`
fn is_quoted_newline_line(line: &str) -> bool {
    line.len() >= 4 && line.starts_with('"') && line.ends_with("\\n\"") && !line[1..line.len() - 3].contains(['\r', '\u{2028}', '\u{2029}'])
}

/// `extract(string)` of PO.parse
fn po_extract(string: &str) -> String {
    let string = js_trim(string);
    //string.replace(/^[^"]*"|"$/g, '')
    let string = match string.find('"') {
        Some(q) => {
            let rest = &string[q + 1..];
            match rest.strip_suffix('"') {
                Some(r) => r.to_string(),
                None => rest.to_string(),
            }
        }
        None => string,
    };
    //string.replace(/\\([abtnvfr'"\\?]|([0-7]{3})|x([0-9a-fA-F]{2}))/g, ...)
    let chars: Vec<char> = string.chars().collect();
    let mut result = String::with_capacity(string.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\\' && i + 1 < chars.len() {
            let esc = chars[i + 1];
            let simple = match esc {
                'a' => Some('\u{7}'),
                'b' => Some('\u{8}'),
                't' => Some('\t'),
                'n' => Some('\n'),
                'v' => Some('\u{B}'),
                'f' => Some('\u{C}'),
                'r' => Some('\r'),
                '\'' | '"' | '\\' | '?' => Some(esc),
                _ => None,
            };
            if let Some(c) = simple {
                result.push(c);
                i += 2;
                continue;
            }
            if i + 3 < chars.len() && chars[i + 1..i + 4].iter().all(|c| ('0'..='7').contains(c)) {
                let oct: String = chars[i + 1..i + 4].iter().collect();
                let code = u32::from_str_radix(&oct, 8).unwrap();
                result.push(char::from_u32(code).unwrap());
                i += 4;
                continue;
            }
            if esc == 'x' && i + 3 < chars.len() && chars[i + 2].is_ascii_hexdigit() && chars[i + 3].is_ascii_hexdigit() {
                let hex: String = chars[i + 2..i + 4].iter().collect();
                let code = u32::from_str_radix(&hex, 16).unwrap();
                result.push(char::from_u32(code).unwrap());
                i += 4;
                continue;
            }
        }
        result.push(chars[i]);
        i += 1;
    }
    result
}

/// `PO.parsePluralForms(pluralFormsString).nplurals`
fn parse_plural_forms_nplurals(plural_forms_string: &str) -> Option<String> {
    let mut nplurals: Option<String> = None;
    for key_value_string in plural_forms_string.split(';') {
        let trimmed_string = js_trim(key_value_string);
        let (key, value) = match trimmed_string.find('=') {
            Some(equals_index) => (js_trim(&trimmed_string[..equals_index]), js_trim(&trimmed_string[equals_index + 1..])),
            //substring(0, -1) is "" and substring(0) is the whole string
            None => (String::new(), trimmed_string.clone()),
        };
        if key == "nplurals" {
            nplurals = Some(value);
        }
    }
    nplurals
}

/// `finish()` of PO.parse
fn po_finish(item: &mut PoItem, items: &mut Vec<PoItem>, obsolete_count: &mut usize, no_comment_line_count: &mut usize, nplurals: Option<&str>) {
    if !item.msgid.is_empty() {
        if *obsolete_count >= *no_comment_line_count {
            item.obsolete = true;
        }
        *obsolete_count = 0;
        *no_comment_line_count = 0;
        let finished = std::mem::replace(item, PoItem::new(nplurals));
        items.push(finished);
    }
}

impl PoFile {
    /// `new PO()`
    fn new() -> PoFile {
        PoFile {
            comments: Vec::new(),
            extracted_comments: Vec::new(),
            headers: OrderedMap::new(),
            header_order: Vec::new(),
            items: Vec::new(),
        }
    }

    /// `PO.prototype.toString`
    fn serialize(&self) -> String {
        let mut lines: Vec<String> = Vec::new();

        for comment in self.comments.iter() {
            lines.push(js_trim(&format!("# {}", comment)));
        }
        for comment in self.extracted_comments.iter() {
            lines.push(js_trim(&format!("#. {}", comment)));
        }

        lines.push("msgid \"\"".to_string());
        lines.push("msgstr \"\"".to_string());

        let mut header_order: Vec<String> = Vec::new();

        for key in self.header_order.iter() {
            if self.headers.contains_key(key) {
                header_order.push(key.clone());
            }
        }

        for key in self.headers.keys() {
            if !header_order.contains(key) {
                header_order.push(key.clone());
            }
        }

        for key in header_order.iter() {
            lines.push(format!("\"{}: {}\\n\"", key, self.headers.get(key).unwrap()));
        }

        lines.push(String::new());

        for item in self.items.iter() {
            lines.push(item.serialize());
            lines.push(String::new());
        }

        lines.join("\n")
    }

    /// `PO.parse(data)`
    fn parse(data: &str) -> PoFile {
        //support both unix and windows newline formats.
        let data = data.replace("\r\n", "\n");
        let mut po = PoFile::new();
        let mut sections: std::collections::VecDeque<String> = data.split("\n\n").map(|x| x.to_string()).collect();
        let mut headers: Vec<String> = Vec::new();
        //everything until the first 'msgid ""' is considered header
        while sections.front().map(|x| !x.is_empty()).unwrap_or(false) && (headers.is_empty() || !headers.last().unwrap().contains("msgid \"\"")) {
            if has_real_msgid(&sections[0]) {
                //found first real string, adding a dummy header item
                headers.push("msgid \"\"".to_string());
            } else {
                headers.push(sections.pop_front().unwrap());
            }
        }
        let headers = headers.join("\n");
        let lines: Vec<String> = sections.iter().cloned().collect::<Vec<_>>().join("\n").split('\n').map(|x| x.to_string()).collect();

        for key in ["Project-Id-Version", "Report-Msgid-Bugs-To", "POT-Creation-Date", "PO-Revision-Date", "Last-Translator", "Language", "Language-Team", "Content-Type", "Content-Transfer-Encoding", "Plural-Forms"] {
            po.headers.insert(key, String::new());
        }
        po.header_order = Vec::new();

        let mut merged_headers: Vec<String> = Vec::new();
        let mut merge = false;
        for line in headers.split('\n') {
            let mut line = line.to_string();
            if merge {
                //join lines, remove last resp. first "
                let previous = merged_headers.pop().unwrap();
                let mut previous_chars = previous.chars();
                previous_chars.next_back();
                let mut line_chars = line.chars();
                line_chars.next();
                line = format!("{}{}", previous_chars.as_str(), line_chars.as_str());
                merge = false;
            }
            if is_quoted_line(&line) && !is_quoted_newline_line(&line) {
                merge = true;
            }
            merged_headers.push(line);
        }
        for header in merged_headers.iter() {
            if header.starts_with("#.") {
                //header.replace(/^#\.\s*/, '')
                po.extracted_comments.push(header[2..].trim_start_matches(is_js_whitespace).to_string());
            } else if header.starts_with('#') {
                //header.replace(/^#\s*/, '')
                po.comments.push(header[1..].trim_start_matches(is_js_whitespace).to_string());
            } else if header.starts_with('"') {
                let mut header = js_trim(header);
                //.replace(/^"/, '')
                if header.starts_with('"') {
                    header.remove(0);
                }
                //.replace(/\\n"$/, '')
                if header.ends_with("\\n\"") {
                    header.truncate(header.len() - 3);
                }
                let mut p = header.split(':');
                let name = js_trim(p.next().unwrap());
                let value = js_trim(&p.collect::<Vec<_>>().join(":"));
                po.headers.insert(name.clone(), value);
                po.header_order.push(name);
            }
        }

        let nplurals = parse_plural_forms_nplurals(po.headers.get("Plural-Forms").map(|x| x.as_str()).unwrap_or(""));
        let nplurals = nplurals.as_deref();
        let mut item = PoItem::new(nplurals);
        let mut context: Option<&'static str> = None;
        let mut plural: usize = 0;
        let mut obsolete_count: usize = 0;
        let mut no_comment_line_count: usize = 0;
        let mut items: Vec<PoItem> = Vec::new();

        for raw_line in lines.iter() {
            let mut line = js_trim(raw_line);
            let mut line_obsolete = false;

            if line.starts_with("#~") {
                // Obsolete item
                //only remove the obsolte comment mark, here
                //might be, this is a new item, so
                //only remember, this line is marked obsolete, count after line is parsed
                line = js_trim(&line[2..]);
                line_obsolete = true;
            }

            let is_translator_comment = line.starts_with('#') && (line.len() == 1 || line[1..].chars().next().map(is_js_whitespace).unwrap_or(false));

            if line.starts_with("#:") {
                // Reference
                po_finish(&mut item, &mut items, &mut obsolete_count, &mut no_comment_line_count, nplurals);
                item.references.push(js_trim(&line[2..]));
            } else if line.starts_with("#,") {
                // Flags
                po_finish(&mut item, &mut items, &mut obsolete_count, &mut no_comment_line_count, nplurals);
                let flags = js_trim(&line[2..]);
                for flag in flags.split(',') {
                    item.flags.insert(flag, true);
                }
            } else if is_translator_comment {
                // Translator comment
                po_finish(&mut item, &mut items, &mut obsolete_count, &mut no_comment_line_count, nplurals);
                item.comments.push(js_trim(&line[1..]));
            } else if line.starts_with("#.") {
                // Extracted comment
                po_finish(&mut item, &mut items, &mut obsolete_count, &mut no_comment_line_count, nplurals);
                item.extracted_comments.push(js_trim(&line[2..]));
            } else if line.starts_with("msgid_plural") {
                // Plural form
                item.msgid_plural = Some(po_extract(&line));
                context = Some("msgid_plural");
                no_comment_line_count += 1;
            } else if line.starts_with("msgid") {
                // Original
                po_finish(&mut item, &mut items, &mut obsolete_count, &mut no_comment_line_count, nplurals);
                item.msgid = po_extract(&line);
                context = Some("msgid");
                no_comment_line_count += 1;
            } else if line.starts_with("msgstr") {
                // Translation
                //var m = line.match(/^msgstr\[(\d+)\]/); plural = m && m[1] ? parseInt(m[1]) : 0;
                plural = 0;
                if let Some(rest) = line.strip_prefix("msgstr[") {
                    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
                    if !digits.is_empty() && rest[digits.len()..].starts_with(']') {
                        plural = digits.parse::<usize>().unwrap_or(usize::MAX);
                    }
                }
                item.msgstr.insert(plural, po_extract(&line));
                context = Some("msgstr");
                no_comment_line_count += 1;
            } else if line.starts_with("msgctxt") {
                // Context
                po_finish(&mut item, &mut items, &mut obsolete_count, &mut no_comment_line_count, nplurals);
                item.msgctxt = Some(po_extract(&line));
                context = Some("msgctxt");
                no_comment_line_count += 1;
            } else {
                // Probably multiline string or blank
                if !line.is_empty() {
                    no_comment_line_count += 1;
                    //JS string concatenation: undefined/null + str gives "undefined..."/"null..."
                    match context {
                        Some("msgstr") => {
                            let current = item.msgstr.remove(&plural).unwrap_or_else(|| "undefined".to_string());
                            item.msgstr.insert(plural, format!("{}{}", current, po_extract(&line)));
                        }
                        Some("msgid") => {
                            let extracted = po_extract(&line);
                            item.msgid.push_str(&extracted);
                        }
                        Some("msgid_plural") => {
                            let current = item.msgid_plural.take().unwrap_or_else(|| "null".to_string());
                            item.msgid_plural = Some(format!("{}{}", current, po_extract(&line)));
                        }
                        Some("msgctxt") => {
                            let current = item.msgctxt.take().unwrap_or_else(|| "null".to_string());
                            item.msgctxt = Some(format!("{}{}", current, po_extract(&line)));
                        }
                        _ => {}
                    }
                }
            }

            if line_obsolete {
                // Count obsolete lines for this item
                obsolete_count += 1;
            }
        }
        po_finish(&mut item, &mut items, &mut obsolete_count, &mut no_comment_line_count, nplurals);
        po.items = items;

        po
    }
}

//Generated with node (Unicode 16.0): the code point ranges matched by /[\p{Separator}\p{Other}\u00AD\u3164\u0001-\u001F]/u
//(\p{Other} includes the unassigned code points; surrogates are included for completeness).
const SEPARATOR_OR_OTHER_RANGES: [(u32, u32); 738] = [
    (0x0, 0x20), (0x7F, 0xA0), (0xAD, 0xAD), (0x378, 0x379), (0x380, 0x383), (0x38B, 0x38B),
    (0x38D, 0x38D), (0x3A2, 0x3A2), (0x530, 0x530), (0x557, 0x558), (0x58B, 0x58C), (0x590, 0x590),
    (0x5C8, 0x5CF), (0x5EB, 0x5EE), (0x5F5, 0x605), (0x61C, 0x61C), (0x6DD, 0x6DD), (0x70E, 0x70F),
    (0x74B, 0x74C), (0x7B2, 0x7BF), (0x7FB, 0x7FC), (0x82E, 0x82F), (0x83F, 0x83F), (0x85C, 0x85D),
    (0x85F, 0x85F), (0x86B, 0x86F), (0x88F, 0x896), (0x8E2, 0x8E2), (0x984, 0x984), (0x98D, 0x98E),
    (0x991, 0x992), (0x9A9, 0x9A9), (0x9B1, 0x9B1), (0x9B3, 0x9B5), (0x9BA, 0x9BB), (0x9C5, 0x9C6),
    (0x9C9, 0x9CA), (0x9CF, 0x9D6), (0x9D8, 0x9DB), (0x9DE, 0x9DE), (0x9E4, 0x9E5), (0x9FF, 0xA00),
    (0xA04, 0xA04), (0xA0B, 0xA0E), (0xA11, 0xA12), (0xA29, 0xA29), (0xA31, 0xA31), (0xA34, 0xA34),
    (0xA37, 0xA37), (0xA3A, 0xA3B), (0xA3D, 0xA3D), (0xA43, 0xA46), (0xA49, 0xA4A), (0xA4E, 0xA50),
    (0xA52, 0xA58), (0xA5D, 0xA5D), (0xA5F, 0xA65), (0xA77, 0xA80), (0xA84, 0xA84), (0xA8E, 0xA8E),
    (0xA92, 0xA92), (0xAA9, 0xAA9), (0xAB1, 0xAB1), (0xAB4, 0xAB4), (0xABA, 0xABB), (0xAC6, 0xAC6),
    (0xACA, 0xACA), (0xACE, 0xACF), (0xAD1, 0xADF), (0xAE4, 0xAE5), (0xAF2, 0xAF8), (0xB00, 0xB00),
    (0xB04, 0xB04), (0xB0D, 0xB0E), (0xB11, 0xB12), (0xB29, 0xB29), (0xB31, 0xB31), (0xB34, 0xB34),
    (0xB3A, 0xB3B), (0xB45, 0xB46), (0xB49, 0xB4A), (0xB4E, 0xB54), (0xB58, 0xB5B), (0xB5E, 0xB5E),
    (0xB64, 0xB65), (0xB78, 0xB81), (0xB84, 0xB84), (0xB8B, 0xB8D), (0xB91, 0xB91), (0xB96, 0xB98),
    (0xB9B, 0xB9B), (0xB9D, 0xB9D), (0xBA0, 0xBA2), (0xBA5, 0xBA7), (0xBAB, 0xBAD), (0xBBA, 0xBBD),
    (0xBC3, 0xBC5), (0xBC9, 0xBC9), (0xBCE, 0xBCF), (0xBD1, 0xBD6), (0xBD8, 0xBE5), (0xBFB, 0xBFF),
    (0xC0D, 0xC0D), (0xC11, 0xC11), (0xC29, 0xC29), (0xC3A, 0xC3B), (0xC45, 0xC45), (0xC49, 0xC49),
    (0xC4E, 0xC54), (0xC57, 0xC57), (0xC5B, 0xC5C), (0xC5E, 0xC5F), (0xC64, 0xC65), (0xC70, 0xC76),
    (0xC8D, 0xC8D), (0xC91, 0xC91), (0xCA9, 0xCA9), (0xCB4, 0xCB4), (0xCBA, 0xCBB), (0xCC5, 0xCC5),
    (0xCC9, 0xCC9), (0xCCE, 0xCD4), (0xCD7, 0xCDC), (0xCDF, 0xCDF), (0xCE4, 0xCE5), (0xCF0, 0xCF0),
    (0xCF4, 0xCFF), (0xD0D, 0xD0D), (0xD11, 0xD11), (0xD45, 0xD45), (0xD49, 0xD49), (0xD50, 0xD53),
    (0xD64, 0xD65), (0xD80, 0xD80), (0xD84, 0xD84), (0xD97, 0xD99), (0xDB2, 0xDB2), (0xDBC, 0xDBC),
    (0xDBE, 0xDBF), (0xDC7, 0xDC9), (0xDCB, 0xDCE), (0xDD5, 0xDD5), (0xDD7, 0xDD7), (0xDE0, 0xDE5),
    (0xDF0, 0xDF1), (0xDF5, 0xE00), (0xE3B, 0xE3E), (0xE5C, 0xE80), (0xE83, 0xE83), (0xE85, 0xE85),
    (0xE8B, 0xE8B), (0xEA4, 0xEA4), (0xEA6, 0xEA6), (0xEBE, 0xEBF), (0xEC5, 0xEC5), (0xEC7, 0xEC7),
    (0xECF, 0xECF), (0xEDA, 0xEDB), (0xEE0, 0xEFF), (0xF48, 0xF48), (0xF6D, 0xF70), (0xF98, 0xF98),
    (0xFBD, 0xFBD), (0xFCD, 0xFCD), (0xFDB, 0xFFF), (0x10C6, 0x10C6), (0x10C8, 0x10CC), (0x10CE, 0x10CF),
    (0x1249, 0x1249), (0x124E, 0x124F), (0x1257, 0x1257), (0x1259, 0x1259), (0x125E, 0x125F), (0x1289, 0x1289),
    (0x128E, 0x128F), (0x12B1, 0x12B1), (0x12B6, 0x12B7), (0x12BF, 0x12BF), (0x12C1, 0x12C1), (0x12C6, 0x12C7),
    (0x12D7, 0x12D7), (0x1311, 0x1311), (0x1316, 0x1317), (0x135B, 0x135C), (0x137D, 0x137F), (0x139A, 0x139F),
    (0x13F6, 0x13F7), (0x13FE, 0x13FF), (0x1680, 0x1680), (0x169D, 0x169F), (0x16F9, 0x16FF), (0x1716, 0x171E),
    (0x1737, 0x173F), (0x1754, 0x175F), (0x176D, 0x176D), (0x1771, 0x1771), (0x1774, 0x177F), (0x17DE, 0x17DF),
    (0x17EA, 0x17EF), (0x17FA, 0x17FF), (0x180E, 0x180E), (0x181A, 0x181F), (0x1879, 0x187F), (0x18AB, 0x18AF),
    (0x18F6, 0x18FF), (0x191F, 0x191F), (0x192C, 0x192F), (0x193C, 0x193F), (0x1941, 0x1943), (0x196E, 0x196F),
    (0x1975, 0x197F), (0x19AC, 0x19AF), (0x19CA, 0x19CF), (0x19DB, 0x19DD), (0x1A1C, 0x1A1D), (0x1A5F, 0x1A5F),
    (0x1A7D, 0x1A7E), (0x1A8A, 0x1A8F), (0x1A9A, 0x1A9F), (0x1AAE, 0x1AAF), (0x1ACF, 0x1AFF), (0x1B4D, 0x1B4D),
    (0x1BF4, 0x1BFB), (0x1C38, 0x1C3A), (0x1C4A, 0x1C4C), (0x1C8B, 0x1C8F), (0x1CBB, 0x1CBC), (0x1CC8, 0x1CCF),
    (0x1CFB, 0x1CFF), (0x1F16, 0x1F17), (0x1F1E, 0x1F1F), (0x1F46, 0x1F47), (0x1F4E, 0x1F4F), (0x1F58, 0x1F58),
    (0x1F5A, 0x1F5A), (0x1F5C, 0x1F5C), (0x1F5E, 0x1F5E), (0x1F7E, 0x1F7F), (0x1FB5, 0x1FB5), (0x1FC5, 0x1FC5),
    (0x1FD4, 0x1FD5), (0x1FDC, 0x1FDC), (0x1FF0, 0x1FF1), (0x1FF5, 0x1FF5), (0x1FFF, 0x200F), (0x2028, 0x202F),
    (0x205F, 0x206F), (0x2072, 0x2073), (0x208F, 0x208F), (0x209D, 0x209F), (0x20C1, 0x20CF), (0x20F1, 0x20FF),
    (0x218C, 0x218F), (0x242A, 0x243F), (0x244B, 0x245F), (0x2B74, 0x2B75), (0x2B96, 0x2B96), (0x2CF4, 0x2CF8),
    (0x2D26, 0x2D26), (0x2D28, 0x2D2C), (0x2D2E, 0x2D2F), (0x2D68, 0x2D6E), (0x2D71, 0x2D7E), (0x2D97, 0x2D9F),
    (0x2DA7, 0x2DA7), (0x2DAF, 0x2DAF), (0x2DB7, 0x2DB7), (0x2DBF, 0x2DBF), (0x2DC7, 0x2DC7), (0x2DCF, 0x2DCF),
    (0x2DD7, 0x2DD7), (0x2DDF, 0x2DDF), (0x2E5E, 0x2E7F), (0x2E9A, 0x2E9A), (0x2EF4, 0x2EFF), (0x2FD6, 0x2FEF),
    (0x3000, 0x3000), (0x3040, 0x3040), (0x3097, 0x3098), (0x3100, 0x3104), (0x3130, 0x3130), (0x3164, 0x3164),
    (0x318F, 0x318F), (0x31E6, 0x31EE), (0x321F, 0x321F), (0xA48D, 0xA48F), (0xA4C7, 0xA4CF), (0xA62C, 0xA63F),
    (0xA6F8, 0xA6FF), (0xA7CE, 0xA7CF), (0xA7D2, 0xA7D2), (0xA7D4, 0xA7D4), (0xA7DD, 0xA7F1), (0xA82D, 0xA82F),
    (0xA83A, 0xA83F), (0xA878, 0xA87F), (0xA8C6, 0xA8CD), (0xA8DA, 0xA8DF), (0xA954, 0xA95E), (0xA97D, 0xA97F),
    (0xA9CE, 0xA9CE), (0xA9DA, 0xA9DD), (0xA9FF, 0xA9FF), (0xAA37, 0xAA3F), (0xAA4E, 0xAA4F), (0xAA5A, 0xAA5B),
    (0xAAC3, 0xAADA), (0xAAF7, 0xAB00), (0xAB07, 0xAB08), (0xAB0F, 0xAB10), (0xAB17, 0xAB1F), (0xAB27, 0xAB27),
    (0xAB2F, 0xAB2F), (0xAB6C, 0xAB6F), (0xABEE, 0xABEF), (0xABFA, 0xABFF), (0xD7A4, 0xD7AF), (0xD7C7, 0xD7CA),
    (0xD7FC, 0xF8FF), (0xFA6E, 0xFA6F), (0xFADA, 0xFAFF), (0xFB07, 0xFB12), (0xFB18, 0xFB1C), (0xFB37, 0xFB37),
    (0xFB3D, 0xFB3D), (0xFB3F, 0xFB3F), (0xFB42, 0xFB42), (0xFB45, 0xFB45), (0xFBC3, 0xFBD2), (0xFD90, 0xFD91),
    (0xFDC8, 0xFDCE), (0xFDD0, 0xFDEF), (0xFE1A, 0xFE1F), (0xFE53, 0xFE53), (0xFE67, 0xFE67), (0xFE6C, 0xFE6F),
    (0xFE75, 0xFE75), (0xFEFD, 0xFF00), (0xFFBF, 0xFFC1), (0xFFC8, 0xFFC9), (0xFFD0, 0xFFD1), (0xFFD8, 0xFFD9),
    (0xFFDD, 0xFFDF), (0xFFE7, 0xFFE7), (0xFFEF, 0xFFFB), (0xFFFE, 0xFFFF), (0x1000C, 0x1000C), (0x10027, 0x10027),
    (0x1003B, 0x1003B), (0x1003E, 0x1003E), (0x1004E, 0x1004F), (0x1005E, 0x1007F), (0x100FB, 0x100FF), (0x10103, 0x10106),
    (0x10134, 0x10136), (0x1018F, 0x1018F), (0x1019D, 0x1019F), (0x101A1, 0x101CF), (0x101FE, 0x1027F), (0x1029D, 0x1029F),
    (0x102D1, 0x102DF), (0x102FC, 0x102FF), (0x10324, 0x1032C), (0x1034B, 0x1034F), (0x1037B, 0x1037F), (0x1039E, 0x1039E),
    (0x103C4, 0x103C7), (0x103D6, 0x103FF), (0x1049E, 0x1049F), (0x104AA, 0x104AF), (0x104D4, 0x104D7), (0x104FC, 0x104FF),
    (0x10528, 0x1052F), (0x10564, 0x1056E), (0x1057B, 0x1057B), (0x1058B, 0x1058B), (0x10593, 0x10593), (0x10596, 0x10596),
    (0x105A2, 0x105A2), (0x105B2, 0x105B2), (0x105BA, 0x105BA), (0x105BD, 0x105BF), (0x105F4, 0x105FF), (0x10737, 0x1073F),
    (0x10756, 0x1075F), (0x10768, 0x1077F), (0x10786, 0x10786), (0x107B1, 0x107B1), (0x107BB, 0x107FF), (0x10806, 0x10807),
    (0x10809, 0x10809), (0x10836, 0x10836), (0x10839, 0x1083B), (0x1083D, 0x1083E), (0x10856, 0x10856), (0x1089F, 0x108A6),
    (0x108B0, 0x108DF), (0x108F3, 0x108F3), (0x108F6, 0x108FA), (0x1091C, 0x1091E), (0x1093A, 0x1093E), (0x10940, 0x1097F),
    (0x109B8, 0x109BB), (0x109D0, 0x109D1), (0x10A04, 0x10A04), (0x10A07, 0x10A0B), (0x10A14, 0x10A14), (0x10A18, 0x10A18),
    (0x10A36, 0x10A37), (0x10A3B, 0x10A3E), (0x10A49, 0x10A4F), (0x10A59, 0x10A5F), (0x10AA0, 0x10ABF), (0x10AE7, 0x10AEA),
    (0x10AF7, 0x10AFF), (0x10B36, 0x10B38), (0x10B56, 0x10B57), (0x10B73, 0x10B77), (0x10B92, 0x10B98), (0x10B9D, 0x10BA8),
    (0x10BB0, 0x10BFF), (0x10C49, 0x10C7F), (0x10CB3, 0x10CBF), (0x10CF3, 0x10CF9), (0x10D28, 0x10D2F), (0x10D3A, 0x10D3F),
    (0x10D66, 0x10D68), (0x10D86, 0x10D8D), (0x10D90, 0x10E5F), (0x10E7F, 0x10E7F), (0x10EAA, 0x10EAA), (0x10EAE, 0x10EAF),
    (0x10EB2, 0x10EC1), (0x10EC5, 0x10EFB), (0x10F28, 0x10F2F), (0x10F5A, 0x10F6F), (0x10F8A, 0x10FAF), (0x10FCC, 0x10FDF),
    (0x10FF7, 0x10FFF), (0x1104E, 0x11051), (0x11076, 0x1107E), (0x110BD, 0x110BD), (0x110C3, 0x110CF), (0x110E9, 0x110EF),
    (0x110FA, 0x110FF), (0x11135, 0x11135), (0x11148, 0x1114F), (0x11177, 0x1117F), (0x111E0, 0x111E0), (0x111F5, 0x111FF),
    (0x11212, 0x11212), (0x11242, 0x1127F), (0x11287, 0x11287), (0x11289, 0x11289), (0x1128E, 0x1128E), (0x1129E, 0x1129E),
    (0x112AA, 0x112AF), (0x112EB, 0x112EF), (0x112FA, 0x112FF), (0x11304, 0x11304), (0x1130D, 0x1130E), (0x11311, 0x11312),
    (0x11329, 0x11329), (0x11331, 0x11331), (0x11334, 0x11334), (0x1133A, 0x1133A), (0x11345, 0x11346), (0x11349, 0x1134A),
    (0x1134E, 0x1134F), (0x11351, 0x11356), (0x11358, 0x1135C), (0x11364, 0x11365), (0x1136D, 0x1136F), (0x11375, 0x1137F),
    (0x1138A, 0x1138A), (0x1138C, 0x1138D), (0x1138F, 0x1138F), (0x113B6, 0x113B6), (0x113C1, 0x113C1), (0x113C3, 0x113C4),
    (0x113C6, 0x113C6), (0x113CB, 0x113CB), (0x113D6, 0x113D6), (0x113D9, 0x113E0), (0x113E3, 0x113FF), (0x1145C, 0x1145C),
    (0x11462, 0x1147F), (0x114C8, 0x114CF), (0x114DA, 0x1157F), (0x115B6, 0x115B7), (0x115DE, 0x115FF), (0x11645, 0x1164F),
    (0x1165A, 0x1165F), (0x1166D, 0x1167F), (0x116BA, 0x116BF), (0x116CA, 0x116CF), (0x116E4, 0x116FF), (0x1171B, 0x1171C),
    (0x1172C, 0x1172F), (0x11747, 0x117FF), (0x1183C, 0x1189F), (0x118F3, 0x118FE), (0x11907, 0x11908), (0x1190A, 0x1190B),
    (0x11914, 0x11914), (0x11917, 0x11917), (0x11936, 0x11936), (0x11939, 0x1193A), (0x11947, 0x1194F), (0x1195A, 0x1199F),
    (0x119A8, 0x119A9), (0x119D8, 0x119D9), (0x119E5, 0x119FF), (0x11A48, 0x11A4F), (0x11AA3, 0x11AAF), (0x11AF9, 0x11AFF),
    (0x11B0A, 0x11BBF), (0x11BE2, 0x11BEF), (0x11BFA, 0x11BFF), (0x11C09, 0x11C09), (0x11C37, 0x11C37), (0x11C46, 0x11C4F),
    (0x11C6D, 0x11C6F), (0x11C90, 0x11C91), (0x11CA8, 0x11CA8), (0x11CB7, 0x11CFF), (0x11D07, 0x11D07), (0x11D0A, 0x11D0A),
    (0x11D37, 0x11D39), (0x11D3B, 0x11D3B), (0x11D3E, 0x11D3E), (0x11D48, 0x11D4F), (0x11D5A, 0x11D5F), (0x11D66, 0x11D66),
    (0x11D69, 0x11D69), (0x11D8F, 0x11D8F), (0x11D92, 0x11D92), (0x11D99, 0x11D9F), (0x11DAA, 0x11EDF), (0x11EF9, 0x11EFF),
    (0x11F11, 0x11F11), (0x11F3B, 0x11F3D), (0x11F5B, 0x11FAF), (0x11FB1, 0x11FBF), (0x11FF2, 0x11FFE), (0x1239A, 0x123FF),
    (0x1246F, 0x1246F), (0x12475, 0x1247F), (0x12544, 0x12F8F), (0x12FF3, 0x12FFF), (0x13430, 0x1343F), (0x13456, 0x1345F),
    (0x143FB, 0x143FF), (0x14647, 0x160FF), (0x1613A, 0x167FF), (0x16A39, 0x16A3F), (0x16A5F, 0x16A5F), (0x16A6A, 0x16A6D),
    (0x16ABF, 0x16ABF), (0x16ACA, 0x16ACF), (0x16AEE, 0x16AEF), (0x16AF6, 0x16AFF), (0x16B46, 0x16B4F), (0x16B5A, 0x16B5A),
    (0x16B62, 0x16B62), (0x16B78, 0x16B7C), (0x16B90, 0x16D3F), (0x16D7A, 0x16E3F), (0x16E9B, 0x16EFF), (0x16F4B, 0x16F4E),
    (0x16F88, 0x16F8E), (0x16FA0, 0x16FDF), (0x16FE5, 0x16FEF), (0x16FF2, 0x16FFF), (0x187F8, 0x187FF), (0x18CD6, 0x18CFE),
    (0x18D09, 0x1AFEF), (0x1AFF4, 0x1AFF4), (0x1AFFC, 0x1AFFC), (0x1AFFF, 0x1AFFF), (0x1B123, 0x1B131), (0x1B133, 0x1B14F),
    (0x1B153, 0x1B154), (0x1B156, 0x1B163), (0x1B168, 0x1B16F), (0x1B2FC, 0x1BBFF), (0x1BC6B, 0x1BC6F), (0x1BC7D, 0x1BC7F),
    (0x1BC89, 0x1BC8F), (0x1BC9A, 0x1BC9B), (0x1BCA0, 0x1CBFF), (0x1CCFA, 0x1CCFF), (0x1CEB4, 0x1CEFF), (0x1CF2E, 0x1CF2F),
    (0x1CF47, 0x1CF4F), (0x1CFC4, 0x1CFFF), (0x1D0F6, 0x1D0FF), (0x1D127, 0x1D128), (0x1D173, 0x1D17A), (0x1D1EB, 0x1D1FF),
    (0x1D246, 0x1D2BF), (0x1D2D4, 0x1D2DF), (0x1D2F4, 0x1D2FF), (0x1D357, 0x1D35F), (0x1D379, 0x1D3FF), (0x1D455, 0x1D455),
    (0x1D49D, 0x1D49D), (0x1D4A0, 0x1D4A1), (0x1D4A3, 0x1D4A4), (0x1D4A7, 0x1D4A8), (0x1D4AD, 0x1D4AD), (0x1D4BA, 0x1D4BA),
    (0x1D4BC, 0x1D4BC), (0x1D4C4, 0x1D4C4), (0x1D506, 0x1D506), (0x1D50B, 0x1D50C), (0x1D515, 0x1D515), (0x1D51D, 0x1D51D),
    (0x1D53A, 0x1D53A), (0x1D53F, 0x1D53F), (0x1D545, 0x1D545), (0x1D547, 0x1D549), (0x1D551, 0x1D551), (0x1D6A6, 0x1D6A7),
    (0x1D7CC, 0x1D7CD), (0x1DA8C, 0x1DA9A), (0x1DAA0, 0x1DAA0), (0x1DAB0, 0x1DEFF), (0x1DF1F, 0x1DF24), (0x1DF2B, 0x1DFFF),
    (0x1E007, 0x1E007), (0x1E019, 0x1E01A), (0x1E022, 0x1E022), (0x1E025, 0x1E025), (0x1E02B, 0x1E02F), (0x1E06E, 0x1E08E),
    (0x1E090, 0x1E0FF), (0x1E12D, 0x1E12F), (0x1E13E, 0x1E13F), (0x1E14A, 0x1E14D), (0x1E150, 0x1E28F), (0x1E2AF, 0x1E2BF),
    (0x1E2FA, 0x1E2FE), (0x1E300, 0x1E4CF), (0x1E4FA, 0x1E5CF), (0x1E5FB, 0x1E5FE), (0x1E600, 0x1E7DF), (0x1E7E7, 0x1E7E7),
    (0x1E7EC, 0x1E7EC), (0x1E7EF, 0x1E7EF), (0x1E7FF, 0x1E7FF), (0x1E8C5, 0x1E8C6), (0x1E8D7, 0x1E8FF), (0x1E94C, 0x1E94F),
    (0x1E95A, 0x1E95D), (0x1E960, 0x1EC70), (0x1ECB5, 0x1ED00), (0x1ED3E, 0x1EDFF), (0x1EE04, 0x1EE04), (0x1EE20, 0x1EE20),
    (0x1EE23, 0x1EE23), (0x1EE25, 0x1EE26), (0x1EE28, 0x1EE28), (0x1EE33, 0x1EE33), (0x1EE38, 0x1EE38), (0x1EE3A, 0x1EE3A),
    (0x1EE3C, 0x1EE41), (0x1EE43, 0x1EE46), (0x1EE48, 0x1EE48), (0x1EE4A, 0x1EE4A), (0x1EE4C, 0x1EE4C), (0x1EE50, 0x1EE50),
    (0x1EE53, 0x1EE53), (0x1EE55, 0x1EE56), (0x1EE58, 0x1EE58), (0x1EE5A, 0x1EE5A), (0x1EE5C, 0x1EE5C), (0x1EE5E, 0x1EE5E),
    (0x1EE60, 0x1EE60), (0x1EE63, 0x1EE63), (0x1EE65, 0x1EE66), (0x1EE6B, 0x1EE6B), (0x1EE73, 0x1EE73), (0x1EE78, 0x1EE78),
    (0x1EE7D, 0x1EE7D), (0x1EE7F, 0x1EE7F), (0x1EE8A, 0x1EE8A), (0x1EE9C, 0x1EEA0), (0x1EEA4, 0x1EEA4), (0x1EEAA, 0x1EEAA),
    (0x1EEBC, 0x1EEEF), (0x1EEF2, 0x1EFFF), (0x1F02C, 0x1F02F), (0x1F094, 0x1F09F), (0x1F0AF, 0x1F0B0), (0x1F0C0, 0x1F0C0),
    (0x1F0D0, 0x1F0D0), (0x1F0F6, 0x1F0FF), (0x1F1AE, 0x1F1E5), (0x1F203, 0x1F20F), (0x1F23C, 0x1F23F), (0x1F249, 0x1F24F),
    (0x1F252, 0x1F25F), (0x1F266, 0x1F2FF), (0x1F6D8, 0x1F6DB), (0x1F6ED, 0x1F6EF), (0x1F6FD, 0x1F6FF), (0x1F777, 0x1F77A),
    (0x1F7DA, 0x1F7DF), (0x1F7EC, 0x1F7EF), (0x1F7F1, 0x1F7FF), (0x1F80C, 0x1F80F), (0x1F848, 0x1F84F), (0x1F85A, 0x1F85F),
    (0x1F888, 0x1F88F), (0x1F8AE, 0x1F8AF), (0x1F8BC, 0x1F8BF), (0x1F8C2, 0x1F8FF), (0x1FA54, 0x1FA5F), (0x1FA6E, 0x1FA6F),
    (0x1FA7D, 0x1FA7F), (0x1FA8A, 0x1FA8E), (0x1FAC7, 0x1FACD), (0x1FADD, 0x1FADE), (0x1FAEA, 0x1FAEF), (0x1FAF9, 0x1FAFF),
    (0x1FB93, 0x1FB93), (0x1FBFA, 0x1FFFF), (0x2A6E0, 0x2A6FF), (0x2B73A, 0x2B73F), (0x2B81E, 0x2B81F), (0x2CEA2, 0x2CEAF),
    (0x2EBE1, 0x2EBEF), (0x2EE5E, 0x2F7FF), (0x2FA1E, 0x2FFFF), (0x3134B, 0x3134F), (0x323B0, 0xE00FF), (0xE01F0, 0x10FFFF),
];
