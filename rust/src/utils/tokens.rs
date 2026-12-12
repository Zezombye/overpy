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

//! Port of src/utils/tokens.ts.

use crate::global_vars::operator_precedence;
use crate::prelude::*;

/// `tokens.slice(start, end)` with the JS clamping semantics.
fn slice_tokens(tokens: &[Token], start: i64, end: i64) -> Vec<Token> {
    let len = tokens.len() as i64;
    let start = start.clamp(0, len) as usize;
    let end = end.clamp(0, len) as usize;
    if start >= end {
        Vec::new()
    } else {
        tokens[start..end].to_vec()
    }
}

impl OverPyCompiler {
    /// Same as splitStrOnDelimiter but for a token list.
    /// If getAllTokens = false, this will only split on the first occurrence of the token.
    pub fn split_tokens(&self, tokens: &[Token], str: &str, get_all_tokens: bool, rtl: bool) -> OpyResult<Vec<Vec<Token>>> {
        let mut result: Vec<Vec<Token>> = Vec::new();
        let mut brackets_level: i64 = 0;

        let len = tokens.len() as i64;
        let (start, end, step, mut latest_delimiter_pos): (i64, i64, i64, i64) = if rtl { (len - 1, -1, -1, len) } else { (0, len, 1, -1) };

        let mut i = start;
        while i != end {
            let text = tokens[i as usize].text.as_str();
            if text == "(" || text == "[" || text == "{" {
                brackets_level += step;
            } else if text == ")" || text == "]" || text == "}" {
                brackets_level -= step;
            } else if text == str && brackets_level == 0 {
                if rtl {
                    result.push(slice_tokens(tokens, i + 1, latest_delimiter_pos));
                } else {
                    result.push(slice_tokens(tokens, latest_delimiter_pos + 1, i));
                }
                latest_delimiter_pos = i;
                if !get_all_tokens {
                    break;
                }
            }
            i += step;
        }

        if brackets_level != 0 {
            return Err(self.error(&format!("Lexer broke (bracket level is {})", brackets_level), None));
        }

        if rtl {
            result.insert(0, slice_tokens(tokens, end + 1, latest_delimiter_pos));
        } else {
            result.push(slice_tokens(tokens, latest_delimiter_pos + 1, end));
        }

        if result[0].is_empty() && result.len() == 1 {
            Ok(Vec::new())
        } else {
            Ok(result)
        }
    }

    //Same as getBracketPositions but for tokens.
    pub fn get_token_bracket_pos(&self, tokens: &[Token], return_first_pair: bool) -> OpyResult<Vec<usize>> {
        let mut brackets_pos: Vec<usize> = Vec::new();
        let mut brackets_level: i64 = 0;
        for i in 0..tokens.len() {
            let text = tokens[i].text.as_str();
            if text == "(" || text == "[" || text == "{" {
                brackets_level += 1;
                if brackets_level == 1 {
                    brackets_pos.push(i);
                }
            } else if text == ")" || text == "]" || text == "}" {
                brackets_level -= 1;
                if brackets_level == 0 {
                    brackets_pos.push(i);
                    if return_first_pair {
                        break;
                    }
                }
            }
        }
        if brackets_level > 0 {
            return Err(self.error("Brackets level above 0! (missing closing bracket)", None));
        }

        Ok(brackets_pos)
    }
}

/// `[..., ...Object.keys(operatorPrecedence)].includes(text)`
fn is_operator(text: &str) -> bool {
    operator_precedence(text).is_some()
}

/// Converts a token list to string. (The TS version also accepts a single token or a string: pass `std::slice::from_ref(&token)` for a single token.)
pub fn disp_tokens(tokens: &[Token], pretty_print: bool) -> String {
    if !pretty_print {
        return tokens.iter().map(|x| x.text.as_str()).collect::<Vec<_>>().join(" ");
    }
    let mut result = String::new();
    for (i, token) in tokens.iter().enumerate() {
        let text = token.text.as_str();
        if ["(", "[", "{", "."].contains(&text) {
            result += text;
        } else if ["+", "-"].contains(&text) && (i == 0 || ["(", "[", "{", ",", "else"].contains(&tokens[i - 1].text.as_str()) || is_operator(&tokens[i - 1].text)) {
            //unary plus/minus
            result += text;
        } else if i < tokens.len() - 1 && ["(", "[", "{"].contains(&tokens[i + 1].text.as_str()) && (["else", ","].contains(&text) || is_operator(text)) {
            result += text;
            result += " ";
        } else if i < tokens.len() - 1 && !(["else", ","].contains(&text) || is_operator(text)) && (tokens[i + 1].text.starts_with('\'') || tokens[i + 1].text.starts_with('"')) {
            result += text;
        } else if i < tokens.len() - 1 && ["(", "[", "{", ")", "]", "}", ".", ",", ":"].contains(&tokens[i + 1].text.as_str()) {
            result += text;
        } else {
            result += text;
            result += " ";
        }
    }
    js::trim(&result).to_string()
}
