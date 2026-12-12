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

//! Port of src/compiler/functions/__customString__.ts.

use std::sync::OnceLock;

use crate::prelude::*;
use crate::utils::ast::num_value;

//Functions for which tags must not be replaced in strings
const WORKSHOP_SETTING_FUNCTIONS: [&str; 5] = ["__createWorkshopSetting__", "createWorkshopSettingBool", "createWorkshopSettingEnum", "createWorkshopSettingInt", "createWorkshopSettingFloat"];

/// `/<(tx\s*|fg\s*#?)([0-9a-fA-F]+>)|(<\/fg>)/` (the `\/` identity escape is written as `/`, which is equivalent)
fn tag_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"<(tx\s*|fg\s*#?)([0-9a-fA-F]+>)|(</fg>)", ""))
}

/// `/^tx\s*0*([0-9a-fA-F]{1,6})>/i`
fn short_tx_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^tx\s*0*([0-9a-fA-F]{1,6})>", "i"))
}

/// `/^tx\s*0*C[0-9a-fA-F]{6,}>/i`
fn tx_c_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^tx\s*0*C[0-9a-fA-F]{6,}>", "i"))
}

/// `/^tx\s*0*C[0-9a-fA-F]{14}>/i`
fn well_formatted_tx_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^tx\s*0*C[0-9a-fA-F]{14}>", "i"))
}

/// `pushText` closure of the TS function.
fn push_text(new_tokens: &mut Vec<StringToken>, text: &str) {
    if let Some(last) = new_tokens.last_mut() {
        if last.type_ == StringTokenType::Text {
            //Text tokens in newTokens are always created here, so it is safe to mutate them
            last.text += text;
            return;
        }
    }
    new_tokens.push(StringToken { type_: StringTokenType::Text, text: text.to_string(), arg_index: None });
}

/// `pushArg` closure of the TS function.
fn push_arg(new_tokens: &mut Vec<StringToken>, string_args: &mut Vec<Ast>, token: StringToken, arg: Ast) {
    new_tokens.push(token);
    string_args.push(arg);
}

pub fn internal_custom_string(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    let mut tokens: Vec<StringToken> = match content.string_tokens() {
        Some(t) => t,
        None => return Err(compiler.error("Custom string has no stringTokens, please report to Zezombye", None)),
    };

    //Check the formatters
    let mut nb_arg_tokens: i64 = 0;
    let mut has_unnumbered_args = false;
    let mut has_numbered_args = false;
    for token in tokens.iter() {
        if token.type_ == StringTokenType::Arg {
            nb_arg_tokens += 1;
            if token.arg_index.is_none() {
                has_unnumbered_args = true;
            } else {
                has_numbered_args = true;
            }
        }
    }
    if has_unnumbered_args {
        if has_numbered_args {
            return Err(compiler.error("Cannot use both numbered and unnumbered formatters in a custom string", None));
        }
        if nb_arg_tokens != content.nb_args() as i64 - 1 {
            return Err(compiler.error(&format!("Too few arguments in .format() function: expected {}, got {}", nb_arg_tokens, content.nb_args() as i64 - 1), None));
        }
    }

    let parent = content.parent();
    let parent_name: Option<String> = parent.as_ref().map(|p| p.name().to_string());
    let grandparent_name: Option<String> = parent.as_ref().and_then(|p| p.parent()).map(|gp| gp.name().to_string());
    //Don't replace tags in workshop settings
    let is_in_workshop_setting = parent_name.as_deref().map(|n| WORKSHOP_SETTING_FUNCTIONS.contains(&n)).unwrap_or(false) || grandparent_name.as_deref().map(|n| WORKSHOP_SETTING_FUNCTIONS.contains(&n)).unwrap_or(false);
    if is_in_workshop_setting {
        for token in tokens.iter_mut() {
            if token.type_ == StringTokenType::Tag || token.type_ == StringTokenType::Holygrail {
                token.type_ = StringTokenType::Text;
            }
        }
    } else if !compiler.enable_tags_setup.get() && tag_regex().test(&content.arg(0).name()) {
        compiler.warn("w_tags", "A tag (<tx> or <fg>) was found in a string, but the #!setupTags directive is needed for OverPy to properly unescape them.", None);
    }
    //For createCasedProgressBarIwt, we still need to know the tags to not lowercase them
    let is_in_cased_progress_bar = parent_name.as_deref() == Some("createCasedProgressBarIwt");

    //Single pass over the tokens, which:
    //- rewrites formatters so that all args are unnumbered (they will later be deduplicated by the string splitting function), converts holygrail tokens to arg tokens and tag tokens to text tokens.
    //  All string modifications that require the two to be distinguished (eg, fullwidth/lowercase which must ignore tags) are done in the parser stage;
    //- when optimizing, converts the arguments to text when possible (literal numbers, null, string literals which are merged into this string);
    //- concatenates consecutive text tokens.
    let mut new_tokens: Vec<StringToken> = Vec::new();
    let mut string_args: Vec<Ast> = Vec::new();
    let mut unnumbered_arg_index: usize = 1; //index in content.args of the next unnumbered arg

    for mut token in tokens.into_iter() {
        if token.type_ == StringTokenType::Text {
            push_text(&mut new_tokens, &token.text);
            continue;
        }
        if token.type_ == StringTokenType::Tag {
            if is_in_cased_progress_bar {
                new_tokens.push(token);
            } else {
                token.type_ = StringTokenType::Text;
                push_text(&mut new_tokens, &token.text);
            }
            continue;
        }

        let mut arg: Ast;
        if token.type_ == StringTokenType::Holygrail {
            if is_in_cased_progress_bar {
                //Transform to a tag, it will be converted in that function
                token.type_ = StringTokenType::Tag;
                new_tokens.push(token);
                continue;
            }
            let holygrail = compiler.ast_typed("__holygrail__", "GlobalVariable")?;
            arg = compiler.ast_args("__globalVar__", vec![holygrail])?;
            token.type_ = StringTokenType::Arg;
            token.text = "{}".to_string();
            token.arg_index = None;
        } else {
            //arg token
            match token.arg_index {
                None => {
                    arg = content.arg(unnumbered_arg_index);
                    unnumbered_arg_index += 1;
                }
                Some(arg_index) => {
                    if content.nb_args() - 1 <= arg_index {
                        return Err(compiler.error(&format!("Too few arguments in .format() function: expected {}, got {}", arg_index + 1, content.nb_args() - 1), None));
                    }
                    arg = content.arg(arg_index + 1).deep_clone(); // +1 because the first arg is the string itself
                    token.arg_index = None; //make it unnumbered
                    token.text = "{}".to_string();
                }
            }
        }

        if !compiler.enable_optimization.get() {
            push_arg(&mut new_tokens, &mut string_args, token, arg);
            continue;
        }

        //When possible, convert the arguments to text.
        if arg.is("__customString__") {
            //Merge the args and the tokens of the nested string. It was already processed by this function, so its tokens are only text and arg tokens, and its args are not converted again.
            let nested_tokens = arg.string_tokens().expect("nested custom string has no stringTokens");
            let mut nested_arg_index: usize = 1;
            for nested_token in nested_tokens {
                if nested_token.type_ == StringTokenType::Text {
                    push_text(&mut new_tokens, &nested_token.text);
                } else {
                    push_arg(&mut new_tokens, &mut string_args, nested_token, arg.arg(nested_arg_index));
                    nested_arg_index += 1;
                }
            }
            continue;
        }
        let mut text: Option<String> = None;
        if arg.is("__array__") {
            compiler.warn("w_array_in_string", "Cannot directly display an array in a string, as only the first value will be shown. Use the arrayToString() function.", Some(&arg.file_stack()));
            if arg.nb_args() == 0 {
                text = Some(String::new());
            } else {
                arg = arg.arg(0);
            }
        }
        if arg.is("null") {
            text = Some("0".to_string());
        } else if arg.is("__number__") {
            let number = num_value(&arg).expect("__number__ without number value");
            if number.abs() <= NUMBER_LIMIT {
                //JS: number.toFixed(2).replace(".00", "") (first occurrence only)
                text = Some(js::to_fixed(number, 2).replacen(".00", "", 1));
            }
        }
        match text {
            //Replace the arg token with a text token
            Some(text) => push_text(&mut new_tokens, &text),
            None => push_arg(&mut new_tokens, &mut string_args, token, arg),
        }
    }

    //texture tag autocorrect
    //we have to manually check the arg content to find what used to be holygrail tokens, as they are now arg tokens
    if compiler.enable_tags_setup.get() {
        let mut arg_index: usize = 0;
        for i in 0..new_tokens.len() {
            if new_tokens[i].type_ == StringTokenType::Arg {
                arg_index += 1;
                continue;
            }
            if new_tokens[i].type_ != StringTokenType::Text || i == 0 || new_tokens[i - 1].type_ != StringTokenType::Arg {
                continue;
            }
            let string_arg = string_args[arg_index - 1].clone();
            if string_arg.is("__globalVar__") && string_arg.arg(0).is("__holygrail__") {
                let text = new_tokens[i].text.clone();
                let matched_hex: Option<String> = short_tx_regex().find(&text).map(|m| m.group(1).expect("missing capture group 1").to_string());
                if let Some(hex) = matched_hex {
                    //console.log(match[1]);
                    let template = "txC00000000000000";
                    let gt_index = text.find('>').expect("matched <tx> tag without '>'");
                    new_tokens[i].text = format!("{}{}{}", &template[..template.len() - hex.len()], hex, &text[gt_index..]);
                }
                let text = new_tokens[i].text.clone();
                if tx_c_regex().test(&text) && !well_formatted_tx_regex().test(&text) {
                    let gt_index = text.find('>').expect("matched <tx> tag without '>'");
                    compiler.warn("w_malformatted_tx", &format!("Malformatted <tx> tag '<{}>'. <tx> tags must be in the form <txC000000000xxxxx>.", &text[..gt_index]), None);
                }
            }
        }
    }

    let mut name = String::new();
    for token in new_tokens.iter() {
        name += &token.text;
    }
    content.set_string_tokens(Some(new_tokens));
    content.arg(0).set_name(name);
    let mut args = vec![content.arg(0)];
    args.extend(string_args);
    content.set_args(args);

    Ok(content.clone())
}
