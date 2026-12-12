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

//! Port of src/compiler/functions/createCasedProgressBarIwt.ts.
//!
//! The TS code iterates over the text with UTF-16 indexes. The Rust port iterates over chars: a character outside of
//! the BMP is two UTF-16 code units in JS, none of which is in `alphabet` or in `blizzGlobalWidths` (whose keys are all
//! single code units), so it is handled as two characters of the default width that always stay together.

use std::sync::OnceLock;

use crate::prelude::*;

/// Entry of the `alphabet` table of the TS code.
#[allow(dead_code)]
struct CasedLetter {
    letter: char,
    lower: &'static str,
    width: f64,
    xmin: f64,
    lower_width: f64,
    lower_xmin: f64,
}

static ALPHABET: [CasedLetter; 26] = [
    CasedLetter { letter: 'a', lower: "\u{ff41}", width: 285.0, xmin: 21.0, lower_width: 512.0, lower_xmin: 130.0 },
    CasedLetter { letter: 'b', lower: "\u{ff42}", width: 285.0, xmin: 28.0, lower_width: 512.0, lower_xmin: 136.0 },
    CasedLetter { letter: 'c', lower: "\u{ff43}", width: 256.0, xmin: 16.0, lower_width: 512.0, lower_xmin: 142.0 },
    CasedLetter { letter: 'd', lower: "\u{ff44}", width: 285.0, xmin: 13.0, lower_width: 512.0, lower_xmin: 136.0 },
    CasedLetter { letter: 'e', lower: "\u{ff45}", width: 285.0, xmin: 20.0, lower_width: 512.0, lower_xmin: 135.0 },
    CasedLetter { letter: 'f', lower: "\u{ff46}", width: 142.0, xmin: 9.0, lower_width: 512.0, lower_xmin: 195.0 },
    CasedLetter { letter: 'g', lower: "\u{ff47}", width: 285.0, xmin: 15.0, lower_width: 512.0, lower_xmin: 138.0 },
    CasedLetter { letter: 'h', lower: "\u{ff48}", width: 285.0, xmin: 36.0, lower_width: 512.0, lower_xmin: 150.0 },
    CasedLetter { letter: 'i', lower: "\u{456}", width: 114.0, xmin: 34.0, lower_width: 115.0, lower_xmin: 36.0 },
    CasedLetter { letter: 'j', lower: "\u{458}", width: 114.0, xmin: -9.0, lower_width: 115.0, lower_xmin: -9.0 },
    CasedLetter { letter: 'k', lower: "\u{ff4b}", width: 256.0, xmin: 30.0, lower_width: 512.0, lower_xmin: 142.0 },
    CasedLetter { letter: 'l', lower: "I", width: 114.0, xmin: 35.0, lower_width: 142.0, lower_xmin: 51.0 },
    CasedLetter { letter: 'm', lower: "\u{ff4d}", width: 426.0, xmin: 36.0, lower_width: 512.0, lower_xmin: 79.0 },
    CasedLetter { letter: 'n', lower: "\u{ff4e}", width: 285.0, xmin: 36.0, lower_width: 512.0, lower_xmin: 149.0 },
    CasedLetter { letter: 'o', lower: "\u{ff4f}", width: 285.0, xmin: 18.0, lower_width: 512.0, lower_xmin: 135.0 },
    CasedLetter { letter: 'p', lower: "\u{ff50}", width: 285.0, xmin: 28.0, lower_width: 512.0, lower_xmin: 136.0 },
    CasedLetter { letter: 'q', lower: "\u{ff51}", width: 285.0, xmin: 13.0, lower_width: 512.0, lower_xmin: 136.0 },
    CasedLetter { letter: 'r', lower: "\u{ff52}", width: 170.0, xmin: 35.0, lower_width: 512.0, lower_xmin: 191.0 },
    CasedLetter { letter: 's', lower: "\u{ff53}", width: 256.0, xmin: 17.0, lower_width: 512.0, lower_xmin: 147.0 },
    CasedLetter { letter: 't', lower: "\u{ff54}", width: 142.0, xmin: 7.0, lower_width: 512.0, lower_xmin: 195.0 },
    CasedLetter { letter: 'u', lower: "\u{ff55}", width: 285.0, xmin: 33.0, lower_width: 512.0, lower_xmin: 149.0 },
    CasedLetter { letter: 'v', lower: "\u{ff56}", width: 256.0, xmin: 5.0, lower_width: 512.0, lower_xmin: 134.0 },
    CasedLetter { letter: 'w', lower: "\u{ff57}", width: 370.0, xmin: 3.0, lower_width: 512.0, lower_xmin: 76.0 },
    CasedLetter { letter: 'x', lower: "\u{ff58}", width: 256.0, xmin: 9.0, lower_width: 512.0, lower_xmin: 139.0 },
    CasedLetter { letter: 'y', lower: "\u{ff59}", width: 256.0, xmin: 10.0, lower_width: 512.0, lower_xmin: 139.0 },
    CasedLetter { letter: 'z', lower: "\u{ff5a}", width: 256.0, xmin: 16.0, lower_width: 512.0, lower_xmin: 147.0 },
];

/// `alphabet[letter]` (undefined -> None).
fn get_cased_letter(letter: char) -> Option<&'static CasedLetter> {
    ALPHABET.iter().find(|x| x.letter == letter)
}

/// `letter in alphabet`, where `letter` is a string of at most one character.
fn is_in_alphabet(letter: &str) -> bool {
    let mut chars = letter.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) => get_cased_letter(c).is_some(),
        _ => false,
    }
}

/// `blizzGlobalWidths[letter] ?? blizzGlobalDefaultWidth`, summed over the UTF-16 code units of the character.
fn get_char_width(letter: char) -> f64 {
    if (letter as u32) > 0xFFFF {
        //Two code units (surrogates), none of which is in blizzGlobalWidths
        return 2.0 * g().blizz_global_default_width;
    }
    let mut buf = [0u8; 4];
    let key: &str = letter.encode_utf8(&mut buf);
    match g().blizz_global_widths.get(key) {
        Some(width) => width.as_f64().expect("blizzGlobalWidths value is not a number"),
        None => g().blizz_global_default_width,
    }
}

/// `Math.max(a, b)` (NaN is propagated, +0 is greater than -0).
fn js_math_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        return f64::NAN;
    }
    if a > b || (a == 0.0 && b == 0.0 && b.is_sign_negative()) {
        a
    } else {
        b
    }
}

/// Anchored match of `/^(<fg\s*#?[0-9a-f\{\}]+>|<\/fg>)/i`, returning the byte length of the match.
/// Hand-written equivalent of the regex: `\s`, `#` and `[0-9a-f{}]` are disjoint and none contains `>`, so greedy matching
/// without backtracking is exact; the `i` flag (without `u`) only makes ASCII letters match their other case.
fn match_fg_tag(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    if bytes.len() >= 5 && bytes[0] == b'<' && bytes[1] == b'/' && bytes[2].eq_ignore_ascii_case(&b'f') && bytes[3].eq_ignore_ascii_case(&b'g') && bytes[4] == b'>' {
        return Some(5);
    }
    if bytes.len() < 3 || bytes[0] != b'<' || !bytes[1].eq_ignore_ascii_case(&b'f') || !bytes[2].eq_ignore_ascii_case(&b'g') {
        return None;
    }
    let mut pos = 3;
    //\s*
    for c in s[3..].chars() {
        if js::is_js_whitespace(c) {
            pos += c.len_utf8();
        } else {
            break;
        }
    }
    //#?
    if pos < bytes.len() && bytes[pos] == b'#' {
        pos += 1;
    }
    //[0-9a-f\{\}]+
    let start = pos;
    while pos < bytes.len() && (bytes[pos].is_ascii_hexdigit() || bytes[pos] == b'{' || bytes[pos] == b'}') {
        pos += 1;
    }
    if pos == start {
        return None;
    }
    if pos < bytes.len() && bytes[pos] == b'>' {
        Some(pos + 1)
    } else {
        None
    }
}

/// `text.replace(/(<fg\s*#?[0-9a-f\{\}]+>|<\/fg>)/gi, "")`
fn remove_fg_tags(text: &str) -> String {
    let mut result = String::new();
    let mut i = 0;
    while i < text.len() {
        if let Some(match_len) = match_fg_tag(&text[i..]) {
            i += match_len;
            continue;
        }
        let c = text[i..].chars().next().unwrap();
        result.push(c);
        i += c.len_utf8();
    }
    result
}

//The coin change tables, keyed by the coins used. The table for a target only depends on the smaller targets, so it is extended as needed and shared between calls
//(this function is called once per letter when generating cased text, with the full DP recomputed each time before).
struct BestSpacesTable {
    costs: Vec<f64>,
    coins_used: Vec<f64>,
}

thread_local! {
    static BEST_SPACES_TABLES: RefCell<HashMap<String, BestSpacesTable>> = RefCell::new(HashMap::default());
}

//Cached coins for the "spaces" table, which is what all the callers use
static SPACE_COINS: OnceLock<Vec<f64>> = OnceLock::new();

pub fn get_space_coins() -> Vec<f64> {
    //Object.keys(spaces).map(Number): the keys are integers, so the JS order (ascending) is the order of the data file
    SPACE_COINS.get_or_init(|| g().spaces.keys().iter().map(|k| js::str_to_num(k)).collect()).clone()
}

/// `array[index]` for a number index: undefined (NaN in the Rust port, which is what arithmetic on undefined gives) if
/// the index is not an integer in range.
fn js_array_get(array: &[f64], index: f64) -> f64 {
    if index >= 0.0 && index.fract() == 0.0 && index < array.len() as f64 {
        array[index as usize]
    } else {
        f64::NAN
    }
}

/// Returns the coins (widths of the `spaces` table) to use to reach the target width. An element is NaN where the TS
/// code pushes `undefined` (non-integer target), which `spaces[j]` then maps to undefined, joined as "".
pub fn get_best_spaces(coins: &[f64], target: f64) -> Vec<f64> {
    let table_key = coins.iter().map(|c| js::num_to_str(*c)).collect::<Vec<_>>().join(",");
    BEST_SPACES_TABLES.with(|tables| {
        let mut tables = tables.borrow_mut();
        let table = tables.entry(table_key).or_insert_with(|| BestSpacesTable { costs: vec![0.0], coins_used: vec![0.0] });
        let costs = &mut table.costs;
        let coins_used = &mut table.coins_used;

        let mut i = costs.len() as f64;
        while i <= target {
            let mut best_cost: f64 = 999999999999999.0;
            let mut best_coin: f64 = -1.0;

            for &coin in coins {
                if coin <= i {
                    let cost = 1.0 + js_array_get(&costs[..], i - coin);
                    if cost < best_cost {
                        best_cost = cost;
                        best_coin = coin;
                    }
                }
            }

            costs.push(best_cost);
            coins_used.push(best_coin);
            i += 1.0;
        }

        let mut target = target;
        let mut ret = Vec::new();
        while target > 0.0 {
            let coin = js_array_get(&coins_used[..], target);
            ret.push(coin);
            target -= coin;
        }

        ret
    })
}

/// `getBestSpaces(getSpaceCoins(), width).map((j) => spaces[j]).join("")`
fn get_spaces_for_width(width: f64) -> String {
    get_best_spaces(&get_space_coins(), width)
        .iter()
        //A missing entry is undefined, which join() turns into ""
        .map(|j| g().spaces.get_str(&js::num_to_str(*j)).unwrap_or(""))
        .collect::<Vec<_>>()
        .join("")
}

struct CasedText {
    content: String,
    width: f64,
}

//More like "generateCasedSegment" as the algorithm is the same after a texture tag or after a formatter.
fn generate_cased_line(text: &str, nb_texts: usize) -> Vec<String> {
    let mut text_width: f64 = 0.0;
    //We cannot get rid of the "space" of the first fullwidth letter, so take it into account
    let mut found_letter_to_lowercase = false;
    let text_copy = remove_fg_tags(text);
    for c in text_copy.chars() {
        if get_cased_letter(c).is_some() {
            found_letter_to_lowercase = true;
        }
        //The letters i, j, and l are not fullwidth
        if "abcdefghkmnopqrstuvwxyz".contains(c) {
            text_width = js_math_max(0.0, get_cased_letter(c).unwrap().lower_xmin - text_width);
            break;
        } else {
            text_width += get_char_width(c);
        }
    }
    if !found_letter_to_lowercase {
        //don't do anything
        return vec![text.to_string(); nb_texts];
    }
    let mut texts: Vec<CasedText> = (0..nb_texts).map(|_| CasedText { content: String::new(), width: 0.0 }).collect();
    let mut text_idx: usize = 0;
    let mut last_letter = String::new();

    //Byte index (the TS code uses a UTF-16 index)
    let mut i = 0;
    while i < text.len() {
        let letter = text[i..].chars().next().unwrap();

        if let Some(cased_letter) = get_cased_letter(letter) {
            text_idx += 1;
            text_idx %= nb_texts;

            let width_to_get = js_math_max(0.0, text_width - texts[text_idx].width - cased_letter.lower_xmin + cased_letter.xmin);

            let spaces_to_add = get_spaces_for_width(width_to_get);
            texts[text_idx].content += &spaces_to_add;
            texts[text_idx].width += width_to_get;
            texts[text_idx].content += cased_letter.lower;
            texts[text_idx].width += cased_letter.lower_width;
            last_letter = letter.to_string();
        } else if match_fg_tag(&text[i..]).is_some() {
            //Add the tag to all the strings, and skip past it
            //text.indexOf(">", i): the match ends with ">"
            let tag_end = i + text[i..].find('>').expect("fg tag without '>'");
            for t in texts.iter_mut() {
                t.content += &text[i..tag_end + 1];
            }
            i = tag_end;
            text_idx += 1;
            text_idx %= nb_texts;
            //continue (with the i++ of the for loop)
            i += 1;
            continue;
        } else if letter != ' ' {
            if texts[text_idx].content.is_empty() || is_in_alphabet(&last_letter) || last_letter == " " {
                text_idx += 1;
                text_idx %= nb_texts;

                let width_to_get = text_width - texts[text_idx].width;

                let spaces_to_add = get_spaces_for_width(width_to_get);
                texts[text_idx].content += &spaces_to_add;
                texts[text_idx].width += width_to_get;
            }
            texts[text_idx].content.push(letter);
            texts[text_idx].width += get_char_width(letter);
            last_letter = letter.to_string();
        } else if letter == ' ' {
            last_letter = letter.to_string();
        }
        text_width += get_char_width(letter);
        i += letter.len_utf8();
    }

    //Math.max(...texts.map((t) => t.width), textWidth)
    let max_text_width = texts.iter().map(|t| t.width).chain(std::iter::once(text_width)).fold(f64::NEG_INFINITY, js_math_max);

    for t in texts.iter_mut() {
        let width_to_get = max_text_width - t.width;
        let spaces_to_add = get_spaces_for_width(width_to_get);
        t.content += &spaces_to_add;
        t.width += width_to_get;
    }

    texts.into_iter().map(|t| t.content).collect()
}

/// The `reduce` of the TS code: concatenates consecutive text/tag tokens.
fn concatenate_consecutive_tokens(string_tokens: Vec<StringToken>) -> Vec<StringToken> {
    let mut acc: Vec<StringToken> = Vec::new();
    for token in string_tokens {
        let same_type_as_last = acc.last().map(|last| last.type_ == token.type_).unwrap_or(false);
        if (token.type_ == StringTokenType::Text || token.type_ == StringTokenType::Tag) && same_type_as_last {
            acc.last_mut().unwrap().text += &token.text;
        } else {
            acc.push(token);
        }
    }
    acc
}

/// `parent.children.splice(index, 0, ...items)` (JS clamps the index to the array length).
fn insert_children(parent: &Ast, index: i64, items: Vec<Ast>) {
    let mut children = parent.children();
    let index = (index.max(0) as usize).min(children.len());
    let tail = children.split_off(index);
    children.extend(items);
    children.extend(tail);
    parent.set_children(children);
}

pub fn create_cased_progress_bar_iwt(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if !content.arg(0).is("__number__") {
        return Err(compiler.error("First argument of createCasedProgressBarIwt must be a literal number", Some(&content.arg(0).file_stack())));
    }
    if content.arg(0).arg(0).num_value() < 2.0 || content.arg(0).arg(0).num_value() > 6.0 {
        return Err(compiler.error("Number of texts must be between 2 and 6", Some(&content.arg(0).file_stack())));
    }
    if !content.arg(2).is("__customString__") {
        return Err(compiler.error("Text must be a literal custom string", Some(&content.arg(2).file_stack())));
    }
    for arg in content.args() {
        if compiler.ast_contains_random(&arg)? {
            return Err(compiler.error("Cannot use random functions in createCasedProgressBarIwt", Some(&arg.file_stack())));
        }
    }

    let mut iwts: Vec<Ast> = Vec::new();
    let nb_texts_value = content.arg(0).arg(0).num_value();
    //JS: Array(nbTexts) (used below for any text) throws a RangeError if nbTexts is not an integer
    if !js::is_integer(nb_texts_value) {
        panic!("RangeError: Invalid array length ({})", js::num_to_str(nb_texts_value));
    }
    let nb_texts = nb_texts_value as usize;
    //The TS code modifies the stringTokens array of the custom string in place; the Rust port works on a copy
    //(the custom string AST is discarded, only its format arguments are used).
    let mut string_tokens: Vec<StringToken> = content.arg(2).string_tokens().expect("__customString__ without stringTokens");

    let mut i = 0;
    while i < string_tokens.len() {
        if string_tokens[i].type_ == StringTokenType::Text && string_tokens[i].text.contains('\n') {
            //Add two spaces on both sides to counteract the initial fullwidth xmin making the lines not left aligned
            let token_text = string_tokens[i].text.replace('\n', "  \n  ");
            string_tokens[i].text = token_text.clone();
            //Splice to not put the newlines in the generateCasedLine function
            let new_tokens: Vec<StringToken> = token_text.split('\n').map(|x| StringToken { text: x.to_string(), type_: StringTokenType::Text, arg_index: None }).collect();
            for j in 0..new_tokens.len() {
                string_tokens.insert(i + j * 2, new_tokens[j].clone());
                if j < new_tokens.len() - 1 {
                    //Add a new line token
                    string_tokens.insert(i + j * 2 + 1, StringToken { text: "\n".to_string(), type_: StringTokenType::Arg, arg_index: None });
                }
            }
            i += new_tokens.len() * 2 - 1;
            string_tokens.remove(i); //Remove the original token
        }
        i += 1;
    }

    //Concatenate consecutive text/tag tokens
    string_tokens = concatenate_consecutive_tokens(string_tokens);

    //Convert fg tags to text tokens, otherwise there is a big space around the tag.
    //This will not work properly if the tag contains a formatter, but I honestly can't be bothered to fix.
    let mut i = 0;
    while i < string_tokens.len() {
        let token = string_tokens[i].clone();
        if token.type_ == StringTokenType::Tag && (token.text.to_lowercase().starts_with("<fg") || token.text.to_lowercase().starts_with("</fg>")) {
            //JS: token.text.indexOf(">")+1, which is 0 if there is no ">"
            let split_pos = token.text.find('>').map(|p| p + 1).unwrap_or(0);
            string_tokens[i] = StringToken { text: token.text[..split_pos].to_string(), type_: StringTokenType::Text, arg_index: None };
            //There might be a tx tag immediately following the fg tag, so we need to check for that
            string_tokens.insert(i + 1, StringToken { text: token.text[split_pos..].to_string(), type_: StringTokenType::Tag, arg_index: None });
        }
        i += 1;
    }

    string_tokens.retain(|t| !t.text.is_empty());

    //Concatenate consecutive text/tag tokens again
    string_tokens = concatenate_consecutive_tokens(string_tokens);

    //console.log(stringTokens);

    let mapped_tokens: Vec<Vec<String>> = string_tokens.iter().map(|t| if t.type_ == StringTokenType::Text { generate_cased_line(&t.text, nb_texts) } else { vec![t.text.clone(); nb_texts] }).collect();
    //let mappedTokens = tokenRuns.map((run) => run[0].text !== "\n" ? generateCasedLine(run, nbTexts) : Array(nbTexts).fill("").map((x) => run[0].text));
    //let mappedTokens: string[][] = generateCasedLine(stringTokens, nbTexts);

    //console.log(mappedTokens);

    let cased_texts: Vec<String> = (0..nb_texts)
        .map(|i| {
            let joined: String = mapped_tokens.iter().map(|x| x[i].as_str()).collect::<Vec<_>>().join("");
            //Add a zero-width space at the end to fix the ow2 bug where trailing spaces are trimmed
            joined.split('\n').map(|x| format!("{}\u{AD}", x)).collect::<Vec<_>>().join("\n")
        })
        .collect();
    /*let casedTexts = generateCasedLine(stringTokens, nbTexts).map(x =>
        //Add a zero-width space at the end to fix the ow2 bug where trailing spaces are trimmed
        x.split("\n").map((x) => x + "\u00AD").join("\n")
    );*/

    //console.log(casedTexts);

    for i in 0..nb_texts {
        let format_args: Vec<Ast> = content.arg(2).args()[1..].to_vec();
        iwts.push(compiler.ast_args(
            "createProgressBarInWorldText",
            vec![
                content.arg(1),                                                //visibility
                compiler.get_ast_for_number(i as f64),                         //percentage
                compiler.get_ast_for_custom_string(&cased_texts[i], format_args)?, //text
                content.arg(3),                                                //position
                content.arg(4),                                                //scale
                content.arg(5),                                                //clipping
                compiler.get_ast_for_color_white(),                            //progress bar color
                content.arg(6),                                                //text color
                content.arg(7),                                                //reeval
                content.arg(8),                                                //spec visibility
            ],
        )?);
    }

    //JS: content.parent! (a TypeError if there is no parent)
    let parent = content.parent().expect("createCasedProgressBarIwt has no parent");
    insert_children(&parent, parent.child_index() + 1, iwts[1..].to_vec());

    Ok(iwts[0].clone())
}
