//! Port of src/godClasses.ts.
//!
//! The TS code has two classes, `OverPyCompiler` and `OverPyDecompiler`, whose methods are attached through
//! `X.prototype.method = function () {...}` in many files, several methods being shared by both classes.
//! The Rust port merges them into a single struct (`OverPyDecompiler` is a type alias), with
//! `is_decompiler` replacing `this instanceof OverPyCompiler` checks. Methods are spread over many
//! `impl OverPyCompiler` blocks, one per ported TS file.
//!
//! All methods take `&self` (like JS methods, they freely call each other and nest calls such as
//! `compiler.ast("vect", vec![compiler.get_ast_for_0(), ...])`), so every mutable field uses interior
//! mutability: `Cell` for Copy values, `RefCell` for the rest. Keep `RefCell` borrows short: never hold a
//! borrow across a call to another compiler method (clone the value out first).

use std::cell::{Cell, RefCell};
use crate::fxhash::{FxHashMap as HashMap, FxHashSet as HashSet};

use crate::json::{Json, OrderedMap};
use crate::types::{AstConstantData, AstMacroData, CompilationDiagnostic, DecompilerGoto, ExistingPoFile, FileStack, MacroData, Subroutine, TranslatedString, Variable};
use crate::utils::ast::Ast;
use crate::utils::logging::get_internal_file_stack;

pub struct OverPyCompiler {
    /// true if this instance was created as an `OverPyDecompiler`.
    pub is_decompiler: bool,

    // ---- Fields shared by OverPyCompiler and OverPyDecompiler ----
    pub global_variables: RefCell<Vec<Variable>>,
    pub player_variables: RefCell<Vec<Variable>>,
    pub subroutines: RefCell<Vec<Subroutine>>,
    /// Names of the declared variables/subroutines, for O(1) lookups (the vecs above are kept for ordering). Maintained by addVariable/addSubroutine.
    pub global_variable_names: RefCell<HashSet<String>>,
    pub player_variable_names: RefCell<HashSet<String>>,
    pub subroutine_names: RefCell<HashSet<String>>,
    /// OWLanguage ("en-US", ...)
    pub current_language: RefCell<String>,
    pub nb_tabs: Cell<i64>,
    //Global variables used to keep track of the name for the current array element/index.
    //Should be null at the beginning and end of each rule; if not, throws an error.
    pub current_array_element_name: RefCell<String>,
    pub current_array_index_name: RefCell<String>,
    /// Whether the rule has a variable goto (like "goto loc+A"), meaning some optimizations cannot be done safely.
    pub current_rule_has_variable_goto: Cell<bool>,
    /// The stack of the files (macros count as "files").
    pub file_stack: RefCell<FileStack>,
    /// All warnings encountered during this compilation run.
    pub encountered_warnings: RefCell<Vec<CompilationDiagnostic>>,
    /// The extensions that are activated in the current gamemode.
    pub activated_extensions: RefCell<Vec<String>>,

    // ---- OverPyCompiler fields ----
    pub main_file_name: RefCell<String>,
    /// The absolute path of the folder containing the main file. Used for relative paths.
    pub root_path: RefCell<String>,
    /// Called after compilation to transform the compiled output. Set with #!postCompileHook.
    /// The TS code stores a JS function; the Rust port stores the path of the script (see quickjs.rs).
    pub post_compile_hook: RefCell<Option<String>>,
    /// Set at each rule, to get the rule name for translated strings
    pub current_rule_name: RefCell<String>,
    /// Set at each rule, to check whether it is legal to use "eventPlayer" and related.
    pub current_rule_event: RefCell<String>,
    /// Set at each rule (but only in astToWorkshop). Used for ruleCondition.
    pub current_rule_conditions: RefCell<Vec<Ast>>,
    /// The number of times the specified label is referenced. If that number is 0, then the label is considered as not accessed.
    pub current_rule_label_access: RefCell<HashMap<String, i64>>,
    //Optimization settings
    pub enable_optimization: Cell<bool>,
    pub optimize_for_size: Cell<bool>,
    pub optimize_for_size_aggressive: Cell<bool>,
    pub optimize_strict: Cell<bool>,

    //Macros
    pub macros: RefCell<Vec<MacroData>>,
    pub ast_constants: RefCell<OrderedMap<AstConstantData>>,
    pub ast_macros: RefCell<OrderedMap<AstMacroData>>,
    pub ast_macro_local_variables: RefCell<Vec<String>>,

    /// All warnings encountered during this compilation run that were either suppressed or otherwise ignored.
    pub hidden_warnings: RefCell<Vec<String>>,
    /// A set of warning types that will not invoke a visible warning. Specified using the @SuppressWarnings annotation, and applies to the current rule only.
    pub suppressed_warning_types: RefCell<Vec<String>>,
    /// A set of warning types that will not invoke a visible warning
    pub globally_suppressed_warning_types: RefCell<Vec<String>>,
    /// A list of imported files, to prevent import loops.
    pub imported_files: RefCell<Vec<String>>,

    pub disable_unused_vars: Cell<bool>,
    pub compiled_custom_game_settings: RefCell<String>,

    /// An unique number for automatically generated labels.
    pub unique_number: Cell<i64>,

    //Initialization directives for global and player variables.
    pub global_init_directives: RefCell<Vec<Ast>>,
    pub player_init_directives: RefCell<Vec<Ast>>,

    /// Workshop setting names, as each name must be unique even if belonging to different categories.
    pub workshop_setting_names: RefCell<Vec<String>>,

    /// User-declared enums.
    pub enum_members: RefCell<OrderedMap<OrderedMap<Ast>>>,

    //Replacements for 0, 1, and Team.1. Those are functions that give exactly those values, and are able to be applied to all inputs. As such, they are not function dependent.
    pub replacement_for_0: RefCell<String>,
    pub replacement_for_1: RefCell<String>,
    pub replacement_for_team_1: RefCell<String>,
    pub replacement_for_empty_string: RefCell<String>,

    /// The number of elements the gamemode takes.
    pub nb_elements: Cell<i64>,
    /// For the weird behavior where element count goes up by 1 for every 2 hero literals in the parameters of an action argument.
    pub nb_heroes_in_value: Cell<i64>,
    /// The amount of available extension points.
    pub available_extension_points: Cell<i64>,
    /// List of used maps for the getCurrentMap() fix, in lowercase. JS Set: insertion-ordered, no duplicates.
    pub used_maps: RefCell<Vec<String>>,

    /// Bypass for <tx> and <fg>
    pub enable_tags_setup: Cell<bool>,

    //Translation options
    /// TranslationLanguage codes ("fr", "es_mx", ...)
    pub translation_languages: RefCell<Vec<String>>,
    pub keep_unused_translations: Cell<bool>,
    pub disable_translation_source_lines: Cell<bool>,
    pub use_player_var_for_translations: Cell<bool>,
    pub generate_rule_for_translations_player_var: Cell<bool>,
    pub use_tl_err: Cell<bool>,
    /// List of translated strings encountered during compilation
    pub translated_strings: RefCell<Vec<TranslatedString>>,
    /// Parsed ASTs of user-content macros that are used several times in this compilation (eg the rule prefix template), keyed by macro text. See parseOpyMacro.
    pub compilation_macro_ast_cache: RefCell<HashMap<String, Ast>>,
    /// The .po files read by importFromPoFiles, keyed by language. Used by exportToPoFiles to keep the existing headers and to not rewrite unchanged files.
    pub existing_po_files: RefCell<OrderedMap<ExistingPoFile>>,
    /// The constant that will be used to determine the player's language (a Constant data object)
    pub translation_language_constant: RefCell<Option<Json>>,
    pub translation_language_constant_opy: RefCell<String>,

    //Misc compilation options
    pub exclude_variables_in_compilation: Cell<bool>,
    pub globalvar_init_rule_name: RefCell<String>,
    pub playervar_init_rule_name: RefCell<String>,
    pub disable_inspector: Cell<bool>,
    pub debug_element_count: Cell<bool>,
    pub allow_macro_redeclaration: Cell<bool>,
    pub use_variable_for_compression_alphabet: Cell<bool>,
    pub write_to_output_file: Cell<bool>,

    /// Stack of rule prefixes, managed by __pushRulePrefixStack__ and __popRulePrefixStack__ around #!include directives.
    pub rule_prefix_stack: RefCell<Vec<String>>,
    /// The current rule prefix set by #!rulePrefix. Empty string means no prefix.
    pub current_rule_prefix: RefCell<String>,
    pub rule_prefix_template: RefCell<String>,
    pub rule_prefix_template_filestack: RefCell<FileStack>,

    // ---- OverPyDecompiler fields ----
    /// Declare variables and subroutines that are used but not declared (index -1, left for the compiler to assign), instead of throwing.
    pub declare_unknown_names: Cell<bool>,
    /// Global variable used to mark the action number of the last loop in the rule. Is reset at each rule.
    pub decompilation_label_number: Cell<i64>,
    /// Global variable used for "skip", to keep track of where the skip ends. Is reset at each rule.
    pub decompiler_gotos: RefCell<Vec<DecompilerGoto>>,
    /// Global variable used to keep track of operator precedence. Is reset at each action and rule condition.
    pub operator_precedence_stack: RefCell<Vec<HashMap<String, i64>>>,
}

/// `OverPyDecompiler` is the same struct (see module docs); create it with `OverPyCompiler::new_decompiler()`.
pub type OverPyDecompiler = OverPyCompiler;

impl OverPyCompiler {
    fn new_impl(is_decompiler: bool) -> OverPyCompiler {
        //Make sure the data tables are loaded (equivalent of the module-level code + postInitialLoad).
        crate::global_vars::g();
        OverPyCompiler {
            is_decompiler,
            global_variables: RefCell::new(Vec::new()),
            player_variables: RefCell::new(Vec::new()),
            subroutines: RefCell::new(Vec::new()),
            global_variable_names: RefCell::new(HashSet::default()),
            player_variable_names: RefCell::new(HashSet::default()),
            subroutine_names: RefCell::new(HashSet::default()),
            current_language: RefCell::new("en-US".to_string()),
            nb_tabs: Cell::new(0),
            current_array_element_name: RefCell::new(String::new()),
            current_array_index_name: RefCell::new(String::new()),
            current_rule_has_variable_goto: Cell::new(false),
            //The decompiler starts with an empty file stack, the compiler with the internal one.
            file_stack: RefCell::new(if is_decompiler { FileStack::new() } else { get_internal_file_stack() }),
            encountered_warnings: RefCell::new(Vec::new()),
            activated_extensions: RefCell::new(Vec::new()),

            main_file_name: RefCell::new(String::new()),
            root_path: RefCell::new(String::new()),
            post_compile_hook: RefCell::new(None),
            current_rule_name: RefCell::new(String::new()),
            current_rule_event: RefCell::new(String::new()),
            current_rule_conditions: RefCell::new(Vec::new()),
            current_rule_label_access: RefCell::new(HashMap::default()),
            enable_optimization: Cell::new(true),
            optimize_for_size: Cell::new(false),
            optimize_for_size_aggressive: Cell::new(false),
            optimize_strict: Cell::new(false),
            macros: RefCell::new(Vec::new()),
            ast_constants: RefCell::new(OrderedMap::new()),
            ast_macros: RefCell::new(OrderedMap::new()),
            ast_macro_local_variables: RefCell::new(Vec::new()),
            hidden_warnings: RefCell::new(Vec::new()),
            suppressed_warning_types: RefCell::new(Vec::new()),
            globally_suppressed_warning_types: RefCell::new(Vec::new()),
            imported_files: RefCell::new(Vec::new()),
            disable_unused_vars: Cell::new(false),
            compiled_custom_game_settings: RefCell::new(String::new()),
            unique_number: Cell::new(1),
            global_init_directives: RefCell::new(Vec::new()),
            player_init_directives: RefCell::new(Vec::new()),
            workshop_setting_names: RefCell::new(Vec::new()),
            enum_members: RefCell::new(OrderedMap::new()),
            replacement_for_0: RefCell::new(String::new()),
            replacement_for_1: RefCell::new(String::new()),
            replacement_for_team_1: RefCell::new(String::new()),
            replacement_for_empty_string: RefCell::new(String::new()),
            nb_elements: Cell::new(0),
            nb_heroes_in_value: Cell::new(0),
            available_extension_points: Cell::new(0),
            used_maps: RefCell::new(Vec::new()),
            enable_tags_setup: Cell::new(false),
            translation_languages: RefCell::new(Vec::new()),
            keep_unused_translations: Cell::new(false),
            disable_translation_source_lines: Cell::new(false),
            use_player_var_for_translations: Cell::new(false),
            generate_rule_for_translations_player_var: Cell::new(true),
            use_tl_err: Cell::new(true),
            translated_strings: RefCell::new(Vec::new()),
            compilation_macro_ast_cache: RefCell::new(HashMap::default()),
            existing_po_files: RefCell::new(OrderedMap::new()),
            translation_language_constant: RefCell::new(None),
            translation_language_constant_opy: RefCell::new(String::new()),
            exclude_variables_in_compilation: Cell::new(false),
            globalvar_init_rule_name: RefCell::new("Initialize global variables".to_string()),
            playervar_init_rule_name: RefCell::new("Initialize player variables".to_string()),
            disable_inspector: Cell::new(false),
            debug_element_count: Cell::new(false),
            allow_macro_redeclaration: Cell::new(false),
            use_variable_for_compression_alphabet: Cell::new(false),
            write_to_output_file: Cell::new(false),
            rule_prefix_stack: RefCell::new(Vec::new()),
            current_rule_prefix: RefCell::new(String::new()),
            rule_prefix_template: RefCell::new(String::new()),
            rule_prefix_template_filestack: RefCell::new(FileStack::new()),

            declare_unknown_names: Cell::new(false),
            decompilation_label_number: Cell::new(0),
            decompiler_gotos: RefCell::new(Vec::new()),
            operator_precedence_stack: RefCell::new(Vec::new()),
        }
    }

    /// `new OverPyCompiler()`
    pub fn new() -> OverPyCompiler {
        OverPyCompiler::new_impl(false)
    }

    /// `new OverPyDecompiler()`
    pub fn new_decompiler() -> OverPyDecompiler {
        OverPyCompiler::new_impl(true)
    }

    //Small accessors for the most used fields, to keep call sites readable.

    /// `this.fileStack` (cloned)
    pub fn file_stack(&self) -> FileStack {
        self.file_stack.borrow().clone()
    }
    /// `this.fileStack = fileStack`
    pub fn set_file_stack(&self, file_stack: FileStack) {
        *self.file_stack.borrow_mut() = file_stack;
    }
    /// `this.currentLanguage`
    pub fn current_language(&self) -> String {
        self.current_language.borrow().clone()
    }
}

impl Default for OverPyCompiler {
    fn default() -> Self {
        OverPyCompiler::new()
    }
}
