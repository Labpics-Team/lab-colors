import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import init, { colors, compileProgramWire, isProgramError } from "../index.js";
import {compileColorProgram} from "../pkg/labcolors.js";

await init({module_or_path: readFileSync(new URL("../pkg/labcolors_bg.wasm", import.meta.url))});
const field = {kind: "unorm8", coordinate: "load", opacities: {outgoing: "complement", incoming: "direct"}};
const matte = "#121212";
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
    assert.deepEqual(frame.values.stroke.rgb, [121, 166, 185]);
    assert.deepEqual(frame.materialField, {...field, stateCount: 256});
    assert.equal(frame.opacities, undefined);
    assert.deepEqual(frame.context, {matte: [18, 18, 18]});
    assert.equal(frame.cleanliness.reason, "no-declared-profile");
    assert.deepEqual(point.resolve({matte, outgoing: 1, incoming: 0}).values.stroke.rgb, [141, 187, 206]);
    assert.deepEqual(point.resolve({matte, outgoing: 0, incoming: 1}).values.stroke.rgb, [141, 187, 206]);
    assert.throws(() => program.resolve({matte, outgoing: 0.5}), check("color_invalid_context"));
    assert.throws(() => program.resolve({matte: {kind: "affine-srgb8", from: matte, to: "#ffffff"}}), check("color_unsupported_context"));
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
    assert.ok(byte >= 45 && byte <= 198);
    assert.ok(encoded.materialConstraintBytes.some(([,k]) => k === byte));
    const failures = [];
    for (let k = 0; k <= 255; k++) {
      if (point.resolve({matte, outgoing: (255-k)/255, incoming: k/255}).state === "conflict") failures.push(k);
    }
    assert.deepEqual(failures, Array.from({length:154}, (_,i)=>i+45));
    assert.ok(failures.includes(byte));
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
  try {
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
    assert.ok(witness.byte >= 45 && witness.byte <= 198);
    assert.deepEqual(program.resolve({matte}).values.stroke.rgb, [8, 32, 56]);
  } finally {
    program.dispose();
    fresh.dispose();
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

test("the blue image outline preserves hue and chroma with no caption or WCAG criterion", async () => {
  const {c, stroke} = card();
  const program = await c.compile({stroke}, {materialField: field});
  const point = await c.compile({stroke});
  try {
    const frame = program.resolve({matte});
    assert.deepEqual(Object.keys(frame.values), ["stroke"]);
    const pigment = frame.values.stroke.rgb;
    assert.deepEqual(pigment, [121,166,185]);
    const original = oklab([141,187,206]), chosen = oklab(pigment);
    const differenceInHue = Math.abs(Math.atan2(original[2],original[1])-Math.atan2(chosen[2],chosen[1])) * 180/Math.PI;
    assert.ok(differenceInHue < 0.70);
    assert.ok(Math.abs(Math.hypot(...original.slice(1))-Math.hypot(...chosen.slice(1))) < 0.00002);
    const distances = Array.from({length:256}, (_,k) => distance(chosen,oklab(imageAt(k))));
    const prior = Array.from({length:256}, (_,k) => distance(original,oklab(imageAt(k))));
    assert.ok(Math.abs(Math.min(...distances)-0.117337045) < 1e-8);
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
  for (const [offset, value, code] of [[4, 2, "program_material_field_version"],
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
      isProgramError(error) && error.operation === "updateDeclaredField" && error.code === "program_unsupported_material_field");
    const snapshot = runtime.updateObserved(1n, Uint32Array.of(1), Uint8Array.of(18,18,18), 1);
    try {
      assert.equal(snapshot.state, "ready");
      assert.equal(snapshot.outputCount(), 17);
      for (let index = 0; index < 17; index++) assert.deepEqual([...snapshot.outputRgb(index)], [121, 166, 185]);
    } finally { snapshot.free(); }
  } finally { runtime.free(); }
  const program = await c.compile(entries, options);
  try {
    assert.deepEqual(program.inputs, ["matte"]);
    const frame = program.resolve({matte});
    assert.equal(frame.state, "ready");
    assert.equal(Object.keys(frame.values).length, 17);
    assert.deepEqual(frame.values.mark16.rgb, [121, 166, 185]);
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
  assert.deepEqual(compact.outputs, ordinary.outputs);
  const [first, scalar, last] = ordinary.opacities;
  assert.deepEqual(compact.opacities, [scalar]);
  const view = new DataView(compact.bytes.buffer);
  const columns = Array.from({length: 6}, (_, n) => view.getUint32(4 + 4 * n, true));
  assert.deepEqual(columns, [1, 2, first.port, 2, last.port, 1]);
  assert.deepEqual(compact.bytes.slice(28), ordinary.bytes);
  assert.throws(() => c.encode(outputs, {encoding: "compact"}), {code: "color_invalid_definition"});
});

test("an authored reference with a fixed transition still resolves through portable physical occurrences", async () => {
  const c = colors({reference: {matte: "#101010"}});
  const base = c.fixed("base", "#e0e0e0").on(c.surface("matte"), {opacity: c.opacity("a", 0)});
  const stroke = c.fixed("stroke", "#778899").on(base, {separation: [0, 2]});
  const program = await c.compile({stroke}, {materialField: {kind: "unorm8", coordinate: "k", opacities: {a: "direct"}}});
  try {
    const frame = program.resolve({matte: "#101010"});
    assert.equal(frame.state, "ready");
    assert.deepEqual(frame.values.stroke.rgb, [119, 136, 153]);
    assert.equal(frame.materialField.stateCount, 256);
  } finally { program.dispose(); }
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
