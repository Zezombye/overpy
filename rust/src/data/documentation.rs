//! Port of src/data/opy/documentation.ts. The `documentationKw` table itself is loaded from the JSON data
//! (`g().documentation_kw`, an object of LocalizableStrings: `{"en-US": "...", "ko-KR": "..."}`).

use crate::prelude::*;

/// `documentationKw[key]`. The TS `DocumentationKey` type guarantees that the key exists; an unknown key is a bug.
fn documentation_entry(key: &str) -> &'static Json {
    g().documentation_kw.get(key).unwrap_or_else(|| panic!("Unknown documentation key '{}'", key))
}

/// `getLocalizedString(value, language)`: `value` is a string, a LocalizableString object (language -> string), or None (undefined).
pub fn get_localized_string(value: Option<&Json>, language: &str) -> String {
    let value = match value {
        None | Some(Json::Null) => return String::new(),
        Some(value) => value,
    };
    if let Json::String(s) = value {
        return s.clone();
    }
    //value[language] ?? value["en-US"] ?? ""
    match value.get(language).filter(|x| !x.is_null()).or_else(|| value.get("en-US").filter(|x| !x.is_null())) {
        Some(localized) => localized.to_js_string(),
        None => String::new(),
    }
}

/// `formatDocumentation(key, language, ...args)`: replaces `{0}`, `{1}`... by the arguments (strings or numbers).
pub fn format_documentation(key: &str, language: &str, args: &[Json]) -> String {
    let mut result = get_localized_string(Some(documentation_entry(key)), language);
    for (index, arg) in args.iter().enumerate() {
        //result.replaceAll(`{${index}}`, String(arg))
        result = result.replace(&format!("{{{}}}", index), &arg.to_js_string());
    }
    result
}

/// `localizableDocumentation(key, ...args)`: the formatted documentation in each language of the entry, as a LocalizableString object.
pub fn localizable_documentation(key: &str, args: &[Json]) -> Json {
    let mut result = Json::new_object();
    for language in documentation_entry(key).keys() {
        let formatted = format_documentation(key, &language, args);
        result.set(language, Json::String(formatted));
    }
    result
}
