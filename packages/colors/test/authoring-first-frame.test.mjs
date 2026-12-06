import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import init, { colors, compileProgramWire, evaluateWcag22 } from "../index.js";
import { oklab, oklabDistance } from "./helpers/oklab.mjs";

await init({ module_or_path: readFileSync(new URL("../pkg/labcolors_bg.wasm", import.meta.url)) });

const firstFrame = { priority: "first-frame" };
const layerStep = 0.078;
const layerTone = {curve: [[0,layerStep], [0.65,0.65 + layerStep],
  ["#f4f4f4","#ffffff"], ["#ffffff","#f4f4f4"]]};

test("a first-frame surface can move locally to support its dependent pigment", async () => {
  const gray = byte => [byte, byte, byte];
  const hex = rgb => "#" + Buffer.from(rgb).toString("hex");
  const readable = (ink, backdrop) => assert.equal(
    evaluateWcag22(hex(ink), hex(backdrop), "sc-1.4.3-text-default").decision, "pass");
  for (const [anchor, ground, step, levels, usage] of [
    ["#0f62fe", 71, layerStep, 3, "single"],
    ["#0f62fe", 71, layerStep, 3, "repeated"],
    ["#8050cb", 81, 0.11, 2, "repeated"],
    ["#0f62fe", 71, layerStep, 3, "separated"],
  ]) {
    const repeated = usage === "repeated";
    const reference = {paper: gray(255), neighbor: gray(255)};
    const c = colors({reference});
    const layer = c.role("paper paint", "#f4f4f4");
    const caption = c.role("annotation", "#525252");
    const accent = c.role("ink", anchor, {prefer: "hue-and-chroma"});
    const tone = {curve: [[0, step], [0.65, 0.65 + step], ["#f4f4f4", "#ffffff"], ["#ffffff", "#f4f4f4"]]};
    const hard = {contrast: "wcag22-text"};
    const neighbor = c.surface("neighbor");
    const outputs = {untouched: caption.on(neighbor, hard)};
    if (repeated) {
      outputs.side = layer.on(neighbor, {tone});
      outputs.originalInk = accent.on(outputs.side, hard);
    }
    let parent = c.surface("paper");
    for (let i = 0; i < levels; i++) {
      parent = outputs["layer" + i] = layer.on(parent, {tone});
      outputs["caption" + i] = caption.on(parent, hard);
      if (i === levels - 2) outputs.mark = repeated
        ? c.reapply(outputs.originalInk, parent, hard) : accent.on(parent, hard);
    }
    if (usage === "separated") {
      outputs.symbol = c.fixed("symbol", "#000000").on(parent);
      c.separate(outputs.mark, outputs.symbol, [0.3, 2]);
    }
    const program = await c.compile(outputs);
    try {
      const original = program.resolve(reference, firstFrame);
      const frame = program.resolve({...reference, paper: gray(ground)}, firstFrame);
      assert.equal(frame.state,"ready");
      const v = frame.values;
      assert.deepEqual(v.untouched, original.values.untouched);
      let backdrop = gray(ground);
      for (let i = 0; i < levels; i++) {
        const paint = v["layer" + i].rgb;
        assert.deepEqual(paint, gray(paint[0]));
        const requested = oklab(backdrop)[0] + step;
        if (i === levels - 2) {
          // Gray 117 supports a dark ink; on gray 106 a light ink can also
          // remain distinct from black. These witnesses bound this fixture.
          const witness = gray(usage === "separated" ? 106 : 117);
          assert.ok(Math.abs(oklab(paint)[0] - requested) <= Math.abs(oklab(witness)[0] - requested));
          readable(v.mark.rgb, paint);
        } else {
          assert.ok(oklab(gray(paint[0] - 1))[0] <= requested && requested <= oklab(gray(paint[0] + 1))[0]);
        }
        readable(v["caption" + i].rgb, paint);
        backdrop = paint;
      }
      if (repeated) {
        assert.deepEqual(v.side, original.values.side);
        assert.deepEqual(v.originalInk.rgb, v.mark.rgb);
        readable(v.originalInk.rgb, v.side.rgb);
      }
      if (usage === "separated") assert.ok(oklabDistance(v.mark.rgb, v.symbol.rgb) >= 0.3);
    } finally { program.dispose(); }
  }
});

test("the first frame follows the visible parent at every layer and keeps its text readable", async () => {
  const white = [255, 255, 255], paper = [244, 244, 244];
  const c = colors({reference: {canvas: white, other: white}});
  const canvas = c.surface("canvas"), layer = c.role("layer", paper), ink = c.role("ink", "#525252");
  // In the dark range each successive layer gains the same Oklab lightness.
  // The light branch alternates the original paper and white.
  const outputs = {pageText: ink.on(canvas, {contrast: "wcag22-text"}),
    unchanged: ink.on(c.surface("other"), {contrast: "wcag22-text"})};
  let parent = canvas;
  for (let i = 0; i < 3; i++) {
    parent = outputs["layer" + i] = layer.on(parent, {tone: layerTone});
    outputs["text" + i] = ink.on(parent, {contrast: "wcag22-text"});
  }
  const program = await c.compile(outputs);
  const hex = rgb => "#" + Buffer.from(rgb).toString("hex");
  const readable = (paint, ground) =>
    assert.equal(evaluateWcag22(hex(paint.rgb), hex(ground), "sc-1.4.3-text-default").decision, "pass");
  try {
    const original = program.resolve({canvas: white, other: white});
    assert.equal(original.state, "ready");
    for (const ground of [[22,22,22], [53,59,74], [96,96,93]]) {
      const frame = program.resolve({canvas: ground, other: white}, firstFrame);
      assert.equal(frame.state, "ready");
      assert.deepEqual(frame.values.unchanged, original.values.unchanged);
      readable(frame.values.pageText, ground);
      let backdrop = ground;
      for (let i = 0; i < 3; i++) {
        const requested = oklab(backdrop)[0] + layerStep;
        const paint = frame.values["layer" + i].rgb, byte = paint[0];
        assert.deepEqual(paint, [byte, byte, byte]);
        // The chosen gray brackets the desired lightness within one source code.
        assert.ok(oklab(Array(3).fill(byte - 1))[0] <= requested);
        assert.ok(requested <= oklab(Array(3).fill(byte + 1))[0]);
        readable(frame.values["text" + i], paint);
        backdrop = paint;
      }
    }
  } finally { program.dispose(); }
});

test("source repair uses the actual material and every visible repeat before accepting the early frame", async () => {
  const c = colors({reference: {page: "#ffffff"}});
  const page = c.surface("page"), role = c.role("layer", "#f4f4f4", {domain: "neutral"});
  const translucent = role.on(page, {tone: layerTone, opacity: 0.34});
  const caption = c.role("caption", "#6d6d6d", {domain: "neutral"}).on(translucent, {contrast: "wcag22-text"});
  const paper = role.on(page, {tone: layerTone});
  const wash = c.role("brand", "#0043ce").on(paper, {opacity: 0});
  const link = c.reapply(wash, paper, {opacity: 1, contrast: "wcag22-text"});
  const program = await c.compile({translucent, caption, paper, wash, link});
  const hex = rgb => "#" + Buffer.from(rgb).toString("hex");
  try {
    const ground = [64,3,43];
    const early = program.resolve({page: ground}, firstFrame);
    assert.equal(early.state, "ready");
    const {translucent, caption, paper, wash, link} = early.values;
    assert.equal(translucent.opacity, 0.34);
    const visible = translucent.rgb.map((byte,i) => Math.round(ground[i] + (byte-ground[i]) * translucent.opacity));
    assert.deepEqual(translucent.rgb, Array(3).fill(translucent.rgb[0]));
    assert.ok(oklab(visible)[0] < 0.5);
    assert.equal(evaluateWcag22(hex(caption.rgb), hex(visible), "sc-1.4.3-text-default").decision, "pass");
    assert.ok(oklab(paper.rgb)[0] < 0.5);
    assert.deepEqual(wash.rgb, link.rgb);
    assert.equal(wash.opacity, 0);
    assert.equal(link.opacity, 1);
    assert.ok(link.rgb[2] > link.rgb[0]);
    assert.equal(evaluateWcag22(hex(link.rgb), hex(paper.rgb), "sc-1.4.3-text-default").decision, "pass");
  } finally { program.dispose(); }
});

test("a connected set of visible pairs gets a verified starting frame before refinement", async () => {
  const hex = ["6929c4", "1192e8", "005d5d", "9f1853", "fa4d56", "570408", "198038",
    "002d9c", "ee538b", "b28600", "009d9a", "012749", "8a3800", "a56eff"];
  const anchors = hex.map(s => Array.from(Buffer.from(s, "hex")));
  const white = [255, 255, 255], dark = [22, 22, 22];
  const floor = Math.min(...anchors.map(rgb => oklabDistance(rgb, white))) - 1e-7;
  const c = colors({ reference: { plot: white } }), plot = c.surface("plot");
  const uses = anchors.map((rgb, i) => c.role(`ink${i}`, rgb).on(plot, { separation: [floor, 2] }));
  for (let i = 1; i < uses.length; i++) c.separate(uses[i - 1], uses[i]);
  const program = await c.compile(Object.fromEntries(uses.map((use, i) => [`ink${i}`, use])));
  function check(frame) {
    assert.equal(frame.state, "ready");
    const values = uses.map((_, i) => frame.values[`ink${i}`].rgb);
    for (const rgb of values) assert.ok(oklabDistance(rgb, dark) >= floor - 1e-7);
    for (let i = 1; i < values.length; i++) {
      assert.ok(oklabDistance(values[i - 1], values[i]) >= oklabDistance(anchors[i - 1], anchors[i]) - 1e-7);
    }
    const cases = frame.reference.flatMap(use => use.cases);
    assert.ok(cases.every(c => c.polarity === "lighter"));
    return Math.max(...cases.map(c => c.virtualDistanceSquared));
  }
  try {
    const early = program.resolve({ plot: dark }, firstFrame);
    const firstLoss = check(early);
    assert.equal(early.optimality, "unfinished");
    const refined = program.resolve({ plot: dark });
    assert.ok(check(refined) <= firstLoss);
    assert.deepEqual(program.resolve({ plot: dark }, firstFrame).values, refined.values);
    const restored = program.resolve({ plot: white }, firstFrame);
    assert.equal(restored.optimality, "exact");
    assert.deepEqual(uses.map((_, i) => restored.values[`ink${i}`].rgb), anchors);
  } finally { program.dispose(); }
});

test("a missing separation start leaves the full physical domain available", async () => {
  const grays = [32, 33, 34, 35, 36], rgb = n => [n, n, n];
  const lightness = n => oklab(rgb(n))[0];
  for (const minimum of [0.007, 0.1]) {
    const c = colors({ reference: { paper: "#ffffff" } }), paper = c.surface("paper");
    const options = { domain: "neutral", identity: { lightness: [lightness(32) - 1e-6, lightness(36) + 1e-6] } };
    const left = c.role("left", rgb(34), options).on(paper), right = c.role("right", rgb(34), options).on(paper);
    c.separate(left, right, [minimum, 0.2]);
    const program = await c.compile({ left, right });
    try {
      const early = program.resolve({ paper: "#ffffff" }, firstFrame);
      if (early.state !== "ready") assert.equal(early.reason, "search-limit");
      const result = program.resolve({ paper: "#ffffff" });
      const pairs = grays.flatMap(a => grays.filter(b => oklabDistance(rgb(a), rgb(b)) >= minimum).map(b => [a, b]));
      if (pairs.length === 0) {
        assert.equal(result.state, "conflict");
      } else {
        // Source and reference are identical here. The two peers minimize their worst displacement first.
        const worst = pair => Math.max(...pair.map(n => oklabDistance(rgb(n), rgb(34))));
        assert.equal(result.state, "ready");
        const selected = [result.values.left.rgb[0], result.values.right.rgb[0]];
        assert.ok(pairs.some(([a, b]) => a === selected[0] && b === selected[1]));
        assert.equal(worst(selected), Math.min(...pairs.map(worst)));
      }
    } finally { program.dispose(); }
  }
});

test("a separation start respects emission uncertainty for two translucent marks", async () => {
  const c = colors({ reference: { paper: "#ffffff" } }), paper = c.surface("paper");
  const blue = c.role("blue", "#002d9c").on(paper, { opacity: 0.5 });
  const rose = c.role("rose", "#ee538b").on(paper, { opacity: 0.5 });
  c.separate(blue, rose, [0, 0.28]);
  const p = await c.compile({ blue, rose });
  try {
    assert.equal(p.resolve({ paper: "#ffffff" }).optimality, "exact");
    const early = p.resolve({ paper: "#202020" }, firstFrame);
    assert.equal(early.state, "ready");
    assert.equal(early.optimality, "unfinished");
    const corners = mark => {
      assert.equal(mark.opacity, 0.5);
      const visible = mark.rgb.map(v => Math.round((v + 32) / 2));
      return Array.from({ length: 8 }, (_, bits) =>
        visible.map((v, channel) => Math.min(255, Math.max(0, v + (bits & (1 << channel) ? 3 : -3)))));
    };
    for (const a of corners(early.values.blue)) for (const b of corners(early.values.rose)) {
      assert.ok(oklabDistance(a, b) <= 0.28);
    }
  } finally { p.dispose(); }
});

test("a fixed reference peer on its own surface still participates in a separation start", async () => {
  const c = colors({ reference: { paper: "#ffffff", rail: "#ffffff" } });
  const ink = c.role("ink", "#36367f").on(c.surface("paper"), { separation: [0.35, 2], contrast: "wcag22-text" });
  const fixed = c.fixed("mark", "#b469a1").on(c.surface("rail"));
  c.separate(ink, fixed, [0.1, 2]);
  const p = await c.compile({ ink, fixed });
  try {
    assert.equal(p.resolve({ paper: "#ffffff", rail: "#ffffff" }).optimality, "exact");
    const early = p.resolve({ paper: "#202020", rail: "#ffffff" }, firstFrame);
    assert.equal(early.state, "ready");
    assert.equal(early.optimality, "unfinished");
    assert.deepEqual(early.values.fixed.rgb, [180, 105, 161]);
    assert.ok(oklabDistance(early.values.ink.rgb, [32, 32, 32]) >= 0.35);
    assert.ok(oklabDistance(early.values.ink.rgb, early.values.fixed.rgb) >= 0.1);
    const hex = "#" + Buffer.from(early.values.ink.rgb).toString("hex");
    assert.equal(evaluateWcag22(hex, "#202020", "sc-1.4.3-text-default").decision, "pass");
  } finally { p.dispose(); }
});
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
