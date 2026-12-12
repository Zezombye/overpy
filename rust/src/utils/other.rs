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

//! Port of src/utils/other.ts.
//!
//! `sleep(ms)` (an async helper) is not ported: the Rust port is fully synchronous.

use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::prelude::*;

//camelCase -> UPPER_CASE
pub fn camel_case_to_upper_case(str: &str) -> String {
    //str.split(/(?=[A-Z])/).join("_"): an underscore is inserted before each uppercase ASCII letter, except at the very start of the string
    //(the split ignores the empty match at position 0).
    let mut result = String::with_capacity(str.len() + 4);
    for (i, c) in str.char_indices() {
        if i > 0 && c.is_ascii_uppercase() {
            result.push('_');
        }
        result.push(c);
    }
    result.to_uppercase()
}

//UPPER_CASE -> camelCase
pub fn upper_case_to_camel_case(str: &str) -> String {
    //str.toLowerCase().replace(/(_\w)/g, (x) => x[1].toUpperCase())
    let lowered: Vec<char> = str.to_lowercase().chars().collect();
    let mut result = String::with_capacity(str.len());
    let mut i = 0;
    while i < lowered.len() {
        if lowered[i] == '_' && i + 1 < lowered.len() && (lowered[i + 1].is_ascii_alphanumeric() || lowered[i + 1] == '_') {
            result.extend(lowered[i + 1].to_uppercase());
            i += 2;
        } else {
            result.push(lowered[i]);
            i += 1;
        }
    }
    //result = result[0].toLowerCase() + result.substring(1);
    let mut chars = result.chars();
    //JS: result[0] is undefined for an empty string, and calling toLowerCase() on it throws a TypeError.
    let first = chars.next().expect("upperCaseToCamelCase: cannot convert an empty string");
    let mut final_result: String = first.to_lowercase().collect();
    final_result.push_str(chars.as_str());
    final_result
}

pub fn to_title_case(str: &str) -> String {
    static LETTERS_REGEX: OnceLock<Regex> = OnceLock::new();
    let letters_regex = LETTERS_REGEX.get_or_init(|| Regex::new(r"[\p{Letter}']+", "gu"));
    letters_regex.replace_fn(str, |m| {
        let txt = m.as_str();
        let mut chars = txt.chars();
        let mut result = String::with_capacity(txt.len());
        if let Some(first) = chars.next() {
            //txt.charAt(0).toUpperCase(): charAt() returns an UTF-16 code unit, so a letter outside of the BMP (a surrogate pair) is left unchanged.
            if (first as u32) > 0xFFFF {
                result.push(first);
            } else {
                result.extend(first.to_uppercase());
            }
        }
        result.push_str(chars.as_str());
        result
    })
}

thread_local! {
    /// State of the xorshift64 generator used by `shuffle_array` (0 = not seeded yet).
    static RANDOM_STATE: Cell<u64> = Cell::new(0);
}

/// Seed for `math_random`: the system time where available. wasm32-unknown-unknown has no clock (SystemTime::now
/// panics there), so the seed comes from the address of a fresh heap allocation, which is at least not constant
/// across embedders; the shuffle only needs to be unpredictable-ish, not cryptographically random.
fn random_seed() -> u64 {
    if cfg!(all(target_arch = "wasm32", target_os = "unknown")) {
        let probe = Box::new(0u8);
        (&*probe as *const u8 as u64).wrapping_mul(0x2545_F491_4F6C_DD1D)
    } else {
        SystemTime::now().duration_since(UNIX_EPOCH).expect("The system clock is set before the UNIX epoch").as_nanos() as u64
    }
}

/// `Math.random()`: xorshift64 generator (no external crates). Returns a number in [0, 1).
fn math_random() -> f64 {
    RANDOM_STATE.with(|state| {
        let mut x = state.get();
        if x == 0 {
            x = random_seed() ^ 0x9E37_79B9_7F4A_7C15;
            if x == 0 {
                x = 0x9E37_79B9_7F4A_7C15;
            }
        }
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        state.set(x);
        //53 random bits -> [0, 1)
        (x >> 11) as f64 / (1u64 << 53) as f64
    })
}

/// Shuffles the array in place (the TS version also returns it).
pub fn shuffle_array<T>(a: &mut Vec<T>) {
    if a.is_empty() {
        return;
    }
    let mut i = a.len() - 1;
    while i > 0 {
        let j = (math_random() * (i + 1) as f64).floor() as usize;
        a.swap(i, j);
        i -= 1;
    }
}

pub fn is_number(x: &Json) -> bool {
    let x_str = x.to_js_string();
    if js::trim(&x_str).is_empty() || x.is_null() {
        return false;
    }
    //parseInt(x)/parseFloat(x) convert x to a string first (radix 0 = not specified)
    x.is_number() || !js::parse_int(&x_str, 0).is_nan() || !js::parse_float(&x_str).is_nan()
}

impl OverPyCompiler {
    pub fn get_file_stack_copy(&self) -> FileStack {
        //File stacks are values in the Rust port, so cloning copies each member.
        self.file_stack()
    }
}

//Reverses the comparison operator.
pub fn reverse_operator(content: &str) -> String {
    let reversed = match content {
        "==" => "!=",
        "!=" => "==",
        "<=" => ">",
        ">=" => "<",
        "<" => ">=",
        ">" => "<=",
        //JS: returns undefined (the TS type only allows the operators above)
        _ => panic!("reverseOperator: unknown comparison operator '{}'", content),
    };
    reversed.to_string()
}

//Returns 4 spaces (or a tab) per tab level.
pub fn tab_level(nb_tabs: usize, use_tabs: bool) -> String {
    let mut result = String::with_capacity(nb_tabs * 4);
    for _ in 0..nb_tabs {
        if use_tabs {
            result += "\t";
        } else {
            result += "    ";
        }
    }
    result
}

//Returns true if the given string starts with a parenthesis (or a bracket/curly bracket).
pub fn starts_with_parenthesis(content: &str) -> bool {
    matches!(content.chars().next(), Some('(') | Some('[') | Some('{'))
}

/// Checks if a character is a valid character for a variable name.
/// @param c The character to check.
/// @returns Whether the character is a valid character for a variable name.
pub fn is_var_char(c: char) -> bool {
    c.is_ascii_uppercase() || c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '@' || c == '$'
}

//ty stackoverflow
//sleep(ms): not ported (async helper, unused by the compiler).

impl OverPyCompiler {
    //Used for automatically generated names.
    pub fn get_unique_number(&self) -> i64 {
        self.unique_number.set(self.unique_number.get() + 1);
        self.unique_number.get()
    }
}

pub fn get_rule_event_categories(rule_event: &str) -> Vec<&'static str> {
    //ruleEventCategories[ruleEvent] || noRuleEventCategories
    match rule_event {
        "global" => vec![],
        "eachPlayer" => vec!["player"],
        "playerDealtDamage" => vec!["player", "damage", "damageOrHealing"],
        "playerDealtFinalBlow" => vec!["player", "damage", "damageOrHealing"],
        "playerDealtHealing" => vec!["player", "healing", "damageOrHealing"],
        "playerDealtKnockback" => vec!["player", "damageOrHealing", "damage", "healing"],
        "playerDied" => vec!["player", "damage", "damageOrHealing"],
        "playerEarnedElimination" => vec!["player", "damage", "damageOrHealing"],
        "playerJoined" => vec!["player"],
        "playerLeft" => vec!["player"],
        "playerTookDamage" => vec!["player", "damage", "damageOrHealing"],
        "playerReceivedHealing" => vec!["player", "healing", "damageOrHealing"],
        "playerReceivedKnockback" => vec!["player", "damageOrHealing", "damage", "healing"],
        "__subroutine__" => vec!["player", "damageOrHealing", "damage", "healing"],
        _ => vec![],
    }
}
