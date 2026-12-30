#!/usr/bin/env node

import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { dirname, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { gzipSync } from "node:zlib";

const SCRIPT_PATH = fileURLToPath(import.meta.url);
const REPO_ROOT = resolve(dirname(SCRIPT_PATH), "..");

export const DEFAULT_BUDGET = resolve(
  REPO_ROOT,
  "packages/colors/bench/wasm.json",
);

const SCHEMA_VERSION = 4;
const CANONICAL_ARTIFACT = "packages/colors/pkg/labcolors_bg.wasm";
const CANONICAL_PLATFORM = "linux-x64";
const TOOLCHAIN_KEYS = [
  "rust",
  "rustcCommit",
  "wasmPack",
  "wasmBindgen",
  "target",
  "cargoProfile",
  "node",
  "binaryenRelease",
  "binaryenNodeArchiveSha256",
  "wasmOptFlags",
];
const PATH_REMAP = /^[A-Z][A-Z0-9_]*=\/[^\r\n]+$/u;
const MEASUREMENT_SOURCE = /^github-actions-run-[1-9][0-9]*$/u;

function fail(message) {
  throw new Error(`WASM size budget: ${message}`);
}

function sha256(value) {
  return createHash("sha256").update(value).digest("hex");
}

function exactKeys(value, expected, label) {
  if (value === null || typeof value !== "object" || Array.isArray(value)) {
    fail(`${label} must be an object with exactly ${expected.join(", ")}`);
  }
  const actual = Object.keys(value);
  if (
    actual.length !== expected.length ||
    actual.some((key, index) => key !== expected[index])
  ) {
    fail(`${label} must contain exactly ${expected.join(", ")} in canonical order`);
  }
}

function nonEmptyLine(value, label) {
  if (
    typeof value !== "string" ||
    value.length === 0 ||
    value.includes("\r") ||
    value.includes("\n")
  ) {
    fail(`${label} must be one non-empty line`);
  }
}

function positiveSafeInteger(value, label) {
  if (!Number.isSafeInteger(value) || value <= 0) {
    fail(`${label} must be a positive safe integer`);
  }
}

function validateBudgetValue(budget) {
  exactKeys(
    budget,
    ["schemaVersion", "artifact", "toolchain", "recipe", "measurement"],
    "budget",
  );
  if (budget.schemaVersion !== SCHEMA_VERSION) {
    fail(`schemaVersion must be ${SCHEMA_VERSION}`);
  }
  if (budget.artifact !== CANONICAL_ARTIFACT) {
    fail(`artifact must be ${CANONICAL_ARTIFACT}`);
  }

  exactKeys(budget.toolchain, TOOLCHAIN_KEYS, "toolchain");
  for (const key of TOOLCHAIN_KEYS) {
    nonEmptyLine(budget.toolchain[key], `toolchain.${key}`);
  }

  if (budget.toolchain.cargoProfile !== "release" || budget.toolchain.target !== "wasm32-unknown-unknown") {
    fail("toolchain must select the supported release WASM target");
  }
  exactKeys(budget.recipe, ["cargoProfile", "llvmInlineThreshold", "rustPathRemap", "commands"], "recipe");
  const profile = budget.recipe.cargoProfile;
  exactKeys(profile, ["opt-level", "debug", "split-debuginfo", "strip", "debug-assertions", "overflow-checks",
    "lto", "panic", "incremental", "codegen-units", "rpath"], "recipe.cargoProfile");
  if (![0, 1, 2, 3, "s", "z"].includes(profile["opt-level"])) fail("invalid recipe.cargoProfile.opt-level");
  for (const key of ["debug", "debug-assertions", "overflow-checks", "incremental", "rpath"]) {
    if (typeof profile[key] !== "boolean") fail(`recipe.cargoProfile.${key} must be a boolean`);
  }
  if (profile["split-debuginfo"] !== "off" || profile.strip !== "symbols" ||
      profile.lto !== "fat" || profile.panic !== "abort") {
    fail("recipe.cargoProfile must retain the supported WASM link and debug settings");
  }
  positiveSafeInteger(profile["codegen-units"], "recipe.cargoProfile.codegen-units");
  positiveSafeInteger(budget.recipe.llvmInlineThreshold, "recipe.llvmInlineThreshold");
  if (
    !Array.isArray(budget.recipe.rustPathRemap) ||
    budget.recipe.rustPathRemap.length === 0 ||
    budget.recipe.rustPathRemap.some((mapping) => !PATH_REMAP.test(mapping)) ||
    new Set(budget.recipe.rustPathRemap).size !== budget.recipe.rustPathRemap.length
  ) {
    fail("recipe.rustPathRemap must contain unique canonical environment mappings");
  }
  if (
    !Array.isArray(budget.recipe.commands) ||
    budget.recipe.commands.length === 0
  ) {
    fail("recipe.commands must contain at least one logical shell command");
  }
  for (const [index, command] of budget.recipe.commands.entries()) {
    nonEmptyLine(command, `recipe.commands[${index}]`);
  }
  if (new Set(budget.recipe.commands).size !== budget.recipe.commands.length) {
    fail("recipe.commands must not contain duplicates");
  }

  exactKeys(
    budget.measurement,
    ["source", "platform", "rawBytes"],
    "measurement",
  );
  if (
    typeof budget.measurement.source !== "string" ||
    !MEASUREMENT_SOURCE.test(budget.measurement.source)
  ) {
    fail("measurement.source must identify one GitHub Actions run");
  }
  if (budget.measurement.platform !== CANONICAL_PLATFORM) {
    fail(`measurement.platform must be ${CANONICAL_PLATFORM}`);
  }
  positiveSafeInteger(budget.measurement.rawBytes, "measurement.rawBytes");


}

export function parseBudgetDocument(bytes, budgetPath) {
  const document = Buffer.isBuffer(bytes) ? bytes : Buffer.from(bytes);
  let budget;
  try {
    budget = JSON.parse(document.toString("utf8"));
  } catch (error) {
    fail(`cannot parse ${budgetPath}: ${error.message}`);
  }
  validateBudgetValue(budget);
  return budget;
}

function readBudget(path) {
  try {
    return parseBudgetDocument(readFileSync(path), path);
  } catch (error) {
    if (error instanceof Error && error.message.startsWith("WASM size budget:")) {
      throw error;
    }
    fail(`cannot read ${path}: ${error.message}`);
  }
}

export function evaluateWasmBudget(budget, wasm, currentPlatform) {
  const bytes = Buffer.isBuffer(wasm) ? wasm : Buffer.from(wasm);
  if (
    bytes.length < 8 ||
    !bytes.subarray(0, 4).equals(Buffer.from([0, 97, 115, 109]))
  ) {
    fail("runtime artifact is not a WebAssembly binary");
  }

  const rawBytes = bytes.length;
  const gzipBytes = gzipSync(bytes, { level: 9 }).length;
  const artifactSha256 = sha256(bytes);
  const isCanonicalPlatform = currentPlatform === budget.measurement.platform;
  if (isCanonicalPlatform && rawBytes > budget.measurement.rawBytes) {
    fail(
      `runtime size exceeds measured budget on ${currentPlatform}: ` +
        `maximum=${budget.measurement.rawBytes}B actual=${rawBytes}B; ` +
        `gzip=${gzipBytes}B diagnostic-only sha256=${artifactSha256}`,
    );
  }
  return {
    status: isCanonicalPlatform ? "PASS" : "DIAGNOSTIC",
    rawBytes,
    maxRawBytes: budget.measurement.rawBytes,
    deltaBytes: rawBytes - budget.measurement.rawBytes,
    gzipBytes,
    currentPlatform,
    artifactSha256,
  };
}

function formatResult(result, artifact) {
  const delta = `${result.deltaBytes >= 0 ? "+" : ""}${result.deltaBytes}`;
  return (
    `WASM size budget ${result.status} role=runtime raw=${result.rawBytes}B ` +
    `ceiling=${result.maxRawBytes}B delta=${delta}B gzip=${result.gzipBytes}B ` +
    `diagnostic-only platform=${result.currentPlatform} artifact=${artifact} ` +
    `artifact-sha256=${result.artifactSha256}`
  );
}

function pathsFromArgs(args) {
  const paths = {
    budget: DEFAULT_BUDGET,
    runtime: undefined,
  };
  for (let index = 0; index < args.length; index += 2) {
    const flag = args[index];
    const value = args[index + 1];
    if (value === undefined) fail(`${flag ?? "argument"} requires a path`);
    if (flag === "--budget") paths.budget = resolve(value);
    else if (flag === "--runtime-wasm") paths.runtime = resolve(value);
    else fail(`unknown argument ${flag}`);
  }
  return paths;
}

function main(args) {
  const paths = pathsFromArgs(args);
  const budget = readBudget(paths.budget);
  const runtimePath = paths.runtime ?? resolve(REPO_ROOT, budget.artifact);
  let wasm;
  try {
    wasm = readFileSync(runtimePath);
  } catch (error) {
    fail(`cannot read runtime artifact ${runtimePath}: ${error.message}`);
  }
  const result = evaluateWasmBudget(
    budget,
    wasm,
    `${process.platform}-${process.arch}`,
  );
  const artifact = relative(REPO_ROOT, runtimePath).replaceAll("\\", "/");
  console.log(formatResult(result, artifact));
}

if (process.argv[1] !== undefined && resolve(process.argv[1]) === SCRIPT_PATH) {
  main(process.argv.slice(2));
}
