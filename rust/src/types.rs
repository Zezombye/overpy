//! Port of src/types.d.ts (and of a few small types declared elsewhere in the TS code that are shared
//! across modules, so that every module agrees on them).

use std::rc::Rc;
use std::sync::Arc;

use crate::json::{Json, OrderedMap};
use crate::utils::ast::Ast;

/// `ow_languages`. The TS code uses the string values ("en-US", ...) everywhere, so the Rust port does too.
pub const OW_LANGUAGES: [&str; 15] = ["de-DE", "en-US", "es-ES", "es-MX", "fr-FR", "it-IT", "ja-JP", "ko-KR", "pl-PL", "pt-BR", "ru-RU", "th-TH", "tr-TR", "zh-CN", "zh-TW"];

/// OverPy type, port of `type Type = string[] | string | { [key: string]: string | Type[] }`.
///
/// - `"float"` -> `Type::Name("float")`
/// - `["float", "Vector"]` -> `Type::Union([...])`
/// - `{"Array": "float"}` -> `Type::Obj("Array", Type::Name("float"))`
/// - `{"Vector": ["float", "float", "float"]}` -> `Type::Obj("Vector", Type::Union(...))`: for the vector types
///   the inner array is a list of per-component types (not a union), exactly as in the TS code.
///
/// Types are immutable and shared (`Arc`), so cloning one (done for every AST node) never allocates. `Arc` rather than
/// `Rc` because the types of the built-in functions live in the global, thread-shared data.
#[derive(Clone, Debug, PartialEq)]
pub enum Type {
    Name(Arc<str>),
    Union(Arc<Vec<Type>>),
    Obj(Arc<str>, Arc<Type>),
}

impl Type {
    pub fn name(s: impl Into<Arc<str>>) -> Type {
        Type::Name(s.into())
    }
    /// `[a, b, ...]`
    pub fn union(types: Vec<Type>) -> Type {
        Type::Union(Arc::new(types))
    }
    /// `{key: value}`
    pub fn obj(key: impl Into<Arc<str>>, value: Type) -> Type {
        Type::Obj(key.into(), Arc::new(value))
    }
    /// `{"Array": inner}`
    pub fn array_of(inner: Type) -> Type {
        Type::obj("Array", inner)
    }
    /// `type === s` (only true for a plain string type).
    pub fn is(&self, s: &str) -> bool {
        matches!(self, Type::Name(n) if &**n == s)
    }
    /// `typeof type === "string" ? type : None`
    pub fn as_name(&self) -> Option<&str> {
        match self {
            Type::Name(n) => Some(n),
            _ => None,
        }
    }
    /// `Object.keys(type)[0]` for object types.
    pub fn obj_key(&self) -> Option<&str> {
        match self {
            Type::Obj(k, _) => Some(k),
            _ => None,
        }
    }
    /// The array elements, as `Type[]` (for `Union`, or for the component list of vector types).
    pub fn as_list(&self) -> Option<&Vec<Type>> {
        match self {
            Type::Union(v) => Some(v),
            _ => None,
        }
    }
    /// Converts a JSON type description (as found in the data files) to a Type.
    pub fn from_json(json: &Json) -> Type {
        match json {
            Json::String(s) => Type::name(s.as_str()),
            Json::Array(a) => Type::union(a.iter().map(Type::from_json).collect()),
            Json::Object(o) => {
                if o.len() != 1 {
                    panic!("Type::from_json: expected an object with exactly one key, got {}", json.stringify());
                }
                let (k, v) = o.get_index(0).unwrap();
                Type::obj(k.as_str(), Type::from_json(v))
            }
            _ => panic!("Type::from_json: invalid type {}", json.stringify()),
        }
    }
    pub fn to_json(&self) -> Json {
        match self {
            Type::Name(n) => Json::String(n.to_string()),
            Type::Union(v) => Json::Array(v.iter().map(|t| t.to_json()).collect()),
            Type::Obj(k, v) => {
                let mut m = OrderedMap::new();
                m.insert(k.to_string(), v.to_json());
                Json::Object(m)
            }
        }
    }
    /// JS `String(type)` / `type.toString()`: arrays are joined with ",", objects give "[object Object]".
    pub fn js_to_string(&self) -> String {
        match self {
            Type::Name(n) => n.to_string(),
            Type::Union(v) => v.iter().map(|t| t.js_to_string()).collect::<Vec<_>>().join(","),
            Type::Obj(_, _) => "[object Object]".to_string(),
        }
    }
}

impl From<&str> for Type {
    fn from(s: &str) -> Type {
        Type::name(s)
    }
}
impl From<String> for Type {
    fn from(s: String) -> Type {
        Type::name(s)
    }
}

/// Immutable shared string: `clone()` is a refcount increment. Behaves like a `String` for reading
/// (`==` with `&str`/`String`, `as_str()`, `Display`, deref to `str`). Used for AST names, which are cloned constantly.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RcStr(Rc<str>);

impl RcStr {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Default for RcStr {
    fn default() -> RcStr {
        RcStr(Rc::from(""))
    }
}

impl std::ops::Deref for RcStr {
    type Target = str;
    fn deref(&self) -> &str {
        &self.0
    }
}

impl std::borrow::Borrow<str> for RcStr {
    fn borrow(&self) -> &str {
        &self.0
    }
}

impl AsRef<str> for RcStr {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for RcStr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::fmt::Debug for RcStr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&*self.0, f)
    }
}

impl From<&str> for RcStr {
    fn from(s: &str) -> RcStr {
        RcStr(Rc::from(s))
    }
}
impl From<String> for RcStr {
    fn from(s: String) -> RcStr {
        RcStr(Rc::from(s))
    }
}
impl From<&String> for RcStr {
    fn from(s: &String) -> RcStr {
        RcStr(Rc::from(s.as_str()))
    }
}
impl From<RcStr> for String {
    fn from(s: RcStr) -> String {
        s.0.to_string()
    }
}

impl PartialEq<str> for RcStr {
    fn eq(&self, other: &str) -> bool {
        &*self.0 == other
    }
}
impl PartialEq<&str> for RcStr {
    fn eq(&self, other: &&str) -> bool {
        &*self.0 == *other
    }
}
impl PartialEq<String> for RcStr {
    fn eq(&self, other: &String) -> bool {
        &*self.0 == other.as_str()
    }
}
impl PartialEq<RcStr> for str {
    fn eq(&self, other: &RcStr) -> bool {
        self == &*other.0
    }
}
impl PartialEq<RcStr> for &str {
    fn eq(&self, other: &RcStr) -> bool {
        *self == &*other.0
    }
}
impl PartialEq<RcStr> for String {
    fn eq(&self, other: &RcStr) -> bool {
        self.as_str() == &*other.0
    }
}

/// One layer of the file stack (port of `FileStackMember = ScriptFileStackMember | MacroFileStackMember`).
/// `static_member == true` is a ScriptFileStackMember; for those, the macro-only fields are unused.
/// The strings are `Rc<str>` so that copying a member (which happens for every token) does not allocate.
#[derive(Clone, Debug, PartialEq)]
pub struct FileStackMember {
    pub name: Rc<str>,
    pub path: Option<Rc<str>>,
    /// null when the file stack is internal
    pub start_line: Option<i64>,
    pub start_col: Option<i64>,
    /// endCol/endLine are only for tokens, null for files
    pub end_col: Option<i64>,
    pub end_line: Option<i64>,
    pub static_member: bool,
    //MacroFileStackMember fields
    pub remaining_chars: i64,
    pub call_nb_chars: i64,
    pub call_cols: i64,
    pub call_lines: i64,
}

impl FileStackMember {
    /// A ScriptFileStackMember (`staticMember: true`), with `remainingChars: 99999999999` as in the TS code.
    pub fn script(name: impl Into<Rc<str>>, path: Option<Rc<str>>, start_line: Option<i64>, start_col: Option<i64>) -> FileStackMember {
        FileStackMember {
            name: name.into(),
            path,
            start_line,
            start_col,
            end_col: None,
            end_line: None,
            static_member: true,
            remaining_chars: 99999999999,
            call_nb_chars: 0,
            call_cols: 0,
            call_lines: 0,
        }
    }
}

/// A file stack: shared and copy-on-write. In JS, ASTs and tokens share file stack arrays by reference
/// (`ast.fileStack = compiler.fileStack`); the TS code never mutates a file stack it handed out, so sharing an
/// immutable `Rc` gives the same semantics, and `clone()` is a refcount increment instead of a deep copy.
/// The mutating methods (`push`, `pop`, `last_mut`, `index_mut`, ...) copy the members first if the stack is shared
/// (`Rc::make_mut`), so a mutation is never visible through other clones — exactly like the former `Vec` values.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct FileStack(Rc<Vec<FileStackMember>>);

impl FileStack {
    pub fn new() -> FileStack {
        FileStack::default()
    }
    fn members_mut(&mut self) -> &mut Vec<FileStackMember> {
        Rc::make_mut(&mut self.0)
    }
    pub fn push(&mut self, member: FileStackMember) {
        self.members_mut().push(member);
    }
    pub fn pop(&mut self) -> Option<FileStackMember> {
        self.members_mut().pop()
    }
    pub fn last_mut(&mut self) -> Option<&mut FileStackMember> {
        self.members_mut().last_mut()
    }
    pub fn to_vec(&self) -> Vec<FileStackMember> {
        self.0.as_ref().clone()
    }
}

impl std::ops::Deref for FileStack {
    type Target = [FileStackMember];
    fn deref(&self) -> &[FileStackMember] {
        &self.0
    }
}

impl std::ops::DerefMut for FileStack {
    fn deref_mut(&mut self) -> &mut [FileStackMember] {
        self.members_mut()
    }
}

impl From<Vec<FileStackMember>> for FileStack {
    fn from(members: Vec<FileStackMember>) -> FileStack {
        FileStack(Rc::new(members))
    }
}

impl Extend<FileStackMember> for FileStack {
    fn extend<I: IntoIterator<Item = FileStackMember>>(&mut self, iter: I) {
        self.members_mut().extend(iter);
    }
}

impl<'a> IntoIterator for &'a FileStack {
    type Item = &'a FileStackMember;
    type IntoIter = std::slice::Iter<'a, FileStackMember>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

/// Port of the `Token` class (compiler/tokenizer.ts), defined here so every module agrees on it.
/// `crate::compiler::tokenizer` re-exports it.
#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    /// Shared (`RcStr`): tokens are copied a lot by the parser (`tokens.slice()` in JS only copies references).
    pub text: RcStr,
    pub file_stack: FileStack,
}

impl Token {
    /// `new Token(text, fileStack)`: also sets endCol/endLine of the last file stack member.
    pub fn new(text: impl Into<RcStr>, mut file_stack: FileStack) -> Token {
        let text: RcStr = text.into();
        let nb_newlines = text.matches('\n').count() as i64;
        //JS: text.length - lastNewlineIndex - 1, in UTF-16 code units
        let after_last_newline = match text.rfind('\n') {
            Some(i) => &text[i + 1..],
            None => &text[..],
        };
        let nb_cols = after_last_newline.encode_utf16().count() as i64;
        let last_member = file_stack.last_mut().expect("Token created with an empty file stack");
        //JS: null + n = n... but these are only null for internal file stacks, where the positions do not matter.
        last_member.end_col = last_member.start_col.map(|c| c + nb_cols);
        last_member.end_line = last_member.start_line.map(|l| l + nb_newlines);
        Token { text, file_stack }
    }
}

impl std::fmt::Display for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.text)
    }
}

/// Port of the `LogicalLine` class (compiler/tokenizer.ts). `crate::compiler::tokenizer` re-exports it.
#[derive(Clone, Debug, Default)]
pub struct LogicalLine {
    pub indent_level: usize,
    pub tokens: Vec<Token>,
}

#[derive(Clone, Debug)]
pub struct Variable {
    pub name: String,
    /// -1 = not assigned yet
    pub index: i64,
    pub file_stack: FileStack,
    pub is_chased: bool,
    pub is_used_in_for_loop: bool,
    pub is_used_in_rule_condition: bool,
}

#[derive(Clone, Debug)]
pub struct Subroutine {
    pub name: String,
    pub file_stack: FileStack,
    /// -1 = not assigned yet
    pub index: i64,
    pub is_from_def_statement: bool,
    pub has_event_player_vars: bool,
    pub has_event_damage_vars: bool,
    pub has_event_healing_vars: bool,
    pub has_event_damage_or_healing_vars: bool,
    /// wait or wait until
    pub has_wait_function: bool,
    pub calls_subroutines: Vec<String>,
}

/// `#!define` macro (port of `MacroData = FunctionMacroData | NonFunctionMacroData`).
#[derive(Clone, Debug)]
pub struct MacroData {
    pub is_function: bool,
    pub file_stack: FileStack,
    pub content: String,
    pub is_member: bool,
    pub starting_col: i64,
    pub text: String,
    pub name: String,
    pub replacement: String,
    //FunctionMacroData only
    pub args: Vec<String>,
    pub is_script: bool,
    pub script_path: String,
}

#[derive(Clone, Debug)]
pub struct AstMacroArg {
    pub name: String,
    pub default: Option<Ast>,
    pub default_str: Option<String>,
    pub type_: Type,
}

/// `macro` statement (port of `AstMacroData`).
#[derive(Clone, Debug)]
pub struct AstMacroData {
    pub name: String,
    pub lines: Vec<Ast>,
    pub lines_str: Vec<String>,
    pub class_: Option<String>,
    pub args: Vec<AstMacroArg>,
}

#[derive(Clone, Debug)]
pub struct AstConstantData {
    pub name: String,
    pub class_: Option<String>,
    pub value: Ast,
    pub value_str: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Warning,
    Error,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CompilationDiagnostic {
    pub message: String,
    pub file_stack: Option<FileStack>,
    pub severity: Severity,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StringTokenType {
    Text,
    Arg,
    Holygrail,
    Tag,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StringToken {
    pub type_: StringTokenType,
    pub text: String,
    pub arg_index: Option<usize>,
}

/// Return value of `getOperator` / `getOperatorInStr`: `{operatorFound: string | null; operatorPosition: number}`.
#[derive(Clone, Debug, PartialEq)]
pub struct OperatorSearchResult {
    pub operator_found: Option<String>,
    /// -1 when not found
    pub operator_position: i64,
}

/// Default value of a built-in function argument (`Argument.default`, which is `any` in TS).
/// (User-declared macros have already parsed defaults: see `AstMacroArg::default`.)
/// Must not contain an `Ast`: FuncDef/ArgDef live in the global (thread-shared) data.
#[derive(Clone, Debug)]
pub enum ArgDefault {
    Null,
    Bool(bool),
    Number(f64),
    /// Either a constant name (eg "ALL") or OverPy code to parse (eg "getAllPlayers()").
    Str(String),
}

impl ArgDefault {
    pub fn from_json(json: &Json) -> ArgDefault {
        match json {
            Json::Null => ArgDefault::Null,
            Json::Bool(b) => ArgDefault::Bool(*b),
            Json::Number(n) => ArgDefault::Number(*n),
            Json::String(s) => ArgDefault::Str(s.clone()),
            _ => panic!("Unhandled argument default value {}", json.stringify()),
        }
    }
}

/// Port of `Argument` (types.d.ts), the typed view of an entry of a function's `args` in the data files.
#[derive(Clone, Debug)]
pub struct ArgDef {
    pub name: String,
    pub description: Option<Json>,
    pub type_: Type,
    /// None = `undefined` (no default)
    pub default: Option<ArgDefault>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub literal_max: Option<f64>,
    pub is_duplicated_in_macro: bool,
    pub can_replace_0_by_false: bool,
    pub can_replace_0_by_null: bool,
    pub can_replace_1_by_true: bool,
    pub can_replace_null_vector_by_null: bool,
    pub can_replace_empty_string_by_empty_array: bool,
    /// The original JSON object, for any field not listed above.
    pub raw: Json,
}

impl ArgDef {
    pub fn from_json(json: &Json) -> ArgDef {
        ArgDef {
            name: json.get_str("name").unwrap_or_else(|| panic!("Argument without name: {}", json.stringify())).to_string(),
            description: json.get("description").cloned(),
            type_: Type::from_json(json.get("type").unwrap_or_else(|| panic!("Argument without type: {}", json.stringify()))),
            default: json.get("default").map(ArgDefault::from_json),
            min: json.get_f64("min"),
            max: json.get_f64("max"),
            literal_max: json.get_f64("literalMax"),
            is_duplicated_in_macro: json.get_truthy("isDuplicatedInMacro"),
            can_replace_0_by_false: json.get_truthy("canReplace0ByFalse"),
            can_replace_0_by_null: json.get_truthy("canReplace0ByNull"),
            can_replace_1_by_true: json.get_truthy("canReplace1ByTrue"),
            can_replace_null_vector_by_null: json.get_truthy("canReplaceNullVectorByNull"),
            can_replace_empty_string_by_empty_array: json.get_truthy("canReplaceEmptyStringByEmptyArray"),
            raw: json.clone(),
        }
    }
}

/// Typed view of an entry of `funcKw` (actions, values, opyFuncs, opyInternalFuncs, opyMacros merged).
#[derive(Clone, Debug)]
pub struct FuncDef {
    pub name: String,
    /// `args: null` -> None (the function is used without parentheses, eg `eventPlayer`)
    pub args: Option<Vec<ArgDef>>,
    /// `return`
    pub return_: Type,
    pub is_constant: bool,
    pub is_literal: bool,
    pub has_literal_limit: bool,
    pub can_be_put_in_boolean: bool,
    pub hide_from_autocomplete: bool,
    pub class: Option<String>,
    /// opyMacros only: the macro body
    pub macro_: Option<String>,
    /// The original JSON object (translations, guid, description, and any field not listed above).
    pub raw: Json,
}

impl FuncDef {
    pub fn from_json(name: &str, json: &Json) -> FuncDef {
        let args = match json.get("args") {
            None | Some(Json::Null) => None,
            Some(Json::Array(a)) => Some(a.iter().map(ArgDef::from_json).collect()),
            Some(other) => panic!("Invalid args for function '{}': {}", name, other.stringify()),
        };
        FuncDef {
            name: name.to_string(),
            args,
            return_: Type::from_json(json.get("return").unwrap_or_else(|| panic!("Function '{}' has no return type", name))),
            is_constant: json.get_truthy("isConstant"),
            is_literal: json.get_truthy("isLiteral"),
            has_literal_limit: json.get_truthy("hasLiteralLimit"),
            can_be_put_in_boolean: json.get_truthy("canBePutInBoolean"),
            hide_from_autocomplete: json.get_truthy("hideFromAutocomplete"),
            class: json.get_str("class").map(|s| s.to_string()),
            macro_: json.get_str("macro").map(|s| s.to_string()),
            raw: json.clone(),
        }
    }
    /// `funcKw[name].args?.length ?? 0`
    pub fn nb_args(&self) -> usize {
        self.args.as_ref().map(|a| a.len()).unwrap_or(0)
    }
    /// `funcKw[name].args[i]`. Panics if out of range or args is null (a TypeError in JS terms).
    pub fn arg(&self, i: usize) -> &ArgDef {
        &self.args.as_ref().unwrap_or_else(|| panic!("Function '{}' has null args", self.name))[i]
    }
}

/// Port of `TranslatedString` (compiler/translations.ts). The per-language fields (`de`, `en`, `es_es`, ...)
/// are stored in `translations`, keyed by the TranslationLanguage code.
#[derive(Clone, Debug, PartialEq)]
pub struct TranslatedString {
    pub default: String,
    pub occurrences: Vec<String>,
    pub context: Option<String>,
    pub comments: Option<Vec<String>>,
    pub has_multiple_occurrences_notification: bool,
    pub translations: OrderedMap<String>,
}

/// Entry of `existingPoFiles` (godClasses.ts).
#[derive(Clone, Debug)]
pub struct ExistingPoFile {
    pub content: String,
    pub header_order: Vec<String>,
    pub headers: OrderedMap<String>,
}

/// Port of `CompressionInfo` (compiler/functions/compressed.ts). `arrayType` is `string | null` in practice.
#[derive(Clone, Debug)]
pub struct CompressionInfo {
    pub str_values: Vec<String>,
    pub min_decimal_place: i64,
    pub max_decimal_place: i64,
    pub offset: f64,
    pub array_type: Option<String>,
}

/// `cacheScope` parameter of `parseOpyMacro` (`boolean | "compilation"`, undefined = false).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MacroCacheScope {
    /// false / undefined: no caching
    NoCache,
    /// true: cached globally (internal data such as argument defaults)
    Global,
    /// "compilation": cached for the current compilation only (user content)
    Compilation,
}

/// Entry of `decompilerGotos` (godClasses.ts).
#[derive(Clone, Debug)]
pub struct DecompilerGoto {
    pub remaining_actions: i64,
    pub label: String,
}
