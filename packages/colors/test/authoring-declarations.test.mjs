import assert from "node:assert/strict";
import test from "node:test";
import { ColorAuthoringError, colors } from "../authoring.js";

test("pair separation takes distinct local applications and needs a range without a reference", () => {
  const c = colors(), role = c.fixed("слой", "#ffffff");
  const left = role.on(c.surface("one")), right = role.on(c.surface("two"));
  const foreign = colors(), other = foreign.role("слой", "#ffffff").on(foreign.surface("other"));
  assert.doesNotThrow(() => c.separate(left, right, [0, 0]));
  assert.doesNotThrow(() => c.separate(left, right, [2, 2]));
  assert.throws(() => c.separate(left, right), { code: "color_invalid_definition", path: "separate.range" });
  assert.throws(() => c.separate(left, left, [0, 2]), { code: "color_invalid_definition", path: "separate" });
  for (const member of [role, left.against, { ...left }, other]) {
    assert.throws(() => c.separate(member, right, [0, 2]), { code: "color_foreign_reference", path: "separate.left" });
    assert.throws(() => c.separate(left, member, [0, 2]), { code: "color_foreign_reference", path: "separate.right" });
  }
  for (const bounds of [undefined, null, [], [0.1], [0.1, 0.2, 0.3], [NaN, 1], [0, Infinity],
    [-0.1, 1], [0.5, 0.1], [0, 2.1], ["0", 0.5]]) {
    assert.throws(() => c.separate(left, right, bounds), { code: "color_invalid_definition" });
  }
});

test("tonal preservation declares local uses on one authored reference surface", () => {
  const c = colors({ reference: { canvas: "#ffffff", other: "#202020" } });
  const canvas = c.surface("canvas"), other = c.surface("other");
  const strong = c.role("strong", "#444444").on(canvas);
  const weak = c.role("weak", "#666666").on(canvas);
  assert.doesNotThrow(() => c.preserveTonalHierarchy([strong, weak]));
  for (const members of [[], [strong], [strong, strong], [strong, weak.role], [strong, { ...weak }]]) {
    assert.throws(() => c.preserveTonalHierarchy(members), ColorAuthoringError);
  }
  assert.throws(() => c.preserveTonalHierarchy([strong, weak.role.on(other)]),
    { code: "color_invalid_definition", path: "preserveTonalHierarchy" });
  const foreign = colors({ reference: { canvas: "#ffffff" } });
  assert.throws(() => c.preserveTonalHierarchy([strong, foreign.role("foreign", "#666666").on(foreign.surface("canvas"))]),
    { code: "color_foreign_reference" });
  assert.throws(() => colors().preserveTonalHierarchy([strong, weak]),
    { code: "color_invalid_definition", path: "preserveTonalHierarchy" });
});

test("authored references admit finite RGB values and own properties only", async () => {
  for (const reference of [null, { canvas: undefined }, { canvas: "#fff" }, { canvas: [256, 0, 0] }]) {
    assert.throws(() => colors({ reference }), ColorAuthoringError);
  }
  let inheritedReads = 0;
  const inherited = Object.create(Object.defineProperty({}, "canvas", {
    enumerable: true,
    get() { inheritedReads++; return "#ffffff"; },
  }));
  const c = colors({ reference: inherited });
  const ink = c.role("ink", "#222222").on(c.surface("canvas"));
  await assert.rejects(c.compile({ ink }),
    { code: "color_invalid_definition", path: "colors.options.reference.canvas" });
  assert.equal(inheritedReads, 0);
  const typo = colors({ reference: { typo: "#ffffff" } });
  await assert.rejects(typo.compile({ ink: typo.fixed("ink", "#222222").on(typo.surface("canvas")) }),
    { code: "color_invalid_definition", path: "colors.options.reference.typo" });
});

test("cleanliness profiles are admitted explicitly without accepting invented ratings", () => {
  assert.doesNotThrow(() => colors({ cleanliness: "nominal-srgb8-v2" }));
  for (const cleanliness of [null, true, false, 0.8, "auto", "whole-field", {}, []]) {
    assert.throws(() => colors({ cleanliness }),
      (error) => error instanceof ColorAuthoringError && error.path === "colors.options.cleanliness");
  }
  assert.throws(() => colors({ qualityScore: 1 }), ColorAuthoringError);
  const hostile = { get cleanliness() { throw new Error("caller getter"); } };
  assert.throws(() => colors(hostile), (error) => error.code === "color_invalid_definition");
});

test("one immutable role creates local uses and can share a use explicitly", () => {
  const c = colors();
  const canvas = c.surface("canvas"), island = c.surface("island");
  const source = [0, 103, 244];
  const accent = c.role("акцент.ссылка", source);
  source[0] = 255;
  const link = accent.on(canvas), otherLink = accent.on(island);
  assert.deepEqual(accent.anchor, [0, 103, 244]);
  assert.equal(link.role, accent);
  assert.equal(otherLink.role, accent);
  assert.notEqual(link, otherLink);
  assert.notEqual(accent.on(canvas), link);
  const label = c.role("label", "#ffffff", { domain: "neutral" });
  assert.equal(label.on(link).against, link);
  assert.equal(label.on(link).against, link);
  assert.equal(Object.isFrozen(accent), true);
  assert.equal(Object.isFrozen(accent.anchor), true);
  assert.equal("adaptive" in accent, false);
});

test("references from another declaration and fabricated references are rejected", () => {
  const a = colors(), b = colors();
  const surface = a.surface("surface"), role = a.role("role", "#0067f4");
  for (const foreign of [b.surface("surface"), b.role("role", "#0067f4").on(b.surface("other")), { ...surface }, null]) {
    assert.throws(() => role.on(foreign), (error) => error instanceof ColorAuthoringError && error.code === "color_foreign_reference");
  }
  assert.throws(() => role.on(surface, { tone: { from: b.surface("tone"), curve: [[0, 0.1], [1, 0.9]] } }),
    (error) => error.code === "color_foreign_reference");
  const panel = role.on(surface);
  assert.throws(() => role.on(surface, { tone: "reference" }), { path: "role.on.policy.tone" });
  assert.doesNotThrow(() => role.on(panel, { tone: { curve: [[0, 0.1], [1, 0.9]] } }));
  for (const from of [panel, null]) {
    assert.throws(() => role.on(panel, { tone: { from, curve: [[0, 0.1], [1, 0.9]] } }),
      { code: "color_foreign_reference", path: "role.on.policy.tone.from" });
  }
});

test("a physical role explains a visible reference tone at declaration", () => {
  const c = colors({reference:{paper:"#5577aa"}});
  const pigment = c.role("ink", "#808080", {prefer:"pigment"});
  assert.throws(() => pigment.on(c.surface("paper"), {tone:"reference", opacity:.5}),
    (error) => error.path === "role.on.policy.tone" && /visible composition.*pigment role/u.test(error.message));
});

test("an explicitly fixed source rejects an adaptation preference", () => {
  const c = colors(), canvas = c.surface("canvas");
  const fixed = c.fixed("print", "#f1ede7");
  assert.doesNotThrow(() => fixed.on(canvas, { opacity: 0.8 }));
  assert.throws(() => fixed.on(canvas, { tone: "reference" }), { path: "role.on.policy.tone" });
  assert.throws(() => fixed.on(canvas, { tone: { from: canvas, curve: [[0, 0.1], [1, 0.9]] } }),
    (error) => error.code === "color_invalid_definition" && error.path === "role.on.policy.tone");
  assert.throws(() => fixed.on(canvas, { tone: { curve: [[0, 0.1], [1, 0.9]] } }),
    { code: "color_invalid_definition", path: "role.on.policy.tone" });
});

test("tone swatches encode without WASM and capture the caller's RGB channels", () => {
  const c = colors(), canvas = c.surface("canvas"), layer = c.role("layer", "#444444");
  const red = [255, 0, 0], white = [255, 255, 255];
  const use = layer.on(canvas, { tone: { curve: [[0, white], [red, "#222222"], ["#ffffff", 0]] } });
  const original = c.encode({ use }).bytes;
  red.fill(1);
  white.fill(0);
  assert.deepEqual(c.encode({ use }).bytes, original);
  const copy = colors(), otherCanvas = copy.surface("canvas");
  const same = copy.role("layer", "#444444").on(otherCanvas,
    { tone: { curve: [[0, "#ffffff"], ["#ff0000", [34, 34, 34]], [[255, 255, 255], 0]] } });
  assert.deepEqual(copy.encode({ use: same }).bytes, original);
  for (const bad of ["#fff", "#ffffff80", [0, 1], [0, 1, 2, 3], [0, -1, 0]]) {
    assert.throws(() => layer.on(canvas, { tone: { curve: [[0, bad], [1, 1]] } }), ColorAuthoringError);
  }
});

test("malformed physical policies fail before compilation", () => {
  const c = colors(), canvas = c.surface("canvas"), role = c.role("role", "#c45f35");
  const curves = [[], [[0, 0.1]], [[0.1, 0.1], [1, 0.9]], [[0, 0.1], [0, 0.8], [1, 0.9]], [[0, 0.1], [1, Number.NaN]]];
  for (const curve of curves) {
    assert.throws(() => role.on(canvas, { tone: { from: canvas, curve } }), ColorAuthoringError);
  }
  for (const opacity of [null, false, -0.1, 1.1, Infinity, Number.NaN, "0.8"]) {
    assert.throws(() => role.on(canvas, { opacity }),
      (error) => error instanceof ColorAuthoringError && error.path === "role.on.policy.opacity");
  }
  assert.doesNotThrow(() => role.on(canvas, { opacity: 0 }));
  assert.doesNotThrow(() => role.on(canvas, { opacity: undefined }));
  assert.throws(() => role.on(canvas, { contrast: "automatic-human-readability" }), ColorAuthoringError);
  assert.throws(() => c.role("unsafe", "#112233", { identity: { maxHueDeviation: 181 } }), ColorAuthoringError);
  assert.throws(() => c.role("unsafe", "#112233", { identity: { chroma: [0, 1.1] } }), ColorAuthoringError);
  for (const relative of [[0.9, 0.2], [0, 1.1]]) {
    assert.throws(() => c.role("unsafe", "#112233", { identity: { chroma: {relative} } }), ColorAuthoringError);
  }
  assert.throws(() => c.role("unsafe", "#112233", { maxChange: Number.MAX_VALUE }), ColorAuthoringError);
  assert.throws(() => c.role("unsafe", "#112233", { saturation: 1 }), ColorAuthoringError);
  assert.doesNotThrow(() => c.role("unsafe", "#112233"));
  assert.doesNotThrow(() => c.role("neutral", "#333333", { domain: "neutral", identity: { lightness: [0.1, 0.8] } }));
});

test("a nested declaration cannot be overwritten by a getter during admission", () => {
  const c = colors();
  let nested;
  const source = [0, 103, 244];
  Object.defineProperty(source, 0, { get() { nested = c.role("shared", "#5a9bff"); return 0; } });
  assert.throws(() => c.role("shared", source), (error) => error.code === "color_invalid_definition");
  assert.deepEqual(nested.anchor, [90, 155, 255]);
  assert.throws(() => c.role("shared", "#0067f4"), ColorAuthoringError);
});

test("output map accepts only reachable local uses", async () => {
  const c = colors(), surface = c.surface("surface"), role = c.role("role", "#0067f4");
  await assert.rejects(c.compile({ color: role }), (error) => error.code === "color_foreign_reference");
  await assert.rejects(c.compile({ color: surface }), (error) => error.code === "color_foreign_reference");
  await assert.rejects(c.compile({}), (error) => error.code === "color_invalid_definition");
  const other = colors();
  await assert.rejects(c.compile({ color: other.role("role", "#0067f4").on(other.surface("surface")) }),
    (error) => error.code === "color_foreign_reference");
});
