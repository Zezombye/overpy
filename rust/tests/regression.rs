//! Port of the compilation part of runTests.mjs: compiles every `src/tests/*.opy` file of the TS project and
//! compares the output with `src/tests/results/*.txt` (line endings normalized).
//! Run with `cargo test --release -- --nocapture`.

use std::fs;
use std::path::PathBuf;

//Same allocator as the CLI, so that the fixtures also exercise it.
#[global_allocator]
static ALLOCATOR: overpy::allocator::OverpyAllocator = overpy::allocator::OverpyAllocator;

/// Tests that need JavaScript execution (script macros / #!postCompileHook), which the Rust port does not support.
const JS_TESTS: [&str; 2] = ["include.opy", "postCompileHook.opy"];

fn ts_tests_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("src").join("tests")
}

fn normalize(s: &str) -> String {
    s.replace("\r\n", "\n")
}

/// Returns a short description of the first difference between two texts, if any.
fn first_difference(expected: &str, actual: &str) -> Option<String> {
    let expected_lines: Vec<&str> = expected.split('\n').collect();
    let actual_lines: Vec<&str> = actual.split('\n').collect();
    for i in 0..expected_lines.len().max(actual_lines.len()) {
        let e = expected_lines.get(i).copied();
        let a = actual_lines.get(i).copied();
        if e != a {
            return Some(format!("line {}:\n  expected: {:?}\n  actual:   {:?}", i + 1, e, a));
        }
    }
    None
}

#[test]
fn compilation_tests() {
    let tests_dir = ts_tests_dir();
    let root_path = tests_dir.to_string_lossy().replace('\\', "/") + "/";
    let mut files: Vec<String> = fs::read_dir(&tests_dir)
        .expect("could not read the TS tests folder")
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .filter(|f| f.ends_with(".opy"))
        .collect();
    files.sort();

    let mut failures: Vec<String> = Vec::new();
    for file in files.iter() {
        if JS_TESTS.contains(&file.as_str()) {
            println!("Skipping {} (needs JavaScript execution)", file);
            continue;
        }
        println!("Running test {}", file);
        let input = fs::read_to_string(tests_dir.join(file)).unwrap();
        let expected_path = tests_dir.join("results").join(file.replace(".opy", ".txt"));
        let expected = match fs::read_to_string(&expected_path) {
            Ok(e) => normalize(&e),
            Err(_) => {
                println!("  no expected output for {}", file);
                continue;
            }
        };
        match overpy::compile(&input, "en-US", &root_path, file) {
            Ok(result) => {
                if let Some(diff) = first_difference(&expected, &normalize(&result.result)) {
                    failures.push(format!("{}: output differs at {}", file, diff));
                }
            }
            Err(e) => failures.push(format!("{}: compilation error: {}", file, e.message)),
        }
    }

    if !failures.is_empty() {
        panic!("{} compilation test(s) failed:\n\n{}", failures.len(), failures.join("\n\n"));
    }
}

/// Port of the decompilation part of runTests.mjs: decompiles every `src/tests/decompiler/*.txt` file and compares
/// the output with `src/tests/decompiler/results/*.opy`.
#[test]
fn decompilation_tests() {
    let tests_dir = ts_tests_dir().join("decompiler");
    let mut files: Vec<String> = fs::read_dir(&tests_dir)
        .expect("could not read the TS decompiler tests folder")
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .filter(|f| f.ends_with(".txt"))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no decompiler test found");

    let mut failures: Vec<String> = Vec::new();
    for file in files.iter() {
        println!("Running decompiler test {}", file);
        let input = fs::read_to_string(tests_dir.join(file)).unwrap();
        let expected_path = tests_dir.join("results").join(file.replace(".txt", ".opy"));
        let expected = match fs::read_to_string(&expected_path) {
            Ok(e) => normalize(&e),
            Err(_) => {
                println!("  no expected output for {}", file);
                continue;
            }
        };
        match overpy::decompiler::decompiler::decompile_all_rules(&input, "en-US", Default::default()) {
            Ok(result) => {
                if let Some(diff) = first_difference(&expected, &normalize(&result)) {
                    failures.push(format!("{}: output differs at {}", file, diff));
                }
            }
            Err(e) => failures.push(format!("{}: decompilation error: {}", file, e.message)),
        }
    }

    if !failures.is_empty() {
        panic!("{} decompilation test(s) failed:\n\n{}", failures.len(), failures.join("\n\n"));
    }
}
