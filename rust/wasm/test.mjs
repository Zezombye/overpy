// Runs the compilation/decompilation fixtures of src/tests through the WebAssembly build, the way a browser would use it
// (no file system: the files that can be included are passed in the `files` option).
// Usage (from the repo root), after building overpy.wasm (see rust/README.md): node rust/wasm/test.mjs
import { readFileSync, readdirSync, statSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { loadOverpy } from "./overpy.mjs";

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const wasmPath = path.join(repoRoot, "rust/target/wasm32-unknown-unknown/release/overpy.wasm");
const testsDir = path.join(repoRoot, "src/tests");
//Virtual root path: the files exist only in the overlay
const rootPath = "/tests/";
//include.opy/postCompileHook.opy need JavaScript execution; translations*.opy write .po files (no file system in WebAssembly).
const SKIPPED_TESTS = new Set(["include.opy", "postCompileHook.opy", "translations.opy", "translations2.opy"]);

function listFiles(dir) {
    return readdirSync(dir).flatMap((f) => {
        const p = path.join(dir, f);
        return statSync(p).isDirectory() ? listFiles(p) : [p];
    });
}
const files = {};
for (const file of listFiles(testsDir)) {
    files[rootPath + path.relative(testsDir, file).replaceAll("\\", "/")] = readFileSync(file, "utf8");
}

const normalize = (s) => s.replace(/\r\n/g, "\n");
const overpy = await loadOverpy(readFileSync(wasmPath));
let failures = 0;
let passed = 0;
const t0 = performance.now();

for (const file of readdirSync(testsDir).filter((f) => f.endsWith(".opy")).sort()) {
    if (SKIPPED_TESTS.has(file)) continue;
    const expected = normalize(readFileSync(path.join(testsDir, "results", file.replace(".opy", ".txt")), "utf8"));
    try {
        const { result } = overpy.compile(files[rootPath + file], { language: "en-US", rootPath, mainFileName: file, files });
        if (normalize(result) !== expected) {
            failures++;
            console.log("DIFF   compile " + file);
        } else {
            passed++;
        }
    } catch (e) {
        failures++;
        console.log("ERROR  compile " + file + ": " + e.message);
    }
}

const decompilerDir = path.join(testsDir, "decompiler");
for (const file of readdirSync(decompilerDir).filter((f) => f.endsWith(".txt")).sort()) {
    const expected = normalize(readFileSync(path.join(decompilerDir, "results", file.replace(".txt", ".opy")), "utf8"));
    try {
        const { result } = overpy.decompile(readFileSync(path.join(decompilerDir, file), "utf8"));
        if (normalize(result) !== expected) {
            failures++;
            console.log("DIFF   decompile " + file);
        } else {
            passed++;
        }
    } catch (e) {
        failures++;
        console.log("ERROR  decompile " + file + ": " + e.message);
    }
}

//An OverPy error must come back as an exception with its message and file stack, without breaking the module.
try {
    overpy.compile('rule "a":\n    A = foo()\n');
    failures++;
    console.log("ERROR  expected a compilation error");
} catch (e) {
    if (e.name !== "OpyError" || !e.message.startsWith("Unknown function 'foo'") || !Array.isArray(e.fileStack)) {
        failures++;
        console.log("ERROR  unexpected error object: " + e.name + " " + e.message);
    } else {
        passed++;
    }
}
const { result } = overpy.compile('rule "a":\n    A = 1\n');
if (!result.includes("Set Global Variable(A, 1);")) {
    failures++;
    console.log("ERROR  the module does not work after an error");
} else {
    passed++;
}

console.log(`${passed} passed, ${failures} failed (${Math.round(performance.now() - t0)} ms)`);
process.exit(failures ? 1 : 0);
