import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import init, { colors, compileProgramWire, compileColorProgram, isProgramError } from "../index.js";
import { ProgramWireBuilderV1 } from "../program-wire/abi-v1.js";
import { ProgramWireBuilderV2 } from "../program-wire/abi-v2.js";

const fixture = JSON.parse(readFileSync(new URL("../../../conformance/program-runtime-v1.json", import.meta.url), "utf8"));
assert.equal(fixture.schemaVersion, 1);
await init({ module_or_path: readFileSync(new URL("../pkg/labcolors_bg.wasm", import.meta.url)) });
const bytes = (key) => new Uint8Array(Buffer.from(fixture[key], "hex"));
const graph = (builder) => builder.surfaceInputPort(31).solidPaint(41, 21).inputSurface(51, 31)
  .sourceOverOccurrence(61, 41, 51, 64, .2, 1).presentationRoot(71, 61).presentationTarget(71, 61)
  .wcag22VisibleUnary(true, 81, 61, 1).output(91, 41);

test("a host can render the authored declaration using only its bytes and dispatch names", async () => {
  const c = colors({ reference: { sheet: "#fff8ea", panel: "#ffffff" } });
  const sheet = c.surface("sheet");
  const ink = c.role("ink", "#444444", { domain: "neutral" });
  const strong = ink.on(sheet, { contrast: "wcag22-text" });
  const panelInk = ink.on(c.surface("panel"), { contrast: "wcag22-text" });
  const exports = { panelInk, caption: strong, sheetInk: strong };
  const artifact = c.encode(exports);
  const detached = c.encode(exports);
  detached.bytes.fill(0);
  assert.deepEqual(artifact.inputs.map(({ name }) => name), ["sheet", "panel"]);
  assert.equal(new Set(artifact.inputs.map(({ port }) => port)).size, 2);
  assert.equal(artifact.outputs[1].slot, artifact.outputs[2].slot);
  const runtime = compileProgramWire(artifact.bytes, 1);
  const program = await c.compile(exports);
  try {
    const contexts = [
      { panel: [24, 24, 24], sheet: [255, 248, 234] },
      { panel: [255, 255, 255], sheet: [16, 16, 16] },
    ];
    for (const [index, context] of contexts.entries()) {
      const frame = program.resolve(context);
      assert.equal(frame.state, "ready");
      const input = new Uint8Array(artifact.inputs.flatMap(({ name }) => context[name]));
      const snapshot = runtime.updateObserved(BigInt(index + 1), Uint32Array.of(1), input, artifact.inputs.length);
      try {
        assert.equal(snapshot.state, "ready");
        const slots = new Map(Array.from({ length: snapshot.outputCount() }, (_, i) => [snapshot.outputSlot(i), i]));
        for (const { name, slot } of artifact.outputs) {
          assert.ok(slots.has(slot));
          assert.deepEqual([...snapshot.outputRgb(slots.get(slot))], frame.values[name].rgb);
          assert.equal(snapshot.outputOpacity(slots.get(slot)), frame.values[name].opacity);
        }
      } finally { snapshot.free(); }
    }
  } finally { program.dispose(); runtime.free(); }
});

test("one wire compiler keeps editable sources and composition across published formats", () => {
  assert.equal(compileColorProgram, compileProgramWire);
  const sample = runtime => {
    const frame = runtime.updateObserved(1n, Uint32Array.of(1), Uint8Array.of(255, 255, 255), 1);
    try {
      assert.equal(frame.state, "ready");
      return [...frame.outputRgb(0)];
    } finally { frame.free(); }
  };
  for (const [format, expected] of [["fixed", [20, 20, 20]], ["adaptive", [0, 0, 0]]]) {
    const runtime = compileProgramWire(bytes(format), 1);
    try {
      const trial = runtime.compositionTrial(new Uint32Array());
      try { assert.deepEqual(sample(trial), expected); } finally { trial.free(); }
      const edit = () => runtime.withAnchors(Uint32Array.of(21), Uint8Array.of(24, 35, 46));
      if (format === "fixed") {
        const changed = edit();
        try { assert.deepEqual(sample(changed), [24, 35, 46]); } finally { changed.free(); }
      } else {
        assert.throws(edit, error => isProgramError(error) && error.code === "program_update");
      }
      assert.deepEqual(sample(runtime), expected);
    } finally { runtime.free(); }
  }
});

test("a computed target can change its authored anchor within its declared domain", () => {
  const bytes = readFileSync(new URL("../../../crates/labcolors-core/tests/fixtures/computed-coupled.lcpw", import.meta.url));
  const base = compileProgramWire(bytes, 1);
  const changed = base.withAnchors(Uint32Array.of(10), Uint8Array.of(151, 151, 151));
  try {
    assert.equal(changed.withAnchors(Uint32Array.of(10), Uint8Array.of(151, 151, 151)), undefined);
    assert.equal(base.withAnchors(Uint32Array.of(10), Uint8Array.of(150, 150, 150)), undefined);
    const ready = changed.updateObserved(1n, Uint32Array.of(9), Uint8Array.of(255, 255, 255), 1);
    try {
      assert.equal(ready.state, "ready");
      assert.deepEqual([...ready.outputRgb(0)], [151, 151, 151]);
    } finally { ready.free(); }
  } finally { changed.free(); base.free(); }
});

test("two fixed targets from one source share its edit and reject contradictory changes atomically", () => {
  const wire = new ProgramWireBuilderV1().source(1, [20, 20, 20]).fixedTarget(2, 1).fixedTarget(3, 1)
    .solidPaint(4, 2).solidPaint(5, 3).surfaceInputPort(6).inputSurface(7, 6)
    .sourceOverOccurrence(8, 4, 7, 64, .2, 1).sourceOverOccurrence(11, 5, 7, 64, .2, 1)
    .wcag22VisibleUnary(true, 20, 8, 1).wcag22VisibleUnary(true, 21, 11, 1)
    .output(9, 4).output(10, 5).finish();
  const base = compileProgramWire(wire, 1);
  try {
    assert.throws(() => base.withAnchors(Uint32Array.of(2, 3), Uint8Array.of(1, 2, 3, 4, 5, 6)),
      error => isProgramError(error) && error.code === "program_update");
    const changed = base.withAnchors(Uint32Array.of(3), Uint8Array.of(24, 35, 46));
    try {
      for (const [runtime, expected] of [[base, [20, 20, 20]], [changed, [24, 35, 46]]]) {
        const frame = runtime.updateObserved(1n, Uint32Array.of(1), Uint8Array.of(255, 255, 255), 1);
        try {
          assert.equal(frame.state, "ready");
          assert.deepEqual([...frame.outputRgb(0)], expected);
          assert.deepEqual([...frame.outputRgb(1)], expected);
        } finally { frame.free(); }
      }
    } finally { changed.free(); }
  } finally { base.free(); }
});

test("native and Web execute the same versioned runtime history", () => {
  const runtime = compileProgramWire(bytes("adaptive"), 1), held = [];
  try {
    for (const step of fixture.history) {
      const snapshot = step.unknownReason === undefined
        ? runtime.updateObserved(BigInt(step.revision), new Uint32Array(step.backgrounds.map((_, i) => i + 1)), new Uint8Array(step.backgrounds.flat()), 1)
        : runtime.updateUnknown(BigInt(step.revision), step.unknownReason);
      held.push(snapshot); assert.equal(snapshot.state, step.state);
      if (step.rgb) {
        assert.equal(snapshot.outputCount(), 1); assert.equal(snapshot.outputSlot(0), 91);
        assert.deepEqual([...snapshot.outputRgb(0)], step.rgb); assert.equal(snapshot.outputOpacity(0), 1);
      }
    }
    assert.deepEqual([...held[0].outputRgb(0)], [0, 0, 0]);
  } finally { for (const snapshot of held.reverse()) snapshot.free(); runtime.free(); }
});

test("native authoring fixtures match both real Web builders byte for byte", () => {
  assert.deepEqual(graph(new ProgramWireBuilderV1().source(11, [20, 20, 20]).fixedTarget(21, 11)).finish(), bytes("fixed"));
  const adaptive = new ProgramWireBuilderV2().finiteTarget(21, [
    { id: 201, rgb: [0, 0, 0], opacity: 1 }, { id: 202, rgb: [255, 255, 255], opacity: 1 },
  ]).selectionRelease(1n, [
    [{ id: 1, choices: [{ target: 21, candidate: 201 }] }], [{ id: 2, choices: [{ target: 21, candidate: 202 }] }],
  ]);
  assert.deepEqual(graph(adaptive).finish(), bytes("adaptive"));
  const all = new ProgramWireBuilderV1().source(11, [1, 2, 3]).fixedTarget(21, 11)
    .finiteTarget(22, [{ id: 201, rgb: [0, 0, 0], opacity: .5 }, { id: 202, rgb: [255, 255, 255], opacity: 1 }])
    .family(90, Array(32).fill(0)).surfaceInputPort(31).opacityInput(32, .5)
    .solidPaint(41, 21).opacityPaint(42, 41, 32).inputSurface(51, 31).occurrenceSurface(52, 61)
    .sourceOverOccurrence(61, 42, 51, 64, .2, 2).presentationRoot(71, 61).presentationTarget(71, 61)
    .exactVisibleUnary(true, 81, 61, [1, 2, 3]).wcag22VisibleUnary(false, 82, 61, 3)
    .declaredSrgb8CleanSet(true, 83, 71, 61).nominalSrgb8Visible(true, 85, 61).nominalSrgb8Visible(false, 86, 61)
    .exactIntrinsicRelationHard(84, 11, [11]).output(91, 42);
  assert.deepEqual(all.finish(), bytes("encodingOnly"));
});
