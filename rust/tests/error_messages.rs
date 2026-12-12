//! Compares the outcome (output or exact error message, file stack included) of the Rust port with the TypeScript
//! compiler on the inputs of `tests/error_cases.json`. The expected outcomes in `tests/error_expectations.json` are
//! generated from the TS compiler by `tools/gen_error_expectations.mjs`.

use std::fs;
use std::path::PathBuf;

use overpy::json::Json;

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn load(name: &str) -> Json {
    let text = fs::read_to_string(manifest_dir().join("tests").join(name)).unwrap_or_else(|e| panic!("could not read {}: {}", name, e));
    Json::parse(&text).unwrap_or_else(|e| panic!("could not parse {}: {}", name, e))
}

/// Replaces the (machine-specific) root path by "<root>/" in an error message, in both slash styles and ignoring
/// the case (Windows drive letters), like tools/gen_error_expectations.mjs.
fn replace_root_path(message: &str, root_path: &str) -> String {
    let mut result = message.to_string();
    for variant in [root_path.to_string(), root_path.replace('/', "\\")] {
        let lower_variant = variant.to_lowercase();
        loop {
            //ASCII-only lowercasing keeps byte offsets identical between `result` and `lower`
            let lower = result.to_ascii_lowercase();
            match lower.find(&lower_variant.to_ascii_lowercase()) {
                Some(i) => result.replace_range(i..i + variant.len(), "<root>/"),
                None => break,
            }
        }
    }
    result
}

#[test]
fn error_messages_match_typescript() {
    let cases = load("error_cases.json");
    let expectations = load("error_expectations.json");
    let cases = cases.as_array().expect("error_cases.json must be an array");
    let expectations = expectations.as_array().expect("error_expectations.json must be an array");
    assert_eq!(cases.len(), expectations.len(), "error_expectations.json is out of date: regenerate it with tools/gen_error_expectations.mjs");

    //Same root path as tools/gen_error_expectations.mjs
    let root_path = manifest_dir().join("..").join("src").join("tests");
    let root_path = std::fs::canonicalize(&root_path).unwrap().to_string_lossy().replace('\\', "/");
    //canonicalize gives a \\?\ prefix on Windows
    let root_path = root_path.trim_start_matches("//?/").to_string() + "/";

    let mut failures: Vec<String> = Vec::new();
    for (case, expected) in cases.iter().zip(expectations.iter()) {
        let name = case.get_str("name").unwrap();
        assert_eq!(expected.get_str("name"), Some(name), "error_expectations.json is out of date");
        let outcome = if let Some(content) = case.get_str("compile") {
            overpy::compile(content, "en-US", &root_path, "test.opy").map(|r| r.result)
        } else {
            overpy::decompiler::decompiler::decompile_all_rules(case.get_str("decompile").unwrap(), "en-US", Default::default())
        };
        match (outcome, expected.get_str("ok"), expected.get_str("error")) {
            (Ok(result), Some(expected_result), _) => {
                if result.replace("\r\n", "\n") != expected_result.replace("\r\n", "\n") {
                    failures.push(format!("{}: output differs\n--- expected\n{}\n--- actual\n{}", name, expected_result, result));
                }
            }
            (Err(e), _, Some(expected_message)) => {
                let message = replace_root_path(&e.message, &root_path);
                if message != expected_message {
                    failures.push(format!("{}: error message differs\n  expected: {:?}\n  actual:   {:?}", name, expected_message, message));
                }
            }
            (Ok(result), None, Some(expected_message)) => failures.push(format!("{}: expected the error {:?}, but compiled to:\n{}", name, expected_message, result)),
            (Err(e), Some(_), None) => failures.push(format!("{}: expected a successful compilation, got the error {:?}", name, e.message)),
            _ => panic!("invalid expectation for {}", name),
        }
    }
    if !failures.is_empty() {
        panic!("{} case(s) differ from the TypeScript compiler:\n\n{}", failures.len(), failures.join("\n\n"));
    }
}
