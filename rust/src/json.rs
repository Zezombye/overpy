//! Minimal JSON value type, parser and serializer (no external crates).
//!
//! `Json` is used wherever the TypeScript code manipulates dynamic objects (`Record<string, any>`,
//! the data tables in src/data, custom game settings, etc.). Objects keep insertion order, like JS objects
//! (except that JS puts integer-like keys first; the data never relies on that).

use crate::fxhash::FxHashMap as HashMap;
use std::fmt;
use std::ops::Index;

/// Returns the value of `key` if it is a JS "array index" (canonical decimal integer below 2^32 - 1),
/// which JS objects enumerate first, in ascending order.
fn js_array_index(key: &str) -> Option<u32> {
    if key.is_empty() || key.len() > 10 || (key.len() > 1 && key.starts_with('0')) || !key.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let v: u64 = key.parse().ok()?;
    if v < 4294967295 {
        Some(v as u32)
    } else {
        None
    }
}

/// String-keyed map with the key order of a JS object (integer-like keys first in ascending order, then
/// the other keys in insertion order), equivalent of a JS object used as a record.
#[derive(Clone)]
pub struct OrderedMap<V> {
    entries: Vec<(String, V)>,
    index: HashMap<String, usize>,
}

impl<V> Default for OrderedMap<V> {
    fn default() -> Self {
        OrderedMap::new()
    }
}

impl<V: fmt::Debug> fmt::Debug for OrderedMap<V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self.entries.iter().map(|(k, v)| (k, v))).finish()
    }
}

impl<V: PartialEq> PartialEq for OrderedMap<V> {
    fn eq(&self, other: &Self) -> bool {
        self.entries == other.entries
    }
}

impl<V> OrderedMap<V> {
    pub fn new() -> Self {
        OrderedMap { entries: Vec::new(), index: HashMap::default() }
    }
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    /// `key in obj`
    pub fn contains_key(&self, key: &str) -> bool {
        self.index.contains_key(key)
    }
    pub fn get(&self, key: &str) -> Option<&V> {
        self.index.get(key).map(|&i| &self.entries[i].1)
    }
    pub fn get_mut(&mut self, key: &str) -> Option<&mut V> {
        match self.index.get(key) {
            Some(&i) => Some(&mut self.entries[i].1),
            None => None,
        }
    }
    /// `obj[key] = value`: replaces in place if the key exists (keeping its position), else adds it.
    /// Like JS objects, integer-like keys ("0", "12") are kept first, in ascending order; other keys keep insertion order.
    pub fn insert(&mut self, key: impl Into<String>, value: V) -> Option<V> {
        let key = key.into();
        if let Some(&i) = self.index.get(&key) {
            return Some(std::mem::replace(&mut self.entries[i].1, value));
        }
        let position = match js_array_index(&key) {
            Some(n) => self.entries.iter().position(|(k, _)| js_array_index(k).map(|m| m > n).unwrap_or(true)).unwrap_or(self.entries.len()),
            None => self.entries.len(),
        };
        if position == self.entries.len() {
            self.index.insert(key.clone(), self.entries.len());
            self.entries.push((key, value));
        } else {
            self.entries.insert(position, (key, value));
            for (i, (k, _)) in self.entries.iter().enumerate().skip(position) {
                self.index.insert(k.clone(), i);
            }
        }
        None
    }
    /// `delete obj[key]`
    pub fn remove(&mut self, key: &str) -> Option<V> {
        let i = self.index.remove(key)?;
        let (_, value) = self.entries.remove(i);
        for (_, idx) in self.index.iter_mut() {
            if *idx > i {
                *idx -= 1;
            }
        }
        Some(value)
    }
    /// Returns the value for `key`, inserting `default()` first if absent.
    pub fn get_or_insert_with(&mut self, key: &str, default: impl FnOnce() -> V) -> &mut V {
        if !self.index.contains_key(key) {
            self.insert(key.to_string(), default());
        }
        self.get_mut(key).unwrap()
    }
    /// `Object.keys(obj)` (borrowed)
    pub fn keys(&self) -> impl Iterator<Item = &String> {
        self.entries.iter().map(|(k, _)| k)
    }
    /// `Object.keys(obj)` (owned, safe to iterate while mutating the map)
    pub fn key_vec(&self) -> Vec<String> {
        self.entries.iter().map(|(k, _)| k.clone()).collect()
    }
    pub fn values(&self) -> impl Iterator<Item = &V> {
        self.entries.iter().map(|(_, v)| v)
    }
    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut V> {
        self.entries.iter_mut().map(|(_, v)| v)
    }
    pub fn iter(&self) -> impl Iterator<Item = (&String, &V)> {
        self.entries.iter().map(|(k, v)| (k, v))
    }
    pub fn iter_mut(&mut self) -> impl Iterator<Item = (&String, &mut V)> {
        self.entries.iter_mut().map(|(k, v)| (&*k, v))
    }
    /// Index of the key in insertion order.
    pub fn position(&self, key: &str) -> Option<usize> {
        self.index.get(key).copied()
    }
    pub fn get_index(&self, i: usize) -> Option<(&String, &V)> {
        self.entries.get(i).map(|(k, v)| (k, v))
    }
    pub fn clear(&mut self) {
        self.entries.clear();
        self.index.clear();
    }
}

impl<V: Clone> OrderedMap<V> {
    /// `Object.assign(this, other)`: shallow-copies (clones) each entry of `other` into `this`.
    pub fn assign(&mut self, other: &OrderedMap<V>) {
        for (k, v) in other.iter() {
            self.insert(k.clone(), v.clone());
        }
    }
}

impl<V> FromIterator<(String, V)> for OrderedMap<V> {
    fn from_iter<T: IntoIterator<Item = (String, V)>>(iter: T) -> Self {
        let mut map = OrderedMap::new();
        for (k, v) in iter {
            map.insert(k, v);
        }
        map
    }
}

impl<V> IntoIterator for OrderedMap<V> {
    type Item = (String, V);
    type IntoIter = std::vec::IntoIter<(String, V)>;
    fn into_iter(self) -> Self::IntoIter {
        self.entries.into_iter()
    }
}

pub type JsonMap = OrderedMap<Json>;

#[derive(Clone, Debug, PartialEq, Default)]
pub enum Json {
    #[default]
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<Json>),
    Object(JsonMap),
}

/// Returned by indexing when a key/index is missing (the equivalent of JS `undefined`, conflated with null).
pub static JSON_NULL: Json = Json::Null;

impl Json {
    pub fn new_object() -> Json {
        Json::Object(JsonMap::new())
    }
    pub fn new_array() -> Json {
        Json::Array(Vec::new())
    }
    pub fn str(s: impl Into<String>) -> Json {
        Json::String(s.into())
    }

    pub fn parse(text: &str) -> Result<Json, String> {
        let mut parser = Parser { bytes: text.as_bytes(), pos: 0, text };
        parser.skip_ws();
        let value = parser.parse_value()?;
        parser.skip_ws();
        if parser.pos != parser.bytes.len() {
            return Err(parser.err("Unexpected trailing characters"));
        }
        Ok(value)
    }

    pub fn is_null(&self) -> bool {
        matches!(self, Json::Null)
    }
    pub fn is_bool(&self) -> bool {
        matches!(self, Json::Bool(_))
    }
    pub fn is_number(&self) -> bool {
        matches!(self, Json::Number(_))
    }
    pub fn is_string(&self) -> bool {
        matches!(self, Json::String(_))
    }
    pub fn is_array(&self) -> bool {
        matches!(self, Json::Array(_))
    }
    /// `typeof x === "object" && x !== null && !Array.isArray(x)`
    pub fn is_object(&self) -> bool {
        matches!(self, Json::Object(_))
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Json::Bool(b) => Some(*b),
            _ => None,
        }
    }
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Json::Number(n) => Some(*n),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Json::String(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_array(&self) -> Option<&Vec<Json>> {
        match self {
            Json::Array(a) => Some(a),
            _ => None,
        }
    }
    pub fn as_array_mut(&mut self) -> Option<&mut Vec<Json>> {
        match self {
            Json::Array(a) => Some(a),
            _ => None,
        }
    }
    pub fn as_object(&self) -> Option<&JsonMap> {
        match self {
            Json::Object(o) => Some(o),
            _ => None,
        }
    }
    pub fn as_object_mut(&mut self) -> Option<&mut JsonMap> {
        match self {
            Json::Object(o) => Some(o),
            _ => None,
        }
    }

    /// `obj[key]` for objects; None if not an object or the key is missing.
    pub fn get(&self, key: &str) -> Option<&Json> {
        self.as_object().and_then(|o| o.get(key))
    }
    pub fn get_mut(&mut self, key: &str) -> Option<&mut Json> {
        self.as_object_mut().and_then(|o| o.get_mut(key))
    }
    /// `obj[key]` as a string, if it is one.
    pub fn get_str(&self, key: &str) -> Option<&str> {
        self.get(key).and_then(|v| v.as_str())
    }
    /// `obj[key]` as a number, if it is one.
    pub fn get_f64(&self, key: &str) -> Option<f64> {
        self.get(key).and_then(|v| v.as_f64())
    }
    /// `!!obj[key]` (JS truthiness of the member; false if missing).
    pub fn get_truthy(&self, key: &str) -> bool {
        self.get(key).map(|v| v.truthy()).unwrap_or(false)
    }
    /// `key in obj` (false if not an object).
    pub fn has(&self, key: &str) -> bool {
        self.as_object().map(|o| o.contains_key(key)).unwrap_or(false)
    }
    /// `arr[i]` for arrays.
    pub fn at(&self, i: usize) -> Option<&Json> {
        self.as_array().and_then(|a| a.get(i))
    }
    /// `Object.keys(obj)` (empty if not an object).
    pub fn keys(&self) -> Vec<String> {
        self.as_object().map(|o| o.key_vec()).unwrap_or_default()
    }
    /// `obj[key] = value`. Panics if `self` is not an object (a TypeError in JS terms).
    pub fn set(&mut self, key: impl Into<String>, value: Json) {
        match self {
            Json::Object(o) => {
                o.insert(key, value);
            }
            _ => panic!("Json::set called on a non-object value: {}", self.stringify()),
        }
    }
    /// `delete obj[key]`
    pub fn remove(&mut self, key: &str) -> Option<Json> {
        self.as_object_mut().and_then(|o| o.remove(key))
    }
    /// `Object.assign(this, other)` for two objects. Panics if either is not an object.
    pub fn assign(&mut self, other: &Json) {
        let other = other.as_object().unwrap_or_else(|| panic!("Json::assign: source is not an object: {}", other.stringify()));
        match self {
            Json::Object(o) => o.assign(other),
            _ => panic!("Json::assign: target is not an object"),
        }
    }
    /// JS truthiness.
    pub fn truthy(&self) -> bool {
        match self {
            Json::Null => false,
            Json::Bool(b) => *b,
            Json::Number(n) => *n != 0.0 && !n.is_nan(),
            Json::String(s) => !s.is_empty(),
            Json::Array(_) | Json::Object(_) => true,
        }
    }
    /// JS `String(value)` / `"" + value`.
    pub fn to_js_string(&self) -> String {
        match self {
            Json::Null => "null".to_string(),
            Json::Bool(b) => b.to_string(),
            Json::Number(n) => crate::js::num_to_str(*n),
            Json::String(s) => s.clone(),
            Json::Array(a) => a.iter().map(|x| if x.is_null() { String::new() } else { x.to_js_string() }).collect::<Vec<_>>().join(","),
            Json::Object(_) => "[object Object]".to_string(),
        }
    }

    /// `JSON.stringify(value)`
    pub fn stringify(&self) -> String {
        let mut out = String::new();
        write_json(self, &mut out, None, 0);
        out
    }
    /// `JSON.stringify(value, null, indent)`
    pub fn stringify_pretty(&self, indent: &str) -> String {
        let mut out = String::new();
        write_json(self, &mut out, if indent.is_empty() { None } else { Some(indent) }, 0);
        out
    }
}

impl Index<&str> for Json {
    type Output = Json;
    /// `obj[key]`, returning null if missing or not an object (JS would return undefined).
    fn index(&self, key: &str) -> &Json {
        self.get(key).unwrap_or(&JSON_NULL)
    }
}

impl Index<usize> for Json {
    type Output = Json;
    fn index(&self, i: usize) -> &Json {
        self.at(i).unwrap_or(&JSON_NULL)
    }
}

impl From<&str> for Json {
    fn from(s: &str) -> Json {
        Json::String(s.to_string())
    }
}
impl From<String> for Json {
    fn from(s: String) -> Json {
        Json::String(s)
    }
}
impl From<f64> for Json {
    fn from(n: f64) -> Json {
        Json::Number(n)
    }
}
impl From<bool> for Json {
    fn from(b: bool) -> Json {
        Json::Bool(b)
    }
}
impl From<Vec<Json>> for Json {
    fn from(v: Vec<Json>) -> Json {
        Json::Array(v)
    }
}
impl From<JsonMap> for Json {
    fn from(m: JsonMap) -> Json {
        Json::Object(m)
    }
}

/// Escapes a string as `JSON.stringify(str)` does (including the surrounding quotes).
pub fn json_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    write_json_string(s, &mut out);
    out
}

fn write_json_string(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn write_json(value: &Json, out: &mut String, indent: Option<&str>, level: usize) {
    match value {
        Json::Null => out.push_str("null"),
        Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Json::Number(n) => {
            if n.is_finite() {
                out.push_str(&crate::js::num_to_str(*n));
            } else {
                out.push_str("null");
            }
        }
        Json::String(s) => write_json_string(s, out),
        Json::Array(a) => {
            if a.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push('[');
            for (i, item) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                if let Some(ind) = indent {
                    out.push('\n');
                    out.push_str(&ind.repeat(level + 1));
                }
                write_json(item, out, indent, level + 1);
            }
            if let Some(ind) = indent {
                out.push('\n');
                out.push_str(&ind.repeat(level));
            }
            out.push(']');
        }
        Json::Object(o) => {
            if o.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push('{');
            for (i, (k, v)) in o.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                if let Some(ind) = indent {
                    out.push('\n');
                    out.push_str(&ind.repeat(level + 1));
                }
                write_json_string(k, out);
                out.push(':');
                if indent.is_some() {
                    out.push(' ');
                }
                write_json(v, out, indent, level + 1);
            }
            if let Some(ind) = indent {
                out.push('\n');
                out.push_str(&ind.repeat(level));
            }
            out.push('}');
        }
    }
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
    text: &'a str,
}

impl<'a> Parser<'a> {
    fn err(&self, msg: &str) -> String {
        let line = self.text[..self.pos.min(self.text.len())].matches('\n').count() + 1;
        format!("JSON parse error at byte {} (line {}): {}", self.pos, line, msg)
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && matches!(self.bytes[self.pos], b' ' | b'\t' | b'\n' | b'\r') {
            self.pos += 1;
        }
    }

    fn parse_value(&mut self) -> Result<Json, String> {
        if self.pos >= self.bytes.len() {
            return Err(self.err("Unexpected end of input"));
        }
        match self.bytes[self.pos] {
            b'{' => self.parse_object(),
            b'[' => self.parse_array(),
            b'"' => Ok(Json::String(self.parse_string()?)),
            b't' => self.parse_literal("true", Json::Bool(true)),
            b'f' => self.parse_literal("false", Json::Bool(false)),
            b'n' => self.parse_literal("null", Json::Null),
            b'-' | b'0'..=b'9' => self.parse_number(),
            _ => Err(self.err("Unexpected character")),
        }
    }

    fn parse_literal(&mut self, lit: &str, value: Json) -> Result<Json, String> {
        if self.bytes[self.pos..].starts_with(lit.as_bytes()) {
            self.pos += lit.len();
            Ok(value)
        } else {
            Err(self.err("Invalid literal"))
        }
    }

    fn parse_number(&mut self) -> Result<Json, String> {
        let start = self.pos;
        if self.bytes[self.pos] == b'-' {
            self.pos += 1;
        }
        while self.pos < self.bytes.len() && matches!(self.bytes[self.pos], b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-') {
            self.pos += 1;
        }
        let s = &self.text[start..self.pos];
        s.parse::<f64>().map(Json::Number).map_err(|_| self.err(&format!("Invalid number '{}'", s)))
    }

    fn parse_hex4(&mut self) -> Result<u32, String> {
        if self.pos + 4 > self.bytes.len() {
            return Err(self.err("Truncated \\u escape"));
        }
        let hex = &self.text[self.pos..self.pos + 4];
        let v = u32::from_str_radix(hex, 16).map_err(|_| self.err("Invalid \\u escape"))?;
        self.pos += 4;
        Ok(v)
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.pos += 1; // opening quote
        let mut out = String::new();
        loop {
            if self.pos >= self.bytes.len() {
                return Err(self.err("Unterminated string"));
            }
            let b = self.bytes[self.pos];
            match b {
                b'"' => {
                    self.pos += 1;
                    return Ok(out);
                }
                b'\\' => {
                    self.pos += 1;
                    if self.pos >= self.bytes.len() {
                        return Err(self.err("Unterminated escape"));
                    }
                    let e = self.bytes[self.pos];
                    self.pos += 1;
                    match e {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let mut code = self.parse_hex4()?;
                            if (0xD800..0xDC00).contains(&code) && self.bytes[self.pos..].starts_with(b"\\u") {
                                let save = self.pos;
                                self.pos += 2;
                                let low = self.parse_hex4()?;
                                if (0xDC00..0xE000).contains(&low) {
                                    code = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                                } else {
                                    self.pos = save;
                                }
                            }
                            //Lone surrogates cannot be represented in a Rust string; replace them.
                            out.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
                        }
                        _ => return Err(self.err("Invalid escape")),
                    }
                }
                _ => {
                    //Copy a run of plain bytes at once (always ends on a char boundary as '"' and '\\' are ASCII).
                    let start = self.pos;
                    while self.pos < self.bytes.len() && self.bytes[self.pos] != b'"' && self.bytes[self.pos] != b'\\' {
                        self.pos += 1;
                    }
                    out.push_str(&self.text[start..self.pos]);
                }
            }
        }
    }

    fn parse_array(&mut self) -> Result<Json, String> {
        self.pos += 1;
        let mut arr = Vec::new();
        self.skip_ws();
        if self.pos < self.bytes.len() && self.bytes[self.pos] == b']' {
            self.pos += 1;
            return Ok(Json::Array(arr));
        }
        loop {
            self.skip_ws();
            arr.push(self.parse_value()?);
            self.skip_ws();
            if self.pos >= self.bytes.len() {
                return Err(self.err("Unterminated array"));
            }
            match self.bytes[self.pos] {
                b',' => self.pos += 1,
                b']' => {
                    self.pos += 1;
                    return Ok(Json::Array(arr));
                }
                _ => return Err(self.err("Expected ',' or ']'")),
            }
        }
    }

    fn parse_object(&mut self) -> Result<Json, String> {
        self.pos += 1;
        let mut map = JsonMap::new();
        self.skip_ws();
        if self.pos < self.bytes.len() && self.bytes[self.pos] == b'}' {
            self.pos += 1;
            return Ok(Json::Object(map));
        }
        loop {
            self.skip_ws();
            if self.pos >= self.bytes.len() || self.bytes[self.pos] != b'"' {
                return Err(self.err("Expected object key"));
            }
            let key = self.parse_string()?;
            self.skip_ws();
            if self.pos >= self.bytes.len() || self.bytes[self.pos] != b':' {
                return Err(self.err("Expected ':'"));
            }
            self.pos += 1;
            self.skip_ws();
            let value = self.parse_value()?;
            map.insert(key, value);
            self.skip_ws();
            if self.pos >= self.bytes.len() {
                return Err(self.err("Unterminated object"));
            }
            match self.bytes[self.pos] {
                b',' => self.pos += 1,
                b'}' => {
                    self.pos += 1;
                    return Ok(Json::Object(map));
                }
                _ => return Err(self.err("Expected ',' or '}'")),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let text = r#"{"b":1,"a":[true,false,null,"x\né😀"],"c":{"d":-1.5e3}}"#;
        let v = Json::parse(text).unwrap();
        assert_eq!(v.keys(), vec!["b", "a", "c"]);
        assert_eq!(v["a"][3].as_str().unwrap(), "x\né😀");
        assert_eq!(v["c"]["d"].as_f64().unwrap(), -1500.0);
        assert!(v["missing"].is_null());
        let again = Json::parse(&v.stringify()).unwrap();
        assert_eq!(v, again);
    }

    #[test]
    fn ordered_map_remove_keeps_order() {
        let mut m: OrderedMap<i32> = OrderedMap::new();
        m.insert("a", 1);
        m.insert("b", 2);
        m.insert("c", 3);
        m.remove("b");
        m.insert("a", 10);
        assert_eq!(m.key_vec(), vec!["a", "c"]);
        assert_eq!(m.get("a"), Some(&10));
        assert_eq!(m.position("c"), Some(1));
    }

    #[test]
    fn ordered_map_js_integer_key_order() {
        let mut m: OrderedMap<i32> = OrderedMap::new();
        for k in ["all", "b", "10", "2", "02", "-1", "0"] {
            m.insert(k, 0);
        }
        assert_eq!(m.key_vec(), vec!["0", "2", "10", "all", "b", "02", "-1"]);
        for k in m.key_vec() {
            assert_eq!(m.get_index(m.position(&k).unwrap()).unwrap().0, &k);
        }
    }
}
