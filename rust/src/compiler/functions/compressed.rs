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

//! Port of src/compiler/functions/compressed.ts.
//! `CompressionInfo` is defined in types.rs.

use crate::prelude::*;
use crate::utils::logging::function_name_to_string;
use crate::utils::strings::escape_string;

//Use base 100 to compress more efficiently
//Use 1 and 2-byte chars to reduce the kb taken.
//Do NOT use letters and numbers because they can be censored (even numbers as they can form stuff like 1488). I allowed "Q", "q" and "2" because idk how you could make a swear word with that.
//Also do not use the "{" character to avoid creating formatters like {0}.
//All the characters are in the BMP, so the JS index (UTF-16 code unit) is the char index.
pub const ALPHABET: &str = "\u{1}\u{2}\u{3}\u{4}\u{5}\u{6}\u{7}\u{8}\u{9}\u{A}\u{B}\u{C}\u{D}\u{E}\u{F}\u{10}\u{11}\u{12}\u{13}\u{14}\u{15}\u{16}\u{17}\u{18}\u{19}\u{1A}\u{1B}\u{1C}\u{1D}\u{1E}\u{1F}\u{20}!\u{22}#$%&'()*+,-./2:;<=>?@Q[\u{5C}]^_`q|}~\u{7F}\u{80}\u{81}\u{82}\u{83}\u{84}\u{85}\u{86}\u{87}\u{88}\u{89}\u{8A}\u{8B}\u{8C}\u{8D}\u{8E}\u{8F}\u{90}\u{91}\u{92}\u{93}\u{94}\u{95}\u{96}\u{97}\u{98}\u{99}\u{9A}\u{9B}\u{9C}\u{9D}\u{9E}\u{9F}\u{A1}";

/// `Math.min(...values)` (NaN if any value is NaN, -0 is smaller than +0, +Infinity for no values).
fn js_math_min(values: &[f64]) -> f64 {
    let mut result = f64::INFINITY;
    for &v in values {
        if v.is_nan() {
            return f64::NAN;
        }
        if v < result || (v == 0.0 && result == 0.0 && v.is_sign_negative()) {
            result = v;
        }
    }
    result
}

/// `Math.pow(100, exponent)`, where `exponent = exponent_times_2 / 2` is always a multiple of 0.5 here.
/// Computed as the correctly rounded value of 10^exponent_times_2, which is what V8's Math.pow returns for every
/// exponent reachable here (exponent_times_2 >= -3, as minDecimalPlace >= -3).
fn pow_100(exponent_times_2: i64) -> f64 {
    format!("1e{}", exponent_times_2).parse::<f64>().expect("pow_100: invalid float literal")
}

/// `Array(n)`, which throws a RangeError if n is not a non-negative integer.
fn js_array_length(n: f64) -> usize {
    if !(n >= 0.0 && js::is_integer(n)) {
        panic!("RangeError: Invalid array length ({})", js::num_to_str(n));
    }
    n as usize
}

impl OverPyCompiler {
    pub fn prepare_ast_for_compression(&self, content: &Ast, assume_default_values: bool) -> OpyResult<CompressionInfo> {
        if !content.is("__array__") {
            return Err(self.error(&format!("Array for compression must be a literal array, got {}", function_name_to_string(content)), None));
        }
        let mut num_values: Vec<f64> = Vec::new();
        let new_args: Vec<Ast> = content.args().into_iter().map(|x| if x.is("null") { self.get_ast_for_0() } else { x }).collect();
        content.set_args(new_args);
        let args = content.args();
        if args.iter().any(|x| !x.is("__number__") && !x.is("vect")) {
            return Err(self.error("Array for compression must be an array of literal numbers or vectors", None));
        }
        let array_type: &str = if args.iter().all(|x| x.is("__number__")) {
            num_values = args.iter().map(|x| x.arg(0).num_value()).collect();
            "number"
        } else if args.iter().all(|x| x.is("vect")) {
            for arg in args.iter() {
                if arg.args().iter().any(|x| !x.is("__number__")) {
                    return Err(self.error("Array for compression must be an array of literal numbers or vectors", None));
                }
                num_values.extend(arg.args().iter().map(|x| x.arg(0).num_value()));
            }
            "vector"
        } else {
            return Err(self.error("Array for compression cannot include both numbers and vectors", None));
        };

        //The decompression function (using .split()) does not work with empty arrays and would return [0,0]
        if args.is_empty() {
            return Err(self.error("Cannot compress an empty array", None));
        }

        let max_nb_decimals: usize = if array_type == "number" { 3 } else { 2 };

        //Set limit to +/-50k, that way if we don't have info of the offset we can set it to 50k and have a max value of 99999.999 which is 8 digits
        //For vectors, clamp to 2 decimals and +/- 5000, giving 6 digits
        let num_limit: f64 = if array_type == "number" { 49999.0 } else { 4999.0 };
        if num_values.iter().any(|x| x.abs() >= num_limit) {
            return Err(self.error(&format!("Cannot compress a {} +/- {} or larger", array_type, js::num_to_str(num_limit)), None));
        }

        //To handle negative numbers, add an offset such that all numbers are positive, then subtract that offset when decompressing
        let mut offset: f64 = 0.0;
        if assume_default_values {
            if array_type == "number" {
                offset = 50000.0;
            } else {
                offset = 5000.0;
            }
        } else {
            let min_number = js_math_min(&num_values);
            if min_number < 0.0 {
                offset = -min_number;
            }
        }

        let num_values: Vec<f64> = num_values.iter().map(|x| x + offset).collect();

        let mut str_values: Vec<String> = num_values.iter().map(|x| js::to_fixed(*x, max_nb_decimals)).collect();

        //Reverse the strings so that .charAt() gives "" (and .strIndex gives 0) and we can potentially omit characters from the compressed string
        //Remove the decimal place, we round to maxNbDecimals so it is fixed point
        //(the strings are ASCII, so reversing the chars is reversing the UTF-16 code units)
        str_values = str_values.iter().map(|x| x.replacen('.', "", 1).chars().rev().collect::<String>()).collect();

        let min_decimal_place: i64;
        let max_decimal_place: i64;

        if assume_default_values {
            if array_type == "number" {
                min_decimal_place = -3;
                max_decimal_place = 5;
            } else {
                min_decimal_place = -2;
                max_decimal_place = 4;
            }
        } else {
            let mut min_place = -(max_nb_decimals as i64);
            while str_values.iter().all(|x| x.starts_with('0')) {
                str_values = str_values.iter().map(|x| x[1..].to_string()).collect();
                min_place += 1;
            }
            min_decimal_place = min_place;
            //Math.max(...lengths): the array is not empty (checked above)
            max_decimal_place = min_decimal_place + str_values.iter().map(|x| js::utf16_len(x)).max().expect("Array for compression is empty") as i64;
        }
        //Remove trailing zeroes (there might be some because of floating point, eg 0.123)
        str_values = str_values.iter().map(|x| x.trim_end_matches('0').to_string()).map(|x| if x.is_empty() { "0".to_string() } else { x }).collect();

        //console.log(minDecimalPlace, maxDecimalPlace, strValues);

        Ok(CompressionInfo {
            str_values,
            min_decimal_place,
            max_decimal_place,
            offset,
            array_type: Some(array_type.to_string()),
        })
    }

    pub fn compress_to_string(&self, compression_info: &CompressionInfo) -> OpyResult<String> {
        let str_values = &compression_info.str_values;
        let min_decimal_place = compression_info.min_decimal_place;
        let max_decimal_place = compression_info.max_decimal_place;
        let array_type = compression_info.array_type.as_deref();

        let compress_string = |str: &str| -> OpyResult<String> {
            let mut compressed = String::new();
            //The strings only contain ASCII characters (digits), so byte indexes are UTF-16 indexes
            let mut i = 0;
            while i < str.len() {
                let pair = &str[i..(i + 2).min(str.len())];
                let index = js::parse_int(&pair.chars().rev().collect::<String>(), 10);
                //alphabet[index] is undefined for NaN, negative or out of range indexes
                let mapped_char = if index >= 0.0 { ALPHABET.chars().nth(index as usize) } else { None };
                match mapped_char {
                    Some(c) => compressed.push(c),
                    None => return Err(self.error(&format!("Cannot compress '{}', please report to Zezombye", pair), None)),
                }
                i += 2;
            }
            Ok(compressed)
        };

        let compressed_string: String;

        if array_type == Some("number") {
            compressed_string = str_values.iter().map(|x| compress_string(x.as_str())).collect::<OpyResult<Vec<_>>>()?.join("0");
        } else {
            //If there is a way to convert [1,2,3,4,5,6] to [[1,2,3],[4,5,6]] in a single line, please let me know because this would lead to more element saving as we wouldn't need to repeat the decompressionFormula and no need to make all numbers the same length

            //Pad numbers to the end so all numbers are the same length, and make sure to make the length of each number divisible by 2 as we are using base 100
            //(a negative length gives no padding, as with padEnd)
            let padded_length = ((((max_decimal_place - min_decimal_place) as f64) / 2.0).ceil() * 2.0).max(0.0) as usize;
            let str_values: Vec<String> = str_values.iter().map(|x| js::pad_end(x, padded_length, "0")).collect();

            //Group strValues in groups of 3 numbers
            //Vectors are usually map positions. The Y position is usually lower than the X/Z positions.
            //By putting the Y position at the end, we can remove the trailing 0s and save some space. Therefore, only remove the trailing 0s on the 3rd element.
            let grouped_values: Vec<String> = (0..str_values.len() / 3)
                .map(|i| {
                    let y = str_values[i * 3 + 1].trim_end_matches('0');
                    let y = if y.is_empty() { "0" } else { y };
                    [str_values[i * 3].as_str(), str_values[i * 3 + 2].as_str(), y].concat()
                })
                .collect();

            //console.log(groupedValues);

            compressed_string = grouped_values.iter().map(|x| compress_string(x.as_str())).collect::<OpyResult<Vec<_>>>()?.join("0");
        }

        Ok(compressed_string)
    }

    pub fn get_decompression_ast(&self, compressed_string: &Ast, compression_info: &CompressionInfo) -> OpyResult<Ast> {
        let min_decimal_place = compression_info.min_decimal_place;
        let max_decimal_place = compression_info.max_decimal_place;
        let offset = compression_info.offset;
        let array_type = compression_info.array_type.as_deref();

        let formula_alphabet = if self.use_variable_for_compression_alphabet.get() { "__compressionAlphabet__" } else { "x.last()" };
        let formula_compressed_array = if self.use_variable_for_compression_alphabet.get() {
            "$compressedString.split(null[0])".to_string()
        } else {
            format!("[e.concat({}) for e in $compressedString.split(null[0])]", escape_string(ALPHABET, false))
        };

        //Math.ceil((maxDecimalPlace - minDecimalPlace)/2)
        let nb_chars = js_array_length((((max_decimal_place - min_decimal_place) as f64) / 2.0).ceil());

        if array_type == Some("number") {
            let decompression_formula = (0..nb_chars)
                .map(|x| format!("{}*{}.strIndex(x.charAt({}))", js::num_to_str(pow_100(2 * x as i64 + min_decimal_place)), formula_alphabet, x))
                .collect::<Vec<_>>()
                .join(" + ");

            self.parse_opy_macro(
                &format!("[{} - {} for x in {}]", decompression_formula, js::num_to_str(offset), formula_compressed_array),
                &["$compressedString"],
                &[compressed_string.clone()],
                MacroCacheScope::NoCache,
            )
        } else {
            let decompression_formulas: Vec<String> = (0..3)
                .map(|h| {
                    (0..nb_chars)
                        .map(|x| {
                            format!(
                                "\n                    {}*{}.strIndex(x.charAt({}))\n                ",
                                js::num_to_str(pow_100(2 * x as i64 + min_decimal_place)),
                                formula_alphabet,
                                x + nb_chars * h
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(" + ")
                })
                .collect();

            //Remember: order is X, Z, Y
            self.parse_opy_macro(
                &format!(
                    "[vect({},{},{}) - vect(1,1,1)*{} for x in {}]",
                    decompression_formulas[0],
                    decompression_formulas[2],
                    decompression_formulas[1],
                    js::num_to_str(offset),
                    formula_compressed_array
                ),
                &["$compressedString"],
                &[compressed_string.clone()],
                MacroCacheScope::NoCache,
            )
        }
    }
}

pub fn compressed(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    let compression_info = compiler.prepare_ast_for_compression(&content.arg(0), false)?;

    let compressed_string = compiler.compress_to_string(&compression_info)?;

    let compressed_string_ast = compiler.get_ast_for_custom_string(&compressed_string, Vec::new())?;
    compiler.get_decompression_ast(&compressed_string_ast, &compression_info)
}
