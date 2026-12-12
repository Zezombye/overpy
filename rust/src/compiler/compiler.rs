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

//! Port of src/compiler/compiler.ts.

use std::time::Instant;

use crate::prelude::*;
use crate::compiler::functions::compressed::ALPHABET;
use crate::global_vars::DEBUG_PROFILER;
use crate::json::json_quote;
use crate::quickjs::{execute_quick_js_script, initialize_quick_js_runtime, ScriptExecutionKind};
use crate::utils::logging::{ast_to_string, get_internal_file_stack};
use crate::utils::other::{is_number, tab_level};
use crate::utils::strings::escape_string;

/// The object returned by `compile()`: the compiled result along with associated metadata.
#[derive(Clone, Debug)]
pub struct CompileResult {
    pub result: String,
    pub macros: Vec<MacroData>,
    pub ast_macros: OrderedMap<AstMacroData>,
    pub ast_constants: OrderedMap<AstConstantData>,
    pub global_variables: Vec<Variable>,
    pub player_variables: Vec<Variable>,
    pub subroutines: Vec<Subroutine>,
    pub encountered_warnings: Vec<CompilationDiagnostic>,
    pub hidden_warnings: Vec<String>,
    pub enum_members: OrderedMap<OrderedMap<Ast>>,
    pub nb_elements: i64,
    pub activated_extensions: Vec<String>,
    pub spent_extension_points: f64,
    pub available_extension_points: i64,
    pub translation_languages: Vec<String>,
    pub translated_strings: Vec<TranslatedString>,
    pub write_to_output_file: bool,
    pub main_file_name: String,
    pub root_path: String,
    pub imported_files: Vec<String>,
}

/// `{"en": "en-US", ...}[lang]` (translation language without region to OW language)
fn translation_language_to_ow_language(lang: &str) -> Option<&'static str> {
    Some(match lang {
        "en" => "en-US",
        "es" => "es-MX",
        "fr" => "fr-FR",
        "ja" => "ja-JP",
        "pt" => "pt-BR",
        "th" => "th-TH",
        "tr" => "tr-TR",
        "zh" => "zh-CN",
        "de" => "de-DE",
        "it" => "it-IT",
        "ko" => "ko-KR",
        "pl" => "pl-PL",
        "ru" => "ru-RU",
        _ => return None,
    })
}

/// Sum of `customGameSettingsSchema.extensions.values[ext].points` over the activated extensions.
fn get_spent_extension_points(compiler: &OverPyCompiler) -> f64 {
    let mut spent_extension_points = 0.0;
    let activated_extensions = compiler.activated_extensions.borrow().clone();
    for ext in activated_extensions.iter() {
        let extension = g().custom_game_settings_schema["extensions"]["values"].get(ext).unwrap_or_else(|| panic!("TypeError: Cannot read properties of undefined (reading 'points'): unknown extension '{}'", ext));
        //undefined.points would be NaN
        spent_extension_points += extension["points"].as_f64().unwrap_or(f64::NAN);
    }
    spent_extension_points
}

/// Compiles OverPy code to workshop code.
/// The TS function is async (for the QuickJS initialization); the Rust port is synchronous.
pub fn compile(content: &str, language: &str, root_path: &str, main_file_name: &str) -> Result<CompileResult, OpyError> {
    let result = compile_impl(content, language, root_path, main_file_name);
    crate::utils::ast::break_ast_reference_cycles();
    result
}

fn compile_impl(content: &str, language: &str, root_path: &str, main_file_name: &str) -> OpyResult<CompileResult> {
    //performance.now(): only measured in debug mode (there is no clock on wasm32-unknown-unknown, Instant::now panics there)
    let t0 = if DEBUG_MODE || DEBUG_PROFILER { Some(Instant::now()) } else { None };

    //if (DEBUG_PROFILER) (console as any).profile(); (no profiler in the Rust port)
    initialize_quick_js_runtime();
    let mut root_path = js::trim(root_path).to_string().replace('\\', "/");
    if !root_path.ends_with('/') {
        root_path.push('/');
    }

    let compiler = OverPyCompiler::new();
    *compiler.current_language.borrow_mut() = language.to_string();
    *compiler.root_path.borrow_mut() = root_path.clone();
    let mut content = content.to_string();

    //Handle #!mainfile directive
    if content.starts_with("#!mainFile ") {
        //content.substring("#!mainFile ".length, content.indexOf("\n")): substring(11, -1) is substring(0, 11)
        let main_file_arg = match content.find('\n') {
            Some(newline_index) => content["#!mainFile ".len()..newline_index].to_string(),
            None => content[.."#!mainFile ".len()].to_string(),
        };
        let main_file_path = compiler.get_file_paths(&main_file_arg, &root_path)?[0].clone();
        *compiler.main_file_name.borrow_mut() = main_file_path.split('/').last().unwrap().to_string();
        *compiler.root_path.borrow_mut() = main_file_path[..main_file_path.rfind('/').map(|i| i + 1).unwrap_or(0)].to_string();
        content = compiler.get_file_content(&main_file_path)?;
        if DEBUG_MODE {
            eprintln!("content = ");
            eprintln!("{}", content);
        }
    } else {
        *compiler.main_file_name.borrow_mut() = main_file_name.to_string();
    }
    let compiler_root_path = compiler.root_path.borrow().clone();
    compiler.imported_files.borrow_mut().push(compiler_root_path.clone());

    let compiler_main_file_name = compiler.main_file_name.borrow().clone();
    compiler.set_file_stack(vec![FileStackMember::script(
        if compiler_main_file_name.is_empty() { "<main>".to_string() } else { compiler_main_file_name.clone() },
        Some(format!("{}{}", compiler_root_path, compiler_main_file_name).into()),
        Some(1),
        Some(1),
    )].into());
    compiler.macros.borrow_mut().clear();

    let lines = compiler.tokenize(&content)?;

    //console.log("tokens:",structuredClone(lines));

    compiler.set_file_stack(get_internal_file_stack());

    let mut translation_constant_string: Option<String> = None;

    let translation_languages = compiler.translation_languages.borrow().clone();
    if !translation_languages.is_empty() {
        let includes = |lang: &str| translation_languages.iter().any(|x| x == lang);
        if includes("zh") && includes("es_mx") && includes("es_es") {
            //There is no constant that is different in all languages except zh
            return Err(compiler.error("Cannot use language combination zh, es_mx and es_es at the same time", None));
        } else if !(includes("zh_cn") && includes("zh_tw")) && !(includes("es_mx") && includes("es_es")) {
            //Constant that is the same in all Chinese and Spanish languages
            //Use that by default as color constants can be put in strings without wrapping with updateEveryFrame(), so it saves one element
            *compiler.translation_language_constant_opy.borrow_mut() = "Color.WHITE".to_string();
            *compiler.translation_language_constant.borrow_mut() = Some(g().constant_values["ColorLiteral"]["WHITE"].clone());
        } else if includes("es") {
            //Constant that is different in all languages except both Spanish languages
            *compiler.translation_language_constant_opy.borrow_mut() = "updateEveryFrame(Map.ILIOS_RUINS)".to_string();
            *compiler.translation_language_constant.borrow_mut() = Some(g().map_kw["iliosRuins"].clone());
        } else {
            //Constant that is different in all languages
            *compiler.translation_language_constant_opy.borrow_mut() = "updateEveryFrame(Map.PRACTICE_RANGE)".to_string();
            *compiler.translation_language_constant.borrow_mut() = Some(g().map_kw["practiceRange"].clone());
        }

        let translation_language_constant = compiler.translation_language_constant.borrow().clone().unwrap();
        translation_constant_string = Some(
            translation_languages
                .iter()
                .map(|lang| {
                    let ow_language: Option<String> = if lang.contains('_') {
                        let parts: Vec<&str> = lang.split('_').collect();
                        Some(format!("{}-{}", parts[0], parts[1].to_uppercase()))
                    } else {
                        translation_language_to_ow_language(lang).map(|x| x.to_string())
                    };
                    //Array.join converts undefined and null to ""
                    match ow_language.and_then(|l| translation_language_constant.get(&l).cloned()) {
                        None | Some(Json::Null) => String::new(),
                        Some(value) => value.to_js_string(),
                    }
                })
                .collect::<Vec<_>>()
                .join("0"),
        );

        if compiler.use_player_var_for_translations.get() {
            //Initialize to 1.1, that way the player doesn't see "TLErr" while the language is detected, and we can check if the language has been set or not
            let init_value = compiler.tokenize(if compiler.use_tl_err.get() { "1.1" } else { "0.1" })?;
            compiler.add_variable("__languageIndex__", false, -1, &get_internal_file_stack(), Some(init_value[0].tokens.as_slice()))?;
        }
        let init_value = compiler.tokenize(&format!("{}.split(null[0])", escape_string(&format!("\u{EC48}0{}", translation_constant_string.as_deref().unwrap()), false)))?;
        compiler.add_variable("__overpyTranslationHelper__", true, -1, &get_internal_file_stack(), Some(init_value[0].tokens.as_slice()))?;
    }

    if compiler.enable_tags_setup.get() {
        compiler.add_variable("__holygrail__", true, -1, &get_internal_file_stack(), None)?;
    }
    let replacement_for_empty_string = compiler.replacement_for_empty_string.borrow().clone();
    if replacement_for_empty_string == "variable" {
        let init_value = compiler.tokenize("[].charAt(null)")?;
        compiler.add_variable("__emptyString__", true, -1, &get_internal_file_stack(), Some(init_value[0].tokens.as_slice()))?;
    }
    if compiler.use_variable_for_compression_alphabet.get() {
        let init_value = compiler.tokenize(&escape_string(ALPHABET, false))?;
        compiler.add_variable("__compressionAlphabet__", true, -1, &get_internal_file_stack(), Some(init_value[0].tokens.as_slice()))?;
    }

    if !compiler.translation_languages.borrow().is_empty() {
        let translated_strings = compiler.import_from_po_files()?;
        *compiler.translated_strings.borrow_mut() = translated_strings;
    }

    //console.log(structuredClone(translatedStrings));

    let mut ast_rules = compiler.parse_lines(&lines)?;

    compiler.set_file_stack(get_internal_file_stack());

    //Note: the init directive rules must be BEFORE the translation/tx rules, otherwise the variables cannot be initialized with a translated or tx string.
    let init_directives_rules = compiler.get_init_directives_rules()?;
    ast_rules.splice(0..0, init_directives_rules);

    if compiler.use_player_var_for_translations.get() {
        if compiler.translation_languages.borrow().is_empty() {
            return Err(compiler.error("Translations must be setup using the #!translations directive", None));
        }

        if compiler.generate_rule_for_translations_player_var.get() {
            let use_tl_err = compiler.use_tl_err.get();
            let translation_language_constant_opy = compiler.translation_language_constant_opy.borrow().clone();
            //JS: "\u{EC48}0" + null would give "\u{EC48}0null" (cannot happen, as there is at least one translation language here)
            let translation_helper = escape_string(&format!("\u{EC48}0{}", translation_constant_string.as_deref().unwrap_or("null")), false);
            let translation_setup_rule = format!(
                "
    rule \"OverPy translation setup - Determine the player's language\":
        @Event eachPlayer
        @Condition eventPlayer.hasSpawned()
        @Condition not eventPlayer.isDummy()
        @Condition eventPlayer.__languageIndex__ == {language_index_init}
        eventPlayer.__languageIndex__.append(eventPlayer.getFacingDirection())
        eventPlayer.startFacing(
            directionFromAngles(10*{translation_helper}.split(null[0]).index({translation_language_constant_opy}.split([])), 5),
            Math.INFINITY,
            Relativity.TO_WORLD,
            FacingReeval.DIRECTION_AND_TURN_RATE
        )

        #Have a tolerance of 1/100 of a degree to account for precision errors
        waitUntil(not (round(eventPlayer.getHorizontalFacingAngle()*100) % 1000) and abs(eventPlayer.getVerticalFacingAngle() - 5) < 0.01, 15)

        eventPlayer.__languageIndex__[0] = max(1, (abs(eventPlayer.getVerticalFacingAngle() - 5) < 0.01) * round(eventPlayer.getHorizontalFacingAngle()/10))

        eventPlayer.stopFacing()
        eventPlayer.setFacing(eventPlayer.__languageIndex__.last(), Relativity.TO_WORLD)
        eventPlayer.__languageIndex__ = eventPlayer.__languageIndex__{language_index_end}
            ",
                language_index_init = if use_tl_err { "1.1" } else { "0.1" },
                translation_helper = translation_helper,
                translation_language_constant_opy = translation_language_constant_opy,
                language_index_end = if use_tl_err { "[0]" } else { " - 1" },
            );
            let translation_setup_rule_lines = compiler.tokenize(&translation_setup_rule)?;
            let translation_setup_rule = compiler.parse_lines(&translation_setup_rule_lines)?[0].clone();
            ast_rules.insert(0, translation_setup_rule);
        }
    }

    if compiler.enable_tags_setup.get() {
        let underscores = "_".repeat(126);
        let tx_setup_rule = format!(
            "
rule \"OverPy <\\ztx> / <\\zfg> setup code\":
    #By Zezombye
    createDummy(getAllHeroes(),  Team.1 if getNumberOfSlots(Team.1) else Team.2 if getNumberOfSlots(Team.2) else true, false, null, null)
    #More info: https://workshop.codes/wiki/articles/tx-reference-sheet
    getLastCreatedEntity().startForcingName(\"{u}\u{303C}\")
    __holygrail__ = getLastCreatedEntity()[0].split([])
    getLastCreatedEntity().startForcingName(\"{u}\u{0840}\")
    __holygrail__ = \"{u}\u{303C}\".replace(__holygrail__, getLastCreatedEntity()[0]).substring(126, true)
    destroyAllDummies()
        ",
            u = underscores
        );
        let tx_setup_rule_lines = compiler.tokenize(&tx_setup_rule)?;
        let tx_setup_rule = compiler.parse_lines(&tx_setup_rule_lines)?[0].clone();
        ast_rules.insert(0, tx_setup_rule);
    }

    if compiler.disable_inspector.get() {
        let inspector_rule = "
rule \"Disable inspector\":
    disableInspector()
";
        let inspector_rule_lines = compiler.tokenize(inspector_rule)?;
        let inspector_rule = compiler.parse_lines(&inspector_rule_lines)?[0].clone();
        ast_rules.insert(0, inspector_rule);
    }

    if DEBUG_MODE {
        for elem in ast_rules.iter() {
            eprintln!("{}", ast_to_string(elem, 0));
        }
        eprintln!("{:?}", ast_rules);
    }

    let mut result = compiler.compile_rules(&ast_rules)?;

    let spent_extension_points = get_spent_extension_points(&compiler);

    //if (DEBUG_PROFILER) (console as any).profileEnd();
    if let Some(t0) = t0 {
        let t1 = Instant::now();
        eprintln!("Compilation time: {}ms", (t1 - t0).as_secs_f64() * 1000.0);
    }

    if !compiler.translation_languages.borrow().is_empty() {
        let mut translated_strings = compiler.translated_strings.borrow().clone();
        compiler.export_to_po_files(&mut translated_strings)?;
        *compiler.translated_strings.borrow_mut() = translated_strings;
    }

    //Remove duplicated warnings
    let encountered_warnings = compiler.encountered_warnings.borrow().clone();
    let mut unique_encountered_warnings: Vec<CompilationDiagnostic> = Vec::new();
    for warning in encountered_warnings.into_iter() {
        if !unique_encountered_warnings.contains(&warning) {
            unique_encountered_warnings.push(warning);
        }
    }

    let post_compile_hook = compiler.post_compile_hook.borrow().clone();
    if let Some(hook_path) = post_compile_hook {
        compiler.set_file_stack(vec![FileStackMember::script("<postCompileHook>", None, Some(1), Some(1))].into());
        //The TS code calls the function created by the #!postCompileHook directive (tokenizer.ts), which runs the script with QuickJS:
        //executeQuickJSScript(`var content = ${JSON.stringify(content)};\n${scriptText}`, {filename: hookPath, kind: "postCompileHook"})
        let script_text = match std::fs::read(&hook_path) {
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned() + "\n",
            Err(e) => return Err(compiler.error(&e.to_string(), None)),
        };
        let script = format!("var content = {};\n{}", json_quote(&result), script_text);
        result = execute_quick_js_script(&script, Some(&hook_path), ScriptExecutionKind::PostCompileHook, 0)?;
        compiler.set_file_stack(get_internal_file_stack());
    }

    //Bound to a variable so that the RefCell borrows of the tail expression end before the compiler is dropped
    let compile_result = CompileResult {
        result,
        macros: compiler.macros.borrow().clone(),
        ast_macros: compiler.ast_macros.borrow().clone(),
        ast_constants: compiler.ast_constants.borrow().clone(),
        global_variables: compiler.global_variables.borrow().clone(),
        player_variables: compiler.player_variables.borrow().clone(),
        subroutines: compiler.subroutines.borrow().clone(),
        encountered_warnings: unique_encountered_warnings,
        hidden_warnings: compiler.hidden_warnings.borrow().clone(),
        enum_members: compiler.enum_members.borrow().clone(),
        nb_elements: compiler.nb_elements.get(),
        activated_extensions: compiler.activated_extensions.borrow().clone(),
        spent_extension_points,
        available_extension_points: compiler.available_extension_points.get(),
        translation_languages: compiler.translation_languages.borrow().clone(),
        translated_strings: compiler.translated_strings.borrow().clone(),
        write_to_output_file: compiler.write_to_output_file.get(),
        main_file_name: compiler.main_file_name.borrow().clone(),
        root_path: compiler.root_path.borrow().clone(),
        imported_files: compiler.imported_files.borrow().clone(),
    };
    Ok(compile_result)
}

/// JS `Number(value)` (for the custom game settings values, which are numbers in practice).
fn js_to_number(value: &Json) -> f64 {
    match value {
        Json::Number(n) => *n,
        Json::Bool(b) => {
            if *b {
                1.0
            } else {
                0.0
            }
        }
        Json::Null => 0.0,
        Json::String(s) => js::str_to_num(s),
        Json::Array(_) | Json::Object(_) => f64::NAN,
    }
}

/// JS `Math.max(a, b)` (NaN if either is NaN)
fn js_math_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}

/// JS `key in obj`, which throws a TypeError if obj is not an object.
fn js_in(obj: &Json, key: &str) -> bool {
    match obj {
        Json::Object(_) | Json::Array(_) => obj.has(key),
        _ => panic!("TypeError: Cannot use 'in' operator to search for '{}' in {}", key, obj.to_js_string()),
    }
}

/// JS `for (x of value)`, which throws a TypeError if the value is not iterable.
fn js_iterate(value: &Json) -> Vec<Json> {
    match value {
        Json::Array(a) => a.clone(),
        Json::String(s) => s.chars().map(|c| Json::String(c.to_string())).collect(),
        _ => panic!("TypeError: {} is not iterable", value.to_js_string()),
    }
}

/// Element of an array joined with `Array.join` (null and undefined become "").
fn js_join_element(value: &Json) -> String {
    match value {
        Json::Null => String::new(),
        _ => value.to_js_string(),
    }
}

/// Figure out the amount of available slots for a team (or for FFA).
fn get_max_slots(lobby: &Json, slots_key: &str, default_slots_key: &str, gamemodes: &Json) -> f64 {
    if js_in(lobby, slots_key) {
        js_to_number(&lobby[slots_key])
    } else {
        let mut max_slots = 0.0;
        //for (var gamemode in customGameSettings.gamemodes)
        for gamemode in gamemodes.keys() {
            if !g().gamemode_kw.has(&gamemode) {
                continue;
            }
            let gamemode_entry = &g().gamemode_kw[gamemode.as_str()];
            if gamemode_entry.has(default_slots_key) {
                max_slots = js_math_max(max_slots, js_to_number(&gamemode_entry[default_slots_key]));
            }
        }
        max_slots
    }
}

/// The `deserializeObject` closure of compileCustomGameSettings.
fn deserialize_object(compiler: &OverPyCompiler, obj: &JsonMap) -> String {
    let tabs = |nb_tabs: i64| tab_level(nb_tabs as usize, true);
    let mut result = format!("\n{}{{\n", tabs(compiler.nb_tabs.get()));
    compiler.nb_tabs.set(compiler.nb_tabs.get() + 1);
    for (key, value) in obj.iter() {
        let nb_tabs = compiler.nb_tabs.get();
        match value {
            //obj[key].constructor
            Json::Null => panic!("TypeError: Cannot read properties of null (reading 'constructor') (custom game setting '{}')", key),
            Json::Array(elements) => {
                result += &format!("{}{}\n{}{{\n{}", tabs(nb_tabs), key, tabs(nb_tabs), elements.iter().map(|x| format!("{}{}\n", tabs(nb_tabs + 1), x.to_js_string())).collect::<Vec<_>>().join(""));
                result += &format!("{}}}\n", tabs(nb_tabs));
            }
            Json::Object(o) => {
                let prefix = format!("{}{}", tabs(nb_tabs), key);
                result += &format!("{}{}\n", prefix, deserialize_object(compiler, o));
            }
            _ => {
                result += &format!("{}{}: {}\n", tabs(nb_tabs), key, value.to_js_string());
            }
        }
    }
    compiler.nb_tabs.set(compiler.nb_tabs.get() - 1);
    result += &format!("{}}}", tabs(compiler.nb_tabs.get()));
    result
}

impl OverPyCompiler {
    pub fn compile_rules(&self, ast_rules: &[Ast]) -> OpyResult<String> {
        let parsed_ast_rules = self.parse_ast_rules(ast_rules)?;

        if DEBUG_MODE {
            eprintln!("{:?}", parsed_ast_rules);
        }

        //Propagate the subroutine event info to the calling subroutines
        loop {
            let mut has_modification = false;
            let nb_subroutines = self.subroutines.borrow().len();
            for i in 0..nb_subroutines {
                let calls_subroutines = self.subroutines.borrow()[i].calls_subroutines.clone();
                for called_subroutine_name in calls_subroutines.iter() {
                    let called_subroutine = self.subroutines.borrow().iter().find(|s| &s.name == called_subroutine_name).cloned();
                    let called_subroutine = match called_subroutine {
                        Some(s) => s,
                        None => {
                            let subroutine_name = self.subroutines.borrow()[i].name.clone();
                            return Err(self.error(&format!("Subroutine '{}' calls unknown subroutine '{}'", subroutine_name, called_subroutine_name), None));
                        }
                    };
                    let mut subroutines = self.subroutines.borrow_mut();
                    let subroutine = &mut subroutines[i];
                    //for key of ["hasEventPlayerVars", "hasEventDamageVars", "hasEventHealingVars", "hasEventDamageOrHealingVars", "hasWaitFunction"]
                    if called_subroutine.has_event_player_vars && !subroutine.has_event_player_vars {
                        subroutine.has_event_player_vars = true;
                        has_modification = true;
                    }
                    if called_subroutine.has_event_damage_vars && !subroutine.has_event_damage_vars {
                        subroutine.has_event_damage_vars = true;
                        has_modification = true;
                    }
                    if called_subroutine.has_event_healing_vars && !subroutine.has_event_healing_vars {
                        subroutine.has_event_healing_vars = true;
                        has_modification = true;
                    }
                    if called_subroutine.has_event_damage_or_healing_vars && !subroutine.has_event_damage_or_healing_vars {
                        subroutine.has_event_damage_or_healing_vars = true;
                        has_modification = true;
                    }
                    if called_subroutine.has_wait_function && !subroutine.has_wait_function {
                        subroutine.has_wait_function = true;
                        has_modification = true;
                    }
                }
            }
            if !has_modification {
                break;
            }
        }

        //Reset optimization settings before the second pass astRulesToWs
        self.enable_optimization.set(true);
        self.optimize_strict.set(false);
        self.optimize_for_size.set(false);

        let (compiled_rules, element_count_summary) = self.ast_rules_to_ws(&parsed_ast_rules)?;

        self.enable_optimization.set(true);
        self.optimize_strict.set(false);
        self.optimize_for_size.set(false);

        self.set_file_stack(get_internal_file_stack());

        let compiled_custom_game_settings = self.compiled_custom_game_settings.borrow().clone();
        let mut result = element_count_summary + &compiled_custom_game_settings;
        if !self.exclude_variables_in_compilation.get() {
            result += &self.generate_variables_field()?;
            result += &self.generate_subroutines_field()?;
        }
        result += &compiled_rules.join("");

        if self.nb_elements.get() > ELEMENT_LIMIT {
            self.warn("w_element_limit", &format!("The gamemode is over the element limit ({} > {} elements)", self.nb_elements.get(), ELEMENT_LIMIT), None);
        }

        //Check for extension points
        let spent_extension_points = get_spent_extension_points(self);
        if !compiled_custom_game_settings.is_empty() {
            if spent_extension_points > self.available_extension_points.get() as f64 {
                self.warn(
                    "w_extension_points",
                    &format!("The extension points spent ({}) are over the available points ({})", js::num_to_str(spent_extension_points), self.available_extension_points.get()),
                    None,
                );
            }
        } else {
            self.available_extension_points.set(-1);
        }

        Ok(result)
    }

    pub fn get_init_directives_rules(&self) -> OpyResult<Vec<Ast>> {
        let mut result = Vec::new();
        let global_init_directives = self.global_init_directives.borrow().clone();
        if !global_init_directives.is_empty() {
            let rule = self.ast0("__rule__")?;
            rule.set_rule_attributes(RuleAttributes {
                name: Some(self.globalvar_init_rule_name.borrow().clone()),
                event: Some("global".to_string()),
                ..Default::default()
            });
            rule.set_children(global_init_directives);
            result.push(rule);
        }
        let player_init_directives = self.player_init_directives.borrow().clone();
        if !player_init_directives.is_empty() {
            let rule = self.ast0("__rule__")?;
            rule.set_rule_attributes(RuleAttributes {
                name: Some(self.playervar_init_rule_name.borrow().clone()),
                event: Some("eachPlayer".to_string()),
                event_player: Some("all".to_string()),
                event_team: Some("all".to_string()),
                ..Default::default()
            });
            rule.set_children(player_init_directives);
            result.push(rule);
        }
        Ok(result)
    }

    pub fn generate_variables_field(&self) -> OpyResult<String> {
        let mut result = String::new();

        for var_type in ["global", "player"] {
            let mut output_variables: Vec<Option<String>> = vec![None; 128];
            let mut var_names: Vec<String> = Vec::new();
            let var_list = if var_type == "global" { self.global_variables.borrow().clone() } else { self.player_variables.borrow().clone() };
            let mut unassigned_variables: Vec<String> = Vec::new();

            for variable in var_list.iter() {
                //check name
                //JS: /[A-Za-z_]\w*/.test(variable.name) (not anchored)
                if !variable.name.chars().any(|c| c.is_ascii_alphabetic() || c == '_') {
                    return Err(self.error(&format!("Unauthorized name for {} variable: '{}'", var_type, variable.name), Some(&variable.file_stack)));
                }
                //check duplication
                if var_names.contains(&variable.name) {
                    return Err(self.error(&format!("Duplicate declaration of {} variable '{}'", var_type, variable.name), Some(&variable.file_stack)));
                }

                let existing_variable = if variable.index >= 0 && variable.index < 128 { output_variables[variable.index as usize].clone() } else { None };
                if let Some(existing_variable) = existing_variable {
                    let last_member = variable.file_stack.last().unwrap_or_else(|| panic!("TypeError: Cannot read properties of undefined (reading 'startCol') (variable '{}' has an empty file stack)", variable.name));
                    //outputVariables[variable.index] is a string, so its fileStack is undefined and the current file stack is used
                    let file_stack = if last_member.start_col.is_some() { Some(&variable.file_stack) } else { None };
                    return Err(self.error(&format!("Duplicate use of index {} for {} variables '{}' and '{}'", variable.index, var_type, variable.name, existing_variable), file_stack));
                }
                var_names.push(variable.name.clone());
                if variable.index == -1 {
                    unassigned_variables.push(variable.name.clone());
                } else {
                    if variable.index >= 128 || variable.index < 0 {
                        return Err(self.error(&format!("Invalid index '{}' for {} variable '{}', must be from 0 to 127", variable.index, var_type, variable.name), Some(&variable.file_stack)));
                    }
                    output_variables[variable.index as usize] = Some(variable.name.clone());
                }
            }

            for variable in unassigned_variables.iter() {
                let mut found_spot = false;
                if variable.starts_with("__") && variable.ends_with("__") {
                    for i in (0..128).rev() {
                        if output_variables[i].is_none() {
                            found_spot = true;
                            output_variables[i] = Some(variable.clone());
                            break;
                        }
                    }
                } else {
                    for i in 0..128 {
                        if output_variables[i].is_none() {
                            found_spot = true;
                            output_variables[i] = Some(variable.clone());
                            break;
                        }
                    }
                }
                if !found_spot {
                    return Err(self.error(&format!("More than 128 {} variables have been declared", var_type), None));
                }
            }

            let mut var_type_result = String::new();
            for i in 0..128 {
                if let Some(name) = &output_variables[i] {
                    var_type_result += &format!("{}{}: {}\n", tab_level(2, false), i, name);
                }
            }
            if !var_type_result.is_empty() {
                var_type_result = format!("{}{}:\n{}", tab_level(1, false), self.tows(&format!("__{}__", var_type), &g().rule_kw, None)?, var_type_result);
                result += &var_type_result;
            }
        }

        if !result.is_empty() {
            result = format!("{} {{\n{}}}\n\n", self.tows("__variables__", &g().rule_kw, None)?, result);
        }

        Ok(result)
    }

    pub fn generate_subroutines_field(&self) -> OpyResult<String> {
        let mut result = String::new();

        let mut output_subroutines: Vec<Option<String>> = vec![None; 128];
        let mut sub_names: Vec<String> = Vec::new();
        let mut unassigned_subroutines: Vec<String> = Vec::new();

        let subroutines = self.subroutines.borrow().clone();
        for subroutine in subroutines.iter() {
            //check name
            //JS: /[A-Za-z_]\w*/.test(subroutine.name) (not anchored)
            if !subroutine.name.chars().any(|c| c.is_ascii_alphabetic() || c == '_') {
                return Err(self.error(&format!("Unauthorized name for subroutine: '{}'", subroutine.name), None));
            }
            //check duplication
            if sub_names.contains(&subroutine.name) {
                return Err(self.error(&format!("Duplicate declaration of subroutine '{}'", subroutine.name), None));
            }

            let existing_subroutine = if subroutine.index >= 0 && subroutine.index < 128 { output_subroutines[subroutine.index as usize].clone() } else { None };
            if let Some(existing_subroutine) = existing_subroutine {
                return Err(self.error(&format!("Duplicate use of index {} for subroutines '{}' and '{}'", subroutine.index, subroutine.name, existing_subroutine), None));
            }
            sub_names.push(subroutine.name.clone());
            if subroutine.index == -1 {
                unassigned_subroutines.push(subroutine.name.clone());
            } else {
                if subroutine.index >= 128 || subroutine.index < 0 {
                    return Err(self.error(&format!("Invalid index '{}' for subroutine '{}', must be from 0 to 127", subroutine.index, subroutine.name), None));
                }
                output_subroutines[subroutine.index as usize] = Some(subroutine.name.clone());
            }
        }

        for subroutine in unassigned_subroutines.iter() {
            let mut found_spot = false;
            for i in 0..128 {
                if output_subroutines[i].is_none() {
                    found_spot = true;
                    output_subroutines[i] = Some(subroutine.clone());
                    break;
                }
            }
            if !found_spot {
                return Err(self.error("More than 128 subroutines have been declared", None));
            }
        }

        for i in 0..128 {
            if let Some(name) = &output_subroutines[i] {
                result += &format!("{}{}: {}\n", tab_level(1, false), i, name);
            }
        }

        if !result.is_empty() {
            result = format!("{} {{\n{}}}\n\n", self.tows("__subroutines__", &g().rule_kw, None)?, result);
        }

        Ok(result)
    }

    /// Takes ownership of the settings object, as the TS code mutates it.
    pub fn compile_custom_game_settings(&self, mut custom_game_settings: Json) -> OpyResult<()> {
        //typeof customGameSettings !== "object" (null and arrays are objects)
        if !(custom_game_settings.is_object() || custom_game_settings.is_array() || custom_game_settings.is_null()) {
            return Err(self.error("Custom game settings must be an object", None));
        }

        let already_compiled = !self.compiled_custom_game_settings.borrow().is_empty();
        if already_compiled {
            return Err(self.error("Custom game settings have already been declared", None));
        }

        let schema = &g().custom_game_settings_schema;
        let mut result = JsonMap::new();
        if !js_in(&custom_game_settings, "gamemodes") {
            return Err(self.error("Custom game settings must specify a gamemode", None));
        }

        let mut are_only_workshop_maps_enabled = true;

        for key in custom_game_settings.keys() {
            if key == "main" || key == "lobby" {
                //workshop bug - cannot paste "best available"
                if key == "lobby" && custom_game_settings["lobby"].get_str("dataCenterPreference") == Some("bestAvailable") {
                    custom_game_settings.get_mut("lobby").unwrap().remove("dataCenterPreference");
                }
                let ws_key = self.tows(&key, schema, None)?;
                // @ts-ignore - lobby/main settings in src/data/customGameSettings always have the correct schema
                let compiled_dict = self.compile_custom_game_settings_dict(&custom_game_settings[key.as_str()], &schema[key.as_str()]["values"])?;
                result.insert(ws_key, compiled_dict);
                if key == "lobby" {
                    //Figure out the amount of available slots
                    let lobby = &custom_game_settings["lobby"];
                    let gamemodes = &custom_game_settings["gamemodes"];
                    let max_team1_slots = get_max_slots(lobby, "team1Slots", "defaultTeam1Slots", gamemodes);
                    let max_team2_slots = get_max_slots(lobby, "team2Slots", "defaultTeam2Slots", gamemodes);
                    let max_ffa_slots = get_max_slots(lobby, "ffaSlots", "defaultFfaSlots", gamemodes);

                    let max_slots = js_math_max(max_team1_slots + max_team2_slots, max_ffa_slots);
                    if max_slots > 12.0 {
                        return Err(self.error(&format!("The maximum number of slots cannot be over 12 (currently {})", js::num_to_str(max_slots)), None));
                    }
                    self.available_extension_points.set(self.available_extension_points.get() + (4.0 * (12.0 - max_slots)) as i64);
                }
            } else if key == "gamemodes" {
                let ws_gamemodes = self.tows("gamemodes", schema, None)?;
                result.insert(ws_gamemodes.clone(), Json::new_object());
                let mut gamemodes_result = JsonMap::new();
                let gamemodes = custom_game_settings["gamemodes"].clone();
                for gamemode in gamemodes.keys() {
                    if gamemode != "general" {
                        if g().gamemode_kw[gamemode.as_str()].get_truthy("onlyInOw1") {
                            return Err(self.error(&format!("The gamemode '{}' is not available in OW2", gamemode), None));
                        }
                    }
                    let mut ws_gamemode = match self.tows(&gamemode, &schema["gamemodes"]["values"], None) {
                        Ok(ws_gamemode) => ws_gamemode,
                        Err(_) => gamemode.clone(),
                    };
                    let mut is_gamemode_enabled = true;
                    let mut gamemode_settings = gamemodes[gamemode.as_str()].clone();
                    if gamemode_settings.is_null() {
                        panic!("TypeError: Cannot read properties of null (reading 'enabled') (gamemode '{}')", gamemode);
                    }
                    if gamemode_settings.get("enabled") == Some(&Json::Bool(false)) {
                        ws_gamemode = format!("{} {}", self.tows("__disabled__", &g().rule_kw, None)?, ws_gamemode);
                        is_gamemode_enabled = false;
                    }
                    gamemode_settings.remove("enabled");
                    let mut gamemode_result = JsonMap::new();
                    if js_in(&gamemode_settings, "enabledMaps") || js_in(&gamemode_settings, "disabledMaps") {
                        if js_in(&gamemode_settings, "enabledMaps") && js_in(&gamemode_settings, "disabledMaps") {
                            return Err(self.error(&format!("Cannot have both 'enabledMaps' and 'disabledMaps' in gamemode '{}'", gamemode), None));
                        }
                        let maps_key = if js_in(&gamemode_settings, "enabledMaps") { "enabledMaps" } else { "disabledMaps" };
                        let ws_maps_key = self.tows(maps_key, &schema["gamemodes"]["values"]["skirmish"]["values"], None)?;
                        let mut encountered_maps: Vec<String> = Vec::new();
                        gamemode_result.insert(ws_maps_key.clone(), Json::new_array());
                        let mut ws_maps: Vec<Json> = Vec::new();
                        for map in js_iterate(&gamemode_settings[maps_key]) {
                            //typeof map === "object" && !Array.isArray(map)
                            if map.is_object() || map.is_null() {
                                if map.is_null() {
                                    panic!("TypeError: Cannot convert undefined or null to object (map of gamemode '{}')", gamemode);
                                }
                                let map_keys = map.keys();
                                if map_keys.len() != 1 {
                                    return Err(self.error("Malformed map object, should only have 1 key", None));
                                }
                                let map_name = map_keys[0].clone();
                                let mut variants: Vec<String> = Vec::new();
                                let map_entry = g().map_kw.get(&map_name).unwrap_or_else(|| panic!("TypeError: Cannot read properties of undefined (reading 'variants') (unknown map '{}')", map_name));
                                //mapKw[mapName].variants ?? {}
                                let map_variants = match map_entry.get("variants") {
                                    Some(v) if !v.is_null() => v.clone(),
                                    _ => Json::new_object(),
                                };
                                for variant in js_iterate(&map[map_name.as_str()]) {
                                    let variant_key = variant.to_js_string();
                                    if !map_variants.has(&variant_key) {
                                        variants.push(variant_key);
                                        //this.error("Unknown variant '" + variant + "' for map '" + mapName + "'");
                                    } else {
                                        variants.push(js_join_element(&map_variants[variant_key.as_str()]));
                                    }
                                }
                                encountered_maps.push(map_name.clone());
                                ws_maps.push(Json::String(format!("{} {}", self.tows(&map_name, &g().map_kw, None)?, variants.join(" "))));
                            } else {
                                let map_name = map.to_js_string();
                                if !g().map_kw.has(&map_name) {
                                    return Err(self.error(&format!("Unknown map '{}'", map_name), None));
                                } else if g().map_kw[map_name.as_str()].get_truthy("onlyInOw1") {
                                    return Err(self.error(&format!("The map '{}' is not available in OW2", map_name), None));
                                }
                                encountered_maps.push(map_name.clone());
                                ws_maps.push(Json::String(self.tows(&map_name, &g().map_kw, None)?));
                            }
                        }
                        gamemode_result.insert(ws_maps_key, Json::Array(ws_maps));
                        //Test if there are only workshop maps (for extension points)
                        if is_gamemode_enabled && are_only_workshop_maps_enabled {
                            if maps_key == "disabledMaps" {
                                //If only workshop maps are enabled in a gamemode, then it is less than 50%, so it will be "enabled maps".
                                are_only_workshop_maps_enabled = false;
                            } else {
                                for map in encountered_maps.iter() {
                                    if !g().map_kw[map.as_str()].get_truthy("isWorkshopMap") {
                                        are_only_workshop_maps_enabled = false;
                                        break;
                                    }
                                }
                            }
                        }
                        gamemode_settings.remove(maps_key);
                    }

                    // @ts-ignore - customGameSettingsSchema should always has the correct schema
                    //customGameSettingsSchema.gamemodes.values[gamemode]?.values || {}
                    let ref_dict = match schema["gamemodes"]["values"].get(&gamemode).and_then(|x| x.get("values")) {
                        Some(values) if values.truthy() => values.clone(),
                        _ => Json::new_object(),
                    };
                    let compiled_dict = self.compile_custom_game_settings_dict(&gamemode_settings, &ref_dict)?;
                    if let Some(compiled_dict) = compiled_dict.as_object() {
                        gamemode_result.assign(compiled_dict);
                    }
                    gamemodes_result.insert(ws_gamemode, Json::Object(gamemode_result));
                }
                result.insert(ws_gamemodes, Json::Object(gamemodes_result));
            } else if key == "heroes" {
                let ws_heroes = self.tows("heroes", schema, None)?;
                result.insert(ws_heroes.clone(), Json::new_object());
                let mut heroes_result = JsonMap::new();
                let heroes = custom_game_settings["heroes"].clone();
                for team in heroes.keys() {
                    let ws_team = self.tows(&team, &schema["heroes"]["teams"], None)?;
                    heroes_result.insert(ws_team.clone(), Json::new_object());
                    let mut team_result = JsonMap::new();
                    let mut ws_heroes_key: Option<String> = None;
                    let mut ws_heroes_key_obj: Vec<Json> = Vec::new();
                    let mut team_settings = heroes[team.as_str()].clone();
                    if js_in(&team_settings, "enabledHeroes") || js_in(&team_settings, "disabledHeroes") {
                        if js_in(&team_settings, "enabledHeroes") && js_in(&team_settings, "disabledHeroes") {
                            return Err(self.error(&format!("Cannot have both 'enabledHeroes' and 'disabledHeroes' in team '{}'", team), None));
                        }
                        let heroes_key = if js_in(&team_settings, "enabledHeroes") { "enabledHeroes" } else { "disabledHeroes" };
                        ws_heroes_key = Some(self.tows(heroes_key, &schema["heroes"]["values"], None)?);
                        for hero in js_iterate(&team_settings[heroes_key]) {
                            let hero_name = if hero.as_str() == Some("mccree") {
                                "cassidy".to_string()
                            } else if hero.as_str() == Some("hammond") {
                                "wreckingBall".to_string()
                            } else {
                                hero.to_js_string()
                            };
                            ws_heroes_key_obj.push(Json::String(self.tows(&hero_name, &g().hero_kw, None)?));
                        }
                        team_settings.remove(heroes_key);
                    }

                    if js_in(&team_settings, "general") {
                        // @ts-ignore - customGameSettingsSchema should always has the correct schema
                        let compiled_dict = self.compile_custom_game_settings_dict(&team_settings["general"], &schema["heroes"]["values"]["general"]["values"])?;
                        if let Some(compiled_dict) = compiled_dict.as_object() {
                            team_result.assign(compiled_dict);
                        }
                        team_settings.remove("general");
                    }

                    if team_settings["mccree"].truthy() {
                        let mccree = team_settings["mccree"].clone();
                        team_settings.set("cassidy", mccree);
                        team_settings.remove("mccree");
                    }
                    if team_settings["hammond"].truthy() {
                        let hammond = team_settings["hammond"].clone();
                        team_settings.set("wreckingBall", hammond);
                        team_settings.remove("hammond");
                    }

                    for hero in team_settings.keys() {
                        let ws_hero = self.tows(&hero, &g().hero_kw, None)?;
                        let mut hero_settings = team_settings[hero.as_str()].clone();
                        if js_in(&hero_settings, "ability1KB%") {
                            let value = hero_settings["ability1KB%"].clone();
                            hero_settings.set("ability1Kb%", value);
                            hero_settings.remove("ability1KB%");
                        }
                        let hero_schema = schema["heroes"]["values"].get(&hero).unwrap_or_else(|| panic!("TypeError: Cannot read properties of undefined (reading 'values') (hero '{}')", hero));
                        let compiled_dict = self.compile_custom_game_settings_dict(&hero_settings, &hero_schema["values"])?;
                        team_result.insert(ws_hero, compiled_dict);
                    }

                    if let Some(ws_heroes_key) = ws_heroes_key {
                        team_result.insert(ws_heroes_key, Json::Array(ws_heroes_key_obj));
                    }
                    heroes_result.insert(ws_team, Json::Object(team_result));
                }
                result.insert(ws_heroes, Json::Object(heroes_result));
            } else if key == "workshop" {
                let ws_workshop = self.tows(&key, schema, None)?;
                result.insert(ws_workshop.clone(), Json::new_object());
                let mut workshop_result = JsonMap::new();
                let workshop = custom_game_settings["workshop"].clone();
                for workshop_setting in workshop.keys() {
                    let value = &workshop[workshop_setting.as_str()];
                    let compiled_value = if *value == Json::Bool(true) {
                        Json::String(self.tows("__on__", &g().custom_game_settings_kw, None)?)
                    } else if *value == Json::Bool(false) {
                        Json::String(self.tows("__off__", &g().custom_game_settings_kw, None)?)
                    } else if let Json::Array(elements) = value {
                        //Enum value
                        if elements.len() != 1 {
                            return Err(self.error(&format!("Invalid value '{}' for workshop setting '{}', must be of length 1", value.to_js_string(), workshop_setting), None));
                        }
                        Json::String(format!("[{}]", value.to_js_string()))
                    } else if is_number(value) {
                        value.clone()
                    } else if g().hero_kw.has(&value.to_js_string()) {
                        Json::String(self.tows(&value.to_js_string(), &g().hero_kw, None)?)
                    } else {
                        return Err(self.error(&format!("Invalid value '{}' for workshop setting '{}'", value.to_js_string(), workshop_setting), None));
                    };
                    workshop_result.insert(workshop_setting.clone(), compiled_value);
                }
                result.insert(ws_workshop, Json::Object(workshop_result));
            } else {
                return Err(self.error(&format!("Unknown key '{}'", key), None));
            }
        }

        let activated_extensions = self.activated_extensions.borrow().clone();
        if !activated_extensions.is_empty() {
            //[...new Set(this.activatedExtensions)]
            let mut unique_extensions: Vec<String> = Vec::new();
            for extension in activated_extensions.into_iter() {
                if !unique_extensions.contains(&extension) {
                    unique_extensions.push(extension);
                }
            }
            *self.activated_extensions.borrow_mut() = unique_extensions.clone();
            let ws_extensions = self.tows("extensions", schema, None)?;
            let compiled_extensions: Vec<Json> = unique_extensions.iter().map(|x| self.tows(x, &schema["extensions"]["values"], None).map(Json::String)).collect::<OpyResult<Vec<Json>>>()?;
            result.insert(ws_extensions, Json::Array(compiled_extensions));
        }
        if are_only_workshop_maps_enabled {
            self.available_extension_points.set(self.available_extension_points.get() + 16);
        }

        self.nb_tabs.set(0);

        let ws_settings = self.tows("__settings__", &g().rule_kw, None)?;
        let deserialized_settings = deserialize_object(self, &result);
        *self.compiled_custom_game_settings.borrow_mut() = format!("{}{}\n\n", ws_settings, deserialized_settings);
        Ok(())
    }
}
