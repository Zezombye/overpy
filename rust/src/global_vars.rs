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

//! Port of src/globalVars.ts, plus the loading of the data tables of src/data (embedded as JSON, see
//! tools/extract_data.mjs) and the post-load tasks (`postInitialLoad`, which also includes the task of
//! data/opy/preprocessing.ts).
//!
//! All the data is immutable once loaded: access it through `g()`.

use crate::fxhash::{FxHashMap as HashMap, FxHashSet as HashSet};
use std::sync::OnceLock;

use crate::json::{Json, OrderedMap};
use crate::types::{FuncDef, OW_LANGUAGES};
use crate::utils::other::camel_case_to_upper_case;

pub const ELEMENT_LIMIT: i64 = 32768;
//The workshop behaves weirdly with this limit (sometimes it is 100M instead of 10M), so don't perform optimizations if going beyond it
pub const NUMBER_LIMIT: f64 = 10_000_000.0;
//The max length of a custom string, in UTF-8 characters. Beyond this limit, we need to split the string.
//The max total length of 511 bytes got removed.
pub const STR_MAX_LENGTH: usize = 128;
//The max number of arguments in a custom string. Beyond this limit, we need to split the string.
pub const STR_MAX_ARGS: usize = 3;

pub const PAGE_SIZE: usize = 100;
//If it is in a browser then it is assumed to be in debug mode. The Rust port never runs in a browser.
pub const IS_IN_BROWSER: bool = false;
pub const DEBUG_MODE: bool = false;
pub const DEBUG_PROFILER: bool = false;

/// Operator precedence, from lowest to highest.
pub const OPERATOR_PRECEDENCE: &[(&str, i64)] = &[
    ("=", 1),
    ("+=", 1),
    ("-=", 1),
    ("*=", 1),
    ("/=", 1),
    ("%=", 1),
    ("**=", 1),
    ("min=", 1),
    ("max=", 1),
    ("if", 2),
    ("or", 3),
    ("and", 4),
    ("not", 5),
    ("in", 7),
    ("==", 7),
    ("!=", 7),
    ("<=", 7),
    (">=", 7),
    (">", 7),
    ("<", 7),
    ("+", 8),
    ("-", 8),
    ("*", 9),
    ("/", 9),
    ("%", 9),
    //unary plus/minus: 10,
    ("**", 11),
];

/// `operatorPrecedence[op]`
pub fn operator_precedence(op: &str) -> Option<i64> {
    OPERATOR_PRECEDENCE.iter().find(|(k, _)| *k == op).map(|(_, v)| *v)
}

pub const AST_OPERATOR_PRECEDENCE: &[(&str, i64)] = &[
    ("__ifThenElse__", 2),
    ("__or__", 3),
    ("__and__", 4),
    ("__not__", 5),
    ("__arrayContains__", 6),
    ("__equals__", 6),
    ("__inequals__", 6),
    ("__lessThanOrEquals__", 6),
    ("__greaterThanOrEquals__", 6),
    ("__lessThan__", 6),
    ("__greaterThan__", 6),
    ("__add__", 7),
    ("__subtract__", 7),
    ("__multiply__", 8),
    ("__divide__", 8),
    ("__modulo__", 8),
    ("__negate__", 9),
    ("__raiseToPower__", 9),
];

/// `astOperatorPrecedence[name]`
pub fn ast_operator_precedence(name: &str) -> Option<i64> {
    AST_OPERATOR_PRECEDENCE.iter().find(|(k, _)| *k == name).map(|(_, v)| *v)
}

pub const DEFAULT_VAR_NAMES: [&str; 128] = [
    "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S", "T", "U", "V", "W", "X", "Y", "Z", "AA", "AB", "AC", "AD", "AE", "AF", "AG", "AH", "AI", "AJ", "AK", "AL", "AM", "AN", "AO", "AP", "AQ", "AR", "AS", "AT", "AU", "AV", "AW", "AX", "AY", "AZ", "BA", "BB", "BC", "BD", "BE", "BF", "BG", "BH", "BI", "BJ", "BK", "BL", "BM", "BN", "BO", "BP", "BQ", "BR", "BS", "BT", "BU", "BV", "BW", "BX", "BY", "BZ", "CA", "CB", "CC", "CD", "CE", "CF", "CG", "CH", "CI", "CJ", "CK", "CL", "CM", "CN", "CO", "CP", "CQ", "CR", "CS", "CT", "CU", "CV", "CW", "CX", "CY", "CZ", "DA", "DB", "DC", "DD", "DE", "DF", "DG", "DH", "DI", "DJ", "DK", "DL", "DM", "DN", "DO", "DP", "DQ", "DR", "DS", "DT", "DU", "DV", "DW", "DX",
];

pub const RESERVED_MEMBER_NAMES: [&str; 3] = ["x", "y", "z"];

/// Characters that are visually the same as normal ASCII characters (when uppercased), but make the string appear in "big letters" (the i18n font).
/// For now, only greek letters and the "line separator" character.
pub const BIG_LETTERS_MAPPINGS: &[(&str, &str)] = &[
    ("a", "Α"),
    ("A", "Α"),
    ("b", "Β"),
    ("B", "Β"),
    ("e", "Ε"),
    ("E", "Ε"),
    ("h", "Η"),
    ("H", "Η"),
    ("i", "Ι"),
    ("I", "Ι"),
    ("k", "Κ"),
    ("K", "Κ"),
    ("m", "Μ"),
    ("M", "Μ"),
    ("n", "Ν"),
    ("N", "Ν"),
    ("o", "Ο"),
    ("O", "Ο"),
    ("p", "Ρ"),
    ("P", "Ρ"),
    ("t", "Τ"),
    ("T", "Τ"),
    ("x", "Χ"),
    ("X", "Χ"),
    ("y", "Υ"),
    ("Y", "Υ"),
    ("z", "Ζ"),
    ("Z", "Ζ"),
    (".", "\u{2024}"),
    (" ", "\u{2028}"), //line separator
];

/// `bigLettersMappings[c]`
pub fn big_letters_mapping(c: &str) -> Option<&'static str> {
    BIG_LETTERS_MAPPINGS.iter().find(|(k, _)| *k == c).map(|(_, v)| *v)
}

/// Ordered: the TS code iterates over the keys in this order.
pub const CASE_SENSITIVE_REPLACEMENTS: &[(&str, &str)] = &[
    ("æ", "ӕ"),
    ("nj", "ǌ"),
    (" a ", "\u{202f}\u{ff41}\u{202f}"),
    ("a", "ạ"),
    ("b", "ḅ"),
    ("c", "ƈ"),
    ("d", "ḍ"),
    ("e", "ẹ"),
    ("f", "ƒ"),
    ("g", "ǥ"),
    ("h", "һ"),
    ("i", "і"),
    ("j", "ј"),
    ("k", "ḳ"),
    ("l", "I"),
    ("m", "ṃ"),
    ("n", "ṇ"),
    ("o", "ο"),
    ("p", "ṗ"),
    ("q", "ǫ"),
    ("r", "ṛ"),
    ("s", "ѕ"),
    ("t", "ṭ"),
    ("u", "υ"),
    ("v", "ν"),
    ("w", "ẉ"),
    ("x", "ҳ"),
    ("y", "ỵ"),
    ("z", "ẓ"),
];

/// Combinations of 0x01 through 0x1F (excluding 0x09, 0x0A and 0x0D). Used for workshop settings to prevent duplicates.
/// These characters render as zero-width spaces in Overwatch.
/// For some reason, 0x0B and 0x0C aren't sorted according to their ascii value.
pub const WORKSHOP_SETTING_WHITESPACE_CHARS: [u32; 24] = [0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, /*0x0b,0x0c,*/ 0x0e, 0x0f, 0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x1b, 0x1c, 0x1d];

pub const OVERPY_TEMPLATE: &str = r#"#OverPy starter pack

#!setupTags
#!disableInspector

settings {
    "main": {
        "modeName": "Some awesome game mode",
        "description": "OverPy starter pack"
    },
    "gamemodes": {
        "skirmish": {
            "enabledMaps": [
                "workshopIsland"
            ]
        },
        "general": {
            "heroLimit": "off",
            "respawnTime%": 30
        }
    }
}

globalvar counter = 0

rule "Teleport player on pressing interact":
    @Event eachPlayer
    @Condition eventPlayer.isHoldingButton(Button.INTERACT)
    counter++
    eventPlayer.teleport(eventPlayer.getEyePosition() + eventPlayer.getFacingDirection()*5)
    #Hold the player in place, to reset falling velocity
    eventPlayer.startForcingPosition(eventPlayer.getPosition(), false)
    wait()
    eventPlayer.stopForcingPosition()

rule "Display position":
    @Event eachPlayer
    print(f"{Texture.ASSAULT}Position of {eventPlayer}: <fg00FFFFFF>{eventPlayer.getPosition()}</fg>")
    debug(counter)

"#;

/// All the data tables and the values computed from them. Field names follow the TS exports.
pub struct Globals {
    // ---- src/data ----
    pub action_kw: Json,
    /// After the post-load tasks: includes HeroLiteral, MapLiteral, GamemodeLiteral, __ChaseReeval__, and a
    /// "description" member in each enum (exactly like the TS code, which adds it as a member of the enum object).
    pub constant_values: Json,
    /// After computeCustomGameSettingsSchema.
    pub custom_game_settings_schema: Json,
    pub gamemode_kw: Json,
    pub hero_kw: Json,
    pub string_kw: Json,
    pub map_kw: Json,
    pub custom_game_settings_kw: Json,
    pub rule_kw: Json,
    pub event_kw: Json,
    pub event_team_kw: Json,
    pub event_slot_kw: Json,
    /// After `Object.assign(eventPlayerKw, eventSlotKw, heroKw)`.
    pub event_player_kw: Json,
    pub value_func_kw: Json,
    // ---- src/data/opy ----
    pub opy_annotations: Json,
    /// blizzardGlobal.ts `spaces` (Record<number, string>, keys are numbers as strings)
    pub spaces: Json,
    pub blizz_global_default_width: f64,
    pub blizz_global_widths: Json,
    pub opy_constants: Json,
    pub documentation_kw: Json,
    pub opy_funcs: Json,
    pub opy_internal_funcs: Json,
    pub opy_keywords: Json,
    /// With `isDuplicatedInMacro` set on the macro arguments.
    pub opy_macros: Json,
    pub opy_member_funcs: Json,
    pub opy_modules: Json,
    /// Including the "extension" directive added by the post-load task.
    pub preprocessing_directives: Json,
    pub opy_string_entities: Json,
    pub opy_textures: Json,

    // ---- globalVars.ts ----
    pub default_var_names_set: HashSet<String>,
    /// Sub0 to Sub127
    pub default_subroutine_names: Vec<String>,
    pub default_subroutine_names_set: HashSet<String>,
    /// Names that cannot be used for global variables or subroutines.
    pub reserved_names: Vec<String>,
    pub reserved_subroutine_names: Vec<String>,
    /// Fullwidth characters
    pub fullwidth_mappings: OrderedMap<String>,
    /// Sorted.
    pub workshop_setting_whitespace: Vec<String>,
    /// Which types are suitable for a given type. For example, typeMatrix["float"] = ["float", "int", etc].
    pub type_matrix: OrderedMap<Vec<String>>,
    /// Same as typeMatrix, but as sets for O(1) lookups in isTypeSuitable.
    pub type_matrix_sets: HashMap<String, HashSet<String>>,
    /// See globalVars.ts: functions that may return a different value during a game.
    pub not_constant_functions: Vec<String>,
    /// See globalVars.ts for the definition of "literal".
    pub literal_functions: Vec<String>,
    /// "Type.VALUE" -> constant object
    pub constant_kw: Json,
    /// A value is defined as a function that returns a value (eg: "Has Spawned"), or a constant (number, vector, hero...)
    pub value_kw: Json,
    pub ws_func_kw: Json,
    /// funcKw as JSON (for `tows`/`translate`, which take a keyword object).
    pub func_kw_json: Json,
    /// Typed view of funcKw (actions, values, opyFuncs, opyInternalFuncs, opyMacros).
    pub func_kw: HashMap<String, FuncDef>,
    /// Text that gets inserted on top of all js scripts.
    pub built_in_js_functions: String,
    pub built_in_js_functions_nb_lines: usize,
}

static GLOBALS: OnceLock<Globals> = OnceLock::new();

/// Access to the global data (loaded on first use).
pub fn g() -> &'static Globals {
    GLOBALS.get_or_init(load_globals)
}

fn load_json(name: &str, text: &str) -> Json {
    Json::parse(text).unwrap_or_else(|e| panic!("Could not parse embedded data file {}.json: {}", name, e))
}

/// Takes the export `export_name` out of a dumped data module.
fn take_export(module: &mut Json, module_name: &str, export_name: &str) -> Json {
    module.remove(export_name).unwrap_or_else(|| panic!("Export '{}' not found in data file {}.json", export_name, module_name))
}

macro_rules! data_module {
    ($name:literal) => {
        load_json($name, include_str!(concat!("../data/", $name, ".json")))
    };
}

/// `typeTree` element
enum TypeTree {
    Leaf(String),
    Node(&'static str, Vec<TypeTree>),
}

fn leaf(s: &str) -> TypeTree {
    TypeTree::Leaf(s.to_string())
}

fn base_type_tree() -> Vec<TypeTree> {
    use TypeTree::Node;
    vec![
        Node(
            "Object",
            vec![
                leaf("Player"),
                Node(
                    "float",
                    vec![
                        Node(
                            "FloatLiteral",
                            vec![
                                Node("IntLiteral", vec![leaf("UnsignedIntLiteral"), leaf("SignedIntLiteral")]),
                                Node("UnsignedFloatLiteral", vec![leaf("UnsignedIntLiteral")]),
                                Node("SignedFloatLiteral", vec![leaf("SignedIntLiteral")]),
                            ],
                        ),
                        Node("unsigned float", vec![leaf("unsigned int")]),
                        Node("signed float", vec![leaf("signed int")]),
                        Node("int", vec![Node("IntLiteral", vec![leaf("UnsignedIntLiteral"), leaf("SignedIntLiteral")]), leaf("unsigned int"), leaf("signed int")]),
                    ],
                ),
                Node("bool", vec![leaf("BoolLiteral")]),
                leaf("DamageModificationId"),
                leaf("HealingModificationId"),
                leaf("DotId"),
                leaf("HotId"),
                leaf("EntityId"),
                leaf("TextId"),
                leaf("HealthPoolId"),
                leaf("AssistId"),
                leaf("String"),
                Node("Direction", vec![leaf("Vector")]),
                Node("Position", vec![leaf("Vector")]),
                Node("Velocity", vec![leaf("Vector")]),
                leaf("Hero"),
                leaf("Map"),
                leaf("Team"),
                leaf("Gamemode"),
                leaf("Button"),
                leaf("Color"),
            ],
        ),
        leaf("Array"),
        leaf("void"),
        leaf("Type"),
        leaf("Subroutine"),
        leaf("GlobalVariable"),
        leaf("PlayerVariable"),
        leaf("HeroLiteral"),
        leaf("MapLiteral"),
        leaf("GamemodeLiteral"),
        leaf("TeamLiteral"),
        leaf("ButtonLiteral"),
        leaf("ColorLiteral"),
        Node("StringLiteral", vec![leaf("LocalizedStringLiteral"), leaf("CustomStringLiteral")]),
        leaf("Value"),
        //OverPy internal types
        leaf("Lambda"),
        leaf("Label"),
        leaf("Dict"),
        leaf("DictKey"),
        leaf("DictElem"),
        leaf("Raycast"),
    ]
}

fn fill_type_matrix(tree: &TypeTree, type_matrix: &mut OrderedMap<Vec<String>>) {
    match tree {
        TypeTree::Leaf(s) => {
            type_matrix.insert(s.clone(), vec![s.clone()]);
        }
        TypeTree::Node(type_, children) => {
            type_matrix.insert(type_.to_string(), vec![type_.to_string()]);
            for child in children {
                fill_type_matrix(child, type_matrix);
                let child_name = match child {
                    TypeTree::Leaf(s) => s.clone(),
                    TypeTree::Node(n, _) => n.to_string(),
                };
                let child_types = type_matrix.get(&child_name).unwrap().clone();
                type_matrix.get_mut(type_).unwrap().extend(child_types);
            }
        }
    }
}

/// `str.replace("%1$s", value)` (first occurrence only; the values never contain "$" patterns).
fn replace_first(s: &str, pattern: &str, value: &str) -> String {
    s.replacen(pattern, value, 1)
}

/// Port of `computeCustomGameSettingsSchema` (mutates the schema in place).
pub fn compute_custom_game_settings_schema(schema: &mut Json, custom_game_settings_kw: &Json, gamemode_kw: &Json, hero_kw: &Json) {
    let available_languages: Vec<&str> = OW_LANGUAGES.to_vec();

    //Resolve guids for the max team players
    for (slots_key, kw_key) in [("team1Slots", "__team1__"), ("team2Slots", "__team2__")] {
        let slots = schema.get_mut("lobby").and_then(|x| x.get_mut("values")).and_then(|x| x.get_mut(slots_key)).unwrap_or_else(|| panic!("customGameSettingsSchema.lobby.values.{} not found", slots_key));
        for key in slots.keys() {
            if available_languages.contains(&key.as_str()) {
                let entry = match slots.get_str(&key) {
                    Some(e) => e.to_string(),
                    None => panic!("{} does not yield a valid {} entry", key, slots_key),
                };
                // Fall back to enUS if the current language doesn't have an entry for the team slots
                let value = custom_game_settings_kw[kw_key].get_str(&key).or_else(|| custom_game_settings_kw[kw_key].get_str("en-US"));
                let value = match value {
                    Some(v) => v.to_string(),
                    None => panic!("No valid {} entry for {}", slots_key, key),
                };
                slots.set(key.clone(), Json::String(replace_first(&entry, "%1$s", &value)));
            }
        }
    }

    let gamemodes = schema.get_mut("gamemodes").and_then(|x| x.get_mut("values")).expect("customGameSettingsSchema.gamemodes.values not found");

    //Add translations for each gamemode
    for gamemode in gamemode_kw.keys() {
        if !gamemodes.has(&gamemode) {
            let mut entry = Json::new_object();
            entry.set("values", Json::new_object());
            gamemodes.set(gamemode.clone(), entry);
        }
        gamemodes.get_mut(&gamemode).unwrap().assign(&gamemode_kw[gamemode.as_str()]);
    }

    //Apply general settings to each gamemode... but not Elimination for some reason lmao
    let general_values = gamemodes["general"]["values"].clone();
    for gamemode in gamemodes.keys() {
        if gamemode == "elimination" {
            for key in ["enabledMaps", "disabledMaps", "enableEnemyHealthBars", "gamemodeStartTrigger", "healthPackRespawnTime%", "enableKillCam", "enableKillFeed", "enableSkins", "spawnHealthPacks", "perkEliminationCatchupLevelAmount%", "perkGeneration%", "teamOverlay"] {
                //JS assigns undefined if the key is missing from general; such a key would be skipped by every lookup anyway.
                if let Some(v) = general_values.get(key) {
                    gamemodes.get_mut(&gamemode).unwrap().get_mut("values").unwrap().set(key, v.clone());
                }
            }
        } else {
            //Note: general.values is re-read for "general" itself, which is a no-op.
            let current_general = gamemodes["general"]["values"].clone();
            gamemodes.get_mut(&gamemode).unwrap().get_mut("values").unwrap().assign(&current_general);
        }
        if gamemode.ends_with("BalancedOverwatch") {
            let base = gamemodes[gamemode.replace("BalancedOverwatch", "").as_str()]["values"].clone();
            gamemodes.get_mut(&gamemode).unwrap().get_mut("values").unwrap().assign(&base);
        }
    }
    //Can't enable/disable maps in general
    {
        let general = gamemodes.get_mut("general").unwrap().get_mut("values").unwrap();
        general.remove("enabledMaps");
        general.remove("disabledMaps");
    }

    //Apply each gamemode's settings to general settings
    for gamemode in gamemodes.keys() {
        let values = gamemodes[gamemode.as_str()]["values"].clone();
        gamemodes.get_mut("general").unwrap().get_mut("values").unwrap().assign(&values);
    }
    let score_to_win = gamemodes["ffa"]["values"]["scoreToWin"].clone(); //other gamemodes have a more restrictive "score to win" setting
    gamemodes.get_mut("general").unwrap().get_mut("values").unwrap().set("scoreToWin", score_to_win);

    //Generate settings for heroes.general
    let heroes = schema.get_mut("heroes").and_then(|x| x.get_mut("values")).expect("customGameSettingsSchema.heroes.values not found");
    let mut general_hero_values = Json::new_object();
    general_hero_values.assign(&heroes["__generalAndEachHero__"]);
    general_hero_values.assign(&heroes["__generalButNotEachHero__"]);
    let mut general_hero = Json::new_object();
    general_hero.set("values", general_hero_values);
    heroes.set("general", general_hero);

    //Generate settings for each hero
    let mut each_hero = Json::new_object();
    each_hero.assign(&heroes["__generalAndEachHero__"]);
    each_hero.assign(&heroes["__eachHero__"]);

    const SECONDARY_FIRE_KEYS: [&str; 5] = ["secondaryFireCooldown%", "enableSecondaryFire", "secondaryFireMaximumTime%", "secondaryFireRechargeRate%", "secondaryFireEnergyChargeRate%"];
    const ABILITY3_KEYS: [&str; 2] = ["ability3Cooldown%", "enableAbility3"];
    const ABILITY2_KEYS: [&str; 2] = ["ability2Cooldown%", "enableAbility2"];
    const ABILITY1_KEYS: [&str; 2] = ["ability1Cooldown%", "enableAbility1"];
    const PASSIVE_KEYS: [&str; 1] = ["enablePassive"];
    const ULTIMATE_KEYS: [&str; 4] = ["enableUlt", "ultGen%", "combatUltGen%", "passiveUltGen%"];

    for hero in hero_kw.keys() {
        if !heroes.has(&hero) {
            let mut entry = Json::new_object();
            entry.set("values", Json::new_object());
            heroes.set(hero.clone(), entry);
        }

        for key in each_hero.keys() {
            let hero_settings = &each_hero[key.as_str()];
            let include = hero_settings.get("include").filter(|x| !x.is_null());
            let exclude = hero_settings.get("exclude").filter(|x| !x.is_null());
            let list_contains = |list: &Json, hero: &str| list.as_array().map(|a| a.iter().any(|x| x.as_str() == Some(hero))).unwrap_or(false);
            let applies = include.map(|i| list_contains(i, &hero)).unwrap_or(false) || exclude.map(|e| !list_contains(e, &hero)).unwrap_or(false) || (!hero_settings.has("include") && !hero_settings.has("exclude"));
            if !applies {
                continue;
            }

            let dest_key = if key == "enableGenericSecondaryFire" { "enableSecondaryFire".to_string() } else { key.clone() };
            //JSON.parse(JSON.stringify(heroSettings))
            let mut hero_value = hero_settings.clone();

            let ability_field = if SECONDARY_FIRE_KEYS.contains(&key.as_str()) {
                Some("secondaryFire")
            } else if ABILITY3_KEYS.contains(&key.as_str()) {
                Some("ability3")
            } else if ABILITY2_KEYS.contains(&key.as_str()) {
                Some("ability2")
            } else if ABILITY1_KEYS.contains(&key.as_str()) {
                Some("ability1")
            } else if PASSIVE_KEYS.contains(&key.as_str()) {
                Some("passive")
            } else if ULTIMATE_KEYS.contains(&key.as_str()) {
                Some("ultimate")
            } else {
                None
            };

            if let Some(field) = ability_field {
                let hero_data = &hero_kw[hero.as_str()];
                for lang in available_languages.iter() {
                    let lang_key = if hero_value.has(lang) { *lang } else { "en-US" };
                    let value = match hero_value.get_str(lang_key) {
                        Some(v) => v.to_string(),
                        None => panic!("No valid value for {} in {} {}", lang_key, hero, key),
                    };
                    let insert = hero_data[field].get_str(lang).or_else(|| hero_data[field].get_str("en-US"));
                    let insert = match insert {
                        Some(i) => i.to_string(),
                        None => panic!("No valid value for {} in {} {}", field, hero, lang),
                    };
                    hero_value.set(lang.to_string(), Json::String(replace_first(&value, "%1$s", &insert)));
                }
            }

            heroes.get_mut(&hero).unwrap().get_mut("values").unwrap_or_else(|| panic!("customGameSettingsSchema.heroes.values.{}.values not found", hero)).set(dest_key, hero_value);
        }
    }

    heroes.remove("__generalAndEachHero__");
    heroes.remove("__eachHero__");
    heroes.remove("__generalButNotEachHero__");
}

fn build_built_in_js_functions(map_kw: &Json, hero_kw: &Json, gamemode_kw: &Json, constant_values: &Json) -> String {
    let js_enum = |var_name: &str, keys: Vec<String>| -> String {
        format!(
            "var {} = {{{}}}",
            var_name,
            keys.iter().map(|x| format!("{}:'{}.{}'", camel_case_to_upper_case(x), var_name, camel_case_to_upper_case(x))).collect::<Vec<_>>().join(",")
        )
    };
    let mut result = String::from(
        "
function vect(x,y,z) {
    return ({
        x:x,
        y:y,
        z:z,
        toString: function() {
            return \"vect(\"+this.x+\",\"+this.y+\",\"+this.z+\")\";
        }
    });
}

",
    );
    result += &js_enum("Map", map_kw.keys());
    result += "\n";
    result += &js_enum("Hero", hero_kw.keys());
    result += "\n";
    result += &js_enum("Gamemode", gamemode_kw.keys());
    result += "\n";
    result += &js_enum("Color", constant_values["ColorLiteral"].keys());
    result += "\n";
    result += &js_enum("Team", constant_values["TeamLiteral"].keys());
    result += "\n";
    result += &js_enum("Button", constant_values["ButtonLiteral"].keys());
    result += "\n";
    result
}

fn load_globals() -> Globals {
    let mut actions = data_module!("actions");
    let mut constants = data_module!("constants");
    let mut custom_game_settings = data_module!("customGameSettings");
    let mut gamemodes = data_module!("gamemodes");
    let mut heroes = data_module!("heroes");
    let mut localized_strings = data_module!("localizedStrings");
    let mut maps = data_module!("maps");
    let mut other = data_module!("other");
    let mut values = data_module!("values");
    let mut opy_annotations = data_module!("opyAnnotations");
    let mut opy_blizzard_global = data_module!("opyBlizzardGlobal");
    let mut opy_constants = data_module!("opyConstants");
    let mut opy_documentation = data_module!("opyDocumentation");
    let mut opy_functions = data_module!("opyFunctions");
    let mut opy_internal_functions = data_module!("opyInternalFunctions");
    let mut opy_keywords = data_module!("opyKeywords");
    let mut opy_macros_module = data_module!("opyMacros");
    let mut opy_member_functions = data_module!("opyMemberFunctions");
    let mut opy_modules = data_module!("opyModules");
    let mut opy_preprocessing = data_module!("opyPreprocessing");
    let mut opy_string_entities = data_module!("opyStringEntities");
    let mut opy_textures = data_module!("opyTextures");

    let action_kw = take_export(&mut actions, "actions", "actionKw");
    let mut constant_values = take_export(&mut constants, "constants", "constantValues");
    let mut custom_game_settings_schema = take_export(&mut custom_game_settings, "customGameSettings", "customGameSettingsSchema");
    let gamemode_kw = take_export(&mut gamemodes, "gamemodes", "gamemodeKw");
    let hero_kw = take_export(&mut heroes, "heroes", "heroKw");
    let string_kw = take_export(&mut localized_strings, "localizedStrings", "stringKw");
    let map_kw = take_export(&mut maps, "maps", "mapKw");
    let custom_game_settings_kw = take_export(&mut other, "other", "customGameSettingsKw");
    let rule_kw = take_export(&mut other, "other", "ruleKw");
    let event_kw = take_export(&mut other, "other", "eventKw");
    let event_team_kw = take_export(&mut other, "other", "eventTeamKw");
    let event_slot_kw = take_export(&mut other, "other", "eventSlotKw");
    let mut event_player_kw = take_export(&mut other, "other", "eventPlayerKw");
    let value_func_kw = take_export(&mut values, "values", "valueFuncKw");
    let opy_annotations = take_export(&mut opy_annotations, "opyAnnotations", "opyAnnotations");
    let spaces = take_export(&mut opy_blizzard_global, "opyBlizzardGlobal", "spaces");
    let blizz_global_default_width = take_export(&mut opy_blizzard_global, "opyBlizzardGlobal", "blizzGlobalDefaultWidth").as_f64().expect("blizzGlobalDefaultWidth is not a number");
    let blizz_global_widths = take_export(&mut opy_blizzard_global, "opyBlizzardGlobal", "blizzGlobalWidths");
    let opy_constants = take_export(&mut opy_constants, "opyConstants", "opyConstants");
    let documentation_kw = take_export(&mut opy_documentation, "opyDocumentation", "documentationKw");
    let opy_funcs = take_export(&mut opy_functions, "opyFunctions", "opyFuncs");
    let opy_internal_funcs = take_export(&mut opy_internal_functions, "opyInternalFunctions", "opyInternalFuncs");
    let opy_keywords = take_export(&mut opy_keywords, "opyKeywords", "opyKeywords");
    let mut opy_macros = take_export(&mut opy_macros_module, "opyMacros", "opyMacros");
    let opy_member_funcs = take_export(&mut opy_member_functions, "opyMemberFunctions", "opyMemberFuncs");
    let opy_modules = take_export(&mut opy_modules, "opyModules", "opyModules");
    let mut preprocessing_directives = take_export(&mut opy_preprocessing, "opyPreprocessing", "preprocessingDirectives");
    let opy_string_entities = take_export(&mut opy_string_entities, "opyStringEntities", "opyStringEntities");
    let opy_textures = take_export(&mut opy_textures, "opyTextures", "opyTextures");

    //Module-level code of globalVars.ts (runs before the post-load tasks)
    let built_in_js_functions = build_built_in_js_functions(&map_kw, &hero_kw, &gamemode_kw, &constant_values);
    let built_in_js_functions_nb_lines = built_in_js_functions.split('\n').count();

    let default_var_names_set: HashSet<String> = DEFAULT_VAR_NAMES.iter().map(|s| s.to_string()).collect();
    let default_subroutine_names: Vec<String> = (0..128).map(|i| format!("Sub{}", i)).collect();
    let default_subroutine_names_set: HashSet<String> = default_subroutine_names.iter().cloned().collect();

    let mut reserved_names: Vec<String> = opy_keywords.keys();
    reserved_names.push("AsyncBehavior".to_string());
    let mut reserved_subroutine_names: Vec<String> = opy_keywords.keys();

    let mut fullwidth_mappings: OrderedMap<String> = OrderedMap::new();
    for (k, v) in [(" ", "\u{2001}"),("¥", "￥"), ("₩", "￦"), ("¢", "￠"), ("£", "￡"), ("¯", "￣"), ("¬", "￢"), ("¦", "￤")] {
        fullwidth_mappings.insert(k, v.to_string());
    }
    for c in "!\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`abcdefghijklmnopqrstuvwxyz{|}~".chars() {
        fullwidth_mappings.insert(c.to_string(), char::from_u32(c as u32 + 0xfee0).unwrap().to_string());
    }

    let mut workshop_setting_whitespace: Vec<String> = Vec::new();
    for chr in WORKSHOP_SETTING_WHITESPACE_CHARS {
        let c = char::from_u32(chr).unwrap();
        workshop_setting_whitespace.push(c.to_string());
        workshop_setting_whitespace.push(format!("\u{1e}{}", c));
        workshop_setting_whitespace.push(format!("\u{1f}{}", c));
    }
    //JS default sort (UTF-16 code unit order, identical to byte order for these characters)
    workshop_setting_whitespace.sort();

    // ---- Post-load task, priority 20 (globalVars.ts) ----
    {
        let mut hero_literal = Json::new_object();
        for key in hero_kw.keys() {
            hero_literal.set(camel_case_to_upper_case(&key), hero_kw[key.as_str()].clone());
        }
        constant_values.set("HeroLiteral", hero_literal);
        let mut map_literal = Json::new_object();
        for key in map_kw.keys() {
            map_literal.set(camel_case_to_upper_case(&key), map_kw[key.as_str()].clone());
        }
        constant_values.set("MapLiteral", map_literal);
        let mut gamemode_literal = Json::new_object();
        for key in gamemode_kw.keys() {
            gamemode_literal.set(camel_case_to_upper_case(&key), gamemode_kw[key.as_str()].clone());
        }
        constant_values.set("GamemodeLiteral", gamemode_literal);

        let mut chase_reeval = Json::new_object();
        chase_reeval.assign(&constant_values["ChaseRateReeval"]);
        chase_reeval.assign(&constant_values["ChaseTimeReeval"]);
        constant_values.set("__ChaseReeval__", chase_reeval);

        for key in constant_values.keys() {
            let description = if let Some(stripped) = key.strip_suffix("Literal") {
                format!("The built-in `{}` enum.", stripped)
            } else {
                format!("The built-in `{}` enum.", key)
            };
            let mut desc = Json::new_object();
            desc.set("en-US", Json::String(description));
            constant_values.get_mut(&key).unwrap().set("description", desc);
        }
    }

    // ---- Post-load task, priority 21 (globalVars.ts) ----
    event_player_kw.assign(&event_slot_kw);
    event_player_kw.assign(&hero_kw);

    let not_constant_functions: Vec<String> = value_func_kw.as_object().unwrap().iter().filter(|(_, v)| !v.get_truthy("isConstant")).map(|(k, _)| k.clone()).collect();
    let literal_functions: Vec<String> = value_func_kw.as_object().unwrap().iter().filter(|(_, v)| v.get_truthy("isLiteral")).map(|(k, _)| k.clone()).collect();

    let mut constant_kw = Json::new_object();
    for constant in constant_values.keys() {
        for value in constant_values[constant.as_str()].keys() {
            constant_kw.set(format!("{}.{}", constant, value), constant_values[constant.as_str()][value.as_str()].clone());
        }
    }

    let mut value_kw = Json::new_object();
    value_kw.assign(&value_func_kw);
    value_kw.assign(&constant_kw);

    let mut ws_func_kw = Json::new_object();
    ws_func_kw.assign(&action_kw);
    ws_func_kw.assign(&value_func_kw);

    //Set whether a macro argument is duplicated (if so, it will be checked to not contain random values).
    //Done before building funcKw, as in JS funcKw shares the macro objects with opyMacros.
    for macro_name in opy_macros.keys() {
        let macro_obj = opy_macros.get_mut(&macro_name).unwrap();
        let macro_text = macro_obj.get_str("macro").unwrap_or("").to_string();
        if let Some(Json::Array(args)) = macro_obj.get_mut("args") {
            for arg in args.iter_mut() {
                let arg_name = arg.get_str("name").unwrap_or_else(|| panic!("Macro '{}' has an argument without name", macro_name)).to_string();
                //macro.macro.match(new RegExp("\\$" + arg.name, "g")).length
                if macro_text.matches(&format!("${}", arg_name)).count() > 1 {
                    arg.set("isDuplicatedInMacro", Json::Bool(true));
                }
            }
        }
    }

    let mut func_kw_json = Json::new_object();
    func_kw_json.assign(&ws_func_kw);
    func_kw_json.assign(&opy_funcs);
    func_kw_json.assign(&opy_internal_funcs);
    func_kw_json.assign(&opy_macros);

    let mut func_kw: HashMap<String, FuncDef> = HashMap::default();
    for (func, def) in func_kw_json.as_object().unwrap().iter() {
        match def.get("args") {
            Some(Json::Null) => reserved_names.push(func.clone()),
            Some(Json::Array(a)) if a.is_empty() => reserved_subroutine_names.push(func.clone()),
            Some(Json::Array(_)) => {}
            //JS: funcArgs.length on undefined throws a TypeError
            _ => panic!("Function '{}' has no 'args' field", func),
        }
        func_kw.insert(func.clone(), FuncDef::from_json(func, def));
    }

    // ---- Post-load task, priority 23 (globalVars.ts) ----
    compute_custom_game_settings_schema(&mut custom_game_settings_schema, &custom_game_settings_kw, &gamemode_kw, &hero_kw);

    // ---- Post-load task, priority 24 (data/opy/preprocessing.ts) ----
    {
        let extensions = custom_game_settings_schema["extensions"]["values"].clone();
        let list = extensions
            .keys()
            .iter()
            .map(|x| {
                let points = extensions[x.as_str()]["points"].as_f64().unwrap_or_else(|| panic!("Extension '{}' has no points", x));
                format!("- `{}` ({} point{})", x, crate::js::num_to_str(points), if points > 1.0 { "s" } else { "" })
            })
            .collect::<Vec<_>>()
            .join("\n");
        let mut description = Json::new_object();
        description.set("en-US", Json::String(format!("\nActivates a workshop extension. The following extensions are available:\n\n{}\n\n__extensionDescription__\n            ", list)));
        let mut directive = Json::new_object();
        directive.set("description", description);
        directive.set("snippet", Json::String(format!("extension ${{1|{}|}}", extensions.keys().join(","))));
        preprocessing_directives.set("extension", directive);
    }

    // ---- Post-load task, priority 26 (globalVars.ts, postInitialLoad) ----
    let mut type_tree = base_type_tree();
    type_tree.extend(constant_values.keys().into_iter().map(TypeTree::Leaf));
    let mut type_matrix: OrderedMap<Vec<String>> = OrderedMap::new();
    for elem in type_tree.iter() {
        fill_type_matrix(elem, &mut type_matrix);
    }
    type_matrix.get_mut("Vector").unwrap().extend(["Direction", "Position", "Velocity"].iter().map(|s| s.to_string()));
    let type_matrix_sets: HashMap<String, HashSet<String>> = type_matrix.iter().map(|(k, v)| (k.clone(), v.iter().cloned().collect())).collect();
    reserved_names.extend(type_matrix.key_vec());

    Globals {
        action_kw,
        constant_values,
        custom_game_settings_schema,
        gamemode_kw,
        hero_kw,
        string_kw,
        map_kw,
        custom_game_settings_kw,
        rule_kw,
        event_kw,
        event_team_kw,
        event_slot_kw,
        event_player_kw,
        value_func_kw,
        opy_annotations,
        spaces,
        blizz_global_default_width,
        blizz_global_widths,
        opy_constants,
        documentation_kw,
        opy_funcs,
        opy_internal_funcs,
        opy_keywords,
        opy_macros,
        opy_member_funcs,
        opy_modules,
        preprocessing_directives,
        opy_string_entities,
        opy_textures,
        default_var_names_set,
        default_subroutine_names,
        default_subroutine_names_set,
        reserved_names,
        reserved_subroutine_names,
        fullwidth_mappings,
        workshop_setting_whitespace,
        type_matrix,
        type_matrix_sets,
        not_constant_functions,
        literal_functions,
        constant_kw,
        value_kw,
        ws_func_kw,
        func_kw_json,
        func_kw,
        built_in_js_functions,
        built_in_js_functions_nb_lines,
    }
}
