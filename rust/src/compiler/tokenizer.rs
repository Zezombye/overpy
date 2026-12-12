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

//! Port of src/compiler/tokenizer.ts.
//!
//! The tokenizer works on the content as UTF-16 code units (`Vec<u16>`), exactly like the JS code: the cursor,
//! the column numbers of the file stacks and the `remainingChars` of the macro file stack members are all counted
//! in UTF-16 code units. Token texts are converted back to `String` (their bounds are always ASCII characters).

use crate::fxhash::FxHashMap as HashMap;
use std::sync::OnceLock;

use crate::prelude::*;
use crate::utils::logging::debug;
use crate::utils::tokens::disp_tokens;

pub use crate::types::{LogicalLine, Token};

pub struct Macro {
    pub is_function: bool,
    pub args: Vec<String>,
    pub text: String,
    pub replacement: String,
}

impl Macro {
    /// `new Macro(text, replacement, args = [])`
    pub fn new(text: &str, replacement: &str, args: Vec<String>) -> Macro {
        Macro {
            is_function: !args.is_empty(),
            args,
            text: text.to_string(),
            replacement: replacement.to_string(),
        }
    }
}

/// `LogicalLine.toString()`
impl std::fmt::Display for LogicalLine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}{}", " ".repeat(self.indent_level), disp_tokens(&self.tokens, true))
    }
}

//Not the full list of tokens; namely, brackets aren't in this list.
//Sorted by longest first, for greediness.
const OPERATOR_TOKENS: [&str; 24] = ["==", "!=", "<=", ">=", "+=", "-=", "*=", "/=", "%=", "**=", "<", ">", "=", "+", "-", ",", "/", "%", "**", "*", ".", ":", ";", "\\"];

//Operator tokens grouped by their first character code, keeping the longest-first order
fn operator_tokens_by_first_char() -> &'static HashMap<u16, Vec<&'static str>> {
    static MAP: OnceLock<HashMap<u16, Vec<&'static str>>> = OnceLock::new();
    MAP.get_or_init(|| {
        let mut map: HashMap<u16, Vec<&'static str>> = HashMap::default();
        for operator_token in OPERATOR_TOKENS {
            let first_char = operator_token.as_bytes()[0] as u16;
            map.entry(first_char).or_default().push(operator_token);
        }
        map
    })
}

const CHAR_TAB: u16 = 9;
const CHAR_NEWLINE: u16 = 10;
const CHAR_CR: u16 = 13;
const CHAR_SPACE: u16 = 32;
const CHAR_EXCLAMATION: u16 = 33;
const CHAR_DOUBLE_QUOTE: u16 = 34;
const CHAR_HASH: u16 = 35;
const CHAR_SINGLE_QUOTE: u16 = 39;
const CHAR_OPEN_PAREN: u16 = 40;
const CHAR_CLOSE_PAREN: u16 = 41;
const CHAR_STAR: u16 = 42;
const CHAR_SLASH: u16 = 47;
const CHAR_OPEN_BRACKET: u16 = 91;
const CHAR_BACKSLASH: u16 = 92;
const CHAR_CLOSE_BRACKET: u16 = 93;
const CHAR_OPEN_BRACE: u16 = 123;
const CHAR_CLOSE_BRACE: u16 = 125;

/// Same as isVarChar, but on a character code.
fn is_var_char_code(c: u16) -> bool {
    (65..=90).contains(&c) || (97..=122).contains(&c) || (48..=57).contains(&c) || c == 95 || c == 64 || c == 36
}

/// JS `null + n` (null is converted to 0), used for the positions of the file stack members, which are null for internal file stacks.
fn js_null_add(value: Option<i64>, n: i64) -> Option<i64> {
    Some(value.unwrap_or(0) + n)
}

/// `s.trim()` (JS whitespace set).
fn js_trim(s: &str) -> &str {
    s.trim_matches(|c: char| js::is_js_whitespace(c))
}

/// Converts a byte index of `s` (as returned by `get_bracket_positions`) to a UTF-16 index.
pub(crate) fn byte_index_to_utf16(s: &str, byte_index: usize) -> usize {
    s[..byte_index].encode_utf16().count()
}

/// `s.indexOf(sub)`, in UTF-16 code units (-1 if not found).
fn utf16_index_of(s: &str, sub: &str) -> i64 {
    match s.find(sub) {
        Some(b) => s[..b].encode_utf16().count() as i64,
        None => -1,
    }
}

/// `s.search(/\S/)`: UTF-16 index of the first non-whitespace character, or -1.
fn search_non_whitespace(s: &str) -> i64 {
    let mut index: i64 = 0;
    for c in s.chars() {
        if !js::is_js_whitespace(c) {
            return index;
        }
        index += c.len_utf16() as i64;
    }
    -1
}

/// JS `s.substring(start, end)` on UTF-16 code units (negative bounds are clamped to 0, bounds are swapped if start > end).
fn js_substring(s: &str, start: i64, end: i64) -> String {
    let units: Vec<u16> = s.encode_utf16().collect();
    let len = units.len() as i64;
    let mut start = start.clamp(0, len);
    let mut end = end.clamp(0, len);
    if start > end {
        std::mem::swap(&mut start, &mut end);
    }
    String::from_utf16_lossy(&units[start as usize..end as usize])
}

/// The base path for relative paths: the path of the innermost file of the file stack, else the root path.
pub(crate) fn current_base_path(compiler: &OverPyCompiler) -> String {
    let mut base_path = compiler.root_path.borrow().clone();
    let file_stack = compiler.file_stack.borrow();
    for k in (0..file_stack.len()).rev() {
        if let Some(path) = &file_stack[k].path {
            if !path.is_empty() {
                base_path = path.to_string();
                break;
            }
        }
    }
    base_path
}

/// The state of the closures of the TS `tokenize` function.
struct Tokenizer<'a> {
    compiler: &'a OverPyCompiler,
    /// The content, as UTF-16 code units. Modified when macros are resolved.
    content: Vec<u16>,
    /// The cursor. Signed, as the TS code can make it go below 0 (i-- at index 0 when resolving a macro, or a negative moveCursor).
    i: i64,
    result: Vec<LogicalLine>,
    brackets_level: i64,
    current_line: LogicalLine,
    // Track the fileStack position where the first unclosed bracket was opened
    // This allows us to report accurate error locations instead of the current (modified) fileStack
    unclosed_bracket_file_stack: Option<FileStack>,
}

impl<'a> Tokenizer<'a> {
    /// `content[idx]` (None = undefined).
    fn ch(&self, idx: i64) -> Option<u16> {
        if idx < 0 {
            return None;
        }
        self.content.get(idx as usize).copied()
    }

    /// `content.substring(start, end)` for valid bounds.
    fn substring(&self, start: i64, end: i64) -> String {
        String::from_utf16_lossy(&self.content[start as usize..end as usize])
    }

    //The TS code shares a snapshot of the outer file stack members between tokens (they do not change while the innermost
    //file/macro is being tokenized). The Rust file stacks are values, so each token simply gets a copy of the file stack.
    fn get_token_file_stack(&self) -> FileStack {
        self.compiler.file_stack()
    }

    fn add_token(&mut self, text: String) -> OpyResult<()> {
        if text.is_empty() {
            return Err(self.compiler.error("Token is empty, lexer broke", None));
        }

        //debug("Adding token '"+text+"' at "+currentLineNb+":"+currentColNb);

        let length = text.encode_utf16().count() as i64;
        let file_stack = self.get_token_file_stack();
        self.current_line.tokens.push(Token::new(text, file_stack));

        self.move_cursor(length - 1);
        Ok(())
    }

    /// - `length`: length of the macro resolution
    /// - `call_cols`: how many cols the macro CALL takes
    /// - `call_lines`: how many lines the macro CALL takes
    /// - `call_nb_chars`: how many characters the macro call takes
    /// - `name`: used in stack trace, should be macro name or file name
    /// - `starting_col`: the col of the macro start in the file it is declared
    /// - `starting_line`: the line of the macro start in the file it is declared
    fn add_file(&mut self, length: i64, call_nb_chars: i64, call_cols: i64, call_lines: i64, name: String, starting_col: i64, starting_line: Option<i64>) {
        self.compiler.file_stack.borrow_mut().push(FileStackMember {
            name: name.into(),
            path: None,
            start_line: starting_line,
            start_col: Some(starting_col),
            end_line: None,
            end_col: None,
            static_member: false,
            remaining_chars: length,
            call_nb_chars,
            call_cols,
            call_lines,
        });
    }

    fn new_logical_line(&mut self) {
        if !self.current_line.tokens.is_empty() {
            let line = std::mem::take(&mut self.current_line);
            self.result.push(line);
        }

        self.current_line = LogicalLine::default();
    }

    fn move_cursor(&mut self, amount: i64) {
        let compiler = self.compiler;
        let mut j: i64 = 0;
        while j < amount {
            let is_newline = self.ch(self.i + j) == Some(CHAR_NEWLINE);
            let mut file_stack = compiler.file_stack.borrow_mut();
            let len = file_stack.len();
            let mut is_popped = false;
            {
                let current_file = &mut file_stack[len - 1];
                if !current_file.static_member && current_file.remaining_chars > 0 {
                    current_file.remaining_chars -= 1;
                    if current_file.remaining_chars == 0 {
                        is_popped = true;
                    }
                }
            }
            if is_popped {
                let current_file = file_stack.pop().unwrap();
                let next_file = &mut file_stack[len - 2];
                //debug("macro lines = "+macroLines+", macro cols = "+macroCols);
                next_file.start_line = js_null_add(next_file.start_line, current_file.call_lines);
                next_file.start_col = js_null_add(next_file.start_col, current_file.call_lines - 1);
                if !next_file.static_member {
                    next_file.remaining_chars -= current_file.call_nb_chars;
                }
                //The TS code then increments the position of the popped member, which is not referenced anymore.
            } else {
                let current_file = &mut file_stack[len - 1];
                current_file.start_col = js_null_add(current_file.start_col, 1);
                if is_newline {
                    current_file.start_line = js_null_add(current_file.start_line, 1);
                    current_file.start_col = Some(1);
                }
            }
            j += 1;
        }
        self.i += amount;
    }

    fn parse_preprocessing_directive(&mut self, content: &str) -> OpyResult<()> {
        let compiler = self.compiler;
        debug(&format!("Parsing preprocessing directive '{}'", content));
        if content.starts_with("#!define ") || content.starts_with("#!defineMember ") {
            let file_stack = compiler.get_file_stack_copy();
            let macro_ = compiler.parse_macro(&file_stack, content)?;
            compiler.macros.borrow_mut().push(macro_);
            return Ok(());
        }
        if content.starts_with("#!mainFile ") {
            //we must ignore this preprocessor directive
            return Ok(());
        }
        if content.starts_with("#!disableOptimizations") {
            self.add_token("__disableOptimizations__".to_string())?;
            return Ok(());
        }
        if content.starts_with("#!enableOptimizations") {
            self.add_token("__enableOptimizations__".to_string())?;
            return Ok(());
        }
        if let Some(rest) = content.strip_prefix("#!extension ") {
            let added_extension = js_trim(rest).to_string();
            let extensions = &g().custom_game_settings_schema["extensions"]["values"];
            if !extensions.has(&added_extension) {
                return Err(compiler.error(&format!("Unknown extension '{}', valid ones are: {}", added_extension, extensions.keys().join(", ")), None));
            }
            compiler.activated_extensions.borrow_mut().push(added_extension);
            return Ok(());
        }
        if let Some(rest) = content.strip_prefix("#!postCompileHook ") {
            if compiler.post_compile_hook.borrow().is_some() {
                return Err(compiler.error("Post-compile hook is already defined", None));
            }
            let root_path = compiler.root_path.borrow().clone();
            let hook_path = compiler.get_file_paths(js_trim(rest), &root_path)?[0].clone();
            //The TS code reads the script now, and stores a closure that runs it with QuickJS (catching the script errors
            //to add their position with addScriptErrorFileStack). The Rust port stores the path of the script, which is
            //executed by crate::quickjs (JS execution is not supported in the Rust port).
            let _script_text = compiler.get_file_content(&hook_path)?;
            *compiler.post_compile_hook.borrow_mut() = Some(hook_path);
            return Ok(());
        }
        if content.starts_with("#!excludeVariablesInCompilation") {
            compiler.exclude_variables_in_compilation.set(true);
            return Ok(());
        }
        if let Some(rest) = content.strip_prefix("#!translations ") {
            let translations: Vec<String> = rest.split(' ').map(|x| js_trim(&x.replace('-', "_").to_lowercase()).to_string()).collect();
            for translation in translations.iter() {
                if !["de", "en", "es", "es_es", "es_mx", "fr", "it", "ja", "ko", "pl", "pt", "ru", "th", "tr", "zh", "zh_cn", "zh_tw"].contains(&translation.as_str()) {
                    return Err(compiler.error(&format!("Invalid language '{}'", translation), None));
                }
            }
            let includes = |x: &str| translations.iter().any(|t| t == x);
            if includes("es") && (includes("es_es") || includes("es_mx")) {
                return Err(compiler.error("Cannot use 'es' with 'es_es' or 'es_mx'", None));
            }
            if includes("zh") && (includes("zh_cn") || includes("zh_tw")) {
                return Err(compiler.error("Cannot use 'zh' with 'zh_cn' or 'zh_tw'", None));
            }

            *compiler.translation_languages.borrow_mut() = translations;
            return Ok(());
        }
        if let Some(rest) = content.strip_prefix("#!translateWithPlayerVar") {
            compiler.use_player_var_for_translations.set(true);
            let args: Vec<&str> = js_trim(rest).split(' ').collect();
            if args.contains(&"noDetectionRule") {
                compiler.generate_rule_for_translations_player_var.set(false);
            }
            if args.contains(&"noTlErr") {
                compiler.use_tl_err.set(false);
            }
            return Ok(());
        }
        if content.starts_with("#!disableInspector") {
            compiler.disable_inspector.set(true);
            return Ok(());
        }
        if content.starts_with("#!writeToOutputFile") {
            compiler.write_to_output_file.set(true);
            return Ok(());
        }
        if content.starts_with("#!disableTranslationSourceLines") {
            compiler.disable_translation_source_lines.set(true);
            return Ok(());
        }
        if content.starts_with("#!keepUnusedTranslations") {
            compiler.keep_unused_translations.set(true);
            return Ok(());
        }
        if let Some(rest) = content.strip_prefix("#!globalvarInitRuleName ") {
            let rule_name = js_trim(rest);
            let unescaped = compiler.unescape_string(rule_name, true)?;
            *compiler.globalvar_init_rule_name.borrow_mut() = unescaped;
            return Ok(());
        }
        if let Some(rest) = content.strip_prefix("#!playervarInitRuleName ") {
            let rule_name = js_trim(rest);
            let unescaped = compiler.unescape_string(rule_name, true)?;
            *compiler.playervar_init_rule_name.borrow_mut() = unescaped;
            return Ok(());
        }
        if content.starts_with("#!optimizeForSizeAggressive") {
            compiler.optimize_for_size_aggressive.set(true);
            return Ok(());
        }
        if content.starts_with("#!optimizeForSize") {
            let file_stack = compiler.get_file_stack_copy();
            self.current_line.tokens.push(Token::new("__enableOptimizeForSize__", file_stack));
            return Ok(());
        }
        if content.starts_with("#!disableOptimizeForSize") {
            let file_stack = compiler.get_file_stack_copy();
            self.current_line.tokens.push(Token::new("__disableOptimizeForSize__", file_stack));
            return Ok(());
        }
        if content.starts_with("#!optimizeStrict") {
            let file_stack = compiler.get_file_stack_copy();
            self.current_line.tokens.push(Token::new("__enableOptimizeStrict__", file_stack));
            return Ok(());
        }
        if content.starts_with("#!disableOptimizeStrict") {
            let file_stack = compiler.get_file_stack_copy();
            self.current_line.tokens.push(Token::new("__disableOptimizeStrict__", file_stack));
            return Ok(());
        }
        if content.starts_with("#!setupTx") || content.starts_with("#!setupTags") {
            compiler.enable_tags_setup.set(true);
            return Ok(());
        }

        if content.starts_with("#!replace0ByCapturePercentage") {
            if !compiler.replacement_for_0.borrow().is_empty() {
                return Err(compiler.error("A replacement for 0 has already been defined", None));
            }
            *compiler.replacement_for_0.borrow_mut() = "getCapturePercentage".to_string();
            return Ok(());
        }
        if content.starts_with("#!replace0ByIsMatchComplete") {
            if !compiler.replacement_for_0.borrow().is_empty() {
                return Err(compiler.error("A replacement for 0 has already been defined", None));
            }
            *compiler.replacement_for_0.borrow_mut() = "isMatchComplete".to_string();
            return Ok(());
        }
        if content.starts_with("#!replace0ByPayloadProgressPercentage") {
            if !compiler.replacement_for_0.borrow().is_empty() {
                return Err(compiler.error("A replacement for 0 has already been defined", None));
            }
            *compiler.replacement_for_0.borrow_mut() = "getPayloadProgressPercentage".to_string();

            /* Could also use:
            - isAssemblingHeroes()
            - isInSetup()
            - isWaitingForPlayers()
            - isGameInProgress()
            but they are not really reliable compared to the other functions as players may decide to start the game or change gamemode.
            */
            return Ok(());
        }
        if content.starts_with("#!replace1ByMatchRound") {
            if !compiler.replacement_for_1.borrow().is_empty() {
                return Err(compiler.error("A replacement for 1 has already been defined", None));
            }
            *compiler.replacement_for_1.borrow_mut() = "getMatchRound".to_string();
            return Ok(());
        }
        if content.starts_with("#!replaceTeam1ByControlScoringTeam") {
            if !compiler.replacement_for_team_1.borrow().is_empty() {
                return Err(compiler.error("A replacement for Team.1 has already been defined", None));
            }
            *compiler.replacement_for_team_1.borrow_mut() = "getControlScoringTeam".to_string();
            return Ok(());
        }
        if content.starts_with("#!replaceEmptyStringByEmptyArray") {
            if !compiler.replacement_for_empty_string.borrow().is_empty() {
                return Err(compiler.error("A replacement for empty string has already been defined", None));
            }
            *compiler.replacement_for_empty_string.borrow_mut() = "emptyArray".to_string();
            return Ok(());
        }
        if content.starts_with("#!replaceEmptyStringByVariable") {
            if !compiler.replacement_for_empty_string.borrow().is_empty() {
                return Err(compiler.error("A replacement for empty string has already been defined", None));
            }
            *compiler.replacement_for_empty_string.borrow_mut() = "variable".to_string();
            return Ok(());
        }
        if content.starts_with("#!suppressWarnings ") {
            let first_space_index = content.find(' ').unwrap();
            let warning_types: Vec<String> = js_trim(&content[first_space_index..]).split(' ').map(|x| js_trim(x).to_string()).collect();
            compiler.globally_suppressed_warning_types.borrow_mut().extend(warning_types);
            return Ok(());
        }
        if let Some(rest) = content.strip_prefix("#!rulePrefix ") {
            let prefix = js_trim(rest).to_string();
            let tokens = vec![
                Token::new("__rulePrefix__", compiler.get_file_stack_copy()),
                Token::new("(", compiler.get_file_stack_copy()),
                Token::new(prefix, compiler.get_file_stack_copy()),
                Token::new(")", compiler.get_file_stack_copy()),
            ];
            self.current_line.tokens.extend(tokens);
            return Ok(());
        }
        if let Some(rest) = content.strip_prefix("#!rulePrefixTemplate") {
            if !compiler.rule_prefix_template.borrow().is_empty() {
                return Err(compiler.error("A rule prefix template has already been defined", None));
            }
            let trimmed = js_trim(rest);
            let template = if trimmed.is_empty() { r#"f"[{$pathTitle.replace('_', ' ')}] {$rule}" if $rule and not $isDelimiter else $rule"#.to_string() } else { trimmed.to_string() };
            *compiler.rule_prefix_template.borrow_mut() = template.clone();
            let mut rule_prefix_template_filestack = compiler.get_file_stack_copy();
            let last = rule_prefix_template_filestack.len() - 1;
            rule_prefix_template_filestack[last].start_col = Some(utf16_index_of(content, &template) + 1);
            *compiler.rule_prefix_template_filestack.borrow_mut() = rule_prefix_template_filestack;
            return Ok(());
        }
        if content.starts_with("#!useVariableForCompressionAlphabet") {
            compiler.use_variable_for_compression_alphabet.set(true);
            return Ok(());
        }
        if content.starts_with("#!debugElementCount") {
            compiler.debug_element_count.set(true);
            return Ok(());
        }
        if content.starts_with("#!allowMacroRedeclaration") {
            compiler.allow_macro_redeclaration.set(true);
            return Ok(());
        }
        Err(compiler.error(&format!("Unknown preprocessor directive '{}'", content), None))
    }

    /// Body of the main loop of the TS `tokenize` (a `return` is a `continue`; the loop then calls `moveCursor(1)`).
    fn step(&mut self) -> OpyResult<()> {
        let compiler = self.compiler;
        let len = self.content.len() as i64;
        //Dispatch on the character code rather than on 1-char strings
        let c = self.content[self.i as usize];
        if is_var_char_code(c) {
            //Fast path: most characters are part of a word, and none of the special characters checked below are word characters.
            //Increases j as long as there are characters that can compose a word
            let mut j = self.i + 1;
            while j < len && is_var_char_code(self.content[j as usize]) {
                j += 1;
            }

            let mut word = self.substring(self.i, j);

            //Test each macro
            //Macro names are unique, so no other macro can match.
            let macro_index = compiler.macros.borrow().iter().position(|m| m.name == word);
            if let Some(k) = macro_index {
                let macro_ = compiler.macros.borrow()[k].clone();
                let i = self.i as usize;
                let text: Vec<u16>;
                let replacement: String;

                if macro_.is_function {
                    //debug("Resolving function macro "+this.macros[k].name);
                    let rest = String::from_utf16_lossy(&self.content[i..]);
                    let bracket_pos: Vec<usize> = compiler.get_bracket_positions(&rest, true, true)?.iter().map(|&b| byte_index_to_utf16(&rest, b)).collect();
                    let macro_args: Vec<String>;
                    if bracket_pos.len() >= 2 {
                        text = self.content[i..i + bracket_pos[1] + 1].to_vec();
                        let args_str = String::from_utf16_lossy(&self.content[i + bracket_pos[0] + 1..i + bracket_pos[1]]);
                        macro_args = compiler.get_args(&args_str)?;
                    } else {
                        //JS: bracketPos[1] is undefined, so the substring bounds are NaN (treated as 0)
                        text = self.content[..i].to_vec();
                        macro_args = compiler.get_args("")?;
                    }
                    let macro_args_refs: Vec<&str> = macro_args.iter().map(|x| x.as_str()).collect();
                    replacement = compiler.resolve_macro(&macro_, &macro_args_refs, self.current_line.indent_level)?;
                } else {
                    //debug("Resolving normal macro "+this.macros[k].name);
                    text = macro_.name.encode_utf16().collect();
                    //replacement = this.macros[k].replacement;
                    replacement = compiler.resolve_macro(&macro_, &[], self.current_line.indent_level)?;
                }

                let replacement_utf16: Vec<u16> = replacement.encode_utf16().collect();
                let replacement_length = replacement_utf16.len() as i64;
                let text_length = text.len();
                //content = content.substring(0, i) + replacement + content.substring(i + text.length);
                let splice_end = (i + text_length).min(self.content.len());
                self.content.splice(i..splice_end, replacement_utf16);

                let (macro_cols, macro_lines) = match text.iter().rposition(|&x| x == CHAR_NEWLINE) {
                    Some(last_newline_index) => (text_length as i64 - last_newline_index as i64, text.iter().filter(|&&x| x == CHAR_NEWLINE).count() as i64),
                    None => (text_length as i64, 0),
                };

                //JS: if (replacement === undefined) this.error("Replacement is undefined"); resolveMacro always returns a string.

                let starting_line = macro_.file_stack.last().expect("macro without file stack").start_line;
                self.add_file(replacement_length, text_length as i64, macro_cols, macro_lines, macro_.name.clone(), macro_.starting_col, starting_line);

                //debug("Text: "+text);
                //debug("Replacement: "+replacement);

                self.i -= 1;
                {
                    let mut file_stack = compiler.file_stack.borrow_mut();
                    let current_file = file_stack.last_mut().unwrap();
                    if !current_file.static_member {
                        current_file.remaining_chars += 1;
                    }
                }
                //The replacement will be rescanned from the start on the next iteration of the main loop.
                return Ok(());
            }

            //Handle the special case of min= and max= operators
            if (word == "min" || word == "max") && self.ch(self.i + 3) == Some(b'=' as u16) {
                j += 1;
                word = self.substring(self.i, j);
            }
            self.add_token(word)?;
            return Ok(());
        }
        if c == CHAR_NEWLINE {
            //Only end the logical line if the newline is not within brackets.
            if self.brackets_level == 0 {
                self.new_logical_line();
            }
            return Ok(());
        }

        if c == CHAR_TAB {
            if self.current_line.tokens.is_empty() {
                self.current_line.indent_level += 4;
            }
            return Ok(());
        }
        if c == CHAR_SPACE {
            //increase indentation if no token yet; else, do nothing
            if self.current_line.tokens.is_empty() {
                self.current_line.indent_level += 1;
            }
            return Ok(());
        }
        if c == CHAR_CR {
            return Ok(());
        }
        if c == CHAR_BACKSLASH {
            let mut j = self.i + 1;
            while j < len {
                let cj = self.content[j as usize];
                if cj == CHAR_NEWLINE {
                    break;
                } else if cj != CHAR_SPACE && cj != CHAR_CR {
                    return Err(compiler.error("A backslash can only be put at the end of a line", None));
                }
                j += 1;
            }
            self.move_cursor(j - self.i - 1 + 1);
            return Ok(());
        }
        if c == CHAR_OPEN_PAREN || c == CHAR_OPEN_BRACKET || c == CHAR_OPEN_BRACE {
            self.brackets_level += 1;
            // Record the fileStack position when opening a bracket at level 0
            // This is used to report accurate error locations for unclosed brackets
            if self.brackets_level == 1 {
                self.unclosed_bracket_file_stack = Some(compiler.get_file_stack_copy());
            }
            self.add_token(String::from_utf16_lossy(&[c]))?;
            return Ok(());
        }
        if c == CHAR_CLOSE_PAREN || c == CHAR_CLOSE_BRACKET || c == CHAR_CLOSE_BRACE {
            self.brackets_level -= 1;
            if self.brackets_level < 0 {
                return Err(compiler.error("Brackets level below 0 (extraneous closing bracket)", None));
            }
            self.add_token(String::from_utf16_lossy(&[c]))?;
            return Ok(());
        }
        if c == CHAR_HASH && self.ch(self.i + 1) == Some(CHAR_EXCLAMATION) {
            let mut j = self.i;
            let mut is_backslashed = false;
            let mut preprocessing_directive_content: Vec<u16> = Vec::new();
            while j < len {
                let cj = self.content[j as usize];
                if cj == CHAR_BACKSLASH {
                    is_backslashed = true;
                    if j < len - 1 && ![CHAR_SPACE, CHAR_CR, CHAR_NEWLINE].contains(&self.content[(j + 1) as usize]) {
                        preprocessing_directive_content.push(cj);
                    }
                } else if !is_backslashed && cj == CHAR_NEWLINE {
                    break;
                } else if cj != CHAR_SPACE && cj != CHAR_CR {
                    is_backslashed = false;
                    preprocessing_directive_content.push(cj);
                } else {
                    preprocessing_directive_content.push(cj);
                }
                j += 1;
            }
            let preprocessing_directive_content = String::from_utf16_lossy(&preprocessing_directive_content);

            if preprocessing_directive_content.starts_with("#!include ") {
                let space = preprocessing_directive_content.find(' ').unwrap();
                let base_path = current_base_path(compiler);
                let paths = compiler.get_file_paths(&preprocessing_directive_content[space..], &base_path)?;

                for path in paths {
                    let imported_file_content = compiler.get_file_content(&path)?;
                    let filename = compiler.get_filename_from_path(&path);
                    //remainingChars: 99999999999, does not matter
                    let member = FileStackMember::script(filename, Some(path.clone().into()), Some(1), Some(1));
                    compiler.file_stack.borrow_mut().push(member);
                    let push_line = LogicalLine {
                        indent_level: 0,
                        tokens: vec![Token::new("__pushRulePrefixStack__", compiler.get_file_stack_copy())],
                    };
                    let pop_line = LogicalLine {
                        indent_level: 0,
                        tokens: vec![Token::new("__popRulePrefixStack__", compiler.get_file_stack_copy())],
                    };
                    self.result.push(push_line);
                    //Not using push(...lines) as it would overflow the stack for big files
                    let lines = compiler.tokenize(&imported_file_content)?;
                    self.result.extend(lines);
                    self.result.push(pop_line);
                    compiler.file_stack.borrow_mut().pop();
                    self.move_cursor(j - self.i - 1);
                }
            } else {
                self.parse_preprocessing_directive(&preprocessing_directive_content)?;
                self.move_cursor(j - self.i - 1);
            }
            return Ok(());
        }
        if c == CHAR_HASH {
            //Get to the end of the comment. Note: backslashes don't work to continue a line comment.
            let mut j = self.i + 1;
            while j < len && self.content[j as usize] != CHAR_NEWLINE {
                j += 1;
            }

            //To facilitate parsing, do not add the comment if it is in parentheses, as it won't be used for action comments.
            if self.brackets_level != 0 {
                self.move_cursor(j - self.i - 1);
            } else {
                let comment = self.substring(self.i, j);
                self.add_token(comment)?;
            }
        } else if c == CHAR_SLASH && self.ch(self.i + 1) == Some(CHAR_STAR) {
            //Get to the end of the multiline comment
            let mut j = self.i + 2;
            let mut found_end_of_comment = false;
            while j < len {
                if self.content[j as usize] == CHAR_STAR && self.ch(j + 1) == Some(CHAR_SLASH) {
                    found_end_of_comment = true;
                    break;
                }
                j += 1;
            }

            if !found_end_of_comment {
                return Err(compiler.error("Multiline comment isn't terminated (found end of file while searching for end of comment)", None));
            }
            j += 2;
            self.move_cursor(j - self.i - 1);
        } else if c == CHAR_STAR && self.ch(self.i + 1) == Some(CHAR_SLASH) {
            //All ends should be found when a multiline comment start is found.
            return Err(compiler.error("Found end of multiline comment, but no matching beginning", None));
        } else if c == CHAR_DOUBLE_QUOTE || c == CHAR_SINGLE_QUOTE {
            let str_delimiter = c;
            let mut found_end_of_string = false;
            let mut is_backslashed = false;

            //Get to the end of the string
            let mut j = self.i + 1;
            while j < len {
                let cj = self.content[j as usize];
                if !is_backslashed && cj == str_delimiter {
                    found_end_of_string = true;
                    break;
                }
                if cj == CHAR_BACKSLASH && !is_backslashed {
                    is_backslashed = true;
                } else {
                    is_backslashed = false;
                }
                j += 1;
            }

            if !found_end_of_string {
                return Err(compiler.error("String isn't terminated (found end of file while searching for end of string)", None));
            }

            j += 1; //account for closing delimiter
            let string = self.substring(self.i, j);
            self.add_token(string)?;
        } else {
            //Not a word character (handled by the fast path at the top of the loop), so it must be an operator token
            let mut has_token_been_found = false;
            //Test each remaining token starting with this character (longest first)
            if let Some(candidate_tokens) = operator_tokens_by_first_char().get(&c) {
                for candidate_token in candidate_tokens.iter() {
                    let candidate_bytes = candidate_token.as_bytes();
                    let start = self.i as usize;
                    let matches = start + candidate_bytes.len() <= self.content.len() && candidate_bytes.iter().enumerate().all(|(k, &b)| self.content[start + k] == b as u16);
                    if matches {
                        self.add_token(candidate_token.to_string())?;
                        has_token_been_found = true;
                        break;
                    }
                }
            }

            if !has_token_been_found {
                return Err(compiler.error(&format!("Unknown token '{}'", String::from_utf16_lossy(&[c])), None));
            }
        }
        Ok(())
    }
}

impl OverPyCompiler {
    /// Returns an array of logical lines, with their indentation level.
    /// Logical lines are separated by a '\n', if it is not backslashed, and not within brackets.
    pub fn tokenize(&self, content: &str) -> OpyResult<Vec<LogicalLine>> {
        let mut content_utf16: Vec<u16> = content.encode_utf16().collect();
        if !content.ends_with('\n') {
            content_utf16.push(CHAR_NEWLINE);
        }

        let mut tokenizer = Tokenizer {
            compiler: self,
            content: content_utf16,
            i: 0,
            result: Vec::new(),
            brackets_level: 0,
            current_line: LogicalLine::default(),
            unclosed_bracket_file_stack: None,
        };

        tokenizer.new_logical_line();

        tokenizer.i = 0;
        while tokenizer.i < tokenizer.content.len() as i64 {
            tokenizer.step()?;
            tokenizer.move_cursor(1);
        }

        if tokenizer.brackets_level > 0 {
            // Use the recorded fileStack to report accurate line numbers
            // The current fileStack has been modified by moveCursor() during tokenization
            return Err(self.error("Found end of file, but a bracket isn't closed", tokenizer.unclosed_bracket_file_stack.as_ref()));
        }

        if DEBUG_MODE {
            println!("{}", tokenizer.result.iter().map(|x| x.to_string()).collect::<Vec<_>>().join("\n"));
        }

        Ok(tokenizer.result)
    }

    //addScriptErrorFileStack(errorObject, scriptPath, lineOffset): QuickJS-specific (parses the JS error stack), not ported.

    /// `resolveMacro(macro, args = [], indentLevel)`
    pub fn resolve_macro(&self, macro_: &MacroData, args: &[&str], indent_level: usize) -> OpyResult<String> {
        let mut result: String;

        if macro_.is_function {
            //debug("Args: "+args);
            if args.len() != macro_.args.len() {
                return Err(self.error(&format!("Wrong number of arguments for macro {}", macro_.name), None));
            }

            if macro_.is_script {
                let mut script_content = self.get_file_content(&macro_.script_path)?;
                let mut vars = String::new();
                for i in 0..args.len() {
                    vars += &format!("var {}={};", macro_.args[i], args[i]);
                }
                script_content = format!("{}\n{}", vars, script_content);
                script_content = format!("{}{}", g().built_in_js_functions, script_content);
                //The TS code catches the script errors to add their position (addScriptErrorFileStack, QuickJS-specific) then rethrows them with this.error(e).
                result = crate::quickjs::execute_quick_js_script(&script_content, Some(&macro_.script_path), crate::quickjs::ScriptExecutionKind::Macro, g().built_in_js_functions_nb_lines)?;
            } else {
                result = macro_.replacement.clone();
                //debug("result 1 = "+result);

                //Replace macro argument names with their values
                for i in 0..macro_.args.len() {
                    result = Regex::new(&format!("\\b{}\\b", macro_.args[i]), "g").replace(&result, args[i]);
                }

                //debug("result 2 = "+result);
                result = result.replace("\\\n", "\n");
                //debug("result 3 = "+result);
            }
        } else {
            result = macro_.replacement.clone();
        }
        let tabs = format!("\n{}", " ".repeat(indent_level));
        result = result.replace('\n', &tabs);
        Ok(result)
    }

    /// `parseMacro({fileStack, content})`
    pub fn parse_macro(&self, file_stack: &FileStack, content: &str) -> OpyResult<MacroData> {
        //JS: content.indexOf(" ") + 1 (0 if there is no space)
        let content_space_index: Option<usize> = content.find(' ');
        let trimmed_macro_content: &str = match content_space_index {
            Some(index) => &content[index + 1..],
            None => content,
        };
        //Byte indices (the brackets are ASCII characters)
        let bracket_pos = self.get_bracket_positions(trimmed_macro_content, false, true)?;
        let trimmed_space_index: Option<usize> = trimmed_macro_content.find(' ');
        let is_function_macro = !bracket_pos.is_empty() && trimmed_space_index.map(|x| x as i64).unwrap_or(-1) >= bracket_pos[0] as i64;

        let base_path = current_base_path(self);

        let macro_text: String = if is_function_macro {
            js_trim(&trimmed_macro_content[..bracket_pos[1] + 1]).to_string()
        } else {
            match trimmed_space_index {
                Some(index) => js_trim(&trimmed_macro_content[..index]).to_string(),
                //JS: substring(0, -1) is empty
                None => String::new(),
            }
        };

        //The starting col is in UTF-16 code units.
        let content_space_index_utf16: i64 = match content_space_index {
            Some(index) => byte_index_to_utf16(content, index) as i64,
            None => -1,
        };
        let starting_col = content_space_index_utf16
            + 1
            + if is_function_macro {
                byte_index_to_utf16(trimmed_macro_content, bracket_pos[1]) as i64 + 1 + search_non_whitespace(&trimmed_macro_content[bracket_pos[1] + 1..]) + 1
            } else {
                match trimmed_space_index {
                    Some(index) => byte_index_to_utf16(trimmed_macro_content, index) as i64 + search_non_whitespace(&trimmed_macro_content[index..]) + 1,
                    //JS: indexOf is -1, and substring(-1) is the whole string
                    None => -1 + search_non_whitespace(trimmed_macro_content) + 1,
                }
            };

        let name = if is_function_macro { js_trim(&trimmed_macro_content[..bracket_pos[0]]).to_string() } else { macro_text.clone() };
        let replacement = if is_function_macro {
            js_trim(&trimmed_macro_content[bracket_pos[1] + 1..]).to_string()
        } else {
            match trimmed_space_index {
                Some(index) => js_trim(&trimmed_macro_content[index..]).to_string(),
                None => js_trim(trimmed_macro_content).to_string(),
            }
        };

        let mut macro_ = MacroData {
            is_function: is_function_macro,
            file_stack: file_stack.clone(),
            content: trimmed_macro_content.to_string(),
            is_member: content.starts_with("#!defineMember "),
            starting_col,
            text: macro_text,
            name,
            replacement,
            args: Vec::new(),
            is_script: false,
            script_path: String::new(),
        };

        let existing_macro_index = self.macros.borrow().iter().position(|m| m.name == macro_.name);
        if let Some(index) = existing_macro_index {
            if self.allow_macro_redeclaration.get() {
                self.macros.borrow_mut().remove(index);
            } else {
                return Err(self.error(&format!("Macro '{}' is already defined", macro_.name), None));
            }
        }

        //Not sure how to handle the general case of multiple macros referencing each other
        if macro_.text == macro_.replacement {
            return Err(self.error(&format!("Macro '{}' references itself", macro_.name), None));
        }

        if !macro_.is_function {
            //Not a function macro
            if g().reserved_names.contains(&macro_.name) {
                self.warn("w_redefining_keyword", &format!("The macro name '{}' is a keyword", macro_.name), None);
            }
        } else {
            macro_.is_function = true;
            //Function macro
            macro_.args = self.get_args(&macro_.content[bracket_pos[0] + 1..bracket_pos[1]])?;

            //Test for script macro
            if macro_.replacement.starts_with("__script__(") {
                macro_.is_script = true;
                let replacement_length = macro_.replacement.encode_utf16().count() as i64;
                let script_path_str = js_substring(&macro_.replacement, "__script__(".len() as i64, replacement_length - 1);
                macro_.script_path = self.get_file_paths(&script_path_str, &base_path)?[0].clone();
            } else {
                macro_.is_script = false;
            }
        }

        if macro_.text.is_empty() || macro_.replacement.is_empty() {
            return Err(self.error("Expected a macro declaration (eg: #!define myVar A)", None));
        }

        Ok(macro_)
    }
}
