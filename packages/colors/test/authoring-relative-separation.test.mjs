import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import init, { colors, createColors, compileProgramWire } from "../index.js";
import { ProgramWireBuilderV3 } from "../program-wire/abi-v3.js";
import { oklabDistance } from "./helpers/oklab.mjs";

await init({ module_or_path: readFileSync(new URL("../pkg/labcolors_bg.wasm", import.meta.url)) });

const rgb = value => [...Buffer.from(value.slice(1), "hex")];
const gray = value => [value, value, value];
const composite = (paint, backdrop) => paint.rgb.map((value, i) =>
  Math.round(backdrop[i] + paint.opacity * (value - backdrop[i])));

// Lab UI light appearance anchors, including the secondary label's authored material.
const contrast = "wcag22-text";
const paper = "#ffffff", card = "#f7f8fa", dark = "#101012";
const policy = { reference: [0.65, 1.65] };

test("the original Lab UI swatches constrain the same composition on light and dark backdrops", async () => {
  const d = {
    surfaces: { canvas: paper, sidebar: "#f4f4f4" },
    palette: { shell: card, inner: "#f4f4f4", divider: "#b8b8be", pressed: "#ededf1", ink: dark, secondary: "#3c3c43" },
    materials: { edge: 0.25 },
    tokens: {
      panel: { color: "shell", on: "canvas", as: "surface", separation: policy },
      inset: { color: "inner", on: "panel", as: "surface", separation: policy },
      line: { color: "divider", on: "inset", as: "decorative", opacity: "edge", separation: policy },
      state: { color: "pressed", on: "inset", as: "surface", separation: policy },
      main: { color: "ink", on: "panel", as: "text" },
      secondary: { color: "secondary", on: "panel", as: "text", opacity: 0.722 },
      caption: { color: "ink", on: "state", as: "text" },
      stable: { color: "ink", on: "sidebar", as: "text" },
    },
    hierarchy: [["main", "secondary"]],
  };
  const system = await createColors(d);
  const visible = f => {
    const out = { ...f.frame.context };
    for (const [name, spec] of Object.entries(d.tokens)) out[name] = composite(f.values[name], out[spec.on]);
    return out;
  };
  try {
    const baseline = system.resolve(), shifted = system.resolve({ surfaces: { canvas: dark } });
    assert.equal(baseline.ok, true);
    assert.equal(shifted.ok, true);
    assert.deepEqual(baseline.values.panel.rgb, rgb(card));
    assert.deepEqual(baseline.values.stable, shifted.values.stable);
    const authoredGap = oklabDistance(rgb(card), rgb(paper));
    const shown = visible(shifted);
    const actualGap = oklabDistance(shown.panel, shown.canvas);
    assert.ok(actualGap >= authoredGap * policy.reference[0] && actualGap <= authoredGap * policy.reference[1]);
    const wire = system.encode(), runtime = compileProgramWire(wire.bytes, 1);
    let snapshot;
    try {
      const inputs = Uint8Array.from(wire.inputs.flatMap(({ name }) => shown[name]));
      const opacities = Float64Array.from(wire.opacities.flatMap(({ name, port }) => [port, d.materials[name]]));
      snapshot = runtime.updateObserved(1n, Uint32Array.of(1), inputs, wire.inputs.length, opacities);
      assert.equal(snapshot.state, "ready");
      const checks = snapshot.assessmentReport().cells.map(c => c.assessment);
      assert.equal(checks.filter(c => c.kind === "wcag22-srgb8" && c.verdict === "pass").length, 4);
      const separations = checks.filter(c => c.kind === "visible-separation");
      assert.equal(separations.length, 4);
      for (const name of ["panel", "inset", "line", "state"]) {
        const c = separations.find(({ visible, backdrop }) =>
          visible.join() === shown[name].join() && backdrop.join() === shown[d.tokens[name].on].join());
        assert.ok(c, name);
        assert.equal(c.verdict, "pass");
        assert.ok(c.minimum > 0 && c.minimum <= c.distanceBounds[0] && c.distanceBounds[1] <= c.maximum);
      }
    } finally { snapshot?.free(); runtime.free(); }

    // Zero opacity is physically indistinguishable, not cured by the opaque pigment's geometry.
    const refused = system.resolve({ materials: { edge: 0 }, surfaces: { canvas: dark } });
    assert.equal(refused.ok, false);
    assert.equal("css" in refused, false);
    assert.ok(refused.frame.diagnostics.some(x => x.requirement === "separation" && x.outputs.includes("line")));
    assert.deepEqual(system.resolve().css, baseline.css);
  } finally { system.dispose(); }
});

test("the same relative relation works on a colored backdrop when authored identity allows it", async () => {
  const canvas = "#102f2f", inset = "#f4f4f4";
  const system = await createColors({
    surfaces: { canvas: paper },
    palette: { shell: { color: card, identity: { maxHueDeviation: 180, chroma: [0, 0.2] } }, inset, ink: dark },
    tokens: {
      panel: { color: "shell", on: "canvas", as: "surface", separation: policy },
      well: { color: "inset", on: "panel", as: "surface", separation: policy },
      label: { color: "ink", on: "well", as: "text" },
    },
  });
  try {
    const f = system.resolve({ surfaces: { canvas } });
    assert.equal(f.ok, true);
    const actual = [[f.values.panel.rgb, rgb(canvas)], [f.values.well.rgb, f.values.panel.rgb]];
    const original = [[rgb(card), rgb(paper)], [rgb(inset), rgb(card)]];
    for (const [i, pair] of actual.entries()) {
      const authored = oklabDistance(...original[i]);
      assert.ok(oklabDistance(...pair) >= authored * policy.reference[0]);
      assert.ok(oklabDistance(...pair) <= authored * policy.reference[1]);
    }
    assert.ok(f.values.well.rgb.every(channel => channel === f.values.well.rgb[0]));
  } finally { system.dispose(); }
});

test("editing a current paint cannot redefine the authored distance band", async () => {
  const system = await createColors({
    surfaces: { canvas: paper }, palette: { panel: { color: card, fixed: true, input: true } },
    tokens: { panel: { color: "panel", on: "canvas", as: "surface", separation: policy } },
  });
  try {
    const authored = system.resolve();
    assert.equal(authored.ok, true);
    for (const panel of [paper, dark]) {
      const attempt = system.resolve({ palette: { panel } });
      assert.equal(attempt.frame.state, "conflict");
      assert.equal("css" in attempt, false);
      assert.ok(attempt.frame.diagnostics.some(x => x.requirement === "separation"));
    }
    assert.deepEqual(system.resolve().css, authored.css);
  } finally { system.dispose(); }
});

test("point reference separation does not accept one valid case in place of a whole field", async () => {
  const c = colors({ reference: { canvas: paper } }), canvas = c.surface("canvas");
  const panel = c.fixed("surface", card).on(canvas, { separation: policy });
  const label = c.fixed("ink", dark).on(panel, { contrast });
  const program = await c.compile({ panel, label });
  try {
    assert.equal(program.resolve({ canvas: paper }).state, "ready");
    const conflict = program.resolve({ canvas: { kind: "affine-srgb8", from: paper, to: gray(16) } });
    assert.equal(conflict.state, "conflict");
    assert.equal("values" in conflict, false);
    assert.ok(conflict.diagnostics.some(x => x.requirement === "separation" && x.fieldWitness?.input === "canvas"));
  } finally { program.dispose(); }
});

test("reference range is profile data, not an unvalidated client-side conversion", () => {
  const makeWire = (...factors) => new ProgramWireBuilderV3()
    .surfaceInputPort(1).inputSurface(2, 1).source(3, gray(200)).fixedTarget(4, 3).solidPaint(5, 4)
    .pointOccurrence(6, 5, 2).referenceBackdropSeparationHard(7, 6, ...factors).output(8, 5);
  assert.throws(() => compileProgramWire(makeWire(0, 1.5).compose([]).finish(), 1));
  const reference = [[1, gray(255)]];
  const open = (minimum, maximum) => compileProgramWire(makeWire(minimum, maximum).composeReference([], reference).finish(), 1);
  const measure = runtime => {
    const snap = runtime.updateObserved(1n, Uint32Array.of(1), Uint8Array.from(gray(255)), 1);
    try {
      const report = snap.assessmentReport();
      return { identity: report.contentIdentity, ...report.cells[0].assessment };
    } finally { snap.free(); }
  };
  const a = open(-0, 1.5), same = open(0, 1.5), different = open(0, 2);
  try {
    const witness = measure(a), unchanged = measure(same), wider = measure(different);
    assert.equal(witness.kind, "visible-separation");
    assert.deepEqual(witness.visible, gray(200));
    assert.deepEqual(witness.backdrop, gray(255));
    assert.equal(witness.maximum, witness.distance * 1.5);
    assert.deepEqual(unchanged.identity, witness.identity);
    assert.notDeepEqual(wider.identity, witness.identity);
    assert.equal(wider.maximum, witness.distance * 2);
  } finally { different.free(); same.free(); a.free(); }
});

test("reference corridor requires a reference and a distinguishable authored sample for a positive floor", async () => {
  const plain = colors();
  assert.throws(() => plain.role("ink", card).on(plain.surface("canvas"), { separation: policy }),
    { code: "color_invalid_definition" });
  const c = colors({ reference: { canvas: paper } }), canvas = c.surface("canvas");
  const ink = c.fixed("ink", dark), coincident = ink.on(canvas, { opacity: 0, separation: policy });
  await assert.rejects(c.compile({ coincident }), { code: "program_compile" });
  const noFloor = ink.on(canvas, { opacity: 0, separation: { reference: [-0, 3] } });
  const program = await c.compile({ noFloor });
  try { assert.equal(program.resolve({ canvas: dark }).state, "ready"); }
  finally { program.dispose(); }

  const b = new ProgramWireBuilderV3(), before = b.finish();
  for (const factors of [[1.01, 2], [0.5, 0.99], [0, Infinity], [NaN, 1], [-1, 2]]) {
    assert.throws(() => b.referenceBackdropSeparationHard(1, 2, ...factors));
    assert.deepEqual(b.finish(), before);
  }
});
