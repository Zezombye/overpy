//! C ABI entry points, used by the WebAssembly build (`wasm32-unknown-unknown`) through the JS glue in
//! `wasm/overpy.mjs`. No wasm-bindgen: strings cross the boundary as UTF-8 bytes in the module's memory, and every
//! call answers with a JSON document.
//!
//! Protocol:
//! 1. the host allocates input buffers with `overpy_alloc(len)` and writes UTF-8 bytes into them;
//! 2. it calls `overpy_compile` / `overpy_decompile` with (pointer, length) pairs; the inputs are freed by the call;
//! 3. the call returns 0 on success, 1 on an OverPy error (2 if the input was not valid UTF-8/JSON);
//! 4. the host reads the JSON answer at `overpy_output_ptr()` (`overpy_output_len()` bytes). It stays valid until the next call.
//!
//! The functions also compile on native targets (they are plain `extern "C"` functions), which keeps them type-checked
//! by the normal build.

use std::cell::RefCell;
use crate::fxhash::FxHashMap as HashMap;

use crate::decompiler::decompiler::{decompile_all_rules, DecompileOptions};
use crate::json::{Json, JsonMap};
use crate::types::{CompilationDiagnostic, FileStack, Severity};
use crate::utils::file::set_file_content_overlay;
use crate::utils::logging::OpyError;

thread_local! {
    static OUTPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

const STATUS_OK: u32 = 0;
const STATUS_OPY_ERROR: u32 = 1;
const STATUS_INVALID_INPUT: u32 = 2;

/// Allocates `len` zeroed bytes and returns a pointer to them (to be passed back to an entry point, which frees them).
#[no_mangle]
pub extern "C" fn overpy_alloc(len: usize) -> *mut u8 {
    //A boxed slice has exactly `len` bytes, so it can be rebuilt from (ptr, len) without knowing a capacity.
    Box::into_raw(vec![0u8; len].into_boxed_slice()) as *mut u8
}

/// Rebuilds the boxed slice allocated by `overpy_alloc`.
///
/// # Safety
/// `ptr` must come from `overpy_alloc(len)` with the same `len`, and must not be used afterwards.
unsafe fn reclaim(ptr: *mut u8, len: usize) -> Box<[u8]> {
    Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len))
}

/// Frees a buffer returned by `overpy_alloc` that was not passed to an entry point.
///
/// # Safety
/// `ptr` must come from `overpy_alloc(len)` with the same `len`, and must not be used afterwards.
#[no_mangle]
pub unsafe extern "C" fn overpy_free(ptr: *mut u8, len: usize) {
    drop(reclaim(ptr, len));
}

#[no_mangle]
pub extern "C" fn overpy_output_ptr() -> *const u8 {
    OUTPUT.with(|o| o.borrow().as_ptr())
}

#[no_mangle]
pub extern "C" fn overpy_output_len() -> usize {
    OUTPUT.with(|o| o.borrow().len())
}

/// Takes ownership of an input buffer written by the host, and decodes it as UTF-8.
///
/// # Safety
/// `ptr` must come from `overpy_alloc(len)`, with `len` initialized bytes.
unsafe fn take_input(ptr: *mut u8, len: usize) -> Result<String, String> {
    let bytes = reclaim(ptr, len).into_vec();
    String::from_utf8(bytes).map_err(|e| format!("Input is not valid UTF-8: {}", e))
}

fn set_output(json: Json) {
    let text = json.stringify();
    OUTPUT.with(|o| *o.borrow_mut() = text.into_bytes());
}

fn invalid_input(message: String) -> u32 {
    let mut answer = JsonMap::new();
    answer.insert("message", Json::String(message));
    set_output(Json::Object(answer));
    STATUS_INVALID_INPUT
}

pub fn file_stack_to_json(file_stack: &FileStack) -> Json {
    let opt = |v: Option<i64>| v.map(|n| Json::Number(n as f64)).unwrap_or(Json::Null);
    Json::Array(
        file_stack
            .iter()
            .map(|member| {
                let mut m = JsonMap::new();
                m.insert("name", Json::String(member.name.to_string()));
                if let Some(path) = &member.path {
                    m.insert("path", Json::String(path.to_string()));
                }
                m.insert("startLine", opt(member.start_line));
                m.insert("startCol", opt(member.start_col));
                m.insert("endLine", opt(member.end_line));
                m.insert("endCol", opt(member.end_col));
                m.insert("staticMember", Json::Bool(member.static_member));
                Json::Object(m)
            })
            .collect(),
    )
}

fn diagnostic_to_json(diagnostic: &CompilationDiagnostic) -> Json {
    let mut m = JsonMap::new();
    m.insert("message", Json::String(diagnostic.message.clone()));
    m.insert("fileStack", diagnostic.file_stack.as_ref().map(file_stack_to_json).unwrap_or(Json::Null));
    m.insert("severity", Json::String(if diagnostic.severity == Severity::Error { "error" } else { "warning" }.to_string()));
    Json::Object(m)
}

fn error_to_json(error: &OpyError) -> Json {
    diagnostic_to_json(&error.to_diagnostic())
}

fn strings_to_json(v: &[String]) -> Json {
    Json::Array(v.iter().map(|s| Json::String(s.clone())).collect())
}

/// Reads the `files` option (`{path: content}`), used as the file overlay (the WebAssembly build has no file system).
fn apply_file_overlay(options: &Json) -> Result<(), String> {
    let mut overlay: HashMap<String, String> = HashMap::default();
    if let Some(files) = options.get("files") {
        let files = files.as_object().ok_or("'files' must be an object of path -> content")?;
        for (path, content) in files.iter() {
            let content = content.as_str().ok_or_else(|| format!("The content of file '{}' must be a string", path))?;
            overlay.insert(path.clone(), content.to_string());
        }
    }
    set_file_content_overlay(overlay);
    Ok(())
}

/// Compiles OverPy code. Options (JSON object, all optional): `language` ("en-US"), `rootPath`, `mainFileName`,
/// `files` (`{path: content}`, for `#!include` and friends).
/// Answer: `{result, warnings, hiddenWarnings, nbElements, activatedExtensions, spentExtensionPoints,
/// availableExtensionPoints, mainFileName, rootPath, importedFiles, writeToOutputFile}`, or the error `{message, fileStack, severity}`.
///
/// # Safety
/// Both buffers must come from `overpy_alloc` (see the module docs); they are freed by this call.
#[no_mangle]
pub unsafe extern "C" fn overpy_compile(content_ptr: *mut u8, content_len: usize, options_ptr: *mut u8, options_len: usize) -> u32 {
    let content = take_input(content_ptr, content_len);
    let options = take_input(options_ptr, options_len);
    let (content, options) = match (content, options) {
        (Ok(c), Ok(o)) => (c, o),
        (Err(e), _) | (_, Err(e)) => return invalid_input(e),
    };
    let options = if options.trim().is_empty() { Json::new_object() } else { match Json::parse(&options) {
        Ok(o) => o,
        Err(e) => return invalid_input(format!("Invalid options: {}", e)),
    } };
    if let Err(e) = apply_file_overlay(&options) {
        return invalid_input(e);
    }
    let language = options.get_str("language").unwrap_or("en-US");
    let root_path = options.get_str("rootPath").unwrap_or("");
    let main_file_name = options.get_str("mainFileName").unwrap_or("");

    match crate::compile(&content, language, root_path, main_file_name) {
        Ok(r) => {
            let mut m = JsonMap::new();
            m.insert("result", Json::String(r.result));
            m.insert("warnings", Json::Array(r.encountered_warnings.iter().map(diagnostic_to_json).collect()));
            m.insert("hiddenWarnings", strings_to_json(&r.hidden_warnings));
            m.insert("nbElements", Json::Number(r.nb_elements as f64));
            m.insert("activatedExtensions", strings_to_json(&r.activated_extensions));
            m.insert("spentExtensionPoints", Json::Number(r.spent_extension_points));
            m.insert("availableExtensionPoints", Json::Number(r.available_extension_points as f64));
            m.insert("mainFileName", Json::String(r.main_file_name));
            m.insert("rootPath", Json::String(r.root_path));
            m.insert("importedFiles", strings_to_json(&r.imported_files));
            m.insert("writeToOutputFile", Json::Bool(r.write_to_output_file));
            set_output(Json::Object(m));
            STATUS_OK
        }
        Err(e) => {
            set_output(error_to_json(&e));
            STATUS_OPY_ERROR
        }
    }
}

/// Decompiles workshop code. Options (JSON object, all optional): `language` ("en-US"), `ignoreVariableIndex`,
/// `ignoreSubroutineIndex`, `declareUnknownNames` (booleans).
/// Answer: `{result}`, or the error `{message, fileStack, severity}`.
///
/// # Safety
/// Both buffers must come from `overpy_alloc` (see the module docs); they are freed by this call.
#[no_mangle]
pub unsafe extern "C" fn overpy_decompile(content_ptr: *mut u8, content_len: usize, options_ptr: *mut u8, options_len: usize) -> u32 {
    let content = take_input(content_ptr, content_len);
    let options = take_input(options_ptr, options_len);
    let (content, options) = match (content, options) {
        (Ok(c), Ok(o)) => (c, o),
        (Err(e), _) | (_, Err(e)) => return invalid_input(e),
    };
    let options = if options.trim().is_empty() { Json::new_object() } else { match Json::parse(&options) {
        Ok(o) => o,
        Err(e) => return invalid_input(format!("Invalid options: {}", e)),
    } };
    let language = options.get_str("language").unwrap_or("en-US").to_string();
    let decompile_options = DecompileOptions {
        ignore_variable_index: options.get_truthy("ignoreVariableIndex"),
        ignore_subroutine_index: options.get_truthy("ignoreSubroutineIndex"),
        declare_unknown_names: options.get_truthy("declareUnknownNames"),
    };
    match decompile_all_rules(&content, &language, decompile_options) {
        Ok(result) => {
            let mut m = JsonMap::new();
            m.insert("result", Json::String(result));
            set_output(Json::Object(m));
            STATUS_OK
        }
        Err(e) => {
            set_output(error_to_json(&e));
            STATUS_OPY_ERROR
        }
    }
}
