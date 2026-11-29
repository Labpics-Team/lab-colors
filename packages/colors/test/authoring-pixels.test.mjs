import assert from "node:assert/strict";
import {spawnSync} from "node:child_process";
import { readFileSync } from "node:fs";
import test from "node:test";
import init, { colors, pixelGrid } from "../index.js";

await init({module_or_path: readFileSync(new URL("../pkg/labcolors_bg.wasm", import.meta.url))});
const rgba = grays => Uint8ClampedArray.from(grays.flatMap(v => [v, v, v, 255]));

async function checkLimitedMemory(entry, wasm, pages, api) {
  const {default: assert} = await import("node:assert/strict");
  const {readFileSync} = await import("node:fs");
  const {default: init, colors, compileProgramWire, isProgramError, pixelGrid} = await import(entry);
  await init({module_or_path: readFileSync(new URL(wasm))});
  const c = colors(), gray = c.fixed("ink", "#808080");
  const outputs = {inkLeft: gray.on(c.surface("left")), inkRight: gray.on(c.surface("right"))};
  const program = api === "authoring" ? await c.compile(outputs) : null;
  const raw = api === "raw" ? compileProgramWire(c.encode(outputs).bytes, 1) : null;
  const large = new Uint8Array(1920 * 1080 * 8).fill(255), small = large.subarray(0, 8);
  const solids = new Uint8Array(6), slots = new Uint32Array([0, 1]);
  const update = (width, height, packed) => {
    if (raw) {
      const result = raw.updateObservedPixels(1n, new Float64Array([0, 0, width, height]), solids, slots, packed);
      try { return result.state; } finally { result.free(); }
    }
    const grid = pixelGrid({width, height}), size = packed.length / 2;
    return program.resolve({left: grid.surface(packed.subarray(0, size)), right: grid.surface(packed.subarray(size))}).state;
  };
  const resource = error => isProgramError(error) && error.code === "program_resource_exhausted";
  try {
    if (pages === 256) {
      assert.throws(() => update(1920, 1080, large), resource);
      assert.equal(update(1, 1, small), "ready"); // Raw revision 1 is still available after refusal.
    } else {
      assert.equal(update(1920, 1080, large), "ready");
    }
  } finally { raw?.free(); program?.dispose(); }
}

test("Full HD pixel admission reports memory exhaustion and both APIs accept a later frame", () => {
  const entry = new URL("../index.js", import.meta.url).href, wasm = new URL("../pkg/labcolors_bg.wasm", import.meta.url).href;
  for (const api of ["raw", "authoring"]) for (const pages of [256, 512]) {
    const run = spawnSync(process.execPath, [`--wasm-max-mem-pages=${pages}`, "--input-type=module", "--eval",
      `await (${checkLimitedMemory})(${JSON.stringify(entry)}, ${JSON.stringify(wasm)}, ${pages}, ${JSON.stringify(api)})`], {encoding: "utf8", timeout: 15000});
    assert.equal(run.status, 0, run.stderr || String(run.error));
  }
});

async function checker(adaptive) {
  const c = colors(), a = c.surface("a"), b = c.surface("b");
  const ink = adaptive ? c.role("ink", "#808080", {domain: "neutral"}) : c.fixed("ink", "#808080");
  const left = ink.on(a, {opacity: adaptive ? 0.5 : 0});
  const right = c.fixed("clear", "#2c2c2c").on(b, {opacity: 0});
  c.separate(left, right, [adaptive ? 0.7 : 0.5, 2]);
  return c.compile({left, right});
}

test("co-registered observed planes select one paint for every real pair and retain the captured inputs", async () => {
  const program = await checker(true);
  try {
    const grid = pixelGrid({x: -3, y: 17, width: 2, height: 2});
    const bytes = rgba([0, 255, 255, 0]);
    const a = grid.surface(bytes), b = grid.surface(rgba([255, 0, 0, 255]));
    bytes.fill(9);
    const ready = program.resolve({a, b});
    assert.equal(ready.state, "ready");
    assert.equal(ready.scope, "observed-pixels");
    assert.equal(ready.rendering, "unknown");
    assert.deepEqual(ready.region, {x: -3, y: 17, width: 2, height: 2});
    assert.equal(ready.context.a, a);
    assert.equal(ready.context.b, b);
    assert.deepEqual(ready.values.left.rgb, [84, 84, 84]);
    const cross = program.resolve({a: grid.surface(rgba([0, 0, 255, 255])), b: grid.surface(rgba([0, 255, 0, 255]))});
    assert.equal(cross.state, "conflict");
    assert.deepEqual(ready.values.left.rgb, [84, 84, 84]);
    assert.equal(program.resolve({a, b}).state, "ready");
  } finally { program.dispose(); }
});

test("a violation identifies the actual signed device pixel and solid inputs share its whole extent", async () => {
  const program = await checker(false);
  try {
    const grid = pixelGrid({x: -3, y: 17, width: 2, height: 2});
    const a = grid.surface(rgba([0, 255, 255, 0]));
    const bad = program.resolve({a, b: grid.surface(rgba([255, 0, 0, 0]))});
    assert.equal(bad.state, "conflict");
    assert.deepEqual(bad.region, grid.region);
    assert.deepEqual(bad.diagnostics.map(d => d.pixelWitness), [{x: -2, y: 18}]);
    assert.ok(Object.isFrozen(bad.diagnostics[0].pixelWitness));
    const mixed = program.resolve({a: grid.surface(rgba([0, 0, 0, 0])), b: "#ffffff"});
    assert.equal(mixed.state, "ready");
    assert.deepEqual(mixed.context.b, [255, 255, 255]);
    const missing = program.resolve({a});
    assert.ok(["unknown", "stale"].includes(missing.state));
    assert.equal(missing.context.a, a);
    assert.equal("values" in missing, false);
  } finally { program.dispose(); }
});

test("a rectangle captures its own bytes and preserves the prior surface and witness", async () => {
  const program = await checker(false);
  try {
    const grid = pixelGrid({x: -3, y: 17, width: 2, height: 2});
    const a = grid.surface(rgba([0, 255, 255, 0])), b = grid.surface(rgba([255, 0, 0, 255]));
    const source = rgba([0]), rect = {x: -2, y: 18, width: 1, height: 1};
    const changed = b.patch(rect, source);
    source.fill(255);
    assert.equal(program.resolve({a, b}).state, "ready");
    const failed = program.resolve({a, b: changed});
    assert.deepEqual(failed.diagnostics[0].pixelWitness, {x: -2, y: 18});
    // DOMRect and DOMRectReadOnly expose the four region coordinates on their prototype.
    const inherited = Object.create(rect);
    const fromPrototype = b.patch(inherited, rgba([0]));
    assert.deepEqual(program.resolve({a, b: fromPrototype}).diagnostics[0].pixelWitness, {x: -2, y: 18});
    assert.equal(program.resolve({a, b}).state, "ready");
    assert.throws(() => b.patch({...rect, x: -4}, source), {code: "color_invalid_context"});
    assert.throws(() => b.patch({width: 1, height: 1}, source), {code: "color_invalid_context"});
  } finally { program.dispose(); }
});

test("mismatched registrations, transparency and invalid input cannot become a fresh frame", async () => {
  const program = await checker(false);
  try {
    const grid = pixelGrid({width: 1, height: 1}), a = grid.surface(rgba([0]));
    const b = grid.surface(rgba([255]));
    for (const key of ["x", "y"]) {
      assert.throws(() => b.patch({...grid.region, [key]: undefined}, rgba([0])), {code: "color_invalid_context"});
    }
    const foreign = pixelGrid({...grid.region}).surface(rgba([255]));
    assert.throws(() => program.resolve({a, b: foreign}), {code: "color_unsupported_context"});
    assert.throws(() => program.resolve({a, b: {kind: "affine-srgb8", from: "#ffffff", to: "#000000"}}),
      {code: "color_unsupported_context"});
    assert.throws(() => program.resolve({a, b: grid.surface(new Uint8Array([255, 255, 255, 127]))}),
      {code: "color_invalid_context"});
    assert.throws(() => program.resolve({a, b: {...b}}), {code: "color_invalid_context"});
    assert.throws(() => grid.surface(new Uint8Array(3)), {code: "color_invalid_context"});
    assert.throws(() => grid.surface(new Uint8Array(new SharedArrayBuffer(4))), {code: "color_invalid_context"});
    assert.throws(() => pixelGrid({x: 0x7fffffff, width: 2, height: 1}), {code: "color_invalid_context"});
    assert.equal(program.resolve({a, b}).state, "ready");
  } finally { program.dispose(); }
});
