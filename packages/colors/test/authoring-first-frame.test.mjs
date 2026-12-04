import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import init, { colors, compileProgramWire, evaluateWcag22 } from "../index.js";
import { oklab, oklabDistance } from "./helpers/oklab.mjs";

await init({ module_or_path: readFileSync(new URL("../pkg/labcolors_bg.wasm", import.meta.url)) });

const firstFrame = { priority: "first-frame" };
const anchors = [[128, 0, 38], [252, 78, 42], [254, 178, 76]];
const names = ["high", "middle", "low"];
const context = { map: "#707070" };

function mapRoles(sharedMaterial = false) {
  const c = colors({ reference: { map: "#ffffff" } }), map = c.surface("map");
  const material = sharedMaterial ? c.opacity({preferred: 0.7, alternatives: [0.76, 0.93]}) : 0.7;
  const uses = anchors.map((anchor, i) => c.role(names[i], anchor, i === 2
    ? { identity: { maxHueDeviation: 18, chroma: [0.1, 0.12], lightness: [0.84, 0.94] } } : undefined)
    .on(map, { opacity: material, tone: "reference" }));
  c.orderByLightness(uses);
  const outputs = Object.fromEntries(uses.map((use, i) => [names[i], use]));
  if (sharedMaterial) outputs.repeat = c.reapply(uses[0], c.fixed("veil", "#232323").on(map, {opacity: 0.2}));
  return { c, outputs };
}

function checkedDistances(frame) {
  assert.equal(frame.state, "ready");
  let previous = -Infinity;
  return names.map((name, index) => {
    const { rgb, opacity } = frame.values[name];
    assert.equal(opacity, 0.7);
    const sample = frame.reference.find(report => report.outputs.includes(name)).cases[0];
    const visible = rgb.map(channel => Math.round(channel * opacity + 112 * (1 - opacity)));
    assert.deepEqual(visible, sample.actualVisible);
    const [lightness] = oklab(visible);
    assert.ok(lightness > previous);
    previous = lightness;
    if (index === 2) {
      const [l, a, b] = oklab(rgb), [, a0, b0] = oklab(anchors[index]);
      assert.ok(l >= 0.84 && l <= 0.94);
      assert.ok(Math.hypot(a, b) >= 0.1 && Math.hypot(a, b) <= 0.12);
      assert.ok(Math.atan2(Math.abs(a0 * b - b0 * a), a0 * a + b0 * b) <= 18 * Math.PI / 180);
    }
    return oklabDistance(visible, sample.referenceVisible);
  });
}

test("quality refines a complete first frame on the same observation and preserves it for later requests", async () => {
  const { c, outputs } = mapRoles(), bytes = c.encode(outputs).bytes;
  const program = await c.compile(outputs), independent = await c.compile(outputs);
  try {
    program.resolve({ map: "#ffffff" });
    program.resolve({ map: "#727272" });
    const early = program.resolve(context, firstFrame);
    const initial = checkedDistances(early);
    assert.equal(early.optimality, "unfinished");
    const refined = program.resolve(context);
    const distances = checkedDistances(refined);
    distances.forEach((distance, i) => assert.ok(distance < initial[i]));
    assert.deepEqual(refined.values, independent.resolve(context).values);
    assert.deepEqual(program.resolve(context, firstFrame).values, refined.values);
    assert.deepEqual(program.resolve(context, { priority: "quality" }).values, refined.values);
    assert.deepEqual(checkedDistances(early), initial);
    assert.deepEqual(c.encode(outputs).bytes, bytes);
  } finally { program.dispose(); independent.dispose(); }
});

test("a first frame and its refinement each return one shared physical RGBA", async () => {
  const { c, outputs } = mapRoles(true);
  const program = await c.compile(outputs);
  try {
    program.resolve({map: "#ffffff"});
    program.resolve({map: "#727272"});
    const early = program.resolve(context, firstFrame);
    const refined = program.resolve(context);
    assert.equal(early.optimality, "unfinished");
    const initial = checkedDistances(early), next = checkedDistances(refined);
    for (const frame of [early, refined]) assert.deepEqual(frame.values.high, frame.values.repeat);
    assert.notDeepEqual(early.values.high.rgb, refined.values.high.rgb);
    next.forEach((distance, i) => assert.ok(distance < initial[i]));
  } finally { program.dispose(); }
});

test("a changed surface with no admissible initial proposal yields no outputs, and a quality update can recover", async () => {
  const c = colors(), map = c.surface("map");
  const ink = c.role("ink", "#666666").on(map, { contrast: "wcag22-text" });
  const program = await c.compile({ ink });
  try {
    assert.equal(program.resolve({}, firstFrame).state, "unknown");
    const accepted = program.resolve({ map: "#ffffff" }, firstFrame);
    assert.equal(accepted.state, "ready");
    const unavailable = program.resolve({ map: "#666666" }, firstFrame);
    assert.equal(unavailable.state, "unresolved");
    assert.equal(unavailable.reason, "search-limit");
    assert.equal("values" in unavailable, false);
    const stopped = unavailable.diagnostics.find(d => d.kind === "search-limit");
    assert.equal(stopped.stoppedAfter, "initial-proposals");
    assert.ok(stopped.visited > 0n && stopped.visited < stopped.budget);
    const refined = program.resolve({ map: "#666666" });
    assert.equal(refined.state, "ready");
    const hex = "#" + refined.values.ink.rgb.map(byte => byte.toString(16).padStart(2, "0")).join("");
    assert.equal(evaluateWcag22(hex, "#666666", "sc-1.4.3-text-default").decision, "pass");
    assert.deepEqual(accepted.values.ink.rgb, [102, 102, 102]);
    const stale = program.resolve({}, firstFrame);
    assert.equal(stale.state, "stale");
    assert.equal("values" in stale, false);
    assert.throws(() => program.resolve(context, { priority: "quick" }), { code: "color_invalid_definition" });
    const field = { map: { kind: "affine-srgb8", from: "#ffffff", to: "#eeeeee" } };
    assert.equal(program.resolve(field, firstFrame).state, "modeled");
    assert.equal(program.resolve(field, { priority: "quality" }).state, "modeled");
  } finally { program.dispose(); }
  const fixed = await c.compile({ ink: c.fixed("fixed ink", "#666666").on(map, { contrast: "wcag22-text" }) });
  try {
    const failure = fixed.resolve({ map: "#666666" }, firstFrame);
    assert.equal(failure.state, "conflict");
    assert.equal("values" in failure, false);
  } finally { fixed.dispose(); }
});

test("declining a prepared first frame leaves the revision available for a full update", () => {
  const { c, outputs } = mapRoles();
  const runtime = compileProgramWire(c.encode(outputs).bytes, 1);
  const scenarios = new Uint32Array([1]), surface = new Uint8Array([112, 112, 112]);
  let seen;
  try {
    assert.equal(runtime.updateObservedWith(1n, scenarios, surface, 1, snapshot => {
      seen = Array.from(snapshot.outputRgb(0));
      return false;
    }, undefined, "first-frame"), undefined);
    for (const invalid of [null, 1, {}, "quick"]) {
      assert.throws(() => runtime.updateObserved(1n, scenarios, surface, 1, undefined, invalid), { code: "program_update" });
    }
    const quality = runtime.updateObserved(1n, scenarios, surface, 1);
    try {
      assert.equal(quality.state, "ready");
      assert.notDeepEqual(Array.from(quality.outputRgb(0)), seen);
    } finally { quality.free(); }
  } finally { runtime.free(); }
});

test("a retained reference pigment reports the current gradient and its original reference", async () => {
  const c = colors({reference:{paper:"#ffffff"}});
  const ink = c.role("ink","#777777",{prefer:"hue-and-chroma"}).on(c.surface("paper"),{contrast:"wcag22-text"});
  const program = await c.compile({ink});
  const gray = n => [n,n,n];
  const band = n => ({paper:{kind:"affine-srgb8",from:gray(n),to:gray(n+2)}});
  try {
    const original = program.resolve(band(238));
    const early = program.resolve(band(239),firstFrame);
    assert.equal(early.state,"modeled");
    assert.deepEqual(early.values.ink.rgb,original.values.ink.rgb);
    assert.deepEqual(early.reference[0].cases.map(row=>row.actualBackdrop[0]).sort(),[239,240,241]);
    assert.ok(early.reference[0].cases.every(row=>row.referenceVisible[0]===119 && row.referenceBackdrop[0]===255));
    assert.ok(early.reference[0].cases.every(row=>row.actualContrast>=4.5));
    assert.deepEqual(original.reference[0].cases.map(row=>row.actualBackdrop[0]).sort(),[238,239,240]);
  } finally {program.dispose();}
});

test("a field rechecks the accepted middle ranks of two materials as one assignment", async () => {
  const c = colors(), paper = c.surface("paper"), options = {preferred:0, alternatives:[0.25,0.5,0.75,1]};
  const left = c.fixed("left","#000000").on(paper,{opacity:c.opacity(options),separation:[0.31,0.45]});
  const right = c.fixed("right","#101010").on(paper,{opacity:c.opacity(options),separation:[0.31,0.45]});
  c.separate(left,right,[0,0.2]);
  const p = await c.compile({left,right}), oracle = await c.compile({left,right});
  const band = n => ({paper:{kind:"affine-srgb8",from:[n,n,n],to:[n+2,n+2,n+2]}});
  try {
    const old = p.resolve(band(248));
    assert.equal(old.state,"modeled");
    assert.deepEqual([old.values.left.opacity,old.values.right.opacity],[0.5,0.5]);
    const early = p.resolve(band(247),firstFrame);
    assert.equal(early.state,"modeled");
    assert.deepEqual(early.values,old.values);
    assert.equal(early.optimality,"unfinished");
    assert.deepEqual(p.resolve(band(247)).values,oracle.resolve(band(247)).values);
    const impossible = p.resolve(band(0),firstFrame);
    assert.ok(impossible.state === "unresolved" || impossible.state === "conflict");
    assert.equal("values" in impossible,false);
  } finally {p.dispose();oracle.dispose();}
});

test("a feasible proposal from the authored lightness range precedes a retained pigment", async () => {
  const c = colors(), paper = c.surface("paper");
  const ink = c.role("ink","#fafafa",{domain:"neutral",identity:{lightness:[0.35,0.5]}}).on(paper,{contrast:"wcag22-text"});
  const warm = await c.compile({ink}), fresh = await c.compile({ink});
  const band = n => ({paper:{kind:"affine-srgb8",from:[n,n,n],to:[n+2,n+2,n+2]}});
  try {
    assert.deepEqual(warm.resolve(band(165)).values.ink.rgb,[59,59,59]);
    const early = warm.resolve(band(245),firstFrame);
    assert.deepEqual(early.values,fresh.resolve(band(245),firstFrame).values);
    assert.deepEqual(early.values.ink.rgb,[99,99,99]);
  } finally {warm.dispose();fresh.dispose();}
});
