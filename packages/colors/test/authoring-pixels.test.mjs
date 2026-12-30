import assert from "node:assert/strict";
import {spawnSync} from "node:child_process";
import { readFileSync } from "node:fs";
import test from "node:test";
import init, { colors, compileColorProgram, pixelGrid } from "../index.js";
import {pixelObservation, pixelReceiver, pixelSender} from "../authoring-pixels.js";
import {ColorPixelGrid, ColorPixelPlane, RegisteredPixelInputs} from "../pkg/labcolors.js";

await init({module_or_path: readFileSync(new URL("../pkg/labcolors_bg.wasm", import.meta.url))});
const rgba = grays => Uint8ClampedArray.from(grays.flatMap(v => [v, v, v, 255]));

test("encoded output names place each application of shared pigment on its own pixels", () => {
  const c = colors(), paper = c.surface("paper"), panel = c.surface("panel");
  const ink = c.fixed("ink", "#000000");
  const [body, quote] = ink.on([paper, panel], {contrast: "wcag22-text"});
  const repeated = c.reapply(body, panel, {opacity: 0.9, contrast: "wcag22-text"});
  const encoded = c.encode({body, quote, alias: quote, repeated});
  const outputs = Object.fromEntries(encoded.outputs.map(output => [output.name, output]));
  assert.equal(outputs.quote.slot, outputs.alias.slot);
  assert.equal(outputs.quote.occurrence, outputs.alias.occurrence);
  assert.equal(new Set([outputs.body, outputs.quote, outputs.repeated].map(o => o.occurrence)).size, 3);

  const runtime = compileColorProgram(encoded.bytes, 1);
  const grid = new ColorPixelGrid(0, 0, 2, 1);
  const left = grid.rectangle(0, 0, 1, 1), right = grid.rectangle(1, 0, 1, 1);
  const planes = {paper: grid.rgba8(rgba([255, 0])), panel: grid.rgba8(rgba([0, 255]))};
  function resolve(revision, repeatArea) {
    const inputs = grid.observation(new Uint8Array(3 * encoded.inputs.length));
    try {
      encoded.inputs.forEach(({name}, index) => inputs.bind(index, planes[name]));
      inputs.place(outputs.body.occurrence, left);
      inputs.place(outputs.alias.occurrence, right);
      inputs.place(outputs.repeated.occurrence, repeatArea);
      const frame = inputs.update(runtime, revision);
      try { return frame.state; } finally { frame.free(); }
    } finally { inputs.free(); }
  }
  try {
    assert.equal(resolve(1n, right), "ready");
    assert.equal(resolve(2n, left), "unsatisfied");
  } finally {
    planes.paper.free(); planes.panel.free(); left.free(); right.free(); grid.free(); runtime.free();
  }
});

test("an unplaced use still reads outside the other use's footprint after a local patch", async () => {
  const c = colors(), paper = c.surface("paper");
  const ink = c.fixed("ink", "#000000");
  const glyph = ink.on(paper, {contrast: "wcag22-text"});
  const full = ink.on(paper, {contrast: "wcag22-text"});
  const program = await c.compile({glyph, full});
  try {
    const grid = pixelGrid({width: 3, height: 1});
    const first = grid.points(Int32Array.of(0, 0));
    const white = grid.surface(rgba([255, 255, 255]));
    const scene = plane => grid.scene({paper: plane}, [[glyph, first]]);
    const before = program.resolve(scene(white));
    const changed = white.patch({x: 2, y: 0, width: 1, height: 1}, rgba([0]));
    const after = program.resolve(scene(changed));
    assert.equal(before.state, "ready");
    assert.equal(after.state, "conflict");
    assert.deepEqual(after.diagnostics.find(d => d.requirement === "contrast").pixelWitness, {x: 2, y: 0});
    assert.equal(program.resolve(before.context).state, "ready");
  } finally { program.dispose(); }
});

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

test("received pixel planes preserve their bytes across sibling edits, empty frames and restarts", t => {
  const grid = pixelGrid({width: 3, height: 1});
  const root = grid.surface(rgba([21, 42, 63]));
  const replace = (plane, x, gray) => plane.patch({x, y: 0, width: 1, height: 1}, rgba([gray]));
  const first = replace(root, 1, 99), child = replace(first, 2, 77), sibling = replace(root, 0, 55);
  const bind = t.mock.method(RegisteredPixelInputs.prototype, "bind");
  const free = t.mock.method(ColorPixelPlane.prototype, "free");
  const rgb = new Uint8Array(3);
  function scope() {
    const send = pixelSender(), receive = pixelReceiver();
    return {
      frame(plane, expected) {
        const message = send({pixels: [{inputIndex: 0, ...pixelObservation(plane)}]});
        const inputs = receive(structuredClone(message), rgb);
        try {
          const bound = bind.mock.calls.at(-1).arguments[1];
          assert.deepEqual(bound.copyRgba8(), new Uint8Array(rgba(expected)));
          return bound;
        } finally { inputs.free(); }
      },
      clear() { assert.equal(receive(send({pixels: []}), rgb), undefined); },
    };
  }
  const live = scope(), restarted = scope();
  try {
    const original = live.frame(root, [21, 42, 63]);
    const old = live.frame(first, [21, 99, 63]);
    live.frame(child, [21, 99, 77]);
    const branch = live.frame(sibling, [55, 42, 63]);
    assert.ok(free.mock.calls.some(call => call.this === old));
    restarted.frame(child, [21, 99, 77]);
    live.clear();
    for (const discarded of [original, branch]) {
      assert.ok(free.mock.calls.some(call => call.this === discarded));
    }
    live.frame(replace(child, 0, 88), [88, 99, 77]);
    restarted.frame(replace(child, 2, 66), [21, 99, 66]);
  } finally { live.clear(); restarted.clear(); }
});

test("forked pixel captures send local edits to live scopes and restore complete pixels in a new one", () => {
  const width = 1031, grid = pixelGrid({x: -3, y: 17, width, height: 3});
  const bytes = new Uint8Array(width * 3 * 4).fill(255);
  const root = grid.surface(bytes);
  const send = pixelSender();
  const packet = (sender, value) => sender({pixels: [{inputIndex: 0, ...pixelObservation(value)}]});
  const sizes = message => message.records.flatMap(row => row.rgba ? [row.rgba.length] : []);
  assert.deepEqual(sizes(packet(send, root)), [bytes.length]);

  const rect = {x: 1019, y: 17, width: 6, height: 2};
  const ink = new Uint8Array(rect.width * rect.height * 4).fill(255);
  for (let i = 0; i < ink.length; i += 4) ink[i] = i;
  const first = root.patch(rect, ink);
  assert.deepEqual(sizes(packet(send, first)), [ink.length]);
  const pixel = {x: 5, y: 19, width: 1, height: 1}, blue = Uint8Array.of(0, 0, 255, 255);
  const second = first.patch(pixel, blue);
  assert.deepEqual(sizes(packet(send, second)), [4]);
  assert.deepEqual(sizes(packet(send, root.patch(pixel, blue))), [4]);
  const cold = packet(pixelSender(), second);
  assert.deepEqual(sizes(cold), [bytes.length]);
  const expected = bytes.slice();
  for (let i = 0; i < 2; i++) {
    expected.set(ink.subarray(i * 24, (i + 1) * 24), (i * width + 1022) * 4);
  }
  expected.set(blue, (2 * width + 8) * 4);
  assert.deepEqual(cold.records.find(row => row.rgba).rgba, expected);

  // A separate headless scope may move the original capture into Core.
  pixelObservation(root).bind({bind() {}}, 0);
  const green = Uint8Array.of(0, 255, 0, 255);
  const afterHeadless = second.patch(pixel, green);
  expected.set(green, (2 * width + 8) * 4);
  assert.deepEqual(packet(pixelSender(), afterHeadless).records.find(row => row.rgba).rgba, expected);
  assert.deepEqual(packet(pixelSender(), root).records.find(row => row.rgba).rgba, bytes);
  const badRoot = grid.surface(bytes.fill(0));
  assert.throws(() => pixelObservation(badRoot.patch(rect, ink).patch(pixel, blue)).bind({bind() {}}, 0),
    {code: "color_invalid_context"});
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

test("renderer areas preserve independent and ordered pairs through material and glyph moves", async () => {
  const c = colors(), paper = c.surface("paper");
  const text = c.fixed("text", "#000000").on(paper, {contrast: "wcag22-text"});
  const sheet = c.fixed("material", "#ffffff").on(paper, {opacity: 0.5});
  const mark = c.fixed("mark", "#505050").on(sheet, {opacity: 0});
  c.separate(sheet, mark, [0.14, 2]);
  const program = await c.compile({text, sheet, mark});
  try {
    const grid = pixelGrid({x: -1, y: 9, width: 5, height: 1});
    const a = grid.rectangle({x: 0, y: 9, width: 2, height: 1});
    const b = grid.points(Int32Array.of(2, 9, 3, 9));
    const glyph = grid.mask(Uint8Array.of(64, 0, 0, 0, 0));
    const captured = grid.surface(rgba([255, 0, 255, 255, 0]));
    const place = (left, right, title = glyph, surface = captured) =>
      grid.scene({paper: surface}, [[text, title], [sheet, left], [mark, right]]);

    const independent = program.resolve(place(a, b));
    assert.equal(independent.state, "conflict");
    const pair = independent.diagnostics.find(item => item.requirement === "visible-pair-separation");
    assert.deepEqual(pair.pixelWitnesses.map(witness => witness.use), [sheet, mark]);
    assert.ok([0, 1].includes(pair.pixelWitnesses[0].x));
    assert.ok([2, 3].includes(pair.pixelWitnesses[1].x));

    const [left, right] = grid.correspond([a, b]);
    const accepted = program.resolve(place(left, right));
    assert.equal(accepted.state, "ready");
    assert.equal(accepted.scope, "observed-pixel-areas");
    assert.deepEqual(accepted.placements.map(item => item.use), [text, sheet, mark]);
    assert.ok(Object.isFrozen(accepted.placements));
    const replay = program.resolve(accepted.context);
    assert.equal(replay.state, "ready");
    assert.equal(replay.scope, "observed-pixel-areas");
    assert.deepEqual(replay.placements, accepted.placements);
    const changed = captured.patch({x: -1, y: 9, width: 1, height: 1}, rgba([0]));
    const covered = program.resolve(place(left, right, glyph, changed));
    assert.equal(covered.state, "conflict");
    assert.deepEqual(covered.diagnostics.find(item => item.requirement === "contrast").pixelWitness, {x: -1, y: 9});
    const shifted = grid.mask(Uint8Array.of(0, 0, 255, 0, 0));
    assert.equal(program.resolve(place(left, right, shifted, changed)).state, "ready");
    assert.equal(program.resolve(accepted.context).state, "ready");
    for (const inputs of [[], new Map([["paper", captured]]), new Uint8Array(), new Date()]) {
      assert.throws(() => program.resolve(inputs), {code: "color_invalid_context", path: "context"});
      assert.throws(() => grid.scene(inputs, [[text, left]]), {code: "color_invalid_context", path: "pixelGrid.scene"});
    }
    assert.throws(() => grid.scene({paper: captured}, null), {code: "color_invalid_context"});
    assert.throws(() => grid.correspond(null), {code: "color_invalid_context"});

    const moved = grid.rectangle({x: 0, y: 9, width: 1, height: 1});
    const bad = program.resolve(place(left, right, moved));
    assert.equal(bad.state, "conflict");
    assert.deepEqual(bad.diagnostics.find(item => item.requirement === "contrast").pixelWitness, {x: 0, y: 9});
    assert.equal(program.resolve(place(left, right)).state, "ready");
    assert.equal(program.resolve({}).state, "stale");
    assert.equal(accepted.state, "ready");

    const foreign = pixelGrid(grid.region).rectangle({x: -1, y: 9, width: 1, height: 1});
    assert.throws(() => place(foreign, b), {code: "color_invalid_context"});
    assert.throws(() => grid.mask(new Uint8Array(5)), {code: "color_invalid_context"});
    assert.throws(() => program.resolve(place(...grid.correspond([a, moved]))), {code: "color_unsupported_context"});
    const alien = c.fixed("unreachable", "#ffffff").on(paper);
    assert.throws(() => program.resolve(grid.scene({paper: captured}, [[alien, glyph]])),
      {code: "color_foreign_reference"});
  } finally { program.dispose(); }
});

test("raw scene admission preserves the JS numeric domain before placement", async () => {
  const {ColorPixelGrid, compileColorProgram} = await import("../pkg/labcolors.js");
  const c = colors(), paper = c.surface("paper"), ink = c.fixed("ink", "#000000").on(paper);
  const bytes = c.encode({ink}).bytes;
  const grid = new ColorPixelGrid(0, 0, 2, 1);
  const area = grid.rectangle(0, 0, 1, 1), inputs = grid.observation(new Uint8Array(3));
  try {
    for (const invalid of [-1, 0.5, undefined, 2 ** 32]) {
      assert.throws(() => compileColorProgram(bytes, invalid), {code: "program_instantiate"});
      assert.throws(() => inputs.place(invalid, area), {code: "program_update"});
    }
    assert.throws(() => grid.rectangle(0.5, 0, 1, 1), {code: "program_update"});
    assert.throws(() => grid.points(new Float64Array([0, 0])), {code: "program_update"});
  } finally { inputs.free(); area.free(); grid.free(); }
});

test("grouped applications keep each footprint when only one member is exported", async () => {
  const c = colors(), paper = c.surface("paper"), panel = c.surface("panel");
  const role = c.role("ink", "#000000", { maxChange: 0 });
  assert.throws(() => role.on([]), { code: "color_invalid_definition" });
  assert.throws(() => role.on([paper, colors().surface("paper")]), { code: "color_foreign_reference" });
  const [body, quote] = role.on([paper, panel], { contrast: "wcag22-text" });
  assert.equal(body.against, paper);
  assert.equal(quote.against, panel);
  const grid = pixelGrid({ width: 2, height: 1 }), captured = grid.surface(rgba([255, 0]));
  const left = grid.points(Int32Array.of(0, 0)), right = grid.points(Int32Array.of(1, 0));
  for (const label of [body, quote]) {
    const p = await c.compile({ label });
    try {
      const scene = area => grid.scene({ paper: captured, panel: captured }, [[body, left], [quote, area]]);
      assert.equal(p.resolve(scene(left)).state, "ready");
      const rejected = p.resolve(scene(right));
      assert.equal(rejected.state, "conflict");
      assert.ok(rejected.diagnostics.some(d => d.use === quote && d.pixelWitness.x === 1));
    } finally { p.dispose(); }
  }
});

test("two placements of one selected paint check their own physical footprints", async () => {
  const c = colors(), paper = c.surface("paper");
  const original = c.role("ink", "#000000", { maxChange: 0 }).on(paper, { contrast: "wcag22-text" });
  const repeated = c.reapply(original, paper, { opacity: 0.9, contrast: "wcag22-text" });
  const p = await c.compile({ repeated });
  try {
    const grid = pixelGrid({ width: 2, height: 1 }), captured = grid.surface(rgba([255, 0]));
    const left = grid.points(Int32Array.of(0, 0)), right = grid.points(Int32Array.of(1, 0));
    const scene = area => grid.scene({ paper: captured }, [[original, left], [repeated, area]]);
    assert.equal(p.resolve(scene(left)).state, "ready");
    const failed = p.resolve(scene(right));
    assert.equal(failed.state, "conflict");
    assert.ok(failed.diagnostics.some(d => d.use === repeated && d.requirement === "contrast" && d.pixelWitness.x === 1));
  } finally { p.dispose(); }
});

test("patching a second surface rechecks the paint reapplied at that position", async () => {
  const c = colors(), paper = c.surface("paper"), card = c.surface("card");
  const title = c.role("ink", "#000000", {maxChange: 0}).on(paper, {contrast: "wcag22-text"});
  const caption = c.reapply(title, card, {opacity: 0.9, contrast: "wcag22-text"});
  const program = await c.compile({title, caption});
  try {
    const grid = pixelGrid({x: -1, y: 9, width: 3, height: 1});
    const titleArea = grid.points(Int32Array.of(-1, 9)), captionArea = grid.points(Int32Array.of(0, 9));
    const white = grid.surface(rgba([255, 255, 255]));
    const scene = plane => grid.scene({paper: white, card: plane}, [[title, titleArea], [caption, captionArea]]);
    const first = program.resolve(scene(white));
    const outside = white.patch({x: 1, y: 9, width: 1, height: 1}, rgba([0]));
    const current = program.resolve(scene(outside));
    assert.equal(first.state, "ready");
    assert.equal(current.state, "ready");
    assert.deepEqual(current.values, first.values);
    const failed = program.resolve(scene(outside.patch({x: 0, y: 9, width: 1, height: 1}, rgba([0]))));
    assert.equal(failed.state, "conflict");
    const diagnostic = failed.diagnostics.find(d => d.use === caption && d.requirement === "contrast");
    assert.deepEqual(diagnostic.pixelWitness, {x: 0, y: 9});
    assert.deepEqual(program.resolve(current.context).values, current.values);
    assert.deepEqual(program.resolve(first.context).values, first.values);
  } finally { program.dispose(); }
});

test("two independent overlapping material areas preserve shared and separate pixels on a flat plane", async () => {
  const c = colors(), base = c.surface("base");
  const layer = c.fixed("layer", "#000000").on(base, {opacity: 0.5});
  const clear = c.fixed("clear", "#000000").on(layer, {opacity: 0});
  c.separate(layer, clear, [0, 0.15]);
  const program = await c.compile({layer, clear});
  try {
    const rect = {x: 0, y: 0, width: 256, height: 256}, grid = pixelGrid(rect);
    const a = grid.rectangle(rect), b = grid.rectangle(rect);
    const frame = program.resolve(grid.scene({base: "#ffffff"}, [[layer, a], [clear, b]]));
    assert.equal(frame.state, "ready");
    assert.equal(frame.scope, "observed-pixel-areas");
  } finally { program.dispose(); }
});
