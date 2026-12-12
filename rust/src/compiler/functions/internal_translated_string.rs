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

//! Port of src/compiler/functions/__translatedString__.ts.

use crate::compiler::functions::create_cased_progress_bar_iwt::{get_best_spaces, get_space_coins};
use crate::prelude::*;
use crate::utils::strings::{escape_string, get_utf8_byte_length, get_utf8_length};

/// "TLErr" in fullwidth characters followed by the \u{ec48} separator, added at the start of translated strings when `useTlErr` is enabled.
const TLERR_PREFIX: &str = "\u{ff34}\u{ff2c}\u{ff25}\u{ff52}\u{ff52}\u{ec48}";

/// `vectorToString[separator]`
fn vector_to_string(separator: &str) -> Option<&'static str> {
    match separator {
        "Vector.UP" => Some("(0.00, 1.00, 0.00)"),
        "Vector.DOWN" => Some("(0.00, -1.00, 0.00)"),
        "Vector.LEFT" => Some("(1.00, 0.00, 0.00)"),
        "Vector.RIGHT" => Some("(-1.00, 0.00, 0.00)"),
        "Vector.FORWARD" => Some("(0.00, 0.00, 1.00)"),
        "Vector.BACKWARD" => Some("(0.00, 0.00, -1.00)"),
        _ => None,
    }
}

impl OverPyCompiler {
    /// `getAstForTranslatedString(content, replacements = [])`: callers pass `&[]` for the default.
    pub fn get_ast_for_translated_string(&self, content: &Ast, replacements: &[Ast]) -> OpyResult<Ast> {
        let mut replacements: Vec<Ast> = replacements.to_vec();

        if !content.is("__translatedString__") && !content.is("__translateString__") {
            return Err(self.error(&format!("Invalid function '{}' for translated string, please report to Zezombye", content.name()), None));
        }

        let mut action = content.clone();
        while !action.type_is("void") {
            match action.parent() {
                Some(p) => action = p,
                None => break,
            }
        }
        if !action.type_is("void") {
            return Err(self.error("Could not find parent action of translated string", None));
        }
        //console.log("action name: ",action.name);
        let is_reevaluated_client_side = {
            let action_arg_index = action.arg_index();
            action_arg_index >= 0 && action.b().client_side_reevaluated_arg_indexes.as_deref().map_or(false, |v| v.contains(&(action_arg_index as usize)))
        };
        let is_translated_string_literal = content.is("__translatedString__");

        if !is_reevaluated_client_side && !is_translated_string_literal {
            return Err(self.error("Translated string must be a string literal if used in a non-reevaluated action", None));
        }
        if !is_reevaluated_client_side && !action.is("__assignTo__") {
            return Err(self.error("Cannot use translated string if not assigned to a variable or displayed in a reevaluated field", None));
        }

        let mut opy_macro: String;
        let mut replacement_names: Vec<String>;
        let mut replacement_macro = String::new();

        if content.parent().map(|p| p.is("spacesForString")).unwrap_or(false) {
            //The string literal is not put in the macro text, but passed as the "$str" argument (see below)
            let spaces_strings: Vec<String> = content
                .args()
                .iter()
                .map(|x| -> OpyResult<String> {
                    Ok(get_best_spaces(&get_space_coins(), self.get_str_visual_length(&x.name())?)
                        .into_iter()
                        .map(|j| {
                            let key = js::num_to_str(j as f64);
                            g().spaces[key.as_str()].as_str().unwrap_or_else(|| panic!("No space of width {} in spaces", key)).to_string()
                        })
                        .collect::<Vec<String>>()
                        .join(""))
                })
                .collect::<OpyResult<Vec<String>>>()?;
            let spaces_string = format!("{}{}", if self.use_tl_err.get() { TLERR_PREFIX } else { "" }, spaces_strings.join("\u{ec48}"));
            replacements = vec![self.get_ast_for_custom_string(&spaces_string, Vec::new())?];
            replacement_names = vec!["$str".to_string()];
            opy_macro = "$str.split(__overpyTranslationHelper__)".to_string();
        } else if is_translated_string_literal {
            //Warning: if adding more separators, check in a print() function if there is no loss of precision (client-side values have low precision)
            let separators = ["Vector.UP", "Vector.DOWN", "Vector.LEFT", "Vector.RIGHT", "Vector.FORWARD", "Vector.BACKWARD", "1876650.25", "1876651.25", "1876652.25", "1876653.25", "1876654.25", "1876655.25", "1876656.25", "1876657.25", "1876658.25", "1876659.25"];

            let translation_strings: Vec<String> = content.args().iter().map(|x| x.name().replace("{}", "{0}")).collect();

            //\uEC48 is a character from the private use area. Use as separator, as it cannot appear in translated strings
            //__overpyTranslationsHelper__[0] is that character, so we add it to the start of the string so that the translation indexes match when we split it
            //We add "TLERR" at the start to notify the user if the string is stored in a variable then not translated using the "_" function when displayed
            let mut raw_string = format!("{}{}", if self.use_tl_err.get() { TLERR_PREFIX } else { "" }, translation_strings.join("\u{ec48}"));

            if get_utf8_length(&raw_string) <= STR_MAX_LENGTH && replacements.len() <= STR_MAX_ARGS {
                //We can directly use the built-in formatters
                if !replacements.is_empty() {
                    replacement_macro = format!(".format({})", (0..replacements.len()).map(|i| format!("$arg{}", i)).collect::<Vec<String>>().join(", "));
                }
            } else {
                //We have to use .replace()
                for (i, separator) in separators.iter().copied().enumerate() {
                    raw_string = raw_string.replace(&format!("{{{}}}", i), vector_to_string(separator).unwrap_or(separator));
                }

                let parts: Vec<&str> = raw_string.split('\u{ec48}').collect();
                for (h, part) in parts.iter().enumerate() {
                    if get_utf8_byte_length(part) > 511 {
                        //JS: this.translationLanguages[h] is undefined if out of range
                        let language = self.translation_languages.borrow().get(h).cloned().unwrap_or_else(|| "undefined".to_string());
                        return Err(self.error(&format!("Translated string for language '{}' {} is too long, maximum length is 511 bytes", language, escape_string(part, false)), None));
                    }
                }

                for i in 0..replacements.len() {
                    //JS: separators[i] is undefined if out of range
                    replacement_macro += &format!(".replace(updateEveryFrame({}), $arg{})", separators.get(i).copied().unwrap_or("undefined"), i);
                }
            }

            if replacement_macro.starts_with(".format(") {
                //Equivalent to "rawString".format($arg0, ...) in the macro text
                let str_ast = self.get_ast_for_custom_string(&raw_string, replacements.clone())?;
                replacements = vec![str_ast];
                replacement_names = vec!["$str".to_string()];
            } else {
                let str_ast = self.get_ast_for_custom_string(&raw_string, Vec::new())?;
                replacement_names = vec!["$str".to_string()];
                replacement_names.extend((0..replacements.len()).map(|i| format!("$arg{}", i)));
                let mut new_replacements = vec![str_ast];
                new_replacements.extend(replacements);
                replacements = new_replacements;
            }
            opy_macro = "$str.split(__overpyTranslationHelper__)".to_string();
        } else {
            opy_macro = "$translatedString".to_string();
            replacement_names = vec!["$translatedString".to_string()];
            replacements = vec![content.arg(0)];
        }

        let force_not_resolving_translation = content.b().force_not_resolving_translation;
        if is_reevaluated_client_side && !force_not_resolving_translation {
            let is_spectator_translation = content.b().is_spectator_translation;
            if self.use_player_var_for_translations.get() && !is_spectator_translation {
                opy_macro += "[localPlayer.__languageIndex__]";
            } else {
                let language_constant = self.translation_language_constant_opy.borrow().clone();
                opy_macro += &format!("[abs(__overpyTranslationHelper__.index({}.split([])))]", language_constant);
            }
            if !replacement_macro.starts_with(".format(") {
                opy_macro += &replacement_macro;
            }
        } else {
            if !replacement_macro.is_empty() && !replacement_macro.starts_with(".format(") {
                opy_macro = format!("[s{} for s in {}]", replacement_macro, opy_macro);
            }
        }

        //The macro text only depends on the compilation options and the number of replacements, so its parsed AST is reused within the compilation.
        //(It references variables declared by this compilation, so it cannot use the process-wide cache.)
        let replacement_names: Vec<&str> = replacement_names.iter().map(|x| x.as_str()).collect();
        self.parse_opy_macro(&opy_macro, &replacement_names, &replacements, MacroCacheScope::Compilation)
    }
}

pub fn internal_translated_string(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    for arg in content.args() {
        if !arg.type_is("CustomStringLiteral") {
            return Err(compiler.error("Argument of __translatedString__ is not a string literal, please report to Zezombye", None));
        }
    }
    if let Some(parent) = content.parent() {
        if parent.is(".format") && parent.arg_index() == 0 {
            //Format needs to know that it is a translated string (to perform string replacements), so we cannot convert the AST just yet
            return Ok(content.clone());
        }
        if parent.is("spacesForString") {
            //Likewise, this function needs to know that it is a translated string
            return Ok(content.clone());
        }
    }
    compiler.get_ast_for_translated_string(content, &[])
}
