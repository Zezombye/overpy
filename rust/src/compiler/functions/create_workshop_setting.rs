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

//! Port of src/compiler/functions/createWorkshopSetting.ts.

use crate::prelude::*;
use crate::utils::logging::function_name_to_string;
use crate::utils::strings::get_utf8_length;

pub fn internal_create_workshop_setting(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    let content_name = content.name();
    //JS: funcKw[content.name].args throws a TypeError if the function is unknown
    let func_value_args: &Vec<ArgDef> = match &g().func_kw.get(&*content_name).unwrap_or_else(|| panic!("TypeError: funcKw['{}'] is undefined", content_name)).args {
        Some(args) => args,
        None => return Err(compiler.error(&format!("No arguments found for workshop setting: '{}'", content_name), None)),
    };

    //Types are capital here as a type mismatch won't allow pasting
    let nb_args = content.nb_args();
    for i in 0..nb_args {
        if i != 1 && i != 2 {
            //can't properly check the CustomStringLiteral type yet
            let arg = content.arg(i);
            if !compiler.is_type_suitable(&func_value_args[i].type_, &arg.type_(), false)? {
                return Err(compiler.error(&compiler.get_type_check_failed_message(content, i, &func_value_args[i].type_, &arg)?, Some(&arg.file_stack())));
            }
        }
    }

    let setting_type = content.arg(0);
    let setting_category = content.arg(1);
    let setting_name = content.arg(2);
    let setting_default = content.arg(3);
    let sort_order = content.arg(4);
    let type_name = setting_type.name();

    let result: Ast = if setting_type.nb_args() == 0 {
        if type_name == "bool" {
            compiler.ast_args("createWorkshopSettingBool", vec![setting_category, setting_name, setting_default, sort_order])?
        } else if type_name == "int" {
            compiler.ast_args("createWorkshopSettingInt", vec![setting_category, setting_name, setting_default, compiler.get_ast_for_minus_infinity(), compiler.get_ast_for_infinity(), sort_order])?
        } else if type_name == "unsigned int" {
            compiler.ast_args("createWorkshopSettingInt", vec![setting_category, setting_name, setting_default, compiler.get_ast_for_0(), compiler.get_ast_for_infinity(), sort_order])?
        } else if type_name == "signed int" {
            compiler.ast_args("createWorkshopSettingInt", vec![setting_category, setting_name, setting_default, compiler.get_ast_for_minus_infinity(), compiler.get_ast_for_0(), sort_order])?
        } else if type_name == "float" {
            compiler.ast_args("createWorkshopSettingFloat", vec![setting_category, setting_name, setting_default, compiler.get_ast_for_minus_infinity(), compiler.get_ast_for_infinity(), sort_order])?
        } else if type_name == "unsigned float" {
            compiler.ast_args("createWorkshopSettingFloat", vec![setting_category, setting_name, setting_default, compiler.get_ast_for_0(), compiler.get_ast_for_infinity(), sort_order])?
        } else if type_name == "signed float" {
            compiler.ast_args("createWorkshopSettingFloat", vec![setting_category, setting_name, setting_default, compiler.get_ast_for_minus_infinity(), compiler.get_ast_for_0(), sort_order])?
        } else if type_name == "Hero" {
            compiler.ast_args("createWorkshopSettingHero", vec![setting_category, setting_name, setting_default, sort_order])?
        } else {
            return Err(compiler.error(&format!("Invalid type '{}' for argument 1 of function 'createWorkshopSetting', expected 'int', 'float', 'bool', 'enum' or 'Hero'", type_name), Some(&setting_type.file_stack())));
        }
    } else {
        if type_name == "int" {
            compiler.ast_args("createWorkshopSettingInt", vec![setting_category, setting_name, setting_default, setting_type.arg(0), setting_type.arg(1), sort_order])?
        } else if type_name == "float" {
            compiler.ast_args("createWorkshopSettingFloat", vec![setting_category, setting_name, setting_default, setting_type.arg(0), setting_type.arg(1), sort_order])?
        } else if type_name == "__enumType__" {
            compiler.ast_args(
                "createWorkshopSettingEnum",
                vec![
                    setting_category,
                    setting_name,
                    setting_default,
                    compiler.ast_args("__array__", setting_type.args())?,
                    sort_order,
                ],
            )?
        } else {
            return Err(compiler.error(&format!("Invalid type '{}' for argument 1 of function 'createWorkshopSetting', expected 'int', 'float', 'bool', 'enum' or 'Hero'", type_name), Some(&setting_type.file_stack())));
        }
    };

    //Typecheck the default
    let result_name = result.name();
    //JS: funcKw[result.name].args?.[2].type
    let expected_type: Type = match &g().func_kw.get(&*result_name).unwrap_or_else(|| panic!("TypeError: funcKw['{}'] is undefined", result_name)).args {
        Some(args) => args[2].type_.clone(),
        None => return Err(compiler.error(&format!("Could not determine expected type for workshop setting '{}'", content_name), None)),
    };
    let default_arg = result.arg(2);
    if !compiler.is_type_suitable(&expected_type, &default_arg.type_(), false)? {
        //JS: `i` is the loop variable above, which is content.args.length after the loop
        return Err(compiler.error(&compiler.get_type_check_failed_message(&result, nb_args, &expected_type, &default_arg)?, Some(&default_arg.file_stack())));
    }
    Ok(result)
}

//Check the other workshop setting functions here to not have 5 redundant files
//(registered for createWorkshopSettingBool, createWorkshopSettingEnum, createWorkshopSettingFloat, createWorkshopSettingInt and createWorkshopSettingHero)
pub fn create_workshop_setting_bool(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    let category = compiler.create_suitable_workshop_setting_string(&content.arg(0), false)?;
    content.set_arg(0, category);
    let name = compiler.create_suitable_workshop_setting_string(&content.arg(1), true)?;
    content.set_arg(1, name);
    if content.is("createWorkshopSettingEnum") {
        let options = content.arg(3);
        if !options.is("__array__") {
            return Err(compiler.error(&format!("Expected an array for argument 3 of function 'createWorkshopSettingEnum', but got '{}'", function_name_to_string(&options)), Some(&options.file_stack())));
        }
        let mut i = 0;
        while i < options.nb_args() {
            let option = compiler.create_suitable_workshop_setting_string(&options.arg(i), false)?;
            options.set_arg(i, option);
            i += 1;
        }
        let default_value = content.arg(2);
        if !default_value.is("__number__") {
            return Err(compiler.error(&format!("Expected a number literal for argument 2 of function 'createWorkshopSettingEnum', but got '{}'", function_name_to_string(&default_value)), Some(&default_value.file_stack())));
        }
        if default_value.arg(0).num_value() != 0.0 {
            compiler.warn("w_workshop_setting_enum_default", "Default value for workshop setting enum should be 0, as otherwise the first option is not selectable via the UI.", Some(&default_value.file_stack()));
        }
    }
    Ok(content.clone())
}

impl OverPyCompiler {
    pub fn create_suitable_workshop_setting_string(&self, str: &Ast, is_name: bool) -> OpyResult<Ast> {
        self.set_file_stack(str.file_stack());
        if !str.is("__customString__") {
            return Err(self.error(&format!("Expected a custom string literal for workshop setting, but got '{}'", function_name_to_string(str)), None));
        }
        if str.nb_args() > 1 {
            return Err(self.error("Workshop setting strings cannot contain formatting arguments", None));
        }
        let mut text = str.arg(0).name().to_string();
        if get_utf8_length(&text) > 128 {
            return Err(self.error("Workshop setting strings cannot be longer than 128 characters", None));
        }

        //If string is blank, add a fullwidth space as strings cannot only contain regular whitespace.
        //JS: !/\S/.test(text)
        if text.chars().all(js::is_js_whitespace) {
            text.push('\u{3000}');
        }

        //Replace disallowed workshop setting chars
        text = text.replace(':', "\u{E003A}").replace('{', "\u{E007B}").replace('}', "\u{E007D}");

        if is_name {
            //Chars other than :{} are allowed, but are stripped out on copying, so replace them if the string is the setting name (category is not copied and enum names are copied as index)
            //The | char must also be replaced as it makes the setting not recognized on pasting
            text = text
                .replace('"', "\u{E0022}")
                .replace('(', "\u{E0028}")
                .replace(')', "\u{E0029}")
                .replace(',', "\u{E002C}")
                .replace('/', "\u{E002F}")
                .replace(';', "\u{E003B}")
                .replace('\\', "\u{E005C}")
                .replace('|', "\u{E007C}");
            //Check for a duplicate setting. If there is one, add some useless whitespace to the end.
            let mut setting_name = text.clone();
            if self.workshop_setting_names.borrow().contains(&setting_name) {
                let workshop_setting_whitespace = &g().workshop_setting_whitespace;
                let mut i = 0;
                while i < workshop_setting_whitespace.len() && self.workshop_setting_names.borrow().contains(&setting_name) {
                    setting_name = format!("{}{}", text, workshop_setting_whitespace[i]);
                    i += 1;
                }
            }
            text = setting_name;
            self.workshop_setting_names.borrow_mut().push(text.clone());
        }

        //Strings have a max of 128 chars, and must be literals
        if get_utf8_length(&text) > 128 {
            return Err(self.error(&format!("String '{}' was pushed over the 128 characters limit due to OverPy modifications (is now {} characters long)", str.arg(0).name(), get_utf8_length(&text)), None));
        }

        let nb_workshop_settings = self.workshop_setting_names.borrow().len();
        if nb_workshop_settings > 128 {
            return Err(self.error("Cannot have more than 128 workshop settings", None));
        }

        str.arg(0).set_name(text.clone());
        let string_tokens: Vec<StringToken> = self
            .parse_string_tokens(&text, false)
            .into_iter()
            .map(|mut t| {
                if t.type_ == StringTokenType::Tag || t.type_ == StringTokenType::Holygrail {
                    t.type_ = StringTokenType::Text;
                }
                t
            })
            .collect();
        str.set_string_tokens(Some(string_tokens));

        Ok(str.clone())
    }
}
