import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import init, { colors, compileProgramWire, evaluateWcag22, pixelGrid } from "../index.js";
import { ProgramWireBuilderV3 } from "../program-wire/abi-v3.js";

await init({ module_or_path: readFileSync(new URL("../pkg/labcolors_bg.wasm", import.meta.url)) });

const hex = (rgb) => "#" + rgb.map((value) => value.toString(16).padStart(2, "0")).join("");
const textPasses = (foreground, background) =>
  evaluateWcag22(hex(foreground), hex(background), "sc-1.4.3-text-default").decision === "pass";
const grayL = (gray) => Math.cbrt(gray <= 10.31475
  ? gray / (255 * 12.92) : ((gray / 255 + 0.055) / 1.055) ** 2.4);

test("reference tone retains the composited color through substrate and material changes", async () => {
  const c = colors({ reference: { ground: "#fefefe" } });
  const ground = c.surface("ground");
  const opacity = c.opacity("ink", 0.5);
  const color = c.role("ink", "#6f6f6f", { domain: "neutral" }).on(ground, { opacity, tone: "reference" });
  const program = await c.compile({ color });
  try {
    // The reference pixel has a continuous channel of (111 + 254) / 2 = 182.5.
    // Rounding it first would move the optimum by a source code on the next substrate.
    for (const [background, alpha, expected] of [[254, 0.5, 111], [154, 0.5, 211], [184, 0.75, 182], [0, 0.5, 255]]) {
      const frame = program.resolve({ ground: [background, background, background], ink: alpha });
      assert.equal(frame.state, "ready");
      assert.deepEqual(frame.values.color.rgb, [expected, expected, expected]);
      assert.equal(frame.values.color.opacity, alpha);
      assert.equal(frame.reference[0].preference, "explicit-tone");
      assert.equal(frame.reference[0].capacity, null);
    }
  } finally { program.dispose(); }
});

test("a selector must implement the continuous reference tone of every connected use", () => {
  const gray = (value) => [value, value, value];
  const reference = [[31, gray(94)]];
  function graph(withPeer) {
    const b = new ProgramWireBuilderV3()
      .colorTarget(21, gray(111), { domain: "neutral", referenceAppearance: 61, tone: "reference" })
      .surfaceInputPort(31).inputSurface(51, 31).opacityInput(32, 0.37)
      .solidPaint(41, 21).opacityPaint(42, 41, 32).pointOccurrence(61, 42, 51).output(91, 42);
    if (withPeer) b.colorTarget(22, gray(81), { domain: "neutral", referenceAppearance: 62 })
      .solidPaint(43, 22).pointOccurrence(62, 43, 51).visiblePairSeparationHard(77, 61, 62, 0, 2);
    return b;
  }
  for (const withPeer of [false, true]) {
    const ids = withPeer ? [21, 22] : [21];
    const legacy = graph(withPeer).assignment(ids, { reference });
    assert.throws(() => compileProgramWire(legacy.finish(), 1), { code: "program_compile" });
    if (withPeer) {
      assert.throws(() => compileProgramWire(graph(true).compose(ids, { reference }).finish(), 1),
        { code: "program_compile" });
    }
    const p = compileProgramWire(graph(withPeer).composeReference(ids, reference).finish(), 1);
    try {
      // The authored visible channel is 100.29. At backdrop 27, source code
      // 225 gives 100.26. Rounding the reference to 100 would admit 223.
      const frame = p.updateObserved(1n, Uint32Array.of(1), Uint8Array.from(gray(27)), 1);
      try {
        assert.equal(frame.state, "ready");
        assert.deepEqual([...frame.outputRgb(0)], gray(225));
      } finally { frame.free(); }
    } finally { p.free(); }
  }
});

test("reapplied paint keeps shared RGB and checks each occurrence on its own substrate", async () => {
  const light = { page: "#ffffff", panel: "#eeeeee" }, dark = { page: "#151515", panel: "#383838" };
  const c = colors({ reference: light }), page = c.surface("page"), panel = c.surface("panel");
  const ink = c.role("ink", "#202020", { domain: "neutral" });
  const body = ink.on(page, { opacity: 0.9, contrast: "wcag22-text" });
  const strip = c.reapply(body, panel, { opacity: 0.03 });
  const caption = c.reapply(strip, strip, { opacity: 1, contrast: "wcag22-text" });
  const repeated = c.reapply(strip, page);
  const bad = c.reapply(body, panel, { opacity: 0, contrast: "wcag22-text" });
  const programs = await Promise.all([c.compile({ body, strip, caption, repeated }), c.compile({ bad })]);
  try {
    const frames = [light, dark].map((ctx) => programs[0].resolve(ctx));
    for (const frame of frames) {
      assert.equal(frame.state, "ready");
      assert.deepEqual(frame.selection.flatMap(group => group.uses.map(({ use }) => use)), [body]);
      for (const [name, opacity] of Object.entries({ body: 0.9, strip: 0.03, caption: 1, repeated: 0.03 })) {
        assert.deepEqual(frame.values[name].rgb, frame.values.body.rgb);
        assert.equal(frame.values[name].opacity, opacity);
      }
    }
    assert.notDeepEqual(frames[0].values.body.rgb, frames[1].values.body.rgb);
    const rejected = programs[1].resolve(dark);
    assert.equal(rejected.state, "conflict");
    assert.ok(rejected.diagnostics.some(item => item.requirement === "contrast" && item.use === bad));
    assert.throws(() => c.reapply(body, colors().surface("foreign")), { code: "color_foreign_reference" });
    assert.throws(() => c.reapply(body, panel, { tone: { curve: [[0, 1], [1, 0]] } }), { path: "reapply.policy.tone" });
  } finally { for (const program of programs) program.dispose(); }
});

test("a second substrate can change the shared selection to satisfy both occurrences", async () => {
  const context = { light: "#ffffff", dark: "#000000" };
  const c = colors({ reference: context }), light = c.surface("light"), dark = c.surface("dark");
  const text = c.role("text", "#101010", { domain: "neutral" }).on(light, { contrast: "wcag22-text" });
  const panel = c.reapply(text, dark, { contrast: "wcag22-text" });
  const p = await c.compile({ text, panel });
  try {
    const frame = p.resolve(context);
    assert.equal(frame.state, "ready");
    assert.deepEqual(frame.values.text.rgb, frame.values.panel.rgb);
    assert.ok(textPasses(frame.values.text.rgb, [255, 255, 255]));
    assert.ok(textPasses(frame.values.panel.rgb, [0, 0, 0]));
  } finally { p.dispose(); }
});

test("a redundant relation cannot change the continuous tone of translucent material", async () => {
  const tone = 0.6012;
  const loss = (source) => Math.abs(grayL((source + 255) / 2) - tone);
  const expected = Array.from({ length: 256 }, (_, source) => source)
    .reduce((best, source) => loss(source) < loss(best) ? source : best);
  assert.equal(expected, 2);
  for (const reverse of [false, true]) {
    for (const connected of [false, true]) {
      const c = colors({ reference: { canvas: "#ffffff" } });
      const canvas = c.surface("canvas");
      const uses = {};
      for (const key of reverse ? ["b", "a"] : ["a", "b"]) {
        const role = c.role(key, "#404040", { domain: "neutral" });
        uses[key] = key === "a"
          ? role.on(canvas, { opacity: 0.5, tone: { from: canvas, curve: [[0, tone], [1, tone]] } })
          : role.on(canvas);
      }
      if (connected) c.separate(uses.a, uses.b, [0, 2]);
      const program = await c.compile({ a: uses.a, b: uses.b });
      try {
        const frame = program.resolve({ canvas: "#ffffff" });
        assert.equal(frame.state, "ready");
        assert.deepEqual(frame.values.a.rgb, [expected, expected, expected]);
        assert.equal(frame.values.a.opacity, 0.5);
        assert.deepEqual(frame.values.b.rgb, [64, 64, 64]);
        const material = frame.reference.find((entry) => entry.outputs.includes("a"));
        assert.deepEqual(material.cases[0].actualVisible, [129, 129, 129]);
      } finally { program.dispose(); }
    }
  }
});

async function hierarchy({ reverse = false, extra = false, aliases = false } = {}) {
  const c = colors({ reference: { canvas: "#ffffff", ...(extra ? { aside: "#ffffff" } : {}) } });
  const canvas = c.surface("canvas");
  const roles = [c.role(reverse ? "renamed a" : "heading", "#444444"),
    c.role(reverse ? "renamed b" : "description", "#666666")];
  const uses = [];
  const tone = { from: canvas, curve: [[0, 0.7], [1, 0.7]] };
  for (const index of reverse ? [1, 0] : [0, 1]) {
    uses[index] = roles[index].on(canvas, { contrast: "wcag22-text", tone });
  }
  c.preserveTonalHierarchy(uses);
  const outputs = { a: uses[0], b: uses[1] };
  if (aliases) outputs.alias = uses[0];
  if (extra) outputs.other = c.role("unrelated", "#3155be").on(c.surface("aside"), { contrast: "wcag22-text" });
  return { program: await c.compile(outputs), uses };
}

test("ordinary compose balances a connected Point hierarchy independently of creation order and names", async () => {
  const left = await hierarchy(), right = await hierarchy({ reverse: true, aliases: true });
  try {
    const first = left.program.resolve({ canvas: "#000000" });
    const renamed = right.program.resolve({ canvas: "#000000" });
    for (const frame of [first, renamed]) {
      assert.equal(frame.state, "ready");
      assert.equal(frame.optimality, "unfinished", "finite proposals do not prove a continuous optimum");
      assert.deepEqual(frame.selection.map((component) => component.mode), ["joint-point-v1"]);
      assert.equal(frame.reference.length, 2, "Point selection retains reference observations");
      for (const reference of frame.reference) {
        assert.equal(reference.preference, "explicit-tone");
        assert.equal(reference.capacity, null, "explicit tone does not claim implicit strength capacity");
        assert.equal(reference.cases.length, 1);
        assert.deepEqual(reference.cases[0].actualBackdrop, [0, 0, 0]);
        assert.deepEqual(reference.cases[0].actualVisible, frame.values[reference.outputs[0]].rgb);
        assert.ok(Object.isFrozen(reference.cases[0].actualVisible));
      }
      assert.ok(textPasses(frame.values.a.rgb, [0, 0, 0]));
      assert.ok(textPasses(frame.values.b.rgb, [0, 0, 0]));
      // Independent gray-domain witness: either ordered extreme loses > .13 L.
      // The known feasible balanced tuple [181,137] loses < .074 on both uses.
      const worstLoss = Math.max(...[frame.values.a, frame.values.b].map((value) => Math.abs(grayL(value.rgb[0]) - 0.7)));
      assert.ok(worstLoss < 0.1, `a feasible balanced result must beat the ordered extremes: ${worstLoss}`);
    }
    assert.deepEqual(first.values.a, renamed.values.a);
    assert.deepEqual(first.values.b, renamed.values.b);
    assert.deepEqual(renamed.values.alias, renamed.values.a);
    assert.deepEqual(new Set(first.selection[0].uses.map((use) => use.use)), new Set(left.uses));
    assert.ok(Object.isFrozen(first.selection));
    assert.ok(Object.isFrozen(first.selection[0].uses));
  } finally { left.program.dispose(); right.program.dispose(); }
});

test("an independent implicit-reference component neither changes Point choice nor changes its selection mode", async () => {
  const plain = await hierarchy(), extended = await hierarchy({ extra: true });
  try {
    const baseline = plain.program.resolve({ canvas: "#000000" });
    for (const aside of ["#ffffff", "#808080", "#000000"]) {
      const frame = extended.program.resolve({ canvas: "#000000", aside });
      assert.equal(frame.state, "ready");
      assert.equal(frame.optimality, "unfinished", "the Point hierarchy has only a byte-domain result");
      assert.deepEqual(frame.values.a, baseline.values.a);
      assert.deepEqual(frame.values.b, baseline.values.b);
      assert.deepEqual(frame.selection.map((component) => component.mode).sort(), ["joint-point-v1", "joint-reference-peers-v1"]);
      const point = frame.selection.find((component) => component.mode === "joint-point-v1");
      assert.deepEqual(new Set(point.uses.flatMap((use) => use.outputs)), new Set(["a", "b"]));
    }
  } finally { plain.program.dispose(); extended.program.dispose(); }
});

test("ordinary Point search constructs a readable first result from an infeasible authored source", async () => {
  const c = colors(), canvas = c.surface("canvas");
  const ink = c.role("ink", "#eeeeee").on(canvas, { contrast: "wcag22-text" });
  const program = await c.compile({ ink });
  try {
    const white = program.resolve({ canvas: "#ffffff" });
    assert.equal(white.state, "ready");
    assert.equal(white.optimality, "unfinished", "the feasible byte repair has no continuous proof");
    assert.ok(textPasses(white.values.ink.rgb, [255, 255, 255]));
    assert.notDeepEqual(white.values.ink.rgb, [238, 238, 238]);
    assert.equal(white.selection[0].mode, "joint-point-v1");
    const black = program.resolve({ canvas: "#000000" });
    assert.equal(black.state, "ready");
    assert.equal(black.optimality, "exact", "the authored color satisfies contrast and has zero loss");
    assert.ok(textPasses(black.values.ink.rgb, [0, 0, 0]));
    assert.deepEqual(program.resolve({ canvas: "#ffffff" }).values, white.values);
    assert.ok(Object.isFrozen(white.values));
  } finally { program.dispose(); }
});

test("an independent reference search preserves a constant Point use across changes", async () => {
  const c = colors({ reference: { canvas: "#ffffff", paper: "#ffffff" } });
  const canvas = c.surface("canvas"), paper = c.surface("paper");
  const overlay = c.role("overlay", "#888888").on(canvas, {
    opacity: 0, tone: { from: canvas, curve: [[0, 0.55], [1, 0.55]] },
  });
  const ink = c.role("ink", "#222222").on(paper, { contrast: "wcag22-text" });
  const program = await c.compile({ overlay, ink });
  try {
    // Only the ink's support changes. The reused Point proof stays attached to its own component.
    for (const paper of ["#ffffff", "#000000", "#000000", "#ffffff"]) {
      const frame = program.resolve({ canvas: "#ffffff", paper });
      assert.equal(frame.state, "ready");
      assert.deepEqual(frame.selection.map((component) => component.mode).sort(), ["joint-point-v1", "joint-reference-peers-v1"]);
      assert.equal(frame.optimality, paper === "#ffffff" ? "exact" : "unfinished");
      assert.deepEqual(frame.values.overlay.rgb, [136, 136, 136]);
      if (paper === "#000000") assert.notDeepEqual(frame.values.ink.rgb, [34, 34, 34]);
    }
  } finally { program.dispose(); }
});

test("ordinary composition adapts nested paints on translucent material from their authored colors", async () => {
  const paper = [217, 195, 166];
  // Exhausting the 256³ source bytes under the same ±3 emission bounds,
  // visible identity and contrast gives these source paints at minimum
  // continuous Point distance. Several nearby paints round to the same pixel.
  for (const [anchor, closestSource, closestVisible] of [
    ["#0d6efd", [0, 29, 132], [98, 104, 147]],
    ["#0066cc", [0, 33, 108], [98, 106, 134]],
  ]) {
    const c = colors(), surface = c.surface("paper");
    const panel = c.role("action", anchor).on(surface, { opacity: 0.55, contrast: "wcag22-ui" });
    const text = c.role("caption", "#ffffff").on(panel, { contrast: "wcag22-text" });
    const program = await c.compile({ panel, text });
    try {
      const frame = program.resolve({ paper });
      assert.equal(frame.state, "ready");
      assert.equal(frame.optimality, "unfinished");
      const paint = frame.values.panel;
      assert.equal(paint.opacity, 0.55);
      assert.deepEqual(paint.rgb, closestSource);
      const visible = paint.rgb.map((channel, i) => Math.round(paper[i] + paint.opacity * (channel - paper[i])));
      assert.deepEqual(visible, closestVisible);
      assert.equal(evaluateWcag22(hex(visible), hex(paper), "sc-1.4.11-ui-component-or-state").decision, "pass");
      assert.deepEqual(frame.values.text.rgb, [255, 255, 255]);
      assert.ok(textPasses(frame.values.text.rgb, visible));
    } finally { program.dispose(); }
  }
});

test("a translucent warm fill keeps dark ink when both paints must move to make it readable", async () => {
  const c = colors(), surface = c.surface("paper");
  const fill = c.role("fill", "#ce7332").on(surface, { opacity: 0.72, separation: [0.02, 0.6] });
  const ink = c.role("ink", "#242424").on(fill, { contrast: "wcag22-text" });
  const program = await c.compile({ fill, ink });
  try {
    const frame = program.resolve({ paper: "#000000" });
    assert.equal(frame.state, "ready");
    assert.equal(frame.optimality, "unfinished");
    const paint = frame.values.fill;
    const visible = paint.rgb.map((channel) => Math.round(paint.opacity * channel));
    assert.ok(textPasses(frame.values.ink.rgb, visible));
    // Black is within 0.27 L of the authored ink and admits a warm fill.
    // Inverting the ink to a pale gray loses more than this feasible assignment.
    const [r, g, b] = frame.values.ink.rgb;
    assert.ok(r === g && g === b);
    assert.ok(Math.abs(grayL(r) - grayL(36)) < 0.27);
  } finally { program.dispose(); }
});

test("moving a translucent fill reopens the choice of its neutral ink", async () => {
  const c = colors(), surface = c.surface("paper");
  const fill = c.role("fill", "#0066cc").on(surface, { opacity: 0.55, contrast: "wcag22-ui" });
  const ink = c.role("ink", "#555555").on(fill, { contrast: "wcag22-text" });
  const program = await c.compile({ fill, ink });
  try {
    const paper = [250, 244, 238];
    const frame = program.resolve({ paper });
    assert.equal(frame.state, "ready");
    const paint = frame.values.fill;
    assert.equal(paint.opacity, 0.55);
    const visible = paint.rgb.map((v, i) => Math.round(paper[i] + paint.opacity * (v - paper[i])));
    const low = visible.map((v) => Math.max(0, v - 3));
    const high = visible.map((v) => Math.min(255, v + 3));
    assert.equal(evaluateWcag22(hex(high), hex(paper), "sc-1.4.11-ui-component-or-state").decision, "pass");
    // Compare every neutral ink against both ends of the fill's emission range.
    // For fixed fill, a smaller ink loss strictly improves the full sorted profile.
    const distance = (gray) => Math.abs(grayL(gray) - grayL(85));
    const neutral = (gray) => [gray, gray, gray];
    const admissible = Array.from({ length: 256 }, (_, gray) => gray)
      .filter((gray) => textPasses(neutral(gray), low) && textPasses(neutral(gray), high));
    const closest = admissible.reduce((a, b) => distance(a) < distance(b) ? a : b);
    assert.deepEqual(frame.values.ink.rgb, neutral(closest));
    // Independently feasible pair: source #0022ba with ink #1b1b1b.
    assert.ok(distance(closest) <= distance(27));
  } finally { program.dispose(); }
});

test("a branded text hierarchy commits on colored paper independently of declaration order", async () => {
  const surfaces = { paper: "#f7f3ed", aside: "#ffffff" };
  async function compile(reverse) {
    const c = colors({ reference: surfaces }), paper = c.surface("paper");
    const roles = [c.role("heading", "#314dac"), c.role("caption", "#5362aa")];
    const uses = [];
    for (const index of reverse ? [1, 0] : [0, 1]) {
      uses[index] = roles[index].on(paper, { contrast: "wcag22-text" });
    }
    c.preserveTonalHierarchy(uses);
    const glaze = c.role("glaze", "#b64c2c").on(c.surface("aside"), { opacity: 0.72 });
    const mark = c.role("mark", "#352310").on(glaze, { contrast: "wcag22-text" });
    return c.compile({ heading: uses[0], caption: uses[1], glaze, mark });
  }
  const first = await compile(false), second = await compile(true);
  try {
    for (const paper of ["#f7f3ed", "#152537", "#8f8599", "#f7f3ed"]) {
      const direct = first.resolve({ paper, aside: "#f7f3ed" });
      const reverse = second.resolve({ paper, aside: "#f7f3ed" });
      assert.equal(direct.state, "ready");
      assert.equal(reverse.state, "ready");
      assert.deepEqual(direct.values, reverse.values);
      assert.deepEqual(direct.selection.map((part) => part.mode).sort(),
        ["joint-reference-peers-v1", "joint-reference-peers-v1"]);
      const glaze = direct.values.glaze;
      const visibleGlaze = glaze.rgb.map((v, i) => Math.round(direct.context.aside[i] + glaze.opacity * (v - direct.context.aside[i])));
      assert.equal(glaze.opacity, 0.72);
      assert.ok(textPasses(direct.values.mark.rgb, visibleGlaze));
      for (const name of ["heading", "caption"]) {
        const value = direct.values[name].rgb;
        assert.ok(textPasses(value, direct.context.paper));
        assert.ok(value[2] > value[0], "the source remains blue");
        const reference = direct.reference.find((use) => use.outputs.includes(name));
        assert.equal(reference.capacity, null, "a physical limit does not prove feasible contrast capacity");
      }
      const movedAside = first.resolve({ paper, aside: "#152537" });
      assert.equal(movedAside.state, "ready");
      assert.deepEqual(movedAside.values.heading, direct.values.heading);
      assert.deepEqual(movedAside.values.caption, direct.values.caption);
      if (paper === surfaces.paper) {
        assert.deepEqual(direct.values.heading.rgb, [49, 77, 172]);
        assert.deepEqual(direct.values.caption.rgb, [83, 98, 170]);
      }
    }
  } finally { first.dispose(); second.dispose(); }
});

test("observed backgrounds distinguish structurally interchangeable ports before finite reference search", async () => {
  function declare(reverse, source, opacity, range) {
    const c = colors({ reference: { a: "#ffffff", b: "#ffffff" } });
    const surfaces = { a: c.surface("a"), b: c.surface("b") }, uses = {};
    for (const id of reverse ? ["b", "a"] : ["a", "b"]) {
      uses[id] = c.role(id, source, { domain: "neutral" }).on(surfaces[id], { opacity });
    }
    c.separate(uses.a, uses.b, range);
    return { c, outputs: { A: uses.a, B: uses.b } };
  }
  for (const [source, opacity, range, env] of [
    ["#686868", .78, [.16, 1], { a: "#f5f5f5", b: "#d9d9d9" }],
    ["#949494", .28, [0, .20], { a: "#410eea", b: "#402f47" }],
  ]) {
    const build = (reverse) => declare(reverse, source, opacity, range);
    const a = build(false), b = build(true);
    const forward = await a.c.compile(a.outputs), reverse = await b.c.compile(b.outputs);
    try {
      for (const context of [env, { a: env.b, b: env.a }, env]) {
        const left = forward.resolve(context), right = reverse.resolve(context);
        assert.equal(left.state, right.state);
        if (source === "#686868") assert.equal(left.state, "ready");
        if (left.state === "ready") {
          assert.deepEqual(left.values.A, right.values.A);
          assert.deepEqual(left.values.B, right.values.B);
        }
      }
    } finally { forward.dispose(); reverse.dispose(); }
  }
  function correlated(reverse, rows) {
    const { c, outputs } = declare(reverse, "#686868", .78, [.10, 1]);
    const artifact = c.encode(outputs), runtime = compileProgramWire(artifact.bytes, 1);
    const bytes = Uint8Array.from(rows.flatMap(row =>
      artifact.inputs.flatMap(({ name }) => Array(3).fill(row[name]))));
    try {
      const snapshot = runtime.updateObserved(1n, Uint32Array.from(rows, (_, i) => i + 1), bytes, artifact.inputs.length);
      try {
        const slots = new Map(Array.from({ length: snapshot.outputCount() }, (_, i) => [snapshot.outputSlot(i), i]));
        return { state: snapshot.state, rgb: artifact.outputs.map(({slot}) => [...snapshot.outputRgb(slots.get(slot))]) };
      } finally { snapshot.free(); }
    } finally { runtime.free(); }
  }
  // Equal per-port extrema and colour multisets, with a different pairing of
  // the middle rows. A per-port aggregate cannot orient all of these inputs.
  const rows = [{ a: 186, b: 197 }, { a: 197, b: 221 }, { a: 221, b: 186 }];
  const original = correlated(false, rows);
  assert.equal(original.state, "ready");
  assert.deepEqual(correlated(true, rows.toReversed()), original);
});

test("the reference composition resolves an ambiguous pair of admissible materials", async () => {
  const c = colors(), sheet = c.surface("sheet"), card = c.surface("card");
  const ink = c.fixed("ink", "#000000"), choices = { preferred: 0.5, alternatives: [1] };
  const mark = ink.on(sheet, { opacity: c.opacity(choices) });
  const peer = ink.on(card, { opacity: c.opacity(choices) });
  c.separate(mark, peer, [0.05, 2]);
  const ramp = { kind: "linear-srgb8", coordinate: "clock", stops: [
    { at: 0, color: "#fafafa" }, { at: 0.4, color: "#ffffff" }, { at: 1, color: "#efefef" },
  ] };
  const reference = { sheet: ramp, card: "#777777" }, current = { sheet: ramp, card: ramp };
  const program = await c.compile({ mark });
  try {
    assert.equal(program.resolve(current).reason, "ambiguous-preference");
    const result = program.matchComposition(reference, current);
    assert.equal(result.relation, "restored");
    assert.equal(result.frame.values.mark.opacity, 0.5);
    assert.deepEqual(result.composition.mark.coats, [{ rgb: [0, 0, 0], opacity: 0.5 }]);
    assert.equal(result.composition.mark.backdrop.value.coordinate, "clock");
    assert.equal(result.frame.coverage.model, "complete");
    assert.equal(result.frame.coverage.rendering, "unknown");
  } finally { program.dispose(); }
});

test("an opaque output leaves its hidden paint free to meet the original contrast condition", async () => {
  const reference = { base: "#ffffff" }, current = { base: "#000000" };
  const c = colors({ reference }), base = c.surface("base");
  const under = c.role("under", "#222222", { domain: "neutral" }).on(base, { contrast: "wcag22-text" });
  const face = c.role("face", "#aaaaaa", { domain: "neutral" }).on(under, {
    tone: { from: base, curve: [[0, "#444444"], [1, "#aaaaaa"]] },
  });
  const program = await c.compile({ face });
  try {
    assert.deepEqual(program.resolve(current).values.face.rgb, [68, 68, 68]);
    const result = program.matchComposition(reference, current);
    assert.equal(result.relation, "restored");
    const gray = [170, 170, 170];
    assert.deepEqual(result.composition.face, { backdrop: null, coats: [{ rgb: gray, opacity: 1 }] });
    assert.deepEqual(result.frame.values.face.rgb, gray);
    const lower = result.frame.reference.find(({use}) => use === under);
    assert.ok(textPasses(lower.cases[0].actualVisible, [0, 0, 0]));
  } finally { program.dispose(); }
});

test("one assignment restores the pigment and an intermediate layer's opacity together over the whole gradient", async () => {
  const c = colors(), light = c.surface("light"), white = c.fixed("white", "#ffffff");
  const alpha = 1 / 1024;
  const glaze = white.on(c.surface("ramp"), { opacity: c.opacity({ preferred: alpha, alternatives: [0] }) });
  const finish = c.reapply(glaze, glaze, { opacity: c.opacity("exposed", 0) });
  const title = c.role("title", "#aaaaaa", { domain: "neutral" }).on(light, {
    tone: { from: light, curve: [[0, "#444444"], [1, "#aaaaaa"]] },
  });
  const ramp = { kind: "affine-srgb8", coordinate: "clock", from: "#000000", to: "#ffffff" };
  const reference = { ramp, light: "#ffffff", exposed: 0 }, current = { ramp, light: "#000000", exposed: alpha };
  const program = await c.compile({ title, finish });
  try {
    const ordinary = program.matchComposition(current, current);
    assert.equal(ordinary.relation, "preserved");
    assert.deepEqual(ordinary.frame.values.title.rgb, [68, 68, 68]);
    assert.deepEqual(ordinary.composition.finish.coats.map(paint => paint.opacity), [alpha, alpha]);
    const result = program.matchComposition(reference, current);
    assert.equal(result.relation, "restored");
    assert.equal(result.basis, "identical-composition-inputs");
    assert.equal(result.fieldRelation, "unavailable");
    assert.deepEqual(result.frame.values.title.rgb, [170, 170, 170]);
    assert.deepEqual(result.composition.finish.coats, [{ rgb: [255, 255, 255], opacity: alpha }]);
    assert.deepEqual(result.composition, program.matchComposition(reference, reference).composition);
  } finally { program.dispose(); }
});

test("one changed panel restores its own material while shared ports and hidden relations still bind", async () => {
  const alpha = 96 / 255;
  const ramp = { kind: "affine-srgb8", coordinate: "scroll", from: "#19344b", to: "#19344e" };
  for (const mode of ["independent", "shared", "coupled"]) {
    const c = colors(), sheet = c.surface("sheet"), paint = c.fixed("pigment", "#e8f1ff");
    const cover = c.fixed("cover", "#ffffff");
    const material = () => c.opacity({ fromByte: 96, throughByte: 0 });
    const shared = mode === "shared" ? material() : undefined;
    const outputs = {}, witnesses = [], reference = {sheet: ramp};
    for (let i = 0; i < 6; i++) {
      const exposure = "exposure" + i;
      reference[exposure] = 0;
      const bottom = paint.on(sheet, {opacity: c.opacity(exposure, 0)});
      const opacity = shared ?? material();
      outputs["panel" + i] = c.reapply(bottom, bottom, {opacity});
      if (mode === "coupled" && (i === 0 || i === 5)) {
        const hidden = paint.on(sheet, {opacity});
        witnesses.push(hidden);
        outputs["cover" + i] = cover.on(hidden);
      }
    }
    if (mode === "coupled") c.separate(witnesses[0], witnesses[1], [0, 0]);
    const program = await c.compile(outputs);
    try {
      const current = {...reference, exposure5: alpha};
      const authored = program.matchComposition(reference, reference);
      assert.equal(authored.relation, "preserved");
      const result = program.matchComposition(reference, current);
      assert.ok(result.composition);
      if (mode === "independent") {
        assert.equal(result.relation, "restored");
        assert.deepEqual(result.composition, authored.composition);
        assert.equal(result.frame.values.panel5.opacity, 0);
        assert.equal(result.frame.values.panel0.opacity, alpha);
      } else {
        assert.equal(result.reason, "different-composition");
        assert.deepEqual(result.composition, program.matchComposition(current, current).composition);
      }
    } finally { program.dispose(); }
  }
});

test("matching a single rendered stack respects fixed pigments and shared material controls", async () => {
  const alpha = 0.375;
  const ramp = {kind: "affine-srgb8", coordinate: "scroll", from: "#19344b", to: "#28447c"};
  for (const reuse of [false, true]) {
    const c = colors(), input = c.surface("field"), reference = {field: ramp};
    const material = () => c.opacity({preferred: alpha, alternatives: [0]});
    const first = material();
    let top = input;
    for (let i = 0; i < 12; i++) {
      const role = c.fixed("coat" + i, [16 * i, 40, 100]);
      const name = "exposure" + i;
      reference[name] = 0;
      const lower = role.on(top, {opacity: c.opacity(name, 0)});
      const opacity = i === 0 || (reuse && i === 11) ? first : material();
      top = c.reapply(lower, lower, {opacity});
    }
    const program = await c.compile({top});
    try {
      const original = program.matchComposition(reference, reference);
      assert.equal(original.composition.top.coats.length, 12);
      const current = {...reference, exposure11: alpha};
      const last = program.matchComposition(reference, current);
      if (reuse) {
        assert.equal(last.reason, "different-composition");
        assert.deepEqual(last.composition, program.matchComposition(current, current).composition);
      } else {
        assert.equal(last.relation, "restored");
        assert.deepEqual(last.composition, original.composition);
      }
      for (let i = 0; i < 12; i++) current["exposure" + i] = alpha;
      const full = program.matchComposition(reference, current);
      assert.equal(full.relation, "restored");
      assert.deepEqual(full.composition, original.composition);
    } finally { program.dispose(); }
  }
});

test("one control must account for all six appearances in the visible coat count", async () => {
  const c = colors(), ink = c.fixed("pigment", "#334455"), extra = c.opacity("extra", 0);
  const ramp = {kind:"affine-srgb8", coordinate:"scroll", from:"#19344b", to:"#28447c"};
  let top = c.surface("sheet");
  for (let i = 0; i < 6; i++) {
    const opacity = c.opacity({preferred:0.5, alternatives:[0]});
    for (let k = 0; k < (i === 5 ? 6 : 1); k++) top = ink.on(top, {opacity});
  }
  for (let k = 0; k < 6; k++) top = ink.on(top, {opacity:extra});
  const program = await c.compile({top});
  try {
    const before = {sheet:ramp, extra:0}, current = {sheet:ramp, extra:0.5};
    const original = program.matchComposition(before, before);
    assert.equal(original.composition.top.coats.length, 11);
    assert.equal(program.matchComposition(current, current).composition.top.coats.length, 17);
    const selected = program.matchComposition(before, current);
    assert.equal(selected.relation, "restored");
    assert.deepEqual(selected.composition, original.composition);
  } finally { program.dispose(); }
});

test("composition keeps the registered coordinate and reports missing context and observed pixels", async () => {
  const c = colors(), film = c.fixed("white", "#ffffff").on(c.surface("ramp"), { opacity: 0.5 });
  const ramp = { kind: "affine-srgb8", coordinate: "clock", from: "#000000", to: "#ffffff" };
  const program = await c.compile({ film });
  try {
    const twoStops = {kind: "linear-srgb8", coordinate: "clock",
      stops: [{at: 0, color: ramp.from}, {at: 1, color: ramp.to}]};
    const same = program.matchComposition({ramp}, {ramp: twoStops});
    assert.equal(same.relation, "preserved");
    assert.deepEqual(same.composition, program.matchComposition({ramp: twoStops}, {ramp}).composition);
    assert.equal(same.composition.film.backdrop.value.kind, "affine-srgb8");
    const other = program.matchComposition({ ramp }, { ramp: { ...ramp, coordinate: "independent-clock" } });
    assert.equal(other.relation, "unavailable");
    assert.equal(other.reason, "different-composition");
    assert.equal(other.fieldRelation, "unavailable");
    const noReference = program.matchComposition({}, {ramp});
    assert.equal(noReference.state, "ready");
    assert.equal(noReference.reason, "reference-unavailable");
    assert.ok(noReference.referenceFrame.diagnostics.some(item => item.kind === "unknown-input" && item.input === "ramp"));
    assert.deepEqual(noReference.composition, program.matchComposition({ramp}, {ramp}).composition);
    const noCurrent = program.matchComposition({ramp}, {});
    assert.equal(noCurrent.state, "unavailable");
    assert.ok(noCurrent.proposed.diagnostics.some(item => item.kind === "unknown-input" && item.input === "ramp"));
    assert.equal("composition" in noCurrent, false);
    const pixel = pixelGrid({ width: 1, height: 1 }).surface(Uint8Array.of(0, 0, 0, 255));
    assert.throws(() => program.matchComposition({ ramp }, { ramp: pixel }), { code: "color_unsupported_context" });
  } finally { program.dispose(); }
});
