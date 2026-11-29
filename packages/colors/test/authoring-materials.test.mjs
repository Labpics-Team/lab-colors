import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { oklabDistance } from "./helpers/oklab.mjs";
import init, { colors, compileProgramWire, evaluateWcag22, pixelGrid } from "../index.js";

await init({ module_or_path: readFileSync(new URL("../pkg/labcolors_bg.wasm", import.meta.url)) });

test("observed opacity preserves the authored composition and updates all uses with their local material", async () => {
  const c = colors({reference: {page: "#ffffff"}}), page = c.surface("page");
  const secondary = c.opacity("secondary", 0.6), elevation = c.opacity("elevation", 0);
  const ink = c.role("ink", "#000000", {domain: "neutral"});
  const outer = ink.on(page, {opacity: secondary, contrast: "wcag22-text"});
  const paper = c.fixed("paper", "#ffffff").on(page, {opacity: elevation});
  const inner = ink.on(paper, {opacity: secondary, contrast: "wcag22-text"});
  const repeated = c.reapply(outer, page), local = c.reapply(repeated, page, {opacity: 0.25});
  const program = await c.compile({outer, paper, inner, repeated, local});
  try {
    assert.deepEqual(new Set(program.inputs), new Set(["page", "secondary", "elevation"]));
    const light = {page: "#fffFFF", secondary: 0.6, elevation: 0};
    const initial = program.resolve(light);
    assert.equal(initial.state, "ready");
    assert.deepEqual(initial.values.outer.rgb, [0,0,0]);
    const dark = program.resolve({page: "#121212", secondary: 0.7, elevation: 0.119});
    assert.equal(dark.state, "ready");
    for (const selection of dark.reference) assert.deepEqual(selection.cases[0].referenceVisible, [102,102,102]);
    assert.deepEqual(dark.values.repeated, dark.values.outer);
    assert.equal(dark.values.inner.opacity, 0.7);
    assert.equal(dark.values.paper.opacity, 0.119);
    assert.equal(dark.values.local.opacity, 0.25);
    assert.equal(program.resolve({...light, secondary: 0}).state, "conflict");
    assert.equal(program.resolve(light).state, "ready");
    assert.equal(program.resolve({page: light.page, elevation: 0}).state, "stale");
    assert.deepEqual(program.resolve(light).values, initial.values);
    assert.deepEqual(Object.entries(initial.context), [["page", [255,255,255]]]);
    assert.deepEqual(initial.opacities, {secondary: 0.6, elevation: 0});
    assert.ok(Object.isFrozen(initial.opacities));
    assert.deepEqual(program.resolve(initial.context).values, initial.values);
    assert.equal(program.resolve({...initial.context, secondary: 0}).state, "conflict");
    assert.deepEqual(program.resolve({...initial.context, ...dark.opacities, page: "#121212"}).values, dark.values);
    for (const value of [NaN, Infinity, 1.1, -0.1, "0.6"]) {
      assert.throws(() => program.resolve({...light, secondary: value}), {code: "color_invalid_context"});
    }
    assert.throws(() => ink.on(page, {opacity: colors().opacity("foreign", 0.6)}), {code: "color_foreign_reference"});
  } finally { program.dispose(); }
});

test("unchanged surfaces, gradients and registered pixels still observe the entire material proposal", async () => {
  const c = colors(), page = c.surface("page");
  const paint = c.fixed("ink", "#000000").on(page, {opacity: c.opacity("a", 0), contrast: "wcag22-text"});
  const encoded = c.encode({paint}), program = await c.compile({paint});
  const grid = pixelGrid({width: 2, height: 1});
  const pixels = grid.surface(new Uint8Array([255,255,255,255,250,250,250,255]));
  const all = grid.rectangle({x:0, y:0, width:2, height:1});
  try {
    for (const shape of [
      a => ({page: "#ffffff", a}),
      a => ({page: {kind:"affine-srgb8", from:"#fafafa", to:"#ffffff"}, a}),
      a => ({page: pixels, a}),
      a => grid.scene({page: pixels, a}, [[paint, all]]),
    ]) {
      const ready = program.resolve(shape(1));
      assert.ok(["ready", "modeled"].includes(ready.state));
      assert.equal(ready.values.paint.opacity, 1);
      assert.equal(program.resolve(shape(0)).state, "conflict");
      const replay = program.resolve(ready.context);
      assert.deepEqual(replay.values, ready.values);
      assert.equal(replay.scope, ready.scope);
      assert.deepEqual(replay.opacities, {a: 1});
      if (ready.scope === "observed-pixels") {
        const placed = program.resolve(grid.scene(ready.context, [[paint, all]]));
        assert.equal(placed.scope, "observed-pixel-areas");
        assert.deepEqual(placed.values, ready.values);
      }
    }
    const runtime = compileProgramWire(encoded.bytes, 1);
    try {
      const revision = 1n, rows = new Uint32Array([1]), rgb = new Uint8Array([255,255,255]);
      const column = alpha => new Float64Array([encoded.opacities[0].port, alpha]);
      assert.equal(runtime.updateObservedWith(revision, rows, rgb, 1, snapshot => {
        assert.equal(snapshot.state, "unsatisfied");
        return false;
      }, column(0)), undefined);
      const accepted = runtime.updateObserved(revision, rows, rgb, 1, column(1));
      try {
        assert.equal(accepted.state, "ready");
        assert.throws(() => runtime.updateObserved(revision, rows, rgb, 1, column(0)), {code: "program_update"});
        assert.equal(accepted.outputOpacity(0), 1);
      } finally { accepted.free(); }
      assert.throws(() => runtime.updateObserved(revision + 1n, rows, rgb, 1, null), {code: "program_update"});
    } finally { runtime.free(); }
  } finally { program.dispose(); }
});

test("null optional material buffers behave like omitted buffers", async () => {
  const c = colors(), page = c.surface("page");
  const paint = c.fixed("ink", "#000000").on(page);
  const encoded = c.encode({paint});
  const runtime = compileProgramWire(encoded.bytes, 1);
  const rows = new Uint32Array([1]), rgb = new Uint8Array([255,255,255]);
  try {
    const withNull = runtime.updateObserved(1n, rows, rgb, 1, null);
    try { assert.equal(withNull.state, "ready"); }
    finally { withNull.free(); }
    const omitted = runtime.updateObserved(2n, rows, rgb, 1);
    try { assert.equal(omitted.state, "ready"); }
    finally { omitted.free(); }
    let accepted = false;
    runtime.updateObservedWith(3n, rows, rgb, 1, snapshot => {
      accepted = snapshot.state === "ready";
      return accepted;
    }, null);
    assert.equal(accepted, true);
  } finally { runtime.free(); }
});

test("an invisible first use can supply an adaptive source for a visible reapplication", async () => {
  const c = colors(), paper = c.surface("paper"), dark = c.surface("dark");
  const main = c.role("ink", "#000000", {domain: "neutral"}).on(paper, {opacity: c.opacity("mainAlpha", 0)});
  const visible = c.reapply(main, dark, {opacity: c.opacity("markAlpha", 0), contrast: "wcag22-text"});
  const program = await c.compile({main, visible});
  const context = {paper:"#ffffff", dark:"#000000", mainAlpha:0, markAlpha:1};
  try {
    const first = program.resolve(context);
    assert.equal(first.state, "ready");
    assert.equal(first.values.main.opacity, 0);
    assert.equal(first.values.visible.opacity, 1);
    assert.deepEqual(first.values.main.rgb, first.values.visible.rgb);
    const hex = "#" + first.values.visible.rgb.map(value => value.toString(16).padStart(2, "0")).join("");
    assert.equal(evaluateWcag22(hex, "#000000", "sc-1.4.3-text-default").decision, "pass");
    const anchor = [0, 0, 0], nearestPassingGray = [117, 117, 117];
    assert.ok(oklabDistance(first.values.visible.rgb, anchor) <= oklabDistance(nearestPassingGray, anchor),
      "the shared source should be at least as close to the author's ink as the feasible gray");
    assert.equal(program.resolve({...context, mainAlpha:1, markAlpha:0}).state, "conflict");
    const next = program.resolve({...context, dark:"#ffffff"});
    assert.equal(next.state, "ready");
    assert.deepEqual(next.values.visible.rgb, [0,0,0]);
    assert.deepEqual(program.resolve(context).values, first.values);
  } finally {program.dispose();}
});
