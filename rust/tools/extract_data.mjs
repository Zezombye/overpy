// Regenerates rust/data/*.json from the TypeScript data modules in src/data.
// The dumped values are the module-level values, i.e. BEFORE the post-load tasks of globalVars.ts run
// (those tasks are ported to Rust in src/global_vars.rs).
// Usage (from the repo root): node rust/tools/extract_data.mjs
import { build } from "esbuild";
import { writeFileSync, mkdirSync, rmSync } from "node:fs";
import { fileURLToPath, pathToFileURL } from "node:url";
import path from "node:path";

const toolsDir = path.dirname(fileURLToPath(import.meta.url));
const rustDir = path.resolve(toolsDir, "..");
const srcDir = path.resolve(rustDir, "..", "src");
const outDir = path.join(rustDir, "data");

const modules = {
    actions: "data/actions.ts",
    constants: "data/constants.ts",
    customGameSettings: "data/customGameSettings.ts",
    gamemodes: "data/gamemodes.ts",
    heroes: "data/heroes.ts",
    localizedStrings: "data/localizedStrings.ts",
    maps: "data/maps.ts",
    other: "data/other.ts",
    values: "data/values.ts",
    opyAnnotations: "data/opy/annotations.ts",
    opyBlizzardGlobal: "data/opy/blizzardGlobal.ts",
    opyConstants: "data/opy/constants.ts",
    opyDocumentation: "data/opy/documentation.ts",
    opyFunctions: "data/opy/functions.ts",
    opyInternalFunctions: "data/opy/internalFunctions.ts",
    opyKeywords: "data/opy/keywords.ts",
    opyMacros: "data/opy/macros.ts",
    opyMemberFunctions: "data/opy/memberFunctions.ts",
    opyModules: "data/opy/modules.ts",
    opyPreprocessing: "data/opy/preprocessing.ts",
    opyStringEntities: "data/opy/stringEntities.ts",
    opyTextures: "data/opy/textures.ts",
};

const entry = Object.entries(modules)
    .map(([name, file]) => `export * as ${name} from ${JSON.stringify(path.join(srcDir, file).replaceAll("\\", "/"))};`)
    .join("\n");

const bundlePath = path.join(toolsDir, ".extract_data_bundle.mjs");
await build({
    stdin: { contents: entry, resolveDir: srcDir, loader: "ts" },
    bundle: true,
    format: "esm",
    platform: "node",
    outfile: bundlePath,
    logLevel: "warning",
    external: ["vscode", "quickjs-emscripten-core", "@jitl/*"],
});

const bundle = await import(pathToFileURL(bundlePath).href);
rmSync(bundlePath);

//Fail loudly on values that JSON cannot represent, rather than silently dropping them.
function check(value, where) {
    if (typeof value === "function") {
        return false;
    }
    if (typeof value === "number" && !Number.isFinite(value)) {
        throw new Error(`Non-finite number at ${where}`);
    }
    if (value === undefined) {
        throw new Error(`undefined value at ${where}`);
    }
    if (typeof value === "object" && value !== null) {
        for (const [k, v] of Object.entries(value)) {
            if (check(v, where + "." + k) === false) {
                throw new Error(`Function value at ${where}.${k}`);
            }
        }
    }
    return true;
}

mkdirSync(outDir, { recursive: true });
for (const name of Object.keys(modules)) {
    const result = {};
    for (const [exportName, value] of Object.entries(bundle[name])) {
        if (typeof value === "function") {
            continue; //helper functions (eg documentation.ts) are ported by hand
        }
        check(value, name + "." + exportName);
        result[exportName] = value;
    }
    writeFileSync(path.join(outDir, name + ".json"), JSON.stringify(result, null, 1) + "\n");
    console.log("Wrote " + name + ".json (" + Object.keys(result).join(", ") + ")");
}
