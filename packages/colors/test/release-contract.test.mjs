import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const root = new URL("../", import.meta.url);
const read = (name) => readFileSync(new URL(name, root), "utf8");
const pkg = JSON.parse(read("package.json"));

test("terminal tar inventory is exact and excludes retired roots", () => {
  const required = new Set([
    "LICENSE", "NOTICE.md", "LICENSES/CC-BY-4.0.txt", "LICENSES/CC-BY-SA-4.0.txt", "build-metadata.json", "index.js", "index.d.ts", "wcag22.d.ts",
    "theme.js", "theme-scope.js", "theme-worker.js", "theme.d.ts", "authoring.js", "authoring.d.ts", "authoring-graph.js", "authoring-material-field.js", "authoring-frame.js",
    "authoring-program.js", "authoring-css.js", "authoring-view.js", "authoring-raster.js", "authoring-pixels.js", "program-transaction.js",
    "program-wire/abi-v1.js", "program-wire/abi-v1.d.ts",
    "program-wire/encoding.js", "program-wire/abi-v2.js", "program-wire/abi-v2.d.ts",
    "program-wire/abi-v3.js", "program-wire/abi-v3.d.ts",
    "evidence/wcag22-srgb8-v1.json", "evidence/wcag22-srgb8-q55-v1.bin",
    "evidence/wcag22-srgb8-q55-proof-v1.json",
    "evidence/point-support-reference-surplus-q55-bps-proof-v1.json",
    "pkg/dependency-licenses.json", "pkg/THIRD-PARTY-NOTICES.md",
    "pkg/labcolors.js", "pkg/labcolors.d.ts", "pkg/labcolors_bg.wasm",
    "pkg/labcolors_bg.wasm.d.ts", "pkg/snippets/labcolors-wasm-[0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f]/inline0.js",
  ]);
  assert.deepEqual(new Set(pkg.files), required);
  const selector = "pkg/snippets/labcolors-wasm-[0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f]/inline0.js";
  assert.equal(pkg.files.filter((path) => path === selector).length, 1);
  assert.equal(pkg.files.filter((path) => path.includes("[0-9a-f]")).length, 1);
  assert.equal(pkg.files.some((path) => path.includes("?") || path.includes("*")), false);
});

test("terminal package has one root and no legacy subpath", () => {
  const lock = JSON.parse(read("package-lock.json"));
  assert.equal(pkg.version, lock.version);
  assert.equal(pkg.version, lock.packages[""].version);
  assert.deepEqual(Object.keys(pkg.exports).sort(), [
    ".", "./build-metadata.json", "./package.json", "./pkg/labcolors_bg.wasm",
    "./program-wire/abi-v1.js", "./program-wire/abi-v2.js", "./program-wire/abi-v3.js",
  ]);
  assert.equal(Object.hasOwn(pkg.exports, "./program-wire/encoding.js"), false);
  assert.deepEqual(pkg.exports["./program-wire/abi-v2.js"], {
    types: "./program-wire/abi-v2.d.ts", default: "./program-wire/abi-v2.js",
  });
  assert.deepEqual(pkg.exports["./program-wire/abi-v3.js"], {
    types: "./program-wire/abi-v3.d.ts", default: "./program-wire/abi-v3.js",
  });
  assert.deepEqual(pkg.exports["./program-wire/abi-v1.js"], {
    types: "./program-wire/abi-v1.d.ts",
    default: "./program-wire/abi-v1.js",
  });
});

test("root source exports color authoring, Program runtime and permanent capabilities", () => {
  const index = read("index.js");
  for (const required of ["createColors", "colorFamily", "colors", "pixelGrid", "ColorAuthoringError", "compileProgramWire", "ProgramRuntime", "ProgramSnapshot", "evaluateWcag22", "numericalCapabilityManifest"]) {
    assert.match(index, new RegExp(`\\b${required}\\b`, "u"));
  }
  for (const retired of ["LabColors", "applyTheme", "watchTheme", "adaptTheme"]) {
    assert.doesNotMatch(index, new RegExp(`\\b${retired}\\b`, "u"));
  }
});
