// Runs the cases of rust/tests/error_cases.json through the TypeScript compiler (out/overpy_standalone.js, built with
// `node esbuild.js --target standalone`) and writes rust/tests/error_expectations.json, which tests/error_messages.rs
// compares the Rust port against.
// Usage (from the repo root): node rust/tools/gen_error_expectations.mjs [path/to/overpy_standalone.js]
import { readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const standalonePath = process.argv[2] ?? path.join(repoRoot, "out/overpy_standalone.js");
const { compile, decompileAllRules, readyPromise } = await import(pathToFileURL(standalonePath).href);
await readyPromise;

//Same root path as the Rust test (forward slashes, trailing slash)
const rootPath = path.join(repoRoot, "src/tests/").replaceAll("\\", "/");
const cases = JSON.parse(readFileSync(path.join(repoRoot, "rust/tests/error_cases.json"), "utf8"));

//Error messages can contain the (machine-specific) root path: replace it with "<root>/" (both slash styles, any drive letter case).
//tests/error_messages.rs does the same with its own root path.
function replaceRootPath(message) {
    const escape = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    let result = message;
    for (const variant of [rootPath, rootPath.replaceAll("/", "\\")]) {
        result = result.replace(new RegExp(escape(variant), "gi"), "<root>/");
    }
    return result;
}

//The TS compiler prints warnings with console.warn; silence them here.
console.warn = () => {};

const expectations = [];
for (const testCase of cases) {
    let outcome;
    try {
        if ("compile" in testCase) {
            outcome = { ok: (await compile(testCase.compile, "en-US", rootPath, "test.opy")).result };
        } else {
            outcome = { ok: await decompileAllRules(testCase.decompile) };
        }
    } catch (e) {
        outcome = { error: replaceRootPath(e.message) };
    }
    expectations.push({ name: testCase.name, ...outcome });
    console.log((outcome.error !== undefined ? "error " : "ok    ") + testCase.name);
}
writeFileSync(path.join(repoRoot, "rust/tests/error_expectations.json"), JSON.stringify(expectations, null, 4) + "\n");
