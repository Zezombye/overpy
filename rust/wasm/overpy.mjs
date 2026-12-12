// JS glue for the WebAssembly build of the OverPy Rust port (no wasm-bindgen; see src/wasm_api.rs for the protocol).
//
// Build: cargo rustc --release --lib --crate-type cdylib --target wasm32-unknown-unknown
//        -> target/wasm32-unknown-unknown/release/overpy.wasm
//
// Usage:
//   import { loadOverpy } from "./overpy.mjs";
//   const overpy = await loadOverpy(wasmBytes);   // ArrayBuffer/Uint8Array/Response/WebAssembly.Module
//   const { result, warnings } = overpy.compile(source, { language: "en-US", files: { "/path/lib.opy": "..." } });
//   const { result } = overpy.decompile(workshopCode);
// Errors are thrown as `OverPyError` (message, fileStack), like the OpyError of the TypeScript version.

export class OverPyError extends Error {
    constructor(message, fileStack) {
        super(message);
        this.name = "OpyError";
        this.fileStack = fileStack ?? undefined;
    }
}

const encoder = new TextEncoder();
const decoder = new TextDecoder();

export async function loadOverpy(source) {
    let instance;
    if (source instanceof WebAssembly.Module) {
        instance = await WebAssembly.instantiate(source, {});
    } else if (typeof Response !== "undefined" && source instanceof Response) {
        ({ instance } = await WebAssembly.instantiateStreaming(source, {}));
    } else {
        ({ instance } = await WebAssembly.instantiate(source, {}));
    }
    const ex = instance.exports;

    function writeString(str) {
        const bytes = encoder.encode(str);
        const ptr = ex.overpy_alloc(bytes.length);
        //Re-read the memory buffer after each allocation, as the memory may have grown.
        new Uint8Array(ex.memory.buffer, ptr, bytes.length).set(bytes);
        return [ptr, bytes.length];
    }

    function call(entryPoint, content, options) {
        const [contentPtr, contentLen] = writeString(content);
        const [optionsPtr, optionsLen] = writeString(JSON.stringify(options ?? {}));
        //The entry point takes ownership of (and frees) both buffers.
        const status = ex[entryPoint](contentPtr, contentLen, optionsPtr, optionsLen);
        const output = decoder.decode(new Uint8Array(ex.memory.buffer, ex.overpy_output_ptr(), ex.overpy_output_len()));
        const answer = JSON.parse(output);
        if (status === 0) {
            return answer;
        }
        if (status === 1) {
            throw new OverPyError(answer.message, answer.fileStack);
        }
        throw new Error(answer.message);
    }

    return {
        /** @returns {{result: string, warnings: {message: string, fileStack: object[]}[], nbElements: number}} */
        compile: (content, options) => call("overpy_compile", content, options),
        /** @returns {{result: string}} */
        decompile: (content, options) => call("overpy_decompile", content, options),
    };
}
