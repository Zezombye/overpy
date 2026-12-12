//! JavaScript regular expressions: a backtracking engine with JS syntax and semantics (no external crates).
//!
//! `Regex::new(pattern, flags)` takes the JS pattern source (what is between the slashes of a regex literal, or the
//! string given to `new RegExp`) and the JS flags (`d g i m s u v y`). Indices (`Match::start`/`end`, `exec_at`
//! positions, `search`) are byte offsets in the UTF-8 string; the engine always steps over whole chars.
//!
//! Supported syntax: literals and escapes (`\n \r \t \v \f \0 \cX \xHH \uHHHH`, surrogate pairs `\uD83D\uDE00`,
//! `\u{...}` with u/v, identity escapes, Annex B legacy octal escapes without u), `.`, character classes with ranges
//! and negation (`[^...]`, escapes inside), v-flag class set operations (`[A&&B]`, `[A--B]`, nested classes),
//! `\d \D \w \W \s \S \b \B`, `^ $` (multiline with m), capturing / non-capturing / named groups, lookahead and
//! lookbehind (lookbehind bodies are matched backward, like V8), backreferences `\1` and `\k<name>`, alternation,
//! greedy and lazy quantifiers `* + ? {n} {n,} {n,m}`, unicode property escapes `\p{..}`/`\P{..}` (u/v flags only).
//!
//! Approximations / limitations:
//! - Matching always works on Unicode scalar values (chars), also without the u flag. JS without u works on UTF-16 code
//!   units, so results only differ for astral characters (e.g. `.` or `[^a]` would match half of an emoji in JS).
//!   Escapes of lone surrogates never match anything (a Rust string cannot contain them).
//! - Case-insensitive matching (i) uses the non-unicode JS Canonicalize (simple uppercase mapping, no mapping from
//!   non-ASCII to ASCII) for both u and non-u modes, instead of simple case folding for u/v.
//!   Classes are matched case-insensitively by testing the char, its canonical (uppercase) form and the lowercase of it.
//! - `\w`, `\b` and `\B` are ASCII-only, even with the iu flags (JS adds U+017F and U+212A in that case).
//! - Unicode properties: `L`/`Letter` and `Alphabetic` = `char::is_alphabetic()` (Alphabetic property: includes Nl and
//!   some combining marks); `Lu`/`Uppercase_Letter`/`Uppercase` = `char::is_uppercase()`; `Ll`/`Lowercase_Letter`/
//!   `Lowercase` = `char::is_lowercase()`; `N`/`Number` = `char::is_numeric()`; `Z`/`Separator`, `Zs`, `Zl`, `Zp` are
//!   exact lists; `C`/`Other` = Cc + Cf + Co (+ Cs, which cannot occur), WITHOUT Cn (unassigned code points);
//!   `Cc`, `Cf` (explicit list, Unicode 15), `Co`, `Cs`; `White_Space`, `Any`, `ASCII`. Other properties (scripts,
//!   other categories) panic as unsupported. `General_Category=X` / `gc=X` are accepted.
//! - Not supported (panic): `\q{...}` in v-mode classes, pattern modifiers `(?i:...)`, duplicate group names.
//! - Quantifiers with counts above 10000 on atoms that are not a single character panic.
//! - `test`/`find` ignore `lastIndex` (there is no mutable state): use `exec_at` for lastIndex-based loops.
//!
//! Implementation: the pattern is parsed into an AST, compiled into a small program and run by a backtracking VM with
//! an explicit (heap) backtrack stack, so long inputs cannot overflow the call stack (recursion only happens for
//! lookarounds, bounded by the pattern nesting). Greedy/lazy repetitions of single-character atoms (`\s*`, `[^"]*`,
//! `[\s\S]*?`) are executed iteratively with a single backtrack entry.

use crate::js;
use std::sync::Arc;

// =====================================================================================================================
// Public API
// =====================================================================================================================

#[derive(Clone, Copy, Debug, Default)]
struct Flags {
    has_indices: bool,
    global: bool,
    ignore_case: bool,
    multiline: bool,
    dot_all: bool,
    unicode: bool,
    unicode_sets: bool,
    sticky: bool,
}

/// A compiled JavaScript regular expression. Plain data (Send + Sync): can live in a `static OnceLock<Regex>`.
#[derive(Clone, Debug)]
pub struct Regex {
    source: String,
    flags_str: String,
    flags: Flags,
    prog: Vec<Inst>,
    classes: Vec<CharClass>,
    /// Number of capturing groups (excluding the whole match).
    n_groups: usize,
    /// Group names and their indices.
    names: Arc<Vec<(String, usize)>>,
    /// Number of loop registers used by the program.
    n_regs: usize,
    /// If every match must start with one of these two chars (used to skip ahead quickly): the first char, or its
    /// lowercase/uppercase ASCII forms with the i flag.
    first_chars: Option<(char, char)>,
}

/// The result of a successful match (`RegExpExecArray`). Owns its strings.
#[derive(Clone, Debug)]
pub struct Match {
    /// Byte offset of the start of the match in the searched string (`m.index`).
    pub start: usize,
    /// Byte offset of the end of the match in the searched string.
    pub end: usize,
    groups: Vec<Option<String>>,
    ranges: Vec<Option<(usize, usize)>>,
    names: Arc<Vec<(String, usize)>>,
}

impl Match {
    /// `m[0]`
    pub fn as_str(&self) -> &str {
        self.groups[0].as_deref().expect("group 0 of a match is always defined")
    }
    /// `m[i]` (None = undefined: group that did not participate, or index out of range).
    pub fn group(&self, i: usize) -> Option<&str> {
        self.groups.get(i).and_then(|g| g.as_deref())
    }
    /// `m.groups.name` (None = undefined).
    pub fn named(&self, name: &str) -> Option<&str> {
        let (_, i) = self.names.iter().find(|(n, _)| n == name)?;
        self.group(*i)
    }
    /// Number of capturing groups, excluding the whole match (JS `m.length - 1`).
    pub fn group_count(&self) -> usize {
        self.groups.len() - 1
    }
    /// `m.indices[i]` (d flag; always available here): byte range of group `i` (0 = whole match).
    pub fn group_range(&self, i: usize) -> Option<(usize, usize)> {
        self.ranges.get(i).copied().flatten()
    }
    /// `[...m]`: all groups, including the whole match at index 0.
    pub fn to_vec(&self) -> Vec<Option<String>> {
        self.groups.clone()
    }
}

impl Regex {
    /// `new RegExp(pattern, flags)`. Panics on invalid or unsupported syntax / flags.
    pub fn new(pattern: &str, flags: &str) -> Regex {
        let mut f = Flags::default();
        for c in flags.chars() {
            let slot: &mut bool = match c {
                'd' => &mut f.has_indices,
                'g' => &mut f.global,
                'i' => &mut f.ignore_case,
                'm' => &mut f.multiline,
                's' => &mut f.dot_all,
                'u' => &mut f.unicode,
                'v' => &mut f.unicode_sets,
                'y' => &mut f.sticky,
                _ => panic!("Invalid flags supplied to RegExp constructor '{}'", flags),
            };
            if *slot {
                panic!("Invalid flags supplied to RegExp constructor '{}'", flags);
            }
            *slot = true;
        }
        if f.unicode && f.unicode_sets {
            panic!("Invalid flags supplied to RegExp constructor '{}'", flags);
        }
        let chars: Vec<char> = pattern.chars().collect();
        let (total_groups, has_named_groups) = prescan_groups(&chars, f.unicode_sets);
        let mut parser = Parser {
            chars,
            pos: 0,
            pattern,
            flags,
            unicode: f.unicode || f.unicode_sets,
            vmode: f.unicode_sets,
            total_groups,
            has_named_groups,
            group_index: 0,
            names: Vec::new(),
            classes: Vec::new(),
        };
        let root = parser.parse_disjunction();
        if parser.pos < parser.chars.len() {
            parser.err("Unmatched ')'");
        }
        let (prog, n_regs) = {
            let mut c = Compiler {
                prog: Vec::new(),
                n_regs: 0,
                ignore_case: f.ignore_case,
                dot_all: f.dot_all,
                names: &parser.names,
                pattern,
                flags,
            };
            c.emit(Inst::Save(0));
            c.compile(&root, false);
            c.emit(Inst::Save(1));
            c.emit(Inst::Match);
            (c.prog, c.n_regs)
        };
        //With the i flag, an ASCII char only matches its ASCII lowercase/uppercase forms (`canonicalize` never maps a
        //non-ASCII char to ASCII, like the JS Canonicalize), so the prefilter stays exact.
        let first = match first_char(&root) {
            Some(c) if f.ignore_case => {
                if c.is_ascii() {
                    Some((c.to_ascii_lowercase(), c.to_ascii_uppercase()))
                } else {
                    None
                }
            }
            Some(c) => Some((c, c)),
            None => None,
        };
        Regex {
            source: pattern.to_string(),
            flags_str: flags.to_string(),
            flags: f,
            prog,
            classes: parser.classes,
            n_groups: parser.group_index,
            names: Arc::new(parser.names),
            n_regs,
            first_chars: first,
        }
    }

    /// Escapes the regex metacharacters `.*+?^${}()|[]\` of `s` (like `s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")`).
    pub fn escape(s: &str) -> String {
        let mut out = String::with_capacity(s.len() + 8);
        for c in s.chars() {
            if matches!(c, '.' | '*' | '+' | '?' | '^' | '$' | '{' | '}' | '(' | ')' | '|' | '[' | ']' | '\\') {
                out.push('\\');
            }
            out.push(c);
        }
        out
    }

    /// `re.source`
    pub fn source(&self) -> &str {
        &self.source
    }
    /// `re.flags` (as given to the constructor)
    pub fn flags(&self) -> &str {
        &self.flags_str
    }
    pub fn is_global(&self) -> bool {
        self.flags.global
    }
    pub fn is_sticky(&self) -> bool {
        self.flags.sticky
    }
    pub fn is_ignore_case(&self) -> bool {
        self.flags.ignore_case
    }
    pub fn has_indices(&self) -> bool {
        self.flags.has_indices
    }
    /// Number of capturing groups.
    pub fn captures_len(&self) -> usize {
        self.n_groups
    }

    /// `re.test(s)`: searches from 0 (ignoring lastIndex); a sticky regex must match at 0.
    pub fn test(&self, s: &str) -> bool {
        self.search_caps(s, 0, self.flags.sticky).is_some()
    }

    /// `s.match(re)` without g / `re.exec(s)` from index 0.
    pub fn find(&self, s: &str) -> Option<Match> {
        self.exec_internal(s, 0, self.flags.sticky)
    }

    /// `re.exec(s)` with `re.lastIndex = pos` (byte offset): searches from `pos`, or only at `pos` if sticky.
    /// None if `pos > s.len()`. Panics if `pos` is not a char boundary.
    pub fn exec_at(&self, s: &str, pos: usize) -> Option<Match> {
        self.exec_internal(s, pos, self.flags.sticky)
    }

    /// `[...s.matchAll(re)]` / `s.match(re)` with g: all successive matches (an empty match advances by one char).
    /// A sticky regex stops at the first position where it does not match.
    pub fn find_all(&self, s: &str) -> Vec<Match> {
        let mut out = Vec::new();
        let mut pos = 0;
        while pos <= s.len() {
            let m = match self.exec_internal(s, pos, self.flags.sticky) {
                Some(m) => m,
                None => break,
            };
            pos = if m.end == m.start { advance(s, m.end) } else { m.end };
            out.push(m);
        }
        out
    }

    /// `s.search(re)`: byte index of the first match.
    pub fn search(&self, s: &str) -> Option<usize> {
        self.search_caps(s, 0, self.flags.sticky).map(|caps| caps[0].expect("group 0 of a match is always defined"))
    }

    /// `s.replace(re, replacement)`: every match if the regex has the g flag, else the first one.
    /// Replacement patterns: `$1`..`$99`, `$<name>`, `$&`, `$$`, `` $` ``, `$'`.
    pub fn replace(&self, s: &str, replacement: &str) -> String {
        self.replace_with(s, |m: &Match| self.expand(m, s, replacement))
    }

    /// `s.replace(re, fn)`: every match if the regex has the g flag, else the first one.
    pub fn replace_fn(&self, s: &str, f: impl FnMut(&Match) -> String) -> String {
        self.replace_with(s, f)
    }

    /// `s.split(re)`: captured groups are included in the result (undefined groups give "").
    pub fn split(&self, s: &str) -> Vec<String> {
        let mut out = Vec::new();
        let size = s.len();
        if size == 0 {
            if self.search_caps(s, 0, true).is_some() {
                return out;
            }
            out.push(String::new());
            return out;
        }
        //Equivalent of the spec's loop of sticky matches at q = p, p+1, ...: searching from q finds the first q' >= q
        //where a sticky match would succeed, with the same match.
        let mut p = 0;
        let mut q = 0;
        while q < size {
            let m = match self.exec_internal(s, q, false) {
                Some(m) => m,
                None => break,
            };
            if m.start >= size {
                break;
            }
            let e = m.end.min(size);
            if e == p {
                //Empty match at the end of the previous split: try again one char further.
                q = advance(s, m.start);
                continue;
            }
            out.push(s[p..m.start].to_string());
            for i in 1..=self.n_groups {
                out.push(m.group(i).unwrap_or("").to_string());
            }
            p = e;
            q = p;
        }
        out.push(s[p..].to_string());
        out
    }

    fn replace_with<F: FnMut(&Match) -> String>(&self, s: &str, mut f: F) -> String {
        let mut out = String::with_capacity(s.len());
        let mut last = 0;
        if self.flags.global {
            for m in self.find_all(s) {
                out.push_str(&s[last..m.start]);
                out.push_str(&f(&m));
                last = m.end;
            }
        } else if let Some(m) = self.find(s) {
            out.push_str(&s[..m.start]);
            out.push_str(&f(&m));
            last = m.end;
        }
        out.push_str(&s[last..]);
        out
    }

    fn expand(&self, m: &Match, s: &str, replacement: &str) -> String {
        let caps: Vec<Option<&str>> = (1..=self.n_groups).map(|i| m.group(i)).collect();
        if self.names.is_empty() {
            js::get_substitution(m.as_str(), s, m.start, &caps, None, replacement)
        } else {
            let lookup: &dyn Fn(&str) -> Option<String> = &|name: &str| m.named(name).map(|x| x.to_string());
            js::get_substitution(m.as_str(), s, m.start, &caps, Some(lookup), replacement)
        }
    }

    fn exec_internal(&self, s: &str, pos: usize, sticky: bool) -> Option<Match> {
        let caps = self.search_caps(s, pos, sticky)?;
        Some(self.make_match(s, &caps))
    }

    /// Finds the first match starting at or after `pos` (exactly at `pos` if sticky) and returns its capture slots.
    fn search_caps(&self, s: &str, pos: usize, sticky: bool) -> Option<Vec<Option<usize>>> {
        if pos > s.len() {
            return None;
        }
        if !s.is_char_boundary(pos) {
            panic!("Regex: position {} is not a char boundary of the searched string", pos);
        }
        let mut caps: Vec<Option<usize>> = vec![None; (self.n_groups + 1) * 2];
        let mut regs: Vec<usize> = vec![0; self.n_regs];
        //Reused for every start position
        let mut stack: Vec<Bt> = Vec::new();
        let mut start = pos;
        loop {
            if !sticky {
                if let Some((a, b)) = self.first_chars {
                    match s[start..].find(|c: char| c == a || c == b) {
                        Some(off) => start += off,
                        None => return None,
                    }
                }
            }
            if self.run_with_stack(s, 0, start, &mut caps, &mut regs, &mut stack) {
                return Some(caps);
            }
            if sticky || start >= s.len() {
                return None;
            }
            start = next_boundary(s, start);
        }
    }

    fn make_match(&self, s: &str, caps: &[Option<usize>]) -> Match {
        let n = self.n_groups + 1;
        let mut groups = Vec::with_capacity(n);
        let mut ranges = Vec::with_capacity(n);
        for i in 0..n {
            match (caps[2 * i], caps[2 * i + 1]) {
                (Some(a), Some(b)) => {
                    let (a, b) = if a <= b { (a, b) } else { (b, a) };
                    groups.push(Some(s[a..b].to_string()));
                    ranges.push(Some((a, b)));
                }
                _ => {
                    groups.push(None);
                    ranges.push(None);
                }
            }
        }
        let (start, end) = ranges[0].expect("group 0 of a match is always defined");
        Match { start, end, groups, ranges, names: self.names.clone() }
    }
}

// =====================================================================================================================
// Character helpers
// =====================================================================================================================

fn is_line_terminator(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

fn is_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// JS Canonicalize for non-unicode case-insensitive matching: simple uppercase mapping, except that a non-ASCII char
/// never maps to an ASCII one and multi-char uppercase mappings are ignored.
fn canonicalize(c: char) -> char {
    if c.is_ascii() {
        return c.to_ascii_uppercase();
    }
    let mut up = c.to_uppercase();
    match (up.next(), up.next()) {
        (Some(u), None) => {
            if (u as u32) < 128 {
                c
            } else {
                u
            }
        }
        _ => c,
    }
}

/// The char, its canonical form, and the lowercase of the canonical form (if it canonicalizes back to it).
fn case_variants(c: char) -> [char; 3] {
    let u = canonicalize(c);
    let mut l = u;
    let mut lower = u.to_lowercase();
    if let (Some(x), None) = (lower.next(), lower.next()) {
        if canonicalize(x) == u {
            l = x;
        }
    }
    [c, u, l]
}

fn next_boundary(s: &str, pos: usize) -> usize {
    pos + s[pos..].chars().next().expect("next_boundary at the end of the string").len_utf8()
}

fn prev_boundary(s: &str, pos: usize) -> usize {
    pos - s[..pos].chars().next_back().expect("prev_boundary at the start of the string").len_utf8()
}

/// AdvanceStringIndex: next char boundary, or `pos + 1` at the end of the string.
fn advance(s: &str, pos: usize) -> usize {
    match s[pos..].chars().next() {
        Some(c) => pos + c.len_utf8(),
        None => pos + 1,
    }
}

// =====================================================================================================================
// Character classes
// =====================================================================================================================

#[derive(Clone, Copy, Debug, PartialEq)]
enum Prop {
    Letter,
    Uppercase,
    Lowercase,
    Number,
    Separator,
    SpaceSeparator,
    LineSeparator,
    ParagraphSeparator,
    Other,
    Control,
    Format,
    PrivateUse,
    Surrogate,
    WhiteSpace,
    Any,
    Ascii,
}

fn is_space_separator(u: u32) -> bool {
    matches!(u, 0x20 | 0xA0 | 0x1680 | 0x2000..=0x200A | 0x202F | 0x205F | 0x3000)
}

fn is_control(u: u32) -> bool {
    u <= 0x1F || (0x7F..=0x9F).contains(&u)
}

fn is_format(u: u32) -> bool {
    matches!(
        u,
        0xAD | 0x600..=0x605
            | 0x61C
            | 0x6DD
            | 0x70F
            | 0x890..=0x891
            | 0x8E2
            | 0x180E
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x2064
            | 0x2066..=0x206F
            | 0xFEFF
            | 0xFFF9..=0xFFFB
            | 0x110BD
            | 0x110CD
            | 0x13430..=0x1343F
            | 0x1BCA0..=0x1BCA3
            | 0x1D173..=0x1D17A
            | 0xE0001
            | 0xE0020..=0xE007F
    )
}

fn is_private_use(u: u32) -> bool {
    (0xE000..=0xF8FF).contains(&u) || (0xF0000..=0xFFFFD).contains(&u) || (0x100000..=0x10FFFD).contains(&u)
}

fn prop_matches(p: Prop, c: char) -> bool {
    let u = c as u32;
    match p {
        Prop::Letter => c.is_alphabetic(),
        Prop::Uppercase => c.is_uppercase(),
        Prop::Lowercase => c.is_lowercase(),
        Prop::Number => c.is_numeric(),
        Prop::Separator => is_space_separator(u) || u == 0x2028 || u == 0x2029,
        Prop::SpaceSeparator => is_space_separator(u),
        Prop::LineSeparator => u == 0x2028,
        Prop::ParagraphSeparator => u == 0x2029,
        Prop::Other => is_control(u) || is_format(u) || is_private_use(u),
        Prop::Control => is_control(u),
        Prop::Format => is_format(u),
        Prop::PrivateUse => is_private_use(u),
        //Surrogates cannot appear in a Rust string.
        Prop::Surrogate => false,
        Prop::WhiteSpace => c.is_whitespace(),
        Prop::Any => true,
        Prop::Ascii => u < 0x80,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Builtin {
    Digit,
    Word,
    Space,
    Prop(Prop),
}

fn builtin_matches(b: Builtin, c: char) -> bool {
    match b {
        Builtin::Digit => c.is_ascii_digit(),
        Builtin::Word => is_word_char(c),
        Builtin::Space => js::is_js_whitespace(c),
        Builtin::Prop(p) => prop_matches(p, c),
    }
}

#[derive(Clone, Debug)]
enum ClassItem {
    /// A code point (may be a lone surrogate, which never matches).
    Char(u32),
    Range(u32, u32),
    /// A class escape (`\d`, `\p{L}`...), negated if the bool is true.
    Builtin(Builtin, bool),
    /// A nested class (v flag).
    Nested(Box<CharClass>),
}

impl ClassItem {
    fn matches(&self, c: char) -> bool {
        let u = c as u32;
        match self {
            ClassItem::Char(x) => *x == u,
            ClassItem::Range(a, b) => *a <= u && u <= *b,
            ClassItem::Builtin(b, negated) => builtin_matches(*b, c) != *negated,
            ClassItem::Nested(cls) => cls.matches(c),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum SetOp {
    Union,
    Intersection,
    Subtraction,
}

#[derive(Clone, Debug)]
struct CharClass {
    negated: bool,
    op: SetOp,
    items: Vec<ClassItem>,
}

impl CharClass {
    fn never() -> CharClass {
        CharClass { negated: false, op: SetOp::Union, items: Vec::new() }
    }
    fn single(item: ClassItem) -> CharClass {
        CharClass { negated: false, op: SetOp::Union, items: vec![item] }
    }
    /// Membership, ignoring this class's own negation.
    fn contains(&self, c: char) -> bool {
        match self.op {
            SetOp::Union => self.items.iter().any(|it| it.matches(c)),
            SetOp::Intersection => !self.items.is_empty() && self.items.iter().all(|it| it.matches(c)),
            SetOp::Subtraction => match self.items.split_first() {
                Some((first, rest)) => first.matches(c) && !rest.iter().any(|it| it.matches(c)),
                None => false,
            },
        }
    }
    fn matches(&self, c: char) -> bool {
        self.contains(c) != self.negated
    }
}

// =====================================================================================================================
// Parser
// =====================================================================================================================

#[derive(Debug)]
enum Node {
    Empty,
    Char(char),
    Dot,
    Class(usize),
    LineStart,
    LineEnd,
    /// `\b`, or `\B` if true.
    WordBoundary(bool),
    /// A group, capturing if the index is Some.
    Group(Box<Node>, Option<usize>),
    Look { node: Box<Node>, ahead: bool, negate: bool },
    Backref(usize),
    NamedBackref(String),
    /// `max == usize::MAX` means unbounded.
    Repeat { node: Box<Node>, min: usize, max: usize, greedy: bool },
    Concat(Vec<Node>),
    Alt(Vec<Node>),
}

/// Result of parsing an escape: a single code point, or a class escape.
enum Esc {
    Char(u32),
    Item(ClassItem),
}

impl Esc {
    fn into_item(self) -> ClassItem {
        match self {
            Esc::Char(c) => ClassItem::Char(c),
            Esc::Item(i) => i,
        }
    }
}

/// Counts the capturing groups of the pattern (needed to tell backreferences from legacy octal escapes) and
/// whether there are named groups.
fn prescan_groups(chars: &[char], vmode: bool) -> (usize, bool) {
    let mut count = 0;
    let mut has_named = false;
    let mut class_depth = 0usize;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' {
            i += 2;
            continue;
        }
        if class_depth > 0 {
            if c == ']' {
                class_depth -= 1;
            } else if c == '[' && vmode {
                class_depth += 1;
            }
        } else if c == '[' {
            class_depth = 1;
        } else if c == '(' {
            if chars.get(i + 1).copied() != Some('?') {
                count += 1;
            } else if chars.get(i + 2).copied() == Some('<') && !matches!(chars.get(i + 3).copied(), Some('=') | Some('!')) {
                count += 1;
                has_named = true;
            }
        }
        i += 1;
    }
    (count, has_named)
}

struct Parser<'a> {
    chars: Vec<char>,
    pos: usize,
    pattern: &'a str,
    flags: &'a str,
    /// u or v flag
    unicode: bool,
    /// v flag
    vmode: bool,
    total_groups: usize,
    has_named_groups: bool,
    group_index: usize,
    names: Vec<(String, usize)>,
    classes: Vec<CharClass>,
}

impl<'a> Parser<'a> {
    fn err(&self, msg: &str) -> ! {
        panic!("Invalid regular expression: /{}/{}: {}", self.pattern, self.flags, msg)
    }
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }
    fn peek_at(&self, off: usize) -> Option<char> {
        self.chars.get(self.pos + off).copied()
    }
    fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(c) {
            self.pos += 1;
            true
        } else {
            false
        }
    }
    fn looking_at(&self, s: &str) -> bool {
        s.chars().enumerate().all(|(i, c)| self.peek_at(i) == Some(c))
    }
    fn add_class(&mut self, c: CharClass) -> usize {
        self.classes.push(c);
        self.classes.len() - 1
    }
    fn new_group(&mut self) -> usize {
        self.group_index += 1;
        self.group_index
    }

    fn parse_disjunction(&mut self) -> Node {
        let mut alts = vec![self.parse_alternative()];
        while self.eat('|') {
            alts.push(self.parse_alternative());
        }
        if alts.len() == 1 {
            alts.pop().unwrap()
        } else {
            Node::Alt(alts)
        }
    }

    fn parse_alternative(&mut self) -> Node {
        let mut items = Vec::new();
        while let Some(c) = self.peek() {
            if c == '|' || c == ')' {
                break;
            }
            items.push(self.parse_term());
        }
        match items.len() {
            0 => Node::Empty,
            1 => items.pop().unwrap(),
            _ => Node::Concat(items),
        }
    }

    fn parse_term(&mut self) -> Node {
        let c = self.peek().expect("parse_term called at the end of the pattern");
        let (atom, quantifiable) = match c {
            '^' => {
                self.pos += 1;
                (Node::LineStart, false)
            }
            '$' => {
                self.pos += 1;
                (Node::LineEnd, false)
            }
            '\\' if self.peek_at(1) == Some('b') => {
                self.pos += 2;
                (Node::WordBoundary(false), false)
            }
            '\\' if self.peek_at(1) == Some('B') => {
                self.pos += 2;
                (Node::WordBoundary(true), false)
            }
            '\\' => {
                self.pos += 1;
                (self.parse_atom_escape(), true)
            }
            '(' => self.parse_group(),
            '.' => {
                self.pos += 1;
                (Node::Dot, true)
            }
            '[' => {
                self.pos += 1;
                let cls = if self.vmode { self.parse_class_v() } else { self.parse_class() };
                (Node::Class(self.add_class(cls)), true)
            }
            '*' | '+' | '?' => self.err("Nothing to repeat"),
            '{' => {
                if self.unicode {
                    self.err("Lone quantifier brackets");
                }
                if self.read_braces().is_some() {
                    self.err("Nothing to repeat");
                }
                self.pos += 1;
                (Node::Char('{'), true)
            }
            '}' | ']' => {
                if self.unicode {
                    self.err("Lone quantifier brackets");
                }
                self.pos += 1;
                (Node::Char(c), true)
            }
            _ => {
                self.pos += 1;
                (Node::Char(c), true)
            }
        };
        if !quantifiable {
            match self.peek() {
                Some('*') | Some('+') | Some('?') => self.err("Nothing to repeat"),
                Some('{') if self.read_braces().is_some() => self.err("Nothing to repeat"),
                _ => {}
            }
            return atom;
        }
        self.parse_quantifier(atom)
    }

    /// Reads a decimal number starting at index `i`: returns (value, index after the digits).
    fn read_decimal(&self, mut i: usize) -> Option<(usize, usize)> {
        let start = i;
        let mut v: usize = 0;
        while let Some(d) = self.chars.get(i).and_then(|c| c.to_digit(10)) {
            v = v.saturating_mul(10).saturating_add(d as usize);
            i += 1;
        }
        if i == start {
            None
        } else {
            Some((v, i))
        }
    }

    /// If a `{n}`, `{n,}` or `{n,m}` quantifier starts at the current position, returns (min, max, length).
    fn read_braces(&self) -> Option<(usize, usize, usize)> {
        if self.peek() != Some('{') {
            return None;
        }
        let (min, mut i) = self.read_decimal(self.pos + 1)?;
        let max;
        if self.chars.get(i).copied() == Some(',') {
            i += 1;
            match self.read_decimal(i) {
                Some((m, j)) => {
                    max = m;
                    i = j;
                }
                None => max = usize::MAX,
            }
        } else {
            max = min;
        }
        if self.chars.get(i).copied() != Some('}') {
            return None;
        }
        Some((min, max, i + 1 - self.pos))
    }

    fn parse_quantifier(&mut self, atom: Node) -> Node {
        let (min, max) = match self.peek() {
            Some('*') => {
                self.pos += 1;
                (0, usize::MAX)
            }
            Some('+') => {
                self.pos += 1;
                (1, usize::MAX)
            }
            Some('?') => {
                self.pos += 1;
                (0, 1)
            }
            Some('{') => match self.read_braces() {
                Some((mn, mx, len)) => {
                    self.pos += len;
                    if mn > mx {
                        self.err("numbers out of order in {} quantifier");
                    }
                    (mn, mx)
                }
                None => {
                    if self.unicode {
                        self.err("Incomplete quantifier");
                    }
                    //Annex B: '{' that does not start a quantifier is a literal (parsed as the next term).
                    return atom;
                }
            },
            _ => return atom,
        };
        let greedy = !self.eat('?');
        Node::Repeat { node: Box::new(atom), min, max, greedy }
    }

    fn expect_group_end(&mut self) {
        if !self.eat(')') {
            self.err("Unterminated group");
        }
    }

    fn parse_group_name(&mut self) -> String {
        let start = self.pos;
        while let Some(c) = self.peek() {
            if c == '>' {
                break;
            }
            if !(c.is_alphanumeric() || c == '_' || c == '$') {
                self.err("Invalid capture group name");
            }
            self.pos += 1;
        }
        if self.peek() != Some('>') || self.pos == start {
            self.err("Invalid capture group name");
        }
        let name: String = self.chars[start..self.pos].iter().collect();
        self.pos += 1;
        name
    }

    /// Parses a group starting at '('. Returns the node and whether it can be quantified.
    fn parse_group(&mut self) -> (Node, bool) {
        self.pos += 1;
        if !self.eat('?') {
            let idx = self.new_group();
            let inner = self.parse_disjunction();
            self.expect_group_end();
            return (Node::Group(Box::new(inner), Some(idx)), true);
        }
        match self.peek() {
            Some(':') => {
                self.pos += 1;
                let inner = self.parse_disjunction();
                self.expect_group_end();
                (Node::Group(Box::new(inner), None), true)
            }
            Some(c @ ('=' | '!')) => {
                self.pos += 1;
                let inner = self.parse_disjunction();
                self.expect_group_end();
                //Annex B: lookaheads are quantifiable without the u flag.
                (Node::Look { node: Box::new(inner), ahead: true, negate: c == '!' }, !self.unicode)
            }
            Some('<') if matches!(self.peek_at(1), Some('=') | Some('!')) => {
                let negate = self.peek_at(1) == Some('!');
                self.pos += 2;
                let inner = self.parse_disjunction();
                self.expect_group_end();
                (Node::Look { node: Box::new(inner), ahead: false, negate }, false)
            }
            Some('<') => {
                self.pos += 1;
                let name = self.parse_group_name();
                if self.names.iter().any(|(n, _)| *n == name) {
                    self.err("Duplicate capture group name");
                }
                let idx = self.new_group();
                self.names.push((name, idx));
                let inner = self.parse_disjunction();
                self.expect_group_end();
                (Node::Group(Box::new(inner), Some(idx)), true)
            }
            _ => self.err("Invalid group"),
        }
    }

    /// Escape outside of a class; `self.pos` is just after the backslash.
    fn parse_atom_escape(&mut self) -> Node {
        let c = match self.peek() {
            Some(c) => c,
            None => self.err("\\ at end of pattern"),
        };
        if ('1'..='9').contains(&c) {
            let (n, end) = self.read_decimal(self.pos).expect("a digit was peeked");
            if n <= self.total_groups {
                self.pos = end;
                return Node::Backref(n);
            }
            if self.unicode {
                self.err("Invalid escape");
            }
            //Annex B: legacy octal escape or identity escape.
            let code = self.parse_legacy_octal();
            return self.char_node(code);
        }
        if c == 'k' {
            if self.unicode || self.has_named_groups {
                self.pos += 1;
                if !self.eat('<') {
                    self.err("Invalid named reference");
                }
                let name = self.parse_group_name();
                return Node::NamedBackref(name);
            }
            self.pos += 1;
            return Node::Char('k');
        }
        match self.parse_escape(false) {
            Esc::Char(v) => self.char_node(v),
            Esc::Item(item) => Node::Class(self.add_class(CharClass::single(item))),
        }
    }

    fn char_node(&mut self, v: u32) -> Node {
        match char::from_u32(v) {
            Some(ch) => Node::Char(ch),
            //Lone surrogate: can never match in a Rust string.
            None => Node::Class(self.add_class(CharClass::never())),
        }
    }

    /// Annex B LegacyOctalEscapeSequence at the current position (a digit): up to 3 octal digits with a value up
    /// to 0o377; '8' and '9' are identity escapes.
    fn parse_legacy_octal(&mut self) -> u32 {
        let c = self.peek().expect("parse_legacy_octal called at the end of the pattern");
        if c == '8' || c == '9' {
            self.pos += 1;
            return c as u32;
        }
        let mut v = 0u32;
        let mut n = 0;
        while n < 3 {
            match self.peek().and_then(|d| d.to_digit(8)) {
                Some(d) => {
                    let nv = v * 8 + d;
                    if nv > 0o377 {
                        break;
                    }
                    v = nv;
                    self.pos += 1;
                    n += 1;
                }
                None => break,
            }
        }
        v
    }

    /// Reads exactly `n` hex digits (consumed only if all are present).
    fn read_hex(&mut self, n: usize) -> Option<u32> {
        let mut v = 0u32;
        for i in 0..n {
            let d = self.peek_at(i)?.to_digit(16)?;
            v = v * 16 + d;
        }
        self.pos += n;
        Some(v)
    }

    /// After `\u`.
    fn parse_unicode_escape(&mut self) -> Esc {
        if self.unicode && self.peek() == Some('{') {
            let start = self.pos + 1;
            let mut i = start;
            let mut v: u32 = 0;
            while let Some(d) = self.chars.get(i).and_then(|c| c.to_digit(16)) {
                v = v.saturating_mul(16).saturating_add(d);
                i += 1;
            }
            if i == start || self.chars.get(i).copied() != Some('}') || v > 0x10FFFF {
                self.err("Invalid Unicode escape");
            }
            self.pos = i + 1;
            return Esc::Char(v);
        }
        match self.read_hex(4) {
            Some(hi) => {
                if (0xD800..0xDC00).contains(&hi) && self.peek() == Some('\\') && self.peek_at(1) == Some('u') {
                    let save = self.pos;
                    self.pos += 2;
                    match self.read_hex(4) {
                        Some(lo) if (0xDC00..0xE000).contains(&lo) => {
                            return Esc::Char(0x10000 + ((hi - 0xD800) << 10) + (lo - 0xDC00));
                        }
                        _ => self.pos = save,
                    }
                }
                Esc::Char(hi)
            }
            None => {
                if self.unicode {
                    self.err("Invalid Unicode escape");
                }
                Esc::Char('u' as u32)
            }
        }
    }

    fn parse_property(&mut self) -> Prop {
        if !self.eat('{') {
            self.err("Invalid property name");
        }
        let start = self.pos;
        while let Some(c) = self.peek() {
            if c == '}' {
                break;
            }
            self.pos += 1;
        }
        if self.peek() != Some('}') {
            self.err("Invalid property name");
        }
        let name: String = self.chars[start..self.pos].iter().collect();
        self.pos += 1;
        let value: String = match name.split_once('=') {
            Some((k, v)) if k == "General_Category" || k == "gc" => v.to_string(),
            Some(_) => self.err(&format!("Unsupported property name '{}' in the Rust port", name)),
            None => name.clone(),
        };
        match value.as_str() {
            "L" | "Letter" | "Alphabetic" | "Alpha" => Prop::Letter,
            "Lu" | "Uppercase_Letter" | "Uppercase" | "Upper" => Prop::Uppercase,
            "Ll" | "Lowercase_Letter" | "Lowercase" | "Lower" => Prop::Lowercase,
            "N" | "Number" => Prop::Number,
            "Z" | "Separator" => Prop::Separator,
            "Zs" | "Space_Separator" => Prop::SpaceSeparator,
            "Zl" | "Line_Separator" => Prop::LineSeparator,
            "Zp" | "Paragraph_Separator" => Prop::ParagraphSeparator,
            "C" | "Other" => Prop::Other,
            "Cc" | "Control" | "cntrl" => Prop::Control,
            "Cf" | "Format" => Prop::Format,
            "Co" | "Private_Use" => Prop::PrivateUse,
            "Cs" | "Surrogate" => Prop::Surrogate,
            "White_Space" | "space" => Prop::WhiteSpace,
            "Any" => Prop::Any,
            "ASCII" => Prop::Ascii,
            _ => self.err(&format!("Unsupported property name '{}' in the Rust port", name)),
        }
    }

    /// Parses an escape sequence (shared by atoms and classes); `self.pos` is just after the backslash.
    fn parse_escape(&mut self, in_class: bool) -> Esc {
        let c = match self.peek() {
            Some(c) => c,
            None => self.err("\\ at end of pattern"),
        };
        self.pos += 1;
        match c {
            'd' => Esc::Item(ClassItem::Builtin(Builtin::Digit, false)),
            'D' => Esc::Item(ClassItem::Builtin(Builtin::Digit, true)),
            'w' => Esc::Item(ClassItem::Builtin(Builtin::Word, false)),
            'W' => Esc::Item(ClassItem::Builtin(Builtin::Word, true)),
            's' => Esc::Item(ClassItem::Builtin(Builtin::Space, false)),
            'S' => Esc::Item(ClassItem::Builtin(Builtin::Space, true)),
            'p' | 'P' if self.unicode => {
                let prop = self.parse_property();
                Esc::Item(ClassItem::Builtin(Builtin::Prop(prop), c == 'P'))
            }
            'n' => Esc::Char(0x0A),
            'r' => Esc::Char(0x0D),
            't' => Esc::Char(0x09),
            'v' => Esc::Char(0x0B),
            'f' => Esc::Char(0x0C),
            'b' if in_class => Esc::Char(0x08),
            '0' if !matches!(self.peek(), Some('0'..='9')) => Esc::Char(0),
            '0'..='9' => {
                if self.unicode {
                    self.err("Invalid decimal escape");
                }
                self.pos -= 1;
                Esc::Char(self.parse_legacy_octal())
            }
            'c' => match self.peek() {
                Some(l) if l.is_ascii_alphabetic() || (in_class && !self.unicode && (l.is_ascii_digit() || l == '_')) => {
                    self.pos += 1;
                    Esc::Char(l as u32 % 32)
                }
                _ => {
                    if self.unicode {
                        self.err("Invalid unicode escape");
                    }
                    //Annex B: "\c" not followed by a control letter matches a backslash ('c' is parsed next).
                    self.pos -= 1;
                    Esc::Char('\\' as u32)
                }
            },
            'x' => match self.read_hex(2) {
                Some(v) => Esc::Char(v),
                None => {
                    if self.unicode {
                        self.err("Invalid escape");
                    }
                    Esc::Char('x' as u32)
                }
            },
            'u' => self.parse_unicode_escape(),
            _ => {
                if self.unicode && (c.is_alphanumeric() || c == '_') {
                    self.err("Invalid escape");
                }
                Esc::Char(c as u32)
            }
        }
    }

    fn parse_class_atom(&mut self) -> Esc {
        let c = match self.peek() {
            Some(c) => c,
            None => self.err("Unterminated character class"),
        };
        self.pos += 1;
        if c == '\\' {
            self.parse_escape(true)
        } else {
            Esc::Char(c as u32)
        }
    }

    /// Character class without the v flag; `self.pos` is just after '['.
    fn parse_class(&mut self) -> CharClass {
        let negated = self.eat('^');
        let mut items = Vec::new();
        loop {
            match self.peek() {
                None => self.err("Unterminated character class"),
                Some(']') => {
                    self.pos += 1;
                    break;
                }
                Some(_) => {}
            }
            let first = self.parse_class_atom();
            if self.peek() == Some('-') && matches!(self.peek_at(1), Some(c) if c != ']') {
                self.pos += 1;
                let second = self.parse_class_atom();
                match (first, second) {
                    (Esc::Char(a), Esc::Char(b)) => {
                        if a > b {
                            self.err("Range out of order in character class");
                        }
                        items.push(ClassItem::Range(a, b));
                    }
                    (first, second) => {
                        if self.unicode {
                            self.err("Invalid character class");
                        }
                        //Annex B: a class escape in a range makes the '-' literal.
                        items.push(first.into_item());
                        items.push(ClassItem::Char('-' as u32));
                        items.push(second.into_item());
                    }
                }
            } else {
                items.push(first.into_item());
            }
        }
        CharClass { negated, op: SetOp::Union, items }
    }

    /// Character class with the v flag (nested classes, `&&`, `--`); `self.pos` is just after '['.
    fn parse_class_v(&mut self) -> CharClass {
        let negated = self.eat('^');
        let mut items: Vec<ClassItem> = Vec::new();
        let mut op = SetOp::Union;
        loop {
            let c = match self.peek() {
                Some(c) => c,
                None => self.err("Unterminated character class"),
            };
            if c == ']' {
                self.pos += 1;
                break;
            }
            if self.looking_at("&&") || self.looking_at("--") {
                let new_op = if c == '&' { SetOp::Intersection } else { SetOp::Subtraction };
                if items.is_empty() || (op != SetOp::Union && op != new_op) || (op == SetOp::Union && items.len() > 1) {
                    self.err("Invalid set operation in character class");
                }
                op = new_op;
                self.pos += 2;
                continue;
            }
            if c == '[' {
                self.pos += 1;
                let nested = self.parse_class_v();
                items.push(ClassItem::Nested(Box::new(nested)));
                continue;
            }
            if c == '\\' && self.peek_at(1) == Some('q') {
                self.err("\\q{...} is not supported in the Rust port");
            }
            let first = self.parse_class_atom();
            if self.peek() == Some('-') && !self.looking_at("--") && matches!(self.peek_at(1), Some(c2) if c2 != ']') {
                self.pos += 1;
                let second = self.parse_class_atom();
                match (first, second) {
                    (Esc::Char(a), Esc::Char(b)) => {
                        if a > b {
                            self.err("Range out of order in character class");
                        }
                        items.push(ClassItem::Range(a, b));
                    }
                    _ => self.err("Invalid character class"),
                }
            } else {
                items.push(first.into_item());
            }
        }
        CharClass { negated, op, items }
    }
}

// =====================================================================================================================
// Compiler
// =====================================================================================================================

/// A single-character matcher.
#[derive(Clone, Copy, Debug)]
enum Single {
    Char(char),
    /// Case-insensitive char (stored canonicalized).
    CharIC(char),
    /// `.` with the s flag
    Any,
    /// `.` without the s flag
    NotNewline,
    Class(usize),
}

#[derive(Clone, Debug)]
enum Inst {
    /// Matches one char (the one before the position if `back`, in lookbehinds).
    One { m: Single, back: bool },
    /// Repetition of a single-char matcher (`max == usize::MAX`: unbounded).
    Repeat { m: Single, back: bool, min: usize, max: usize, greedy: bool },
    LineStart,
    LineEnd,
    /// `\b`, or `\B` if true.
    WordBoundary(bool),
    /// Try the first target, backtrack to the second.
    Split(usize, usize),
    Jmp(usize),
    /// Stores the position in a capture slot.
    Save(usize),
    /// Resets the capture slots in `a..b` (start of a quantified iteration).
    ClearCaps(usize, usize),
    /// Stores the position in a loop register.
    Mark(usize),
    /// Fails if the position equals the register (empty iteration of a loop).
    Progress(usize),
    Backref { group: usize, back: bool },
    /// Lookaround: the body starts at the next instruction and ends with `Match`; continues at `next`.
    Look { negate: bool, next: usize },
    Match,
}

struct Compiler<'a> {
    prog: Vec<Inst>,
    n_regs: usize,
    ignore_case: bool,
    dot_all: bool,
    names: &'a [(String, usize)],
    pattern: &'a str,
    flags: &'a str,
}

/// Maximum count of a quantifier on an atom that is not a single character (the program is unrolled).
const MAX_UNROLLED_REPEAT: usize = 10000;

impl<'a> Compiler<'a> {
    fn emit(&mut self, inst: Inst) -> usize {
        self.prog.push(inst);
        self.prog.len() - 1
    }

    fn new_reg(&mut self) -> usize {
        self.n_regs += 1;
        self.n_regs - 1
    }

    fn single_of(&self, node: &Node) -> Option<Single> {
        match node {
            Node::Char(c) => Some(if self.ignore_case { Single::CharIC(canonicalize(*c)) } else { Single::Char(*c) }),
            Node::Dot => Some(if self.dot_all { Single::Any } else { Single::NotNewline }),
            Node::Class(i) => Some(Single::Class(*i)),
            _ => None,
        }
    }

    fn compile(&mut self, node: &Node, back: bool) {
        match node {
            Node::Empty => {}
            Node::Char(_) | Node::Dot | Node::Class(_) => {
                let m = self.single_of(node).expect("single-char node");
                self.emit(Inst::One { m, back });
            }
            Node::LineStart => {
                self.emit(Inst::LineStart);
            }
            Node::LineEnd => {
                self.emit(Inst::LineEnd);
            }
            Node::WordBoundary(negate) => {
                self.emit(Inst::WordBoundary(*negate));
            }
            Node::Group(inner, None) => self.compile(inner, back),
            Node::Group(inner, Some(i)) => {
                //When matching backward (lookbehind), the end of the group is reached first.
                let (first, second) = if back { (2 * i + 1, 2 * i) } else { (2 * i, 2 * i + 1) };
                self.emit(Inst::Save(first));
                self.compile(inner, back);
                self.emit(Inst::Save(second));
            }
            Node::Look { node, ahead, negate } => {
                let at = self.emit(Inst::Look { negate: *negate, next: 0 });
                self.compile(node, !*ahead);
                self.emit(Inst::Match);
                let end = self.prog.len();
                if let Inst::Look { next, .. } = &mut self.prog[at] {
                    *next = end;
                }
            }
            Node::Backref(group) => {
                self.emit(Inst::Backref { group: *group, back });
            }
            Node::NamedBackref(name) => {
                let group = match self.names.iter().find(|(n, _)| n == name) {
                    Some((_, i)) => *i,
                    None => panic!("Invalid regular expression: /{}/{}: Invalid named capture referenced", self.pattern, self.flags),
                };
                self.emit(Inst::Backref { group, back });
            }
            Node::Concat(items) => {
                if back {
                    for item in items.iter().rev() {
                        self.compile(item, back);
                    }
                } else {
                    for item in items {
                        self.compile(item, back);
                    }
                }
            }
            Node::Alt(alts) => {
                let mut jumps = Vec::new();
                for (k, alt) in alts.iter().enumerate() {
                    if k + 1 < alts.len() {
                        let split = self.emit(Inst::Split(0, 0));
                        self.compile(alt, back);
                        jumps.push(self.emit(Inst::Jmp(0)));
                        let next = self.prog.len();
                        self.prog[split] = Inst::Split(split + 1, next);
                    } else {
                        self.compile(alt, back);
                    }
                }
                let end = self.prog.len();
                for j in jumps {
                    self.prog[j] = Inst::Jmp(end);
                }
            }
            Node::Repeat { node, min, max, greedy } => self.compile_repeat(node, *min, *max, *greedy, back),
        }
    }

    /// Emits one iteration of a quantified atom (with capture reset and empty-iteration check).
    fn compile_iteration(&mut self, node: &Node, caps: Option<(usize, usize)>, check_progress: bool, back: bool) {
        let reg = if check_progress {
            let r = self.new_reg();
            self.emit(Inst::Mark(r));
            Some(r)
        } else {
            None
        };
        if let Some((a, b)) = caps {
            self.emit(Inst::ClearCaps(a, b));
        }
        self.compile(node, back);
        if let Some(r) = reg {
            self.emit(Inst::Progress(r));
        }
    }

    fn compile_repeat(&mut self, node: &Node, min: usize, max: usize, greedy: bool, back: bool) {
        if max == 0 {
            return;
        }
        if let Some(m) = self.single_of(node) {
            if min == 1 && max == 1 {
                self.emit(Inst::One { m, back });
            } else {
                self.emit(Inst::Repeat { m, back, min, max, greedy });
            }
            return;
        }
        if min > MAX_UNROLLED_REPEAT || (max != usize::MAX && max > MAX_UNROLLED_REPEAT) {
            panic!("Invalid regular expression: /{}/{}: quantifier count too large for the Rust port", self.pattern, self.flags);
        }
        let caps = group_slot_range(node);
        //JS: an iteration beyond the minimum count that matches the empty string fails.
        let nullable = can_be_empty(node);
        for _ in 0..min {
            self.compile_iteration(node, caps, false, back);
        }
        if max == usize::MAX {
            let split = self.emit(Inst::Split(0, 0));
            self.compile_iteration(node, caps, nullable, back);
            self.emit(Inst::Jmp(split));
            let end = self.prog.len();
            self.prog[split] = if greedy { Inst::Split(split + 1, end) } else { Inst::Split(end, split + 1) };
        } else {
            let mut splits = Vec::new();
            for _ in min..max {
                splits.push(self.emit(Inst::Split(0, 0)));
                self.compile_iteration(node, caps, nullable, back);
            }
            let end = self.prog.len();
            for s in splits {
                self.prog[s] = if greedy { Inst::Split(s + 1, end) } else { Inst::Split(end, s + 1) };
            }
        }
    }
}

fn collect_groups(node: &Node, lo: &mut usize, hi: &mut usize) {
    match node {
        Node::Group(inner, idx) => {
            if let Some(i) = idx {
                *lo = (*lo).min(*i);
                *hi = (*hi).max(*i);
            }
            collect_groups(inner, lo, hi);
        }
        Node::Look { node, .. } | Node::Repeat { node, .. } => collect_groups(node, lo, hi),
        Node::Concat(items) | Node::Alt(items) => {
            for item in items {
                collect_groups(item, lo, hi);
            }
        }
        _ => {}
    }
}

/// Capture slot range `a..b` of the capturing groups inside `node`, if any.
fn group_slot_range(node: &Node) -> Option<(usize, usize)> {
    let mut lo = usize::MAX;
    let mut hi = 0;
    collect_groups(node, &mut lo, &mut hi);
    if lo == usize::MAX {
        None
    } else {
        Some((2 * lo, 2 * hi + 2))
    }
}

fn can_be_empty(node: &Node) -> bool {
    match node {
        Node::Char(_) | Node::Dot | Node::Class(_) => false,
        Node::Group(inner, _) => can_be_empty(inner),
        Node::Repeat { node, min, .. } => *min == 0 || can_be_empty(node),
        Node::Concat(items) => items.iter().all(can_be_empty),
        Node::Alt(items) => items.iter().any(can_be_empty),
        _ => true,
    }
}

/// A char that every match must start with (necessary condition), if there is one.
fn first_char(node: &Node) -> Option<char> {
    match node {
        Node::Char(c) => Some(*c),
        Node::Group(inner, _) => first_char(inner),
        Node::Repeat { node, min, .. } if *min >= 1 => first_char(node),
        Node::Concat(items) => {
            for item in items {
                match item {
                    //Zero-width items do not consume the first char.
                    Node::Empty | Node::LineStart | Node::LineEnd | Node::WordBoundary(_) | Node::Look { .. } => continue,
                    _ => return first_char(item),
                }
            }
            None
        }
        _ => None,
    }
}

// =====================================================================================================================
// Matcher (backtracking VM)
// =====================================================================================================================

/// Backtrack stack entries.
enum Bt {
    /// Resume at `pc` with `pos`.
    Alt { pc: usize, pos: usize },
    /// Undo a capture slot change.
    Cap { slot: usize, old: Option<usize> },
    /// Undo a loop register change.
    Reg { reg: usize, old: usize },
    /// Greedy single-char repetition at `rpc` currently ending at `pos`: give back one char.
    Greedy { rpc: usize, min_pos: usize, pos: usize },
    /// Lazy single-char repetition at `rpc` currently ending at `pos` after `count` chars: take one more.
    Lazy { rpc: usize, pos: usize, count: usize },
}

impl Regex {
    fn class_matches(&self, idx: usize, c: char) -> bool {
        let cls = &self.classes[idx];
        let found = if self.flags.ignore_case { case_variants(c).iter().any(|&v| cls.contains(v)) } else { cls.contains(c) };
        found != cls.negated
    }

    fn single_matches(&self, m: &Single, c: char) -> bool {
        match m {
            Single::Char(x) => *x == c,
            Single::CharIC(x) => canonicalize(c) == *x,
            Single::Any => true,
            Single::NotNewline => !is_line_terminator(c),
            Single::Class(i) => self.class_matches(*i, c),
        }
    }

    /// Matches one char at `pos` (before `pos` if `back`); returns the new position.
    fn step(&self, s: &str, m: &Single, pos: usize, back: bool) -> Option<usize> {
        if back {
            let c = s[..pos].chars().next_back()?;
            if self.single_matches(m, c) {
                Some(pos - c.len_utf8())
            } else {
                None
            }
        } else {
            let c = s[pos..].chars().next()?;
            if self.single_matches(m, c) {
                Some(pos + c.len_utf8())
            } else {
                None
            }
        }
    }

    fn at_line_start(&self, s: &str, pos: usize) -> bool {
        pos == 0 || (self.flags.multiline && s[..pos].chars().next_back().map_or(false, is_line_terminator))
    }

    fn at_line_end(&self, s: &str, pos: usize) -> bool {
        pos == s.len() || (self.flags.multiline && s[pos..].chars().next().map_or(false, is_line_terminator))
    }

    fn at_word_boundary(&self, s: &str, pos: usize) -> bool {
        let a = s[..pos].chars().next_back().map_or(false, is_word_char);
        let b = s[pos..].chars().next().map_or(false, is_word_char);
        a != b
    }

    fn match_backref(&self, s: &str, caps: &[Option<usize>], group: usize, pos: usize, back: bool) -> Option<usize> {
        let (a, b) = match (caps.get(2 * group).copied().flatten(), caps.get(2 * group + 1).copied().flatten()) {
            (Some(a), Some(b)) => (a.min(b), a.max(b)),
            //Backreference to an undefined group matches the empty string.
            _ => return Some(pos),
        };
        let sub = &s[a..b];
        if !self.flags.ignore_case {
            if back {
                if s[..pos].ends_with(sub) {
                    Some(pos - sub.len())
                } else {
                    None
                }
            } else if s[pos..].starts_with(sub) {
                Some(pos + sub.len())
            } else {
                None
            }
        } else if back {
            let mut it = s[..pos].chars().rev();
            let mut p = pos;
            for c in sub.chars().rev() {
                let d = it.next()?;
                if canonicalize(c) != canonicalize(d) {
                    return None;
                }
                p -= d.len_utf8();
            }
            Some(p)
        } else {
            let mut it = s[pos..].chars();
            let mut p = pos;
            for c in sub.chars() {
                let d = it.next()?;
                if canonicalize(c) != canonicalize(d) {
                    return None;
                }
                p += d.len_utf8();
            }
            Some(p)
        }
    }

    /// Runs the program from `start_pc` at `start_pos` until a `Match` instruction. On success, `caps` holds the
    /// captures; on failure, `caps` and `regs` are restored to their initial values.
    fn run(&self, s: &str, start_pc: usize, start_pos: usize, caps: &mut [Option<usize>], regs: &mut [usize]) -> bool {
        self.run_with_stack(s, start_pc, start_pos, caps, regs, &mut Vec::new())
    }

    /// `run`, with a caller-provided backtrack stack (cleared first), so that its allocation is reused.
    fn run_with_stack(&self, s: &str, start_pc: usize, start_pos: usize, caps: &mut [Option<usize>], regs: &mut [usize], stack: &mut Vec<Bt>) -> bool {
        let prog = &self.prog;
        stack.clear();
        let mut pc = start_pc;
        let mut pos = start_pos;
        loop {
            let ok = match &prog[pc] {
                Inst::Match => return true,
                Inst::One { m, back } => match self.step(s, m, pos, *back) {
                    Some(np) => {
                        pos = np;
                        pc += 1;
                        true
                    }
                    None => false,
                },
                Inst::Repeat { m, back, min, max, greedy } => {
                    let mut p = pos;
                    let mut count = 0usize;
                    let mut ok = true;
                    while count < *min {
                        match self.step(s, m, p, *back) {
                            Some(np) => {
                                p = np;
                                count += 1;
                            }
                            None => {
                                ok = false;
                                break;
                            }
                        }
                    }
                    if ok {
                        if *greedy {
                            let min_pos = p;
                            while count < *max {
                                match self.step(s, m, p, *back) {
                                    Some(np) => {
                                        p = np;
                                        count += 1;
                                    }
                                    None => break,
                                }
                            }
                            if p != min_pos {
                                stack.push(Bt::Greedy { rpc: pc, min_pos, pos: p });
                            }
                        } else if count < *max {
                            stack.push(Bt::Lazy { rpc: pc, pos: p, count });
                        }
                        pos = p;
                        pc += 1;
                    }
                    ok
                }
                Inst::LineStart => {
                    if self.at_line_start(s, pos) {
                        pc += 1;
                        true
                    } else {
                        false
                    }
                }
                Inst::LineEnd => {
                    if self.at_line_end(s, pos) {
                        pc += 1;
                        true
                    } else {
                        false
                    }
                }
                Inst::WordBoundary(negate) => {
                    if self.at_word_boundary(s, pos) != *negate {
                        pc += 1;
                        true
                    } else {
                        false
                    }
                }
                Inst::Split(a, b) => {
                    stack.push(Bt::Alt { pc: *b, pos });
                    pc = *a;
                    true
                }
                Inst::Jmp(a) => {
                    pc = *a;
                    true
                }
                Inst::Save(slot) => {
                    stack.push(Bt::Cap { slot: *slot, old: caps[*slot] });
                    caps[*slot] = Some(pos);
                    pc += 1;
                    true
                }
                Inst::ClearCaps(a, b) => {
                    for slot in *a..*b {
                        if caps[slot].is_some() {
                            stack.push(Bt::Cap { slot, old: caps[slot] });
                            caps[slot] = None;
                        }
                    }
                    pc += 1;
                    true
                }
                Inst::Mark(r) => {
                    stack.push(Bt::Reg { reg: *r, old: regs[*r] });
                    regs[*r] = pos;
                    pc += 1;
                    true
                }
                Inst::Progress(r) => {
                    if regs[*r] == pos {
                        false
                    } else {
                        pc += 1;
                        true
                    }
                }
                Inst::Backref { group, back } => match self.match_backref(s, caps, *group, pos, *back) {
                    Some(np) => {
                        pos = np;
                        pc += 1;
                        true
                    }
                    None => false,
                },
                Inst::Look { negate, next } => {
                    //Lookarounds are atomic: the body is run to its first success, without backtracking into it.
                    let saved: Vec<Option<usize>> = caps.to_vec();
                    let matched = self.run(s, pc + 1, pos, caps, regs);
                    if *negate {
                        if matched {
                            caps.copy_from_slice(&saved);
                            false
                        } else {
                            pc = *next;
                            true
                        }
                    } else if matched {
                        //Keep the captures of the body, undoably.
                        for (slot, old) in saved.into_iter().enumerate() {
                            if caps[slot] != old {
                                stack.push(Bt::Cap { slot, old });
                            }
                        }
                        pc = *next;
                        true
                    } else {
                        false
                    }
                }
            };
            if !ok {
                let mut resumed = false;
                while let Some(bt) = stack.pop() {
                    match bt {
                        Bt::Alt { pc: p, pos: q } => {
                            pc = p;
                            pos = q;
                            resumed = true;
                            break;
                        }
                        Bt::Cap { slot, old } => caps[slot] = old,
                        Bt::Reg { reg, old } => regs[reg] = old,
                        Bt::Greedy { rpc, min_pos, pos: q } => {
                            let back = match &prog[rpc] {
                                Inst::Repeat { back, .. } => *back,
                                _ => unreachable!("Greedy backtrack entry for a non-Repeat instruction"),
                            };
                            let np = if back { next_boundary(s, q) } else { prev_boundary(s, q) };
                            if np != min_pos {
                                stack.push(Bt::Greedy { rpc, min_pos, pos: np });
                            }
                            pc = rpc + 1;
                            pos = np;
                            resumed = true;
                            break;
                        }
                        Bt::Lazy { rpc, pos: q, count } => {
                            if let Inst::Repeat { m, back, max, .. } = &prog[rpc] {
                                if let Some(np) = self.step(s, m, q, *back) {
                                    if count + 1 < *max {
                                        stack.push(Bt::Lazy { rpc, pos: np, count: count + 1 });
                                    }
                                    pc = rpc + 1;
                                    pos = np;
                                    resumed = true;
                                    break;
                                }
                            }
                        }
                    }
                }
                if !resumed {
                    return false;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_strs(ms: &[Match]) -> Vec<String> {
        ms.iter().map(|m| m.as_str().to_string()).collect()
    }

    #[test]
    fn regex_is_send_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Regex>();
        static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
        assert!(RE.get_or_init(|| Regex::new("a", "g")).test("cat"));
    }

    #[test]
    fn case_insensitive_replace_with_groups() {
        let re = Regex::new(r"\b(a)(ss)\b", "gi");
        assert_eq!(re.replace("Ass mass", "$1\u{ad}$2"), "A\u{ad}ss mass");
        assert_eq!(re.replace("ASS, ass", "$1\u{ad}$2"), "A\u{ad}SS, a\u{ad}ss");
        assert_eq!(Regex::new(r"(f)(uck)", "gi").replace("FUCK fUck", "$1\u{ad}$2"), "F\u{ad}UCK f\u{ad}Uck");
        assert_eq!(Regex::new(r"(r\s*i\s*)(gg\s*e\s*r)\b", "gi").replace("trigger", "$1\u{ad}$2"), "tri\u{ad}gger");
        assert_eq!(Regex::new(r"[a-f]+", "i").find("XABCDEFX").unwrap().as_str(), "ABCDEF");
        assert_eq!(Regex::new(r"[^a-f]+", "i").find("ABCxyzF").unwrap().as_str(), "xyz");
        assert_eq!(Regex::new(r"(<fg\s*#?[0-9a-f\{\}]+>|<\/fg>)", "gi").replace("<FG #FF00{0}>hi</FG>", ""), "hi");
        assert!(Regex::new(r"\u00e9", "i").test("\u{c9}"));
    }

    #[test]
    fn lookbehind() {
        let re = Regex::new(r"(?<!\{)\{(\d*)\}", "g");
        let ms = re.find_all("{1} {{2}}");
        assert_eq!(all_strs(&ms), vec!["{1}"]);
        assert_eq!(ms[0].group(1), Some("1"));
        assert_eq!(Regex::new(r"(?<=\$)\d+", "").find("cost: $42").unwrap().as_str(), "42");
        assert!(!Regex::new(r"(?<=a)b", "").test("cb"));
        assert!(Regex::new(r"(?<=a)b", "").test("ab"));
        //Captures inside lookbehind, matched backward.
        let m = Regex::new(r"(?<=(\d+)(\d+))$", "").find("1053").unwrap();
        assert_eq!(m.group(1), Some("1"));
        assert_eq!(m.group(2), Some("053"));
    }

    #[test]
    fn sticky_exec_at() {
        let re = Regex::new(r"\{(\d*)\}", "y");
        let s = "a{12}b";
        assert!(re.is_sticky());
        assert!(re.exec_at(s, 0).is_none());
        let m = re.exec_at(s, 1).unwrap();
        assert_eq!((m.start, m.end), (1, 5));
        assert_eq!(m.group(1), Some("12"));
        assert!(re.exec_at(s, 2).is_none());
        assert!(re.exec_at(s, 100).is_none());
        assert!(!re.test(s));
        //Non-sticky exec_at searches from the position.
        assert_eq!(Regex::new(r"\d", "g").exec_at("1a2", 1).unwrap().start, 2);
        //tagRegex of parser.ts
        let formatter = r"\{(\d*)\}";
        let tag = Regex::new(&[r"(<(tx\s*|fg\s*#?)([0-9a-fA-F]|(?<!\{)", formatter, r")+>)|(</fg>)"].concat(), "iy");
        let s = "ab<FG#{0}ff>c</fg>";
        assert!(tag.exec_at(s, 0).is_none());
        let m = tag.exec_at(s, 2).unwrap();
        assert_eq!(m.as_str(), "<FG#{0}ff>");
        assert_eq!(m.group(2), Some("FG#"));
        //Captures are reset at each iteration of the '+' (JS RepeatMatcher): the last iteration matched 'f'.
        assert_eq!(m.group(3), Some("f"));
        assert_eq!(m.group(4), None);
        assert_eq!(tag.exec_at("<fg{0}>", 0).unwrap().group(4), Some("0"));
        let m = tag.exec_at(s, 13).unwrap();
        assert_eq!(m.as_str(), "</fg>");
        assert_eq!(m.group(1), None);
        assert_eq!(m.group(5), Some("</fg>"));
        assert_eq!(m.group_count(), 5);
    }

    #[test]
    fn split_like_js() {
        assert_eq!(Regex::new("(?=[A-Z])", "").split("camelCaseString"), vec!["camel", "Case", "String"]);
        assert_eq!(Regex::new("(-)", "").split("a-b"), vec!["a", "-", "b"]);
        assert_eq!(Regex::new(r"\s+", "").split("a  b c"), vec!["a", "b", "c"]);
        assert_eq!(Regex::new(r"\s+", "").split(" a "), vec!["", "a", ""]);
        assert_eq!(Regex::new("", "").split("abc"), vec!["a", "b", "c"]);
        assert_eq!(Regex::new(",", "").split(""), vec![""]);
        assert!(Regex::new("", "").split("").is_empty());
        assert_eq!(Regex::new("(x)|(-)", "").split("a-b"), vec!["a", "", "-", "b"]);
        assert_eq!(Regex::new(r"\r?\n", "").split("a\r\nb\nc"), vec!["a", "b", "c"]);
    }

    #[test]
    fn unicode_properties() {
        let re = Regex::new(r"[\p{Letter}']+", "gu");
        let out = re.replace_fn("hello w\u{f6}rld it's 42 \u{3b1}\u{3b2}", |m| {
            let s = m.as_str();
            let mut chars = s.chars();
            let first = chars.next().unwrap();
            first.to_uppercase().collect::<String>() + chars.as_str()
        });
        assert_eq!(out, "Hello W\u{f6}rld It's 42 \u{391}\u{3b2}");
        assert!(Regex::new(r"^\p{L}+$", "u").test("\u{e9}t\u{e9}"));
        assert!(!Regex::new(r"\p{L}", "u").test("123 !"));
        assert!(Regex::new(r"\P{L}", "u").test("abc1"));
        assert!(!Regex::new(r"\P{L}", "u").test("abc"));
        assert!(Regex::new(r"^\p{Z}$", "u").test("\u{3000}"));
        assert!(Regex::new(r"^\p{Other}$", "u").test("\u{200b}"));
        assert!(Regex::new(r"^\p{C}$", "u").test("\u{e000}"));
        assert!(!Regex::new(r"\p{C}", "u").test("a b"));
        assert!(Regex::new(r"\p{gc=Lu}", "u").test("A"));
        let v = Regex::new(r"[[\p{Letter}]&&[^\u303C\u0840]]", "v");
        assert!(v.test("a"));
        assert!(!v.test("\u{303C}"));
        assert!(!v.test("\u{840}"));
        assert!(!v.test("1"));
        assert_eq!(v.find("1\u{303C}x").unwrap().as_str(), "x");
        let sub = Regex::new(r"^[\p{L}--[a-z]]+$", "v");
        assert!(sub.test("ABC"));
        assert!(!sub.test("ABc"));
        //\p is a literal 'p' without the u flag
        assert!(Regex::new(r"\p", "").test("p"));
    }

    #[test]
    fn lazy_quantifiers() {
        let re = Regex::new(
            r"^([\p{Separator}\p{Other}\u00AD\u3164\u0001-\u001F]*)([\s\S]*?)([\p{Separator}\p{Other}\u00AD\u3164\u0001-\u001F]*)$",
            "u",
        );
        let m = re.find(" \u{3164}hello\nworld\u{ad} \u{200b}").unwrap();
        assert_eq!(m.group(1), Some(" \u{3164}"));
        assert_eq!(m.group(2), Some("hello\nworld"));
        assert_eq!(m.group(3), Some("\u{ad} \u{200b}"));
        let m = re.find("").unwrap();
        assert_eq!(m.group(2), Some(""));
        assert_eq!(Regex::new(r"<([\s\S]*?)>", "").find("a<b>c<d>").unwrap().group(1), Some("b"));
        assert_eq!(Regex::new(r"a{2,}?", "").find("aaaa").unwrap().as_str(), "aa");
        assert_eq!(Regex::new(r"(?:ab)+?", "").find("ababab").unwrap().as_str(), "ab");
        assert_eq!(Regex::new(r"(?:ab){1,2}?c", "").find("ababc").unwrap().as_str(), "ababc");
        assert_eq!(Regex::new(r"a??b", "").find("ab").unwrap().as_str(), "ab");
    }

    #[test]
    fn replace_patterns() {
        let re = Regex::new(r"[.*+?^${}()|[\]\\]", "g");
        assert_eq!(re.replace("a.b*c(d)", "\\$&"), r"a\.b\*c\(d\)");
        assert_eq!(Regex::new("b", "").replace("abcb", "[$`|$'|$$]"), "a[a|cb|$]cb");
        assert_eq!(Regex::new("(?<x>b)", "g").replace("abcb", "<$<x>>"), "a<b>c<b>");
        assert_eq!(Regex::new("(b)", "").replace("abc", "$2$1$10$<x>"), "a$2bb0$<x>c");
        assert_eq!(Regex::new("x*", "g").replace("abc", "-"), "-a-b-c-");
        assert_eq!(Regex::new(r"0+$", "").replace("1.500", ""), "1.5");
        assert_eq!(Regex::new("o", "").replace("foo", "0"), "f0o");
        assert_eq!(Regex::new("o", "g").replace("foo", "0"), "f00");
        assert_eq!(Regex::new(r"(_\w)", "g").replace_fn("ab_cd_ef", |m| m.as_str()[1..].to_uppercase()), "abCdEf");
        assert_eq!(Regex::new(r"\n\t*", "g").replace("a\n\t\tb\nc", " "), "a b c");
        assert_eq!(Regex::new(r"[\u200B\u200E\u200F\uFEFF\u061C]", "g").replace("a\u{200b}b\u{feff}", ""), "ab");
    }

    #[test]
    fn escape_fn() {
        assert_eq!(Regex::escape("a.b*c?(d)[e]{f}|g^h$i\\j+"), r"a\.b\*c\?\(d\)\[e\]\{f\}\|g\^h\$i\\j\+");
        let re = Regex::new(&format!(r"\b{}\b", Regex::escape("x.y")), "g");
        assert_eq!(re.replace("x.y xzy x.yz", "Z"), "Z xzy x.yz");
        assert!(Regex::new(&Regex::escape("1+1=(2)"), "").test("so 1+1=(2)!"));
    }

    #[test]
    fn misc_syntax() {
        assert!(Regex::new(r"^(a+)\1$", "").test("aaaa"));
        assert!(!Regex::new(r"^(a+)\1$", "").test("aaa"));
        assert!(Regex::new(r"^(a)\1$", "i").test("aA"));
        assert!(Regex::new(r"^(?<q>['x])\k<q>$", "").test("''"));
        let m = Regex::new(r"(?<year>\d{4})-(?<month>\d{2})", "").find("on 2024-05-01").unwrap();
        assert_eq!(m.named("year"), Some("2024"));
        assert_eq!(m.named("month"), Some("05"));
        assert_eq!(m.named("day"), None);
        assert_eq!(m.start, 3);
        assert_eq!(Regex::new("^b", "m").find("a\nb").map(|m| m.start), Some(2));
        assert!(Regex::new("^b", "").find("a\nb").is_none());
        assert!(Regex::new("a$", "m").test("a\nb"));
        assert!(!Regex::new("a$", "").test("a\nb"));
        assert_eq!(all_strs(&Regex::new("a*", "g").find_all("baa")), vec!["", "aa", ""]);
        assert!(Regex::new(r"^[A-Fa-f0-9]{4}$", "").test("12aF"));
        assert!(!Regex::new(r"^[A-Fa-f0-9]{4}$", "").test("12aG"));
        assert!(Regex::new(r"^a{2,3}$", "").test("aaa"));
        assert!(!Regex::new(r"^a{2,3}$", "").test("aaaa"));
        assert!(Regex::new(r"^(?:ab){2}$", "").test("abab"));
        assert!(Regex::new("a{", "").test("a{"));
        assert!(Regex::new("a{1,x}", "").test("a{1,x}"));
        assert!(Regex::new("a.c", "s").test("a\nc"));
        assert!(!Regex::new("a.c", "").test("a\nc"));
        assert_eq!(Regex::new(r"\Bb", "").find("ab b").map(|m| m.start), Some(1));
        let m = Regex::new(r"(?:(a)|b)+", "").find("ab").unwrap();
        assert_eq!(m.group(1), None);
        let m = Regex::new(r"(a)|b", "").find("b").unwrap();
        assert_eq!(m.group(1), None);
        assert_eq!(m.group_count(), 1);
        assert_eq!(Regex::new(r"\s", "").search("ab c"), Some(2));
        assert_eq!(Regex::new(r"\s", "").search("abc"), None);
        assert_eq!(Regex::new(r"(?:a|)*", "").find("aab").unwrap().as_str(), "aa");
        assert_eq!(Regex::new(r"(a*)*", "").find("b").unwrap().group(1), None);
        assert_eq!(Regex::new(r"\u{1F600}", "u").find("x\u{1F600}").map(|m| m.start), Some(1));
        assert_eq!(Regex::new(r"\uD83D\uDE00", "").find("x\u{1F600}").map(|m| m.start), Some(1));
        assert!(Regex::new(r"\.opy$", "i").test("main.OPY"));
        let m = Regex::new(r#"^.+?(:)\s+".*"$"#, "d").find(r#"a: b: "x:y""#).unwrap();
        assert_eq!(m.group_range(1), Some((4, 5)));
        assert!(Regex::new(r"[A-Za-z_]\w*", "").test("1abc"));
        assert_eq!(Regex::new(r"\b972777\d+\b", "g").find_all("x 97277712 y 9727771").len(), 2);
        assert!(Regex::new(r"e[\+\-]\d+:F3", "").test("1e+5:F3"));
        assert!(Regex::new(r"^[A-Za-z]:", "").test("C:/x"));
        assert!(Regex::new(r"\x41\101\0", "").test("AA\u{0}"));
        assert!(Regex::new(r"[\b]", "").test("\u{8}"));
        assert!(Regex::new(r"[\d-z]", "").test("-"));
        //`[]` is an empty class (never matches), followed by "a]".
        assert!(!Regex::new(r"[]a]", "").test("a]"));
        assert!(Regex::new(r"[\]a]", "").test("]"));
        assert!(!Regex::new(r"[]", "").test("a"));
        assert!(Regex::new(r"[^]", "").test("\n"));
        assert_eq!(Regex::new(r"(?=(a))a", "").find("a").unwrap().group(1), Some("a"));
        assert_eq!(Regex::new(r"(?!(a))b", "").find("b").unwrap().group(1), None);
        assert_eq!(Regex::new(r"(a)|(b)", "g").find_all("ab").len(), 2);
        assert_eq!(Regex::new(r"\bmap\(\s*(?=[&\-|=\*,?;\.:!])", "g").replace("map( ,x", "M("), "M(,x");
        assert_eq!(Regex::new(r"\d", "").find("a\u{e9}1").map(|m| (m.start, m.end)), Some((3, 4)));
    }

    #[test]
    #[should_panic(expected = "Invalid regular expression")]
    fn invalid_pattern_panics() {
        Regex::new("(a", "");
    }

    #[test]
    #[should_panic(expected = "Invalid flags")]
    fn invalid_flags_panic() {
        Regex::new("a", "gx");
    }

    #[test]
    #[should_panic(expected = "Nothing to repeat")]
    fn nothing_to_repeat_panics() {
        Regex::new("*a", "");
    }

    #[test]
    fn long_inputs_do_not_overflow() {
        let s = "a".repeat(1_000_000);
        assert_eq!(Regex::new(r#"[^"]*"#, "").find(&s).unwrap().end, s.len());
        assert!(Regex::new(r"^\s*a*$", "").test(&s));
        assert_eq!(Regex::new(r"[\s\S]*?$", "").find(&s).unwrap().end, s.len());
        let s2 = "ab".repeat(200_000);
        assert_eq!(Regex::new(r"(?:ab)*", "").find(&s2).unwrap().end, s2.len());
        assert_eq!(Regex::new(r"(a|b)*c", "").find(&format!("{}c", s2)).unwrap().group(1), Some("b"));
        assert_eq!(Regex::new("b", "g").find_all(&s2).len(), 200_000);
    }
}
