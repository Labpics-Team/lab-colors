import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import init, { colors } from "../index.js";

await init({ module_or_path: readFileSync(new URL("../pkg/labcolors_bg.wasm", import.meta.url)) });

const context = { sheet: "#ffeedd", card: "#778899" };
const source = [67, 100, 202];

function linear(channel) {
  const value = channel / 255;
  return value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
}

function oklab([r, g, b]) {
  const red = linear(r), green = linear(g), blue = linear(b);
  const l = Math.cbrt(0.4122214708 * red + 0.5363325363 * green + 0.0514459929 * blue);
  const m = Math.cbrt(0.2119034982 * red + 0.6806995451 * green + 0.1073969566 * blue);
  const s = Math.cbrt(0.0883024619 * red + 0.2817188376 * green + 0.6299787005 * blue);
  return [
    0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
    1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
    0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s,
  ];
}

function oklabDistance(left, right) {
  const a = oklab(left), b = oklab(right);
  return Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);
}

for (const [mode, options] of [
  ["joint-point-v1", {}], ["joint-reference-peers-v1", { reference: context }],
]) {
  test(`${mode} separates two uses of one blue source when both must move`, async () => {
    const c = colors(options), primary = c.role("primary", "#4364ca", { maxChange: 0.1 });
    const sheet = primary.on(c.surface("sheet")), card = primary.on(c.surface("card"));
    c.separate(sheet, card, [0.16, 0.2]);
    const program = await c.compile({ onSheet: sheet, onCard: card });
    try {
      const frame = program.resolve(context);
      assert.equal(frame.state, "ready");
      assert.deepEqual(frame.selection.map((component) => component.mode), [mode]);
      for (const { rgb } of Object.values(frame.values)) {
        assert.notDeepEqual(rgb, source);
        assert.ok(rgb[2] > rgb[1] && rgb[1] > rgb[0]);
        assert.ok(oklabDistance(rgb, source) <= 0.1, `${mode} result exceeds maxChange`);
      }
      const pairDistance = oklabDistance(frame.values.onSheet.rgb, frame.values.onCard.rgb);
      assert.ok(pairDistance >= 0.16 && pairDistance <= 0.2, `${mode} pair distance ${pairDistance}`);
      assert.notDeepEqual(frame.values.onSheet.rgb, frame.values.onCard.rgb);
    } finally { program.dispose(); }
  });
}

test("a wide pair range fits within unequal source movement limits", async () => {
  const c = colors(), sheet = c.surface("sheet"), card = c.surface("card");
  const a = c.role("restricted", "#4364ca", { maxChange: 0.04 }).on(sheet);
  const b = c.role("flexible", "#4364ca", { maxChange: 0.14 }).on(card);
  c.separate(a, b, [0.16, 2]);
  const program = await c.compile({ a, b });
  try {
    const frame = program.resolve(context);
    assert.equal(frame.state, "ready");
    assert.notDeepEqual(frame.values.a.rgb, source);
    assert.notDeepEqual(frame.values.b.rgb, source);
    const pairDistance = oklabDistance(frame.values.a.rgb, frame.values.b.rgb);
    assert.ok(pairDistance >= 0.16 && pairDistance <= 2, `wide pair distance ${pairDistance}`);
    assert.ok(oklabDistance(frame.values.a.rgb, source) <= 0.04, "restricted result exceeds maxChange");
    assert.ok(oklabDistance(frame.values.b.rgb, source) <= 0.14, "flexible result exceeds maxChange");
  } finally { program.dispose(); }
});

test("a wide chromatic product retains an attainable nested-tone profile", async () => {
  const c = colors({ reference: { canvas: "#ffffff" } });
  const ground = c.fixed("veil", "#191919").on(c.surface("canvas"), { opacity: 0.375 });
  const anchors = [[127, 89, 108], [124, 162, 160]];
  const L = (rgb) => oklab(rgb)[0];
  const curve = [[0, L([36, 74, 112])], [L([0, 0, 255]), 0.89], [0.51, L([34, 34, 34])],
    [L([255, 0, 0]), L([192, 240, 232])], [1, L([67, 67, 67])]];
  const panel = c.role("panel", anchors[0]).on(ground, { tone: { curve } });
  const chip = c.role("chip", anchors[1]).on(panel, { tone: { curve } });
  c.separate(panel, chip, [0.07, 0.41]);
  const program = await c.compile({ panel, chip });
  try {
    const frame = program.resolve({ canvas: "#b5b5b5" });
    assert.equal(frame.state, "ready");
    const profile = ([parent, child]) => {
      const grounds = [Array(3).fill(25 * 0.375 + 181 * 0.625), parent];
      const losses = [parent, child].map((rgb, i) => {
        const x = L(grounds[i]), upper = curve.findIndex(([knot]) => knot >= x);
        const [x0, y0] = curve[upper - 1], [x1, y1] = curve[upper];
        const target = oklab(anchors[i]);
        target[0] = y0 + (y1 - y0) * (x - x0) / (x1 - x0);
        return Math.hypot(...oklab(rgb).map((v, axis) => v - target[axis]));
      });
      return losses.sort((a, b) => b - a);
    };
    const witness = [[171, 131, 151], [185, 225, 223]];
    const distance = oklabDistance(...witness);
    assert.ok(distance >= 0.07 && distance <= 0.41);
    const [worst, next] = profile([frame.values.panel.rgb, frame.values.chip.rgb]);
    const [worstWitness, nextWitness] = profile(witness);
    assert.ok(worst < worstWitness || (worst === worstWitness && next <= nextWitness));
  } finally { program.dispose(); }
});

test("nested translucent tones retain attainable profiles within the RGB search budget", async () => {
  const curve = [[0, 0.12], [0.37, 0.91], [0.46, 0.23], [0.59, 0.79], [0.72, 0.35], [1, 0.62]];
  const blend = (source, ground, opacity) =>
    source.map((value, i) => value * opacity + ground[i] * (1 - opacity));
  const veilOn = (gray) => Array(3).fill(25 * 0.375 + gray * 0.625);
  const tone = { curve };
  const fixtures = [
    { canvas: 151, anchors: [[74, 109, 126], [145, 77, 122]], opacity: [0.5, 1],
      witness: [[54, 86, 102], [76, 13, 59]] },
    { canvas: 181, anchors: [[155, 92, 91], [130, 93, 178]], opacity: [0.75, 0.875],
      witness: [[234, 178, 189], [72, 38, 111]] },
  ];
  for (const { canvas, anchors, opacity, witness } of fixtures) {
    const c = colors({ reference: { paper: "#ffffff" } });
    const veil = c.fixed("veil", "#191919").on(c.surface("paper"), { opacity: 0.375 });
    const child = c.role("child", anchors[1]);
    const parent = c.role("parent", anchors[0]).on(veil, { tone, opacity: opacity[0] });
    const chip = child.on(parent, { tone, opacity: opacity[1] });
    c.separate(parent, chip, [0.07, 0.41]);
    const program = await c.compile({ chip, parent });
    const profile = (sources) => {
      let reference = veilOn(255), ground = veilOn(canvas);
      return sources.map((source, i) => {
        reference = blend(anchors[i], reference, opacity[i]);
        const preferred = oklab(reference), L = oklab(ground)[0];
        const upper = curve.findIndex(([knot]) => knot >= L);
        const [x0, y0] = curve[upper - 1], [x1, y1] = curve[upper];
        preferred[0] = y0 + (y1 - y0) * (L - x0) / (x1 - x0);
        ground = blend(source, ground, opacity[i]);
        return Math.hypot(...oklab(ground).map((v, j) => v - preferred[j]));
      }).sort((left, right) => right - left);
    };
    try {
      const frame = program.resolve({ paper: Array(3).fill(canvas) });
      assert.equal(frame.state, "ready");
      assert.equal(frame.optimality, "unfinished");
      const [worst, next] = profile([frame.values.parent.rgb, frame.values.chip.rgb]);
      const [bound, second] = profile(witness);
      assert.ok(worst < bound || (worst === bound && next <= second),
        `canvas ${canvas}: [${worst}, ${next}] exceeds [${bound}, ${second}]`);
    } finally { program.dispose(); }
  }
});
