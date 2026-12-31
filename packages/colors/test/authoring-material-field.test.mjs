import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import init, { colors, compileProgramWire, isProgramError } from "../index.js";
import {compileColorProgram} from "../pkg/labcolors.js";

await init({module_or_path: readFileSync(new URL("../pkg/labcolors_bg.wasm", import.meta.url))});
const field = {kind: "unorm8", coordinate: "load", opacities: {outgoing: "complement", incoming: "direct"}};
const matte = "#121212";
const {materialOutline: outline} = JSON.parse(readFileSync(new URL("../../../conformance/program-runtime-v1.json", import.meta.url)));
const inkPolicy = {contrast: "wcag22-text"};
const strokePolicy = {separation: [0.09, 2]};

function card(fixed = false, strokeAnchor = "#8dbbce") {
  const c = colors();
  const surface = c.surface("matte");
  const outgoing = c.opacity("outgoing", 1);
  const incoming = c.opacity("incoming", 0);
  const placeholder = c.fixed("placeholder", "#f1f5f9").on(surface, {opacity: outgoing});
  const photo = c.fixed("photo", "#fff7ed").on(placeholder, {opacity: incoming});
  const ink = c.role("caption", "#686868", {domain: "neutral"}).on(photo, inkPolicy);
  const strokeRole = fixed ? c.fixed("outline", strokeAnchor) : c.role("outline", strokeAnchor,
    {prefer: "hue-and-chroma", identity: {maxHueDeviation: 6, chroma: [0.045, 0.07]}});
  return {c, photo, ink, stroke: strokeRole.on(photo, strokePolicy)};
}
function check(code) { return (e) => e.code === code; }

test("a raster trial rejects a second value for the same port before the next readback", () => {
  const c = colors();
  const mask = c.fixed("mask", "#778899").on(c.surface("bg"),
    {opacity: c.opacity({preferred: 1, alternatives: [0.5]})});
  const runtime = compileColorProgram(c.encode({mask}).bytes, 1);
  const reference = runtime.captureRasterReference(1, 1, Uint8Array.of(255, 255, 255, 255));
  const trial = reference.start(1, 1, Uint8Array.of(0, 0, 0, 255), false);
  try {
    assert.equal(trial.action(), "try-opacity");
    const [selected] = trial.opacityTrial();
    assert.deepEqual([...trial.opacityTrial(Float64Array.of(900, 0.75))], [selected, 1, 900, 0.75]);
    for (const invalid of [[selected, 0.5], [900, 0.5, 900, 0.5], [900], [900, NaN]]) {
      assert.throws(() => trial.opacityTrial(Float64Array.from(invalid)),
        e => isProgramError(e) && e.operation === "opacityTrial" && e.code === "program_update");
    }
    assert.deepEqual([...trial.opacityTrial()], [selected, 1]);
  } finally {
    trial.free();
    reference.free();
    runtime.free();
  }
});

test("one pigment for each of the caption and stroke across all complementary UNORM8 states", async () => {
  const {c, photo, ink, stroke} = card();
  const options = {materialField: field};
  const program = await c.compile({ink, stroke}, options);
  const point = await c.compile({ink, stroke});
  try {
    assert.deepEqual(program.inputs, ["matte"]);
    const frame = program.resolve({matte});
    assert.equal(frame.state, "ready");
    assert.deepEqual(frame.values.ink.rgb, [74, 74, 74]);
    assert.deepEqual(frame.values.stroke.rgb, outline.dark);
    assert.deepEqual(frame.materialField, {...field, stateCount: 256});
    assert.equal(frame.opacities, undefined);
    assert.deepEqual(frame.context, {matte: [18, 18, 18]});
    assert.equal(frame.cleanliness.reason, "no-declared-profile");
    assert.deepEqual(point.resolve({matte, outgoing: 1, incoming: 0}).values.stroke.rgb, [141, 187, 206]);
    assert.deepEqual(point.resolve({matte, outgoing: 0, incoming: 1}).values.stroke.rgb, [141, 187, 206]);
    assert.throws(() => program.resolve({matte, outgoing: 0.5}), check("color_invalid_context"));
    assert.throws(() => program.resolve({matte: {kind: "affine-srgb8", coordinate: "load", from: matte, to: "#ffffff"}}), check("color_unsupported_context"));
    assert.throws(() => program.captureRaster(() => {}), check("color_unsupported_context"));
    assert.throws(() => c.encode({photo}, options), check("color_unsupported_context"));
  } finally {
    point.dispose();
    program.dispose();
  }
});

test("a fixed stroke fails at an actual physical byte and the ordinary point program reproduces it", async () => {
  const {c, stroke} = card(true);
  const options = {materialField: field};
  const encoded = c.encode({stroke}, options);
  const program = await c.compile({stroke}, options);
  const point = await c.compile({stroke});
  try {
    const frame = program.resolve({matte});
    assert.equal(frame.state, "conflict");
    const violation = frame.diagnostics.find(d => d.requirement === "separation");
    assert.equal(violation.use, stroke);
    assert.deepEqual(violation.outputs, ["stroke"]);
    const {byte, coordinate} = violation.materialWitness;
    assert.equal(coordinate, "load");
    assert.ok(encoded.materialConstraintBytes.some(([,k]) => k === byte));
    const failures = [];
    for (let k = 0; k <= 255; k++) {
      if (point.resolve({matte, outgoing: (255-k)/255, incoming: k/255}).state === "conflict") failures.push(k);
    }
    assert.ok(failures.includes(byte));
    // Compare every reported phase to the nearest actual RGB in the raster
    // allowance. An enclosing Oklab box alone can reject a readable outline.
    const ink = oklab([141, 187, 206]);
    const expected = [];
    for (let k = 0; k <= 255; k++) {
      if (nearest(ink, imageAt(k), emissionRadius(k)) < 0.09) expected.push(k);
    }
    assert.deepEqual(failures, expected);
    assert.deepEqual(frame.diagnostics.map(d => d.materialWitness.byte), expected);
  } finally {
    point.dispose();
    program.dispose();
  }
});

test("an anchor update keeps the compact material coordinate and rolls back a rejected pigment", async () => {
  const {c, stroke} = card(true);
  const freshCard = card(true, "#082038");
  const options = {materialField: field};
  const program = await c.compile({stroke}, options);
  const fresh = await freshCard.c.compile({stroke: freshCard.stroke}, options);
  const runtime = compileColorProgram(c.encode({stroke}, {...options, encoding: "compact"}).bytes, 1);
  const point = await c.compile({stroke});
  try {
    assert.throws(() => runtime.withAnchors(Uint32Array.of(16), new Uint8Array()),
      e => isProgramError(e) && e.operation === "withAnchors" && e.code === "program_update");
    const original = program.resolve({matte});
    assert.equal(original.state, "conflict");
    const accepted = program.resolve({matte}, {anchors: {outline: "#082038"}});
    assert.equal(accepted.state, "ready");
    assert.deepEqual(accepted.values.stroke, fresh.resolve({matte}).values.stroke);
    assert.deepEqual(accepted.materialField, {...field, stateCount: 256});
    const rejected = program.resolve({matte}, {anchors: {outline: "#8dbbce"}});
    assert.equal(rejected.state, "conflict");
    const witness = rejected.diagnostics.find(d => d.requirement === "separation").materialWitness;
    assert.equal(witness.coordinate, "load");
    assert.equal(point.resolve({matte, outgoing: (255-witness.byte)/255, incoming: witness.byte/255}).state, "conflict");
    assert.deepEqual(program.resolve({matte}).values.stroke.rgb, [8, 32, 56]);
  } finally {
    program.dispose();
    fresh.dispose();
    point.dispose();
    runtime.free();
  }
});

// Independent encoded source-over on integer numerators and Ottosson's Oklab matrices.
function visibleChannel(source, alpha, background) {
  return Math.floor((2 * (source * alpha + background * (255 - alpha)) + 255) / 510);
}
function imageAt(k) {
  return [255, 247, 237].map((channel, i) =>
    visibleChannel(channel, k, visibleChannel([241, 245, 249][i], 255-k, 18)));
}
function oklab(rgb) {
  const [r, g, b] = rgb.map(byte => byte / 255).map(v => v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
  const l = Math.cbrt(0.4122214708*r + 0.5363325363*g + 0.0514459929*b);
  const m = Math.cbrt(0.2119034982*r + 0.6806995451*g + 0.1073969566*b);
  const s = Math.cbrt(0.0883024619*r + 0.2817188376*g + 0.6299787005*b);
  return [0.2104542553*l + 0.7936177850*m - 0.0040720468*s,
    1.9779984951*l - 2.4285922050*m + 0.4505937099*s,
    0.0259040371*l + 0.7827717662*m - 0.8086757660*s];
}
function distance(left, right) {
  return Math.hypot(...left.map((a,i) => a-right[i]));
}
// Each translucent layer adds up to three codes and attenuates what it inherits.
function emissionRadius(k) {
  if (k === 0 || k === 255) return 0;
  return Math.floor((1 - k/255) * 3 + 3);
}
function nearest(ink, image, radius) {
  let result = Infinity;
  const near = channel => {
    const low = Math.max(0, channel - radius), high = Math.min(255, channel + radius);
    return Array.from({length: high - low + 1}, (_, i) => low + i);
  };
  const [reds, greens, blues] = image.map(near);
  for (const r of reds) for (const g of greens) for (const b of blues) result = Math.min(result, distance(ink, oklab([r, g, b])));
  return result;
}

test("the blue image outline preserves hue and chroma with no caption or WCAG criterion", async () => {
  const {c, stroke} = card();
  const program = await c.compile({stroke}, {materialField: field});
  const point = await c.compile({stroke});
  try {
    const frame = program.resolve({matte});
    assert.deepEqual(Object.keys(frame.values), ["stroke"]);
    const pigment = frame.values.stroke.rgb;
    assert.deepEqual(pigment, outline.dark);
    const original = oklab([141,187,206]), chosen = oklab(pigment);
    // Preserve the anchor's a/b at the selected lightness, up to RGB8 quantization.
    const [, a, b] = original, [L] = chosen;
    const l = (L + 0.3963377774*a + 0.2158037573*b)**3;
    const m = (L - 0.1055613458*a - 0.0638541728*b)**3;
    const s = (L - 0.0894841775*a - 1.291485548*b)**3;
    const linear = [4.0767416621*l - 3.3077115913*m + 0.2309699292*s,
      -1.2684380046*l + 2.6097574011*m - 0.3413193965*s,
      -0.0041960863*l - 0.7034186147*m + 1.707614701*s];
    assert.ok(linear.every(v => v >= 0 && v <= 1));
    assert.deepEqual(linear.map(v => Math.round(255*(v <= 0.0031308 ? 12.92*v : 1.055*v**(1/2.4)-0.055))), pigment);
    const prior = Array.from({length:256}, (_,k) => distance(original,oklab(imageAt(k))));
    for (let k = 0; k <= 255; k++) {
      assert.ok(nearest(chosen, imageAt(k), emissionRadius(k)) >= strokePolicy.separation[0], `emitted ${k}`);
    }
    assert.equal(prior.filter(value => value < 0.09).length, 109);
    assert.ok(prior[0] > 0.09 && prior[255] > 0.09);
    const fixed = colors();
    const lower = fixed.fixed("placeholder","#f1f5f9").on(fixed.surface("matte"), {opacity:fixed.opacity("a",1)});
    const upper = fixed.fixed("photo","#fff7ed").on(lower, {opacity:fixed.opacity("b",0)});
    const check = await fixed.compile({stroke:fixed.fixed("outline",pigment).on(upper,strokePolicy)});
    try {
      for (let k=0; k<=255; k++) assert.equal(check.resolve({matte,a:(255-k)/255,b:k/255}).state,"ready");
    } finally { check.dispose(); }
    assert.deepEqual(point.resolve({matte,outgoing:0,incoming:1}).values.stroke.rgb,[141,187,206]);
  } finally {
    point.dispose();
    program.dispose();
  }
});

test("a new pigment can fail earlier in a fade than the previous one", async () => {
  // Both grays disappear into the ramp, but at different phases. The only
  // usable ink must stay the same when the author reverses the transition.
  for (const phase of ["direct", "complement"]) for (const pair of [false, true]) {
    const c = colors();
    const fade = c.fixed("fade", "#a0a0a0").on(c.surface("matte"), {opacity: c.opacity("phase", 0)});
    const line = c.role("line", "#808080", {domain: {palette: ["#404040", "#808080", "#ffffff"]}})
      .on(fade, pair ? {} : strokePolicy);
    if (pair) c.separate(line, fade, strokePolicy.separation);
    const program = await c.compile({line}, {materialField: {kind: "unorm8", coordinate: "time", opacities: {phase}}});
    try {
      assert.deepEqual(program.resolve({matte: "#000000"}).values.line.rgb, [255, 255, 255]);
    } finally { program.dispose(); }
  }
});

test("a varying adaptive visible target cannot inherit the objective of a single state", () => {
  const c = colors();
  const a = c.opacity("a", 0);
  const b = c.surface("b");
  const layer = c.role("layer", "#3388cc").on(b, {opacity: a});
  const text = c.fixed("ink", "#000000").on(layer, inkPolicy);
  const options = {materialField: {kind: "unorm8", coordinate: "s", opacities: {a:"direct"}}};
  assert.throws(() => c.encode({text},options),check("color_unsupported_context"));
});

test("runtime rows fit a graph whose portable occurrences exceed the V3 section limit", async () => {
  const {c, photo, stroke} = card();
  const entries = {stroke};
  for (let i = 1; i < 17; i++) entries["mark" + i] = c.reapply(stroke, photo, strokePolicy);
  const options = {materialField: field};
  assert.throws(() => c.encode(entries, options), {code: "PROGRAM_WIRE_TOO_MANY_ENTRIES"});
  const document = c.encode(entries, {...options, encoding: "compact"});
  assert.equal(document.outputs.length, 17);
  assert.throws(() => compileColorProgram(c.encode(entries).bytes, 1, Uint32Array.of(13, 1)),
    error => isProgramError(error) && error.code === "program_unsupported_material_field");
  assert.equal(document.materialConstraintBytes, undefined);
  assert.equal(document.opacities, undefined);
  assert.deepEqual(document.bytes.slice(0, 4), Uint8Array.of(76, 67, 77, 70));
  assert.deepEqual(document.bytes.slice(28), c.encode(entries).bytes);
  for (const [offset, value, code] of [[4, 3, "program_material_field_version"],
    [16, 3, "program_material_field_bindings"], [12, 0xffffffff, "program_material_field_port"]]) {
    const bytes = document.bytes.slice();
    new DataView(bytes.buffer).setUint32(offset, value, true);
    assert.throws(() => compileProgramWire(bytes, 1), error =>
      isProgramError(error) && error.operation === "compileProgramWire" && error.code === code);
  }
  const runtime = compileProgramWire(document.bytes, 1);
  try {
    assert.throws(() => runtime.updateDeclaredField(1n, Uint8Array.of(18,52,86), 0,
      Uint8Array.of(0,0,0), Uint8Array.of(255,255,255)), error =>
      isProgramError(error) && error.operation === "updateDeclaredField" && error.code === "program_resource_exhausted");
    const snapshot = runtime.updateObserved(1n, Uint32Array.of(1), Uint8Array.of(18,18,18), 1);
    try {
      assert.equal(snapshot.state, "ready");
      assert.equal(snapshot.outputCount(), 17);
      for (let index = 0; index < 17; index++) assert.deepEqual([...snapshot.outputRgb(index)], outline.dark);
    } finally { snapshot.free(); }
  } finally { runtime.free(); }
  const program = await c.compile(entries, options);
  try {
    assert.deepEqual(program.inputs, ["matte"]);
    const frame = program.resolve({matte});
    assert.equal(frame.state, "ready");
    assert.equal(Object.keys(frame.values).length, 17);
    assert.deepEqual(frame.values.mark16.rgb, outline.dark);
  } finally { program.dispose(); }
});

test("compact bytes carry ordered bindings while the caller supplies the independent scalar by port", () => {
  const c = colors(), s = c.surface("s");
  const pigment = c.fixed("pigment", "#345678");
  const a = pigment.on(s, {opacity: c.opacity("a", 1)});
  const layer = pigment.on(a, {opacity: c.opacity("progress", 0.75)});
  const b = pigment.on(layer, {opacity: c.opacity("b", 0)});
  const outputs = {ink: c.fixed("ink", "#000000").on(b)};
  const materialField = {kind: "unorm8", coordinate: "progress", opacities: {b: "direct", a: "complement"}};
  const ordinary = c.encode(outputs);
  const compact = c.encode(outputs, {materialField, encoding: "compact"});
  assert.deepEqual(compact.inputs, ordinary.inputs);
  const scalarOutputs = ordinary.outputs.map(({name, slot}) => ({name, slot}));
  assert.deepEqual(compact.outputs, scalarOutputs);
  assert.ok(c.encode(outputs, {materialField}).outputs.every(output => !("occurrence" in output)));
  const [first, scalar, last] = ordinary.opacities;
  assert.deepEqual(compact.opacities, [scalar]);
  const view = new DataView(compact.bytes.buffer);
  const columns = Array.from({length: 6}, (_, n) => view.getUint32(4 + 4 * n, true));
  assert.deepEqual(columns, [1, 2, first.port, 2, last.port, 1]);
  assert.deepEqual(compact.bytes.slice(28), ordinary.bytes);
  assert.throws(() => c.encode(outputs, {encoding: "compact"}), {code: "color_invalid_definition"});
});

test("bounded and constant coatings stay physical across compact and expanded documents", async () => {
  const c = colors(), paper = c.surface("paper");
  const film = c.fixed("film", "#ffffff").on(paper, {opacity:c.opacity("height", 1)});
  const text = c.fixed("text", "#bbbbbb").on(film, {contrast:"wcag22-text"});
  const field = mapping => ({materialField:{kind:"unorm8", coordinate:"height", opacities:{height:mapping}}});
  const constant = {from:0.25, to:0.25};
  const input = {paper:"#000000"};
  const point = await c.compile({film});
  const flat = await c.compile({film}, field(constant));
  try {
    assert.deepEqual(flat.resolve(input).values, point.resolve({...input,height:0.25}).values);
    const options = field({from:0.1, to:0});
    const compact = c.encode({text}, {...options, encoding:"compact"});
    const header = new DataView(compact.bytes.buffer, compact.bytes.byteOffset);
    assert.equal(header.getUint32(4, true), 2);
    assert.equal(header.getFloat64(16, true), 0.1);
    assert.equal(header.getFloat64(24, true), 0);
    for (const encoding of ["compact", undefined]) {
      for (const [outputs, spec, expected] of [[{film},field(constant),"ready"],
        [{text},options,"ready"], [{text},field("direct"),"unsatisfied"]]) {
        const runtime = compileProgramWire(c.encode(outputs, {...spec, encoding}).bytes, 1);
        try {
          const snapshot = runtime.updateObserved(1n, Uint32Array.of(1), Uint8Array.of(0,0,0), 1);
          try {
            assert.equal(snapshot.state, expected);
            if (outputs.film) assert.equal(snapshot.outputOpacity(0), 0.25);
          } finally { snapshot.free(); }
        } finally { runtime.free(); }
      }
    }
    assert.deepEqual(c.encode({text},{...field({from:-0,to:1}),encoding:"compact"}).bytes,
      c.encode({text},{...field("direct"),encoding:"compact"}).bytes);
  } finally { flat.dispose(); point.dispose(); }
});

test("an authored reference with a fixed transition opens as a compact material document", async () => {
  const c = colors({reference: {matte: "#101010"}});
  const base = c.fixed("base", "#e0e0e0").on(c.surface("matte"), {opacity: c.opacity("a", 0)});
  const stroke = c.fixed("stroke", "#778899").on(base, {separation: [0, 2]});
  const options = {materialField: {kind: "unorm8", coordinate: "k", opacities: {a: "direct"}}};
  const program = await c.compile({stroke}, options);
  const encoded = c.encode({stroke}, {...options, encoding: "compact"});
  const runtime = compileProgramWire(encoded.bytes, 1);
  try {
    const frame = program.resolve({matte: "#101010"});
    assert.equal(frame.state, "ready");
    assert.deepEqual(frame.values.stroke.rgb, [119, 136, 153]);
    assert.equal(frame.materialField.stateCount, 256);
    const snapshot = runtime.updateObserved(1n, Uint32Array.of(1), Uint8Array.of(16, 16, 16), 1);
    try { assert.deepEqual([...snapshot.outputRgb(0)], frame.values.stroke.rgb); }
    finally { snapshot.free(); }
  } finally { program.dispose(); runtime.free(); }
});

test("opaque paint shields reference tone while its own backdrop requirement sees every byte", async () => {
  const c = colors({reference: {s: "#ffffff"}}), s = c.surface("s");
  const wash = c.fixed("wash", "#222222").on(s, {opacity: c.opacity("drive", 0)});
  const coverRole = c.fixed("cover", "#eeeeee"), cover = coverRole.on(wash);
  const ink = c.role("ink", "#333333", {domain: "neutral"}).on(cover, {tone: "reference", contrast: "wcag22-text"});
  const guarded = c.reapply(cover, wash, {separation: [0.08, 2]});
  const options = {materialField: {kind: "unorm8", coordinate: "phase", opacities: {drive: "direct"}}};
  const outputs = {cover, ink};
  const point = await c.compile(outputs), both = await c.compile(outputs, options);
  const requireGap = await c.compile({ink, guarded}, options), pointGap = await c.compile({ink, guarded});
  const rgb = Uint8Array.of(255, 255, 255), scenario = Uint32Array.of(1);
  const open = encoding => compileProgramWire(c.encode(outputs, {...options, encoding}).bytes, 1);
  const compact = open("compact"), expanded = open(undefined);
  try {
    const expected = both.resolve({s: "#ffffff"});
    assert.equal(expected.state, "ready");
    for (let k = 0; k < 256; k++) {
      assert.deepEqual(point.resolve({s: "#ffffff", drive: k / 255}).values, expected.values);
    }
    for (const runtime of [compact, expanded]) {
      const snap = runtime.updateObserved(1n, scenario, rgb, 1);
      try {
        assert.equal(snap.state, "ready");
        assert.deepEqual([...snap.outputRgb(0)], expected.values.cover.rgb);
        assert.deepEqual([...snap.outputRgb(1)], expected.values.ink.rgb);
      } finally { snap.free(); }
    }
    const refusal = requireGap.resolve({s: "#ffffff"});
    assert.equal(refusal.state, "conflict");
    const byte = refusal.diagnostics.find(d => d.use === guarded).materialWitness.byte;
    assert.equal(pointGap.resolve({s: "#ffffff", drive: byte / 255}).state, "conflict");
    assert.equal(pointGap.resolve({s: "#ffffff", drive: 1}).state, "ready");
  } finally {
    compact.free(); expanded.free(); point.dispose(); both.dispose(); requireGap.dispose(); pointGap.dispose();
  }
});

test("an opaque reapplication keeps the shared adaptive pigment and the reference of its child", async () => {
  const c = colors({reference: {s: "#ffffff"}}), s = c.surface("s");
  const wash = c.fixed("wash", "#222222").on(s, {opacity: c.opacity("drive", 0)});
  const pigment = c.role("cover", "#eeeeee", {domain: "neutral", maxChange: 0}).on(s, {tone: "reference"});
  const cover = c.reapply(pigment, wash, {separation: [0, 2]});
  const ink = c.role("ink", "#222222", {domain: "neutral"}).on(cover, {tone: "reference", contrast: "wcag22-text"});
  c.separate(pigment, ink);
  const outputs = {pigment, cover, ink};
  const options = {materialField: {kind: "unorm8", coordinate: "phase", opacities: {drive: "direct"}}};
  const field = await c.compile(outputs, options), point = await c.compile(outputs);
  const document = c.encode(outputs, {...options, encoding: "compact"});
  const compact = compileProgramWire(document.bytes, 1);
  try {
    const original = compact.updateObserved(1n, Uint32Array.of(1), Uint8Array.of(255, 255, 255), 1);
    try { assert.equal(original.state, "ready"); }
    finally { original.free(); }
    const resolved = field.resolve({s: "#ffffff"}, {anchors: {cover: "#dddddd"}});
    assert.equal(resolved.state, "ready");
    assert.deepEqual(resolved.values.pigment, resolved.values.cover);
    assert.deepEqual(resolved.values.cover.rgb, [221, 221, 221]);
    for (let k = 0; k < 256; k++) {
      const ordinary = point.resolve({s: "#ffffff", drive: k / 255}, {anchors: {cover: "#dddddd"}});
      assert.deepEqual(ordinary.values, resolved.values);
    }
  } finally { compact.free(); field.dispose(); point.dispose(); }
});

test("a raw coordinate cannot reuse a reference derived on one changing material state", () => {
  const c = colors({reference: {s: "#ffffff"}}), s = c.surface("s");
  const wash = c.fixed("wash", "#222222").on(s, {opacity: c.opacity("drive", 0)});
  const cover = c.fixed("cover", "#eeeeee").on(wash);
  const options = {materialField: {kind: "unorm8", coordinate: "phase", opacities: {drive: "direct"}}};
  const header = c.encode({cover}, {...options, encoding: "compact"}).bytes.slice(0, 20);
  c.separate(wash, cover);
  assert.throws(() => c.encode({cover}, options), check("color_unsupported_context"));
  const raw = c.encode({cover}).bytes, document = new Uint8Array(header.length + raw.length);
  document.set(header);
  document.set(raw, header.length);
  assert.throws(() => compileProgramWire(document, 1), check("program_unsupported_material_field"));
});

test("explicit compact encoding refuses material choices and a varying pigment exposure before export", () => {
  const c = colors(), s = c.surface("s"), drive = c.opacity("drive", 0);
  const wash = c.fixed("wash", "#eeeeee").on(s, {opacity: drive});
  const dot = c.fixed("dot", "#333333").on(wash, {opacity: c.opacity({preferred: 1, alternatives: [0.5]})});
  const translucent = c.role("ink", "#222222", {domain: "neutral"}).on(s, {opacity: 0.5});
  const repeat = c.reapply(translucent, s, {opacity: drive});
  const below = c.fixed("label", "#eeeeee").on(repeat);
  const derived = c.fixed("tinted", "#58798b").on(s, {opacity: 0.5, character: {strength: 0.5}, match: "visible"});
  const reveal = c.reapply(derived, s, {opacity: drive});
  const derivedLabel = c.fixed("caption", "#eeeeee").on(reveal);
  const options = {materialField: {kind: "unorm8", coordinate: "phase", opacities: {drive: "direct"}}};
  for (const outputs of [{dot}, {below}, {derivedLabel}]) {
    assert.throws(() => c.encode(outputs, {...options, encoding: "compact"}), check("color_unsupported_context"));
    const runtime = compileProgramWire(c.encode(outputs, options).bytes, 1);
    runtime.free();
  }
});

test("portable material occurrences remap every backdrop, reused pigment, relation and exported alias", async () => {
  const c = colors({reference: {s: "#aaaaaa"}});
  const s = c.surface("s");
  const first = c.fixed("first", "#ffffff").on(s);
  const second = c.reapply(first, s);
  const t = c.fixed("t", "#000000").on(second);
  const wash = c.reapply(second, s, {opacity: c.opacity("k", 0)});
  const ink = c.reapply(t, wash);
  c.separate(second, ink, [0.1, 2]);
  c.separate(second, wash, [0, 2]);
  const outputs = {second, t, ink, alias: ink};
  const options = {materialField: {kind: "unorm8", coordinate: "phase", opacities: {k: "direct"}}};
  const artifact = c.encode(outputs, options);
  assert.equal(artifact.materialConstraintBytes.length, 256);
  assert.equal(artifact.outputs[2].slot, artifact.outputs[3].slot);
  const p = await c.compile(outputs, options);
  try {
    const frame = p.resolve({s: "#bbbbbb"});
    assert.equal(frame.state, "ready");
    assert.deepEqual(frame.values.second.rgb, [255, 255, 255]);
    assert.deepEqual(frame.values.t.rgb, [0, 0, 0]);
    assert.deepEqual(frame.values.ink, frame.values.t);
    assert.equal(frame.values.alias, frame.values.ink);
  } finally { p.dispose(); }
});


test("an independent gradient and opacity cover all positions and report both coordinates", async () => {
  const options = {materialField: {kind: "unorm8", coordinate: "time", opacities: {fade: "direct"}}};
  const black = Uint8Array.of(0,0,0), white = Uint8Array.of(255,255,255);
  const gradient = {kind: "affine-srgb8", coordinate: "space", from: "#000000", to: "#ffffff"};
  for (const pigment of ["#aaaaaa", "#00ff00"]) {
    const c = colors(), fade = c.opacity("fade", 0);
    const scrim = c.fixed("scrim", "#000000").on(c.surface("matte"), {opacity: fade});
    const mark = c.fixed("mark", pigment).on(scrim, {separation: [0.09, 2]});
    const program = await c.compile({mark}, options), wire = c.encode({mark}, options);
    const complete = compileProgramWire(wire.bytes, 1);
    try {
      const result = program.resolve({matte: gradient});
      const reference = complete.updateDeclaredField(1n, black, 0, black, white);
      try {
        assert.equal(result.coverage.rendering, "unknown");
        if (pigment === "#00ff00") {
          assert.equal(result.state, "modeled");
          assert.equal(reference.state, "ready");
          assert.deepEqual(result.values.mark.rgb, [...reference.outputRgb(0)]);
        } else {
          assert.equal(result.state, "conflict");
          assert.equal(reference.state, "unsatisfied");
          const positions = new Map(wire.materialConstraintBytes);
          const colors = reference.fieldAssessment().witnesses;
          const expected = new Set(reference.diagnostics().witness.violations.map(d =>
            positions.get(d.constraintId) * 256 + colors[d.fieldCase.caseIndex].nominal[0]));
          const actual = new Set(result.diagnostics.map(d => {
            assert.equal(d.materialWitness.coordinate, "time");
            assert.equal(d.fieldWitness.input, "matte");
            return d.materialWitness.byte * 256 + d.fieldWitness.nominal[0];
          }));
          assert.deepEqual(actual, expected);
          assert.ok(actual.has(64 * 256 + 227));
          assert.equal(new Set([...actual].map(pair => pair >>> 8)).size, 116);
        }
      } finally { reference.free(); }
    } finally { complete.free(); program.dispose(); }
  }
});

test("spatial changes refresh the shared pigment and an independent adaptive foreground", async () => {
  const c = colors(), matte = c.surface("matte"), fade = c.opacity("fade", 0);
  const scrim = c.fixed("scrim", "#f0f0f0").on(matte, {opacity: fade});
  const label = c.role("label", "#808080", {domain: "neutral"}).on(scrim, inkPolicy);
  const footer = c.role("footer", "#808080", {domain: "neutral"}).on(matte, inkPolicy);
  const options = {materialField: {kind: "unorm8", coordinate: "time", opacities: {fade: "direct"}}};
  const program = await c.compile({label, footer}, options);
  const complete = compileProgramWire(c.encode({label, footer}, options).bytes, 1);
  try {
    let revision = 0n;
    for (const lo of [240, 239, 240]) {
      const from = [lo, lo, lo], to = [241,241,241];
      const current = program.resolve({matte: {kind: "affine-srgb8", from, to}});
      const ref = complete.updateDeclaredField(++revision, Uint8Array.from(from), 0, Uint8Array.from(from), Uint8Array.from(to));
      try {
        assert.equal(current.state, "modeled");
        assert.equal(ref.state, "ready");
        assert.deepEqual(current.values.label.rgb, [...ref.outputRgb(0)]);
        assert.deepEqual(current.values.footer.rgb, [...ref.outputRgb(1)]);
        assert.notDeepEqual(current.values.label.rgb, [128,128,128]);
      } finally { ref.free(); }
    }
  } finally { complete.free(); program.dispose(); }
});

test("17 unrelated checks admit a whole gradient and all material levels using their marginals", async () => {
  const c = colors(), surface = c.surface("space"), ground = c.surface("ground");
  const fade = c.opacity("fade", 0);
  const film = c.fixed("film", "#efefef").on(ground, {opacity: fade});
  const options = {materialField: {kind: "unorm8", coordinate: "time", opacities: {fade:"direct"}}};
  const outputs = {caption: c.role("caption", "#808080", {domain: "neutral"}).on(film, inkPolicy)};
  for (let i = 0; i < 16; i++) {
    outputs["mark"+i] = c.fixed("role"+i, "#00ff00").on(surface, strokePolicy);
  }
  const g = {kind: "affine-srgb8", coordinate: "x", from:"#000000", to:"#ffffff"};
  const program = await c.compile(outputs, options);
  const wire = c.encode(outputs, {...options, encoding:"compact"});
  const runtime = compileProgramWire(wire.bytes, 1);
  const index = wire.inputs.findIndex(input => input.name === "space");
  try {
    const f = program.resolve({space:g, ground:"#ffffff"});
    assert.equal(f.state, "modeled");
    assert.notDeepEqual(f.values.caption.rgb, [128,128,128]);
    const groundRgb = Uint8Array.from(wire.inputs.flatMap((_,i) => i === index ? [0,0,0] : [255,255,255]));
    const snap = runtime.updateDeclaredField(1n, groundRgb, index, Uint8Array.of(0,0,0), Uint8Array.of(255,255,255));
    try {
      assert.equal(snap.state,"ready");
      assert.equal(snap.materialByteAt(255), 0);
      assert.equal(snap.materialByteAt(256), 1);
      assert.equal(snap.materialByteAt(510), 255);
      assert.equal(snap.materialByteAt(511), undefined);
      assert.equal(snap.assessmentReport().cells.length, 17 * 511);
    } finally { snap.free(); }
  } finally { runtime.free(); program.dispose(); }
});

test("stationary visible cleanliness gets one phase-free witness in compact and portable authoring", async () => {
  for (const fallback of [false, true]) {
    const c = colors({cleanliness:"nominal-srgb8-v2"}), matte = c.surface("matte");
    const scrim = c.fixed("scrim", "#ffffff").on(matte, {opacity:c.opacity("fade", 0)});
    const mark = c.fixed("mark", [0,199,64]).on(scrim, {separation:[0,2]});
    const outputs = {mark};
    if (fallback) outputs.extra = c.fixed("extra", "#000000").on(c.surface("base"),
      {opacity:c.opacity({preferred:1, alternatives:[0.5]})});
    const options = {materialField:{kind:"unorm8",coordinate:"k",opacities:{fade:"direct"}}};
    const program = await c.compile(outputs,options), encoded = c.encode(outputs, options);
    const unfolded = compileProgramWire(encoded.bytes, 1);
    try {
      for (const bg of ["#ffffff",{kind:"affine-srgb8",coordinate:"x",from:"#ffffff",to:"#fefefe"}]) {
        const frame = program.resolve(fallback ? {matte:bg,base:"#ffffff"} : {matte:bg});
        const rows = frame.diagnostics.filter(d => d.use === mark && d.requirement === "cleanliness");
        assert.equal(rows.length, 1);
        assert.equal(rows[0].materialWitness, undefined);
        assert.equal(rows[0].fieldWitness, undefined);
      }
      const snapshot = unfolded.updateObserved(1n,Uint32Array.of(1),new Uint8Array(encoded.inputs.length*3).fill(255),encoded.inputs.length);
      try {
        const failures = snapshot.diagnostics().witness.violations;
        assert.equal(failures.length,1);
        assert.ok(!new Map(encoded.materialConstraintBytes).has(failures[0].constraintId));
      } finally {snapshot.free();}
    } finally {unfolded.free();program.dispose();}
  }
});

test("a joint factor does not duplicate unrelated spatial, material or fixed failures", async () => {
  const c = colors(), matte = c.surface("matte"), base = c.surface("base"), fade = c.opacity("fade",0);
  const pigment = c.fixed("pigment","#ffffff");
  const both = pigment.on(pigment.on(matte,{opacity:fade}), {separation:[0,2]});
  const space = pigment.on(matte,{opacity:0,separation:[0.1,2]});
  const time = pigment.on(pigment.on(base,{opacity:fade}),{separation:[0.1,2]});
  const fixed = pigment.on(base,{opacity:0,separation:[0.1,2]});
  const p = await c.compile({both,space,time,fixed},{materialField:{kind:"unorm8",coordinate:"k",opacities:{fade:"direct"}}});
  try {
    const f = p.resolve({base:"#ffffff",matte:{kind:"affine-srgb8",from:"#ffffff",to:"#fefefe"}});
    const rows = use => f.diagnostics.filter(d=>d.use===use);
    assert.equal(rows(fixed).length,1);
    assert.equal(rows(fixed)[0].fieldWitness,undefined);
    assert.equal(rows(fixed)[0].materialWitness,undefined);
    assert.deepEqual(rows(space).map(d=>d.fieldWitness.nominal[0]).sort(),[254,255]);
    assert.ok(rows(space).every(d=>d.materialWitness===undefined));
    assert.deepEqual(rows(time).map(d=>d.materialWitness.byte),Array.from({length:256},(_,i)=>i));
    assert.ok(rows(time).every(d=>d.fieldWitness===undefined));
  } finally {p.dispose();}
});

test("a spatial component retains its observed scalar independently of another byte material", async () => {
  const c = colors(), matte = c.surface("matte"), base = c.surface("base");
  const shade = c.fixed("shade","#000000").on(matte,{opacity:c.opacity("shadeAlpha",0)});
  const label = c.role("label","#333333",{domain:"neutral"}).on(shade,{contrast:"wcag22-text"});
  const progress = c.fixed("progress","#efefef").on(base,{opacity:c.opacity("fade",0)});
  const end = c.fixed("end","#000000").on(progress,{contrast:"wcag22-text"});
  const graph = {label,end};
  const p = await c.compile(graph,{materialField:{kind:"unorm8",coordinate:"k",opacities:{fade:"direct"}}});
  const scalar = await c.compile(graph);
  const matteField = {kind:"affine-srgb8",coordinate:"x",from:"#fefefe",to:"#ffffff"};
  try {
    const choose = (shadeAlpha) => {
      const context = {matte:matteField,base:"#ffffff",shadeAlpha};
      const frame = p.resolve(context);
      assert.equal(frame.state,"modeled");
      assert.deepEqual(frame.values.label,scalar.resolve({...context,fade:0}).values.label);
      return frame.values.label.rgb;
    };
    const dark = choose(0), bright = choose(1);
    assert.notDeepEqual(dark,bright);
    assert.deepEqual(choose(0),dark);
  } finally {p.dispose();scalar.dispose();}
});

test("an independent opacity choice preserves the spatial report budget after anchor edits", async () => {
  const c = colors(), matte = c.surface("matte"), control = c.surface("control");
  const fade = c.opacity("fade", 0);
  const film = c.fixed("film", "#000000").on(matte, {opacity: fade});
  const marks = {};
  for (let i = 0; i < 8; i++) {
    marks["mark" + i] = c.fixed("mark" + i, "#00ff00").on(film, {separation: [0, 2]});
  }
  const options = {materialField: {kind: "unorm8", coordinate: "time", opacities: {fade: "direct"}}};
  const other = c.fixed("other", "#bbbbbb").on(control, {opacity: c.opacity({preferred: 1, alternatives: [0.5]})});
  const compact = await c.compile(marks, options), expanded = await c.compile({...marks, other}, options);
  const gradient = n => ({kind: "affine-srgb8", coordinate: "x", from: [0,0,0], to: [n,n,n]});
  const small = {matte: gradient(1), control: "#888888"};
  const wide = {matte: gradient(255), control: small.control};
  try {
    assert.equal(compact.resolve({matte: small.matte}).state, "modeled");
    assert.throws(() => compact.resolve({matte: wide.matte}), check("program_resource_exhausted"));
    const kept = expanded.resolve(small, {anchors: {other: "#aaaaaa"}});
    assert.equal(kept.state, "modeled");
    assert.deepEqual(kept.values.other.rgb, [170,170,170]);
    assert.throws(() => expanded.resolve(wide), check("program_resource_exhausted"));
    assert.throws(() => expanded.resolve(wide, {anchors: {other: "#cccccc"}}), check("program_resource_exhausted"));
    assert.deepEqual(expanded.resolve(small).values, kept.values);
  } finally { compact.dispose(); expanded.dispose(); }
});

test("an early contour has the same complete current hard evidence as the independently pinned pigment", () => {
  const adaptive = card();
  const options = {materialField:field,encoding:"compact"};
  const open = ({c,stroke}) => compileProgramWire(c.encode({stroke},options).bytes,1);
  const active = open(adaptive), fresh = open(adaptive);
  const gray = n => Uint8Array.of(n,n,n);
  const draw = (runtime, rev, lo, priority) => runtime.updateDeclaredField(
    rev,gray(lo),0,gray(lo),gray(lo+2),undefined,priority);
  const rows = f => f.assessmentReport().cells.map(({caseIndex,assessment}) => [caseIndex,assessment]);
  try {
    const first = draw(active,1n,18);
    try { assert.deepEqual([...first.outputRgb(0)],outline.dark); } finally {first.free();}
    const early = draw(active,2n,60,"first-frame");
    let earlyRgb;
    try {
      assert.equal(early.state,"ready");
      assert.equal(early.optimality,"exact");
      earlyRgb = [...early.outputRgb(0)];
      const pinned = open(card(true,"#" + Buffer.from(earlyRgb).toString("hex")));
      const held = draw(pinned,1n,60);
      try {
        assert.deepEqual(earlyRgb,[...held.outputRgb(0)]);
        const measured = rows(early);
        assert.equal(measured.length,3*256);
        assert.deepEqual(measured,rows(held));
        assert.deepEqual(early.fieldAssessment(),held.fieldAssessment());
      } finally {held.free();pinned.free();}
    } finally {early.free();}
    const refined = draw(active,3n,60), independent = draw(fresh,1n,60);
    try {
      assert.deepEqual(earlyRgb,[...independent.outputRgb(0)]);
      assert.deepEqual(refined.copyOutputTable(),independent.copyOutputTable());
      assert.deepEqual(rows(refined),rows(independent));
    } finally {refined.free();independent.free();}
  } finally {active.free();fresh.free();}
});
