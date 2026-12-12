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

//! Port of src/decompiler/decompiler.ts.

use std::sync::OnceLock;

use crate::global_vars::DEFAULT_VAR_NAMES;
use crate::prelude::*;
use crate::utils::decompilation::{excerpt_utf16, js_substring, js_trim, object_keys};
use crate::utils::logging::{debug, get_internal_file_stack};
use crate::utils::other::is_number;

//OverPy Decompiler (Workshop -> OverPy)

/// The `options` parameter of `decompileAllRules` (the TS optional fields default to false).
#[derive(Clone, Copy, Debug, Default)]
pub struct DecompileOptions {
    pub ignore_variable_index: bool,
    pub ignore_subroutine_index: bool,
    /// Declare (without index) the variables and subroutines used without being declared, instead of throwing. For partial scripts, e.g. a single rule.
    pub declare_unknown_names: bool,
}

/// Return value of `decompileAllRulesToAst` (`string | [string, Ast[]]`).
#[derive(Clone, Debug)]
pub enum DecompileAllRulesResult {
    /// The content was actions or conditions: the OverPy code.
    Opy(String),
    /// The content was rules: the decompiled custom game settings, and the rules.
    Rules(String, Vec<Ast>),
}

/// `[...new Set(array)]`
fn dedupe(array: &[String]) -> Vec<String> {
    let mut seen: HashSet<&str> = HashSet::default();
    let mut result = Vec::new();
    for x in array {
        if seen.insert(x.as_str()) {
            result.push(x.clone());
        }
    }
    result
}

/// `defaultVarNames.indexOf(name)`
fn default_var_name_index(name: &str) -> i64 {
    match DEFAULT_VAR_NAMES.iter().position(|x| *x == name) {
        Some(p) => p as i64,
        None => -1,
    }
}

/// `defaultSubroutineNames.indexOf(name)`
fn default_subroutine_name_index(name: &str) -> i64 {
    match g().default_subroutine_names.iter().position(|x| x == name) {
        Some(p) => p as i64,
        None => -1,
    }
}

fn map_variant_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\b972777\d+\b", "g"))
}

fn too_high_or_low_number_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"e[\+\-]\d+:F3", ""))
}

/// `decompileAllRules(content, language = "en-US", options = {})`. Synchronous; returns the OpyError instead of throwing it.
pub fn decompile_all_rules(content: &str, language: &str, options: DecompileOptions) -> Result<String, OpyError> {
    let result = decompile_all_rules_impl(content, language, options);
    crate::utils::ast::break_ast_reference_cycles();
    result
}

fn decompile_all_rules_impl(content: &str, language: &str, options: DecompileOptions) -> OpyResult<String> {
    let decompiler = OverPyCompiler::new_decompiler();
    *decompiler.current_language.borrow_mut() = language.to_string();
    decompiler.declare_unknown_names.set(options.declare_unknown_names);

    let result = decompiler.decompile_all_rules_to_ast(content)?;

    if DEBUG_MODE {
        println!("{:?}", result);
    }

    let (mut result, ast_rules) = match result {
        //decompiled rules (result now holds the custom game settings)
        DecompileAllRulesResult::Rules(custom_game_settings, ast_rules) => (custom_game_settings, ast_rules),
        //decompiled actions or conditions
        DecompileAllRulesResult::Opy(opy) => return Ok(opy),
    };

    let mut variable_declarations = String::new();
    if !decompiler.global_variables.borrow().is_empty() {
        decompiler.global_variables.borrow_mut().sort_by_key(|v| v.index);
        let global_variables = decompiler.global_variables.borrow().clone();
        let mut global_variable_declarations = String::new();
        for variable in global_variables.iter() {
            //Index -1: declared by declareUnknownNames, the index is unknown
            if variable.index == -1 || default_var_name_index(&variable.name) != variable.index {
                global_variable_declarations += &format!("globalvar {}", variable.name);
                if !options.ignore_variable_index && variable.index != -1 {
                    global_variable_declarations += &format!(" {}", variable.index);
                }
                global_variable_declarations += "\n";
            }
        }
        if !global_variable_declarations.is_empty() {
            variable_declarations += &format!("#Global variables\n\n{}\n", global_variable_declarations);
        }
    }
    if !decompiler.player_variables.borrow().is_empty() {
        decompiler.player_variables.borrow_mut().sort_by_key(|v| v.index);
        let player_variables = decompiler.player_variables.borrow().clone();
        let mut player_variable_declarations = String::new();
        for variable in player_variables.iter() {
            if variable.index == -1 || default_var_name_index(&variable.name) != variable.index {
                player_variable_declarations += &format!("playervar {}", variable.name);
                if !options.ignore_variable_index && variable.index != -1 {
                    player_variable_declarations += &format!(" {}", variable.index);
                }
                player_variable_declarations += "\n";
            }
        }
        if !player_variable_declarations.is_empty() {
            variable_declarations += &format!("#Player variables\n\n{}\n", player_variable_declarations);
        }
    }

    let mut subroutine_declarations = String::new();
    if !decompiler.subroutines.borrow().is_empty() {
        decompiler.subroutines.borrow_mut().sort_by_key(|s| s.index);
        let subroutines = decompiler.subroutines.borrow().clone();
        for subroutine in subroutines.iter() {
            if subroutine.index == -1 || default_subroutine_name_index(&subroutine.name) != subroutine.index {
                subroutine_declarations += &format!("subroutine {}", subroutine.name);
                if !options.ignore_subroutine_index && subroutine.index != -1 {
                    subroutine_declarations += &format!(" {}", subroutine.index);
                }
                subroutine_declarations += "\n";
            }
        }
        if !subroutine_declarations.is_empty() {
            subroutine_declarations = format!("#Subroutine names\n\n{}\n", subroutine_declarations);
        }
    }
    result += &variable_declarations;
    result += &subroutine_declarations;

    let opy_rules = decompiler.ast_rules_to_opy(&ast_rules)?;
    let activated_extensions = decompiler.activated_extensions.borrow().clone();
    if !activated_extensions.is_empty() {
        result += &format!("#Activated extensions\n\n{}\n\n", dedupe(&activated_extensions).iter().map(|x| format!("#!extension {}\n", x)).collect::<String>());
    }

    result += &opy_rules;

    Ok(result)
}

impl OverPyCompiler {
    /// Decompiles all rules in the given content string to Abstract Syntax Trees (ASTs) or OverPy code.
    ///
    /// @param content - The content string to decompile.
    /// @return If the provided content is actions or conditions, returns the OverPy code in a string.
    /// Otherwise, returns an array with the first element being the custom game settings and the second element being the ASTs.
    pub fn decompile_all_rules_to_ast(&self, content: &str) -> OpyResult<DecompileAllRulesResult> {
        let mut content = js_trim(content);
        let mut custom_game_settings = String::new();

        //Some maps and gamemodes are removed in ow2, making eg "Map("
        //Before anything else, we must replace these to parse brackets correctly
        let map_const_function = self.tows("__map__", &g().value_func_kw, None)?;
        let gamemode_const_function = self.tows("__gamemode__", &g().value_func_kw, None)?;

        //This regex will sadly also replace instances in strings, but I doubt there are many.
        let map_regex = Regex::new(&format!(r"\b{}\(\s*(?=[&\-|=\*,?;\.:!])", map_const_function), "g");
        content = map_regex.replace(&content, &format!("{}(__removed_from_ow2__)", map_const_function));
        let gamemode_regex = Regex::new(&format!(r"\b{}\(\s*(?=[&\-|=\*,?;\.:!])", gamemode_const_function), "g");
        content = gamemode_regex.replace(&content, &format!("{}(__removed_from_ow2__)", gamemode_const_function));

        //Remove comments
        //The TS code removes each comment from the string in place; the kept parts are appended to a new string instead
        //(same result, linear time). The positions below are positions in the original string.
        {
            let bytes = content.as_bytes();
            let mut without_comments = String::with_capacity(content.len());
            let mut kept_segment_start = 0;
            let mut i = 0;
            while i < bytes.len() {
                if bytes[i..].starts_with(b"//") {
                    //Single line comment
                    let end_of_line = match content[i..].find('\n') {
                        Some(p) => i + p,
                        None => content.len(),
                    };
                    without_comments.push_str(&content[kept_segment_start..i]);
                    kept_segment_start = end_of_line;
                    i = end_of_line;
                    continue;
                } else if bytes[i..].starts_with(b"/*") {
                    //Multi-line comment
                    let end_of_comment = match content[i..].find("*/") {
                        Some(p) => i + p,
                        None => return Err(self.error(&format!("Unclosed multiline comment '{}...'", excerpt_utf16(&content, i, 20)), None)),
                    };
                    without_comments.push_str(&content[kept_segment_start..i]);
                    kept_segment_start = end_of_comment + 2;
                    i = end_of_comment + 2;
                    continue;
                } else if bytes[i] == b'"' {
                    //String
                    let mut j = i + 1;
                    let mut is_backslashed = false;
                    let mut found_end_of_string = false;
                    while j < bytes.len() {
                        if bytes[j] == b'"' && !is_backslashed {
                            found_end_of_string = true;
                            break;
                        }
                        if bytes[j] == b'\\' && !is_backslashed {
                            is_backslashed = true;
                        } else {
                            is_backslashed = false;
                        }
                        j += 1;
                    }
                    if !found_end_of_string {
                        return Err(self.error(&format!("Unclosed string '{}...'", excerpt_utf16(&content, i, 20)), None));
                    }
                    i = j;
                }
                i += 1;
            }
            without_comments.push_str(&content[kept_segment_start.min(content.len())..]);
            content = without_comments;
        }

        content = js_trim(&content);
        //console.log(content);

        let bracket_pos = self.get_bracket_positions(&content, false, false)?;
        if bracket_pos.is_empty() {
            return Err(self.error("Content is not workshop code", None));
        }

        //Check for settings
        if content.starts_with(&self.tows("__settings__", &g().rule_kw, None)?) {
            custom_game_settings += &self.decompile_custom_game_settings(&content[bracket_pos[0] + 1..bracket_pos[1]])?;
            content = content[bracket_pos[1] + 1..].to_string();
        }

        if !self.activated_extensions.borrow().is_empty() {
            let deduped = dedupe(&self.activated_extensions.borrow());
            *self.activated_extensions.borrow_mut() = deduped;
        }

        content = js_trim(&content);
        let bracket_pos = self.get_bracket_positions(&content, false, false)?;

        //Check for variable names
        if content.starts_with(&self.tows("__variables__", &g().rule_kw, None)?) {
            self.decompile_var_names(&content[bracket_pos[0] + 1..bracket_pos[1]])?;
            content = content[bracket_pos[1] + 1..].to_string();
        }

        content = js_trim(&content);
        let bracket_pos = self.get_bracket_positions(&content, false, false)?;

        //Check for subroutine names
        if content.starts_with(&self.tows("__subroutines__", &g().rule_kw, None)?) {
            self.decompile_subroutines(&content[bracket_pos[0] + 1..bracket_pos[1]])?;
            content = content[bracket_pos[1] + 1..].to_string();
        }

        content = js_trim(&content);
        let bracket_pos = self.get_bracket_positions(&content, false, false)?;
        if DEBUG_MODE {
            //JS: "" + array of objects
            debug(&format!("global vars: {}", vec!["[object Object]"; self.global_variables.borrow().len()].join(",")));
            debug(&format!("player vars: {}", vec!["[object Object]"; self.player_variables.borrow().len()].join(",")));
            debug(&format!("subroutines: {}", vec!["[object Object]"; self.subroutines.borrow().len()].join(",")));
        }

        //Check if we are decompiling actions or conditions
        if content.starts_with(&self.tows("__actions__", &g().rule_kw, None)?) {
            let actions = self.decompile_actions(&content[bracket_pos[0]..bracket_pos[1] + 1])?;
            return Ok(DecompileAllRulesResult::Opy(self.ast_actions_to_opy(&actions)?));
        }
        if content.starts_with(&self.tows("__conditions__", &g().rule_kw, None)?) {
            let conditions = self.decompile_conditions(&content[bracket_pos[0]..bracket_pos[1] + 1])?;
            return Ok(DecompileAllRulesResult::Opy(conditions.iter().map(|x| self.ast_to_opy(x).map(|opy| format!("@Condition {}", opy))).collect::<OpyResult<Vec<_>>>()?.join("\n")));
        }

        let mut bracket_pos: Vec<i64> = bracket_pos.iter().map(|&x| x as i64).collect();
        bracket_pos.insert(0, -1);
        //A rule looks like this:
        //rule(title) {...}
        //Therefore, each rule ends every 4th bracket position

        let mut ast_rules: Vec<Ast> = Vec::new();

        let mut i = 0;
        while i + 1 < bracket_pos.len() {
            //for (var i = 0; i < 4; i += 4) {
            //JS: if the number of brackets is not a multiple of 4, bracketPos[i + 4] is undefined, and substring(start, NaN) is substring(0, start).
            let end = match bracket_pos.get(i + 4) {
                Some(x) => x + 1,
                None => 0,
            };
            ast_rules.push(self.decompile_rule_to_ast(js_substring(&content, bracket_pos[i] + 1, end))?);
            i += 4;
        }
        Ok(DecompileAllRulesResult::Rules(custom_game_settings, ast_rules))
    }

    pub fn decompile_custom_game_settings(&self, content: &str) -> OpyResult<String> {
        let schema = &g().custom_game_settings_schema;
        let mut result = Json::new_object();
        let ws_disabled = self.tows("__disabled__", &g().rule_kw, None)?;

        //Convert the settings to an object (without even translating).
        let mut serialized = Json::new_object();
        let lines: Vec<String> = content.split('\n').map(js_trim).collect();
        let mut object_stack: Vec<String> = Vec::new();
        //currentObject is a path in `serialized`. Before the first updateCurrentObject(), the TS code writes into a
        //detached object (whose content is discarded).
        let mut detached_object = Json::new_object();
        let mut current_object_is_detached = true;
        let mut depth: i64 = 0;

        fn update_current_object(serialized: &mut Json, object_stack: &[String]) {
            let mut current_object = serialized;
            for elem in object_stack {
                if !current_object.has(elem) {
                    current_object.set(elem.clone(), Json::new_object());
                }
                current_object = match current_object.get_mut(elem) {
                    Some(x) => x,
                    None => panic!("TypeError: cannot use 'in' operator to search for '{}' in null", elem),
                };
            }
        }

        fn get_current_object<'a>(serialized: &'a mut Json, object_stack: &[String]) -> &'a mut Json {
            let mut current_object = serialized;
            for elem in object_stack {
                current_object = match current_object.get_mut(elem) {
                    Some(x) => x,
                    None => panic!("TypeError: Cannot set properties of null (in '{}')", elem),
                };
            }
            current_object
        }

        for i in 0..lines.len() {
            if lines[i].is_empty() || lines[i] == "{" {
                continue;
            } else if i + 1 < lines.len() && lines[i + 1] == "{" {
                object_stack.push(lines[i].clone());
                update_current_object(&mut serialized, &object_stack);
                current_object_is_detached = false;
                depth += 1;
            } else if lines[i] == "}" {
                object_stack.pop();
                update_current_object(&mut serialized, &object_stack);
                current_object_is_detached = false;
                depth -= 1;
                if depth < 0 {
                    return Err(self.error("Depth is less than 0", None));
                }
            } else {
                let current_object = if current_object_is_detached { &mut detached_object } else { get_current_object(&mut serialized, &object_stack) };
                current_object.set(lines[i].clone(), Json::Null);
            }
        }

        if depth > 0 {
            return Err(self.error("Depth is more than 0 (missing closing bracket)", None));
        }

        for category in object_keys(&serialized) {
            let opy_category = self.topy(&category, schema, None)?;
            result.set(opy_category.clone(), Json::new_object());
            let serialized_category = &serialized[category.as_str()];
            if opy_category == "main" || opy_category == "lobby" {
                let dict = self.decompile_custom_game_settings_dict(&object_keys(serialized_category), &schema[opy_category.as_str()]["values"], None)?;
                result.set(opy_category.clone(), dict);
            } else if opy_category == "extensions" {
                let activated_extensions: Vec<String> = object_keys(serialized_category).iter().map(|ext| self.topy(ext, &schema["extensions"]["values"], None)).collect::<OpyResult<Vec<String>>>()?;
                *self.activated_extensions.borrow_mut() = activated_extensions;
                result.remove(&opy_category);
            } else if opy_category == "gamemodes" {
                let mut category_result = Json::new_object();
                for gamemode in object_keys(serialized_category) {
                    let mut is_current_gamemode_disabled = false;
                    let opy_gamemode: String;
                    if gamemode.starts_with(&ws_disabled) {
                        is_current_gamemode_disabled = true;
                        let gamemode_without_disabled = &gamemode[ws_disabled.len()..];
                        opy_gamemode = match self.topy(gamemode_without_disabled, &schema["gamemodes"]["values"], None) {
                            Ok(x) => x,
                            Err(_) => gamemode_without_disabled.to_string(),
                        };
                    } else {
                        opy_gamemode = match self.topy(&gamemode, &schema["gamemodes"]["values"], None) {
                            Ok(x) => x,
                            Err(_) => gamemode.clone(),
                        };
                    }

                    let mut gamemode_result = Json::new_object();
                    if is_current_gamemode_disabled {
                        gamemode_result.set("enabled", Json::Bool(false));
                    }

                    let mut dict: Vec<String> = Vec::new();
                    let serialized_gamemode = &serialized_category[gamemode.as_str()];
                    if !serialized_gamemode.is_null() {
                        for property in object_keys(serialized_gamemode) {
                            let serialized_property = &serialized_gamemode[property.as_str()];
                            if serialized_property.is_null() {
                                //empty object - is actually part of a dict
                                dict.push(property.clone());
                            } else {
                                //The only object in a gamemode should be disabled/enabled maps, which is an array
                                let opy_prop_name = self.topy(&property, &schema["gamemodes"]["values"]["general"]["values"], None)?;
                                gamemode_result.set(opy_prop_name.clone(), Json::Array(Vec::new()));
                                let mut maps: Vec<Json> = Vec::new();
                                for map in object_keys(serialized_property) {
                                    let mut map = map;
                                    //remove number at the end, if there is one
                                    if map.ends_with(" 0") {
                                        map = map[..map.len() - 2].to_string();
                                    }
                                    if map.contains("972777") {
                                        let variants: Vec<String> = map_variant_regex().find_all(&map).iter().map(|x| x.as_str().to_string()).collect();
                                        let map_name = self.topy(&map_variant_regex().replace(&map, ""), &g().map_kw, None)?;
                                        let map_kw_variants = match g().map_kw.get(&map_name).and_then(|m| m.get("variants")).and_then(|v| v.as_object()) {
                                            Some(v) => v,
                                            None => panic!("TypeError: mapKw['{}'].variants is not an object", map_name),
                                        };
                                        let map_kw_variant_names: Vec<String> = map_kw_variants.key_vec();
                                        let mut map_variants: Vec<String> = Vec::new();
                                        for variant in variants.iter() {
                                            let variant_name: Vec<&String> = map_kw_variant_names.iter().filter(|x| map_kw_variants.get(x.as_str()).and_then(|v| v.as_str()) == Some(variant.as_str())).collect();
                                            if variant_name.is_empty() {
                                                //error("Unknown variant '" + variant + "' for map '" + mapName + "'");
                                                map_variants.push(variant.clone());
                                            } else {
                                                map_variants.push(variant_name[0].clone());
                                            }
                                        }
                                        if map_variants.len() == map_kw_variant_names.len() && map_variants.iter().all(|x| map_kw_variant_names.contains(x)) {
                                            maps.push(Json::String(map_name));
                                        } else {
                                            let mut map_obj = Json::new_object();
                                            map_obj.set(map_name, Json::Array(map_variants.into_iter().map(Json::String).collect()));
                                            maps.push(map_obj);
                                        }
                                    } else {
                                        maps.push(Json::String(self.topy(&map, &g().map_kw, None)?));
                                    }
                                }
                                gamemode_result.set(opy_prop_name, Json::Array(maps));
                            }
                        }
                    }

                    //(customGameSettingsSchema[opyCategory].values[opyGamemode] || customGameSettingsSchema[opyCategory].values.general).values
                    let gamemodes_values = &schema[opy_category.as_str()]["values"];
                    let gamemode_schema = match gamemodes_values.get(&opy_gamemode) {
                        Some(x) if x.truthy() => x,
                        _ => &gamemodes_values["general"],
                    };
                    let mut options = Json::new_object();
                    options.set("parent", Json::String(gamemode.clone()));
                    let decompiled_dict = self.decompile_custom_game_settings_dict(&dict, &gamemode_schema["values"], Some(&options))?;
                    gamemode_result.assign(&decompiled_dict);
                    category_result.set(opy_gamemode, gamemode_result);
                }
                result.set(opy_category.clone(), category_result);
            } else if opy_category == "heroes" {
                let mut category_result = Json::new_object();
                for team in object_keys(serialized_category) {
                    let opy_team = self.topy(&team, &schema[opy_category.as_str()]["teams"], None)?;
                    let mut team_result = Json::new_object();

                    let mut dict: Vec<String> = Vec::new();
                    let serialized_team = &serialized_category[team.as_str()];
                    for property in object_keys(serialized_team) {
                        let serialized_property = &serialized_team[property.as_str()];
                        if serialized_property.is_null() {
                            //empty object - is actually part of a dict
                            dict.push(property.clone());
                        } else {
                            //check if it's disabled/enabled heroes
                            if property == self.tows("disabledHeroes", &schema["heroes"]["values"], None)? || property == self.tows("enabledHeroes", &schema["heroes"]["values"], None)? {
                                let opy_prop_name = self.topy(&property, &schema["heroes"]["values"], None)?;
                                team_result.set(opy_prop_name.clone(), Json::Array(Vec::new()));
                                let mut heroes: Vec<Json> = Vec::new();
                                for hero in object_keys(serialized_property) {
                                    heroes.push(Json::String(self.topy(&hero, &g().hero_kw, None)?));
                                }
                                team_result.set(opy_prop_name, Json::Array(heroes));
                            } else {
                                //probably a hero
                                let opy_hero = self.topy(&property, &g().hero_kw, None)?;
                                if !g().hero_kw.has(&opy_hero) {
                                    return Err(self.error(&format!("Unknown hero '{}'", opy_hero), None));
                                }
                                team_result.set(opy_hero.clone(), Json::new_object());
                                let hero_values = match schema[opy_category.as_str()]["values"].get(&opy_hero).and_then(|x| x.get("values")) {
                                    Some(v) => v,
                                    None => return Err(self.error(&format!("Hero '{}' has no values", opy_hero), None)),
                                };
                                let hero_settings_keys = object_keys(serialized_property);
                                let general_values = match schema[opy_category.as_str()]["values"].get("general").and_then(|x| x.get("values")) {
                                    Some(v) if !v.is_null() => v.clone(),
                                    _ => return Err(self.error("No general values for heroes", None)),
                                };
                                let mut options = Json::new_object();
                                options.set("parent", Json::String(property.clone()));
                                options.set("invalidButAcceptedProperties", general_values);
                                let decompiled_dict = self.decompile_custom_game_settings_dict(&hero_settings_keys, hero_values, Some(&options))?;
                                match team_result.get_mut(&opy_hero) {
                                    Some(hero_result) => hero_result.assign(&decompiled_dict),
                                    None => panic!("Hero '{}' disappeared from the result", opy_hero),
                                }
                            }
                        }
                    }

                    if !dict.is_empty() {
                        let general_values = match schema["heroes"]["values"].get("general").and_then(|x| x.get("values")) {
                            Some(v) if !v.is_null() => v,
                            _ => return Err(self.error("No general values for heroes", None)),
                        };
                        let decompiled_dict = self.decompile_custom_game_settings_dict(&dict, general_values, None)?;
                        team_result.set("general", decompiled_dict);
                    }
                    category_result.set(opy_team, team_result);
                }
                result.set(opy_category.clone(), category_result);
            } else if opy_category == "workshop" {
                let mut workshop_result = Json::new_object();
                let workshop_settings: String = object_keys(serialized_category).iter().map(|x| format!("{}\n", x)).collect();
                let mut i = 0;
                while i < workshop_settings.len() {
                    let next_colon_index = match workshop_settings[i..].find(':') {
                        Some(p) => i + p,
                        None => return Err(self.error("Expected a ':', but found none, while parsing workshop settings", None)),
                    };
                    let key = js_trim(&workshop_settings[i..next_colon_index]);
                    i = next_colon_index + 1;
                    let next_newline_index = match workshop_settings[i..].find('\n') {
                        Some(p) => i + p,
                        None => return Err(self.error("Expected a newline, but found none, while parsing workshop settings", None)),
                    };
                    let value = js_trim(&workshop_settings[i..next_newline_index]);
                    let parsed_value: Json = if is_number(&Json::from(value.as_str())) {
                        Json::Number(js::parse_float(&value))
                    } else if value.starts_with('[') && value.ends_with(']') {
                        //workshop enum
                        Json::Array(vec![Json::Number(js::parse_float(&value[1..]))])
                    } else if too_high_or_low_number_regex().test(&value) {
                        //Copy bug for too high/low numbers
                        let colon_index = value.find(':').map(|x| x as i64).unwrap_or(-1);
                        Json::Number(js::parse_float(&format!("1{}", js_substring(&value, 0, colon_index))))
                    } else {
                        //It should be a boolean: translate On/Off.
                        //The TS code assigns the translated value to `value` before checking it, so the hero fallback uses the translated value if the translation succeeded.
                        let mut translated_value = value.clone();
                        let attempt = (|| -> OpyResult<Json> {
                            translated_value = self.topy(&translated_value, &g().custom_game_settings_kw, None)?;
                            if translated_value == "__on__" {
                                Ok(Json::Bool(true))
                            } else if translated_value == "__off__" {
                                Ok(Json::Bool(false))
                            } else {
                                Err(self.error(&format!("Unhandled value '{}'", translated_value), None))
                            }
                        })();
                        match attempt {
                            Ok(x) => x,
                            //Maybe a hero?
                            Err(_) => Json::String(self.topy(&translated_value, &g().hero_kw, None)?),
                        }
                    };
                    i = next_newline_index + 1;
                    workshop_result.set(key, parsed_value);
                }
                result.set(opy_category.clone(), workshop_result);
            }
        }

        Ok(format!("settings {}\n\n", result.stringify_pretty("    ")))
    }

    pub fn decompile_var_names(&self, content: &str) -> OpyResult<()> {
        let var_names: Vec<&str> = content.split(':').collect();
        let mut is_in_global_vars = true;
        let mut current_var_index: f64 = 0.0;
        for i in 0..var_names.len() {
            let var_name = js_trim(var_names[i]);
            if i == 0 {
                //First element is always a var type
                if var_name == self.tows("__global__", &g().rule_kw, None)? {
                    is_in_global_vars = true;
                } else if var_name == self.tows("__player__", &g().rule_kw, None)? {
                    is_in_global_vars = false;
                } else {
                    return Err(self.error(&format!("Unrecognized var type '{}'", var_name), None));
                }
            } else {
                if var_name.chars().any(js::is_js_whitespace) {
                    //var [first, ...rest] = varNames[i].split(/\s+/); (the string is trimmed, so there are no empty parts at the ends)
                    let parts: Vec<&str> = var_name.split(js::is_js_whitespace).filter(|x| !x.is_empty()).collect();
                    let elems: Vec<String> = vec![parts[0].to_string(), parts[1..].join(" ")];
                    if elems.len() != 2 {
                        return Err(self.error(&format!("Could not parse variables field: too many elements on '{}'", var_name), None));
                    }
                    let translated_name = self.translate_name_to_avoid_keywords(&elems[0], if is_in_global_vars { "globalvar" } else { "playervar" })?;
                    self.add_variable(&translated_name, is_in_global_vars, current_var_index as i64, &get_internal_file_stack(), None)?;
                    let index = js::str_to_num(&elems[1]);
                    if !index.is_nan() {
                        current_var_index = index;
                    } else {
                        if elems[1] == self.tows("__global__", &g().rule_kw, None)? {
                            is_in_global_vars = true;
                        } else if elems[1] == self.tows("__player__", &g().rule_kw, None)? {
                            is_in_global_vars = false;
                        } else {
                            return Err(self.error(&format!("Unrecognized var type '{}'", elems[1]), None));
                        }
                    }
                } else {
                    let index = js::str_to_num(&var_name);
                    if !index.is_nan() {
                        current_var_index = index;
                    } else if i == var_names.len() - 1 {
                        let translated_name = self.translate_name_to_avoid_keywords(&var_name, if is_in_global_vars { "globalvar" } else { "playervar" })?;
                        self.add_variable(&translated_name, is_in_global_vars, current_var_index as i64, &get_internal_file_stack(), None)?;
                    } else {
                        return Err(self.error("Could not parse variables field", None));
                    }
                }
            }
        }
        Ok(())
    }

    pub fn decompile_subroutines(&self, content: &str) -> OpyResult<()> {
        let subroutine_content: Vec<&str> = content.split('\n').collect();
        for line in subroutine_content.iter() {
            let line = js_trim(line);
            if line.is_empty() {
                continue;
            }

            let parts: Vec<&str> = line.split(':').collect();
            if parts.len() % 2 != 0 {
                return Err(self.error(&format!("Malformed subroutine field '{}'(expected 2 elements)", line), None));
            }
            let index = js::str_to_num(js::trim(parts[0]));
            let sub_name = js_trim(parts[1]);
            if index.is_nan() {
                return Err(self.error(&format!("Index '{}' in subroutines field should be a number", js::num_to_str(index)), None));
            }
            let translated_name = self.translate_name_to_avoid_keywords(&sub_name, "subroutine")?;
            self.add_subroutine(&translated_name, Some(index as i64), &get_internal_file_stack(), false)?;
        }
        Ok(())
    }
}
