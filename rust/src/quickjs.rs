//! Port of src/quickjs.ts (stub).
//!
//! The TS code executes JavaScript (script macros and `#!postCompileHook`) in a sandboxed QuickJS runtime
//! (quickjs-emscripten, WebAssembly). Executing JavaScript requires a JS engine, which cannot be embedded
//! without external crates, so the Rust port does not support it: `execute_quick_js_script` always throws.
//!
//! Constants of the TS implementation, for reference:
//! - `QUICKJS_WASM_ASSET_NAME = "quickjs-ng.wasm"`
//! - `MACRO_TIMEOUT_MS = 1_000` (timeout of script macros)
//! - `POST_COMPILE_HOOK_TIMEOUT_MS = 2_000` (timeout of post-compile hooks)
//! - `MAX_RUNTIME_MEMORY_BYTES = 64 * 1024 * 1024`
//! - `MAX_RUNTIME_STACK_BYTES = 512 * 1024`
//!
//! The TS version also caches the results of the scripts (keyed by script text) and remaps the line numbers of
//! script errors by `lineOffset` (the number of lines of the built-in JS functions prepended to macro scripts).

use crate::utils::logging::{opy_error, OpyResult};

/// `ScriptExecutionKind`: determines the timeout of the script (`getTimeoutMs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptExecutionKind {
    /// "macro" (the default)
    Macro,
    /// "postCompileHook"
    PostCompileHook,
}

/// `initializeQuickJSRuntime()`: no-op, as there is no JS runtime in the Rust port.
pub fn initialize_quick_js_runtime() {}

/// `executeQuickJSScript(script, {filename, kind, lineOffset})`: always returns an OpyError, as JavaScript execution is not supported in the Rust port.
pub fn execute_quick_js_script(script: &str, filename: Option<&str>, kind: ScriptExecutionKind, line_offset: usize) -> OpyResult<String> {
    let _ = (script, kind, line_offset);
    let message = "JavaScript execution (script macros and #!postCompileHook) is not supported in the Rust port of OverPy";
    match filename {
        Some(filename) => Err(opy_error(&format!("{} (script '{}')", message, filename), None)),
        None => Err(opy_error(message, None)),
    }
}
