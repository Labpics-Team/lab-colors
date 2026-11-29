import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import init, { colors, pixelGrid } from "../index.js";

await init({module_or_path: readFileSync(new URL("../pkg/labcolors_bg.wasm", import.meta.url))});
const rgba = grays => Uint8ClampedArray.from(grays.flatMap(v => [v, v, v, 255]));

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

test("mismatched registrations, transparency and invalid input cannot become a fresh frame", async () => {
  const program = await checker(false);
  try {
    const grid = pixelGrid({width: 1, height: 1}), a = grid.surface(rgba([0]));
    const b = grid.surface(rgba([255]));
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
