// Diagnostic benchmark for an installed package and the equivalent portable V3 declaration.
// node --expose-gc packages/colors/bench/material-field.mjs <package-directory> field|explicit [--cold]
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

const root = resolve(process.argv[2] ?? "packages/colors");
const variant = process.argv[3] ?? "field";
const updates = process.argv[4] === "--cold" ? 0 : 32;
assert.ok(variant === "field" || variant === "explicit");
assert.equal(typeof global.gc, "function", "run with --expose-gc");
const {default: init, colors} = await import(pathToFileURL(resolve(root, "index.js")));
await init({module_or_path: readFileSync(resolve(root, "pkg/labcolors_bg.wasm"))});
const {memory} = await (await import(pathToFileURL(resolve(root, "pkg/labcolors.js")))).default();

function footprint() {
  global.gc();
  return {jsHeap: process.memoryUsage().heapUsed, wasmMemory: memory.buffer.byteLength};
}
function stamp(frame, start) {
  return {ms: performance.now()-start, state: frame.state, optimality: frame.optimality, reason: frame.reason,
    stroke: frame.values?.stroke?.rgb};
}
const {materialOutline} = JSON.parse(readFileSync(new URL("../../../conformance/program-runtime-v1.json", import.meta.url)));
const initialMemory = footprint();
const start = performance.now();
const c = colors(), ground = c.surface("matte");
const placeholder = c.fixed("placeholder", "#f1f5f9"), photo = c.fixed("photo", "#fff7ed");
const outline = c.role("outline", "#8dbbce", {prefer: "hue-and-chroma", identity: {maxHueDeviation: 6, chroma: [0.045,0.07]}});
const boundary = {separation: [0.09, 2]};
let stroke, options;
if (variant === "field") {
  const a = placeholder.on(ground, {opacity: c.opacity("outgoing",1)});
  const b = photo.on(a, {opacity: c.opacity("incoming",0)});
  stroke = outline.on(b, boundary);
  options = {materialField: {kind: "unorm8", coordinate: "load", opacities: {outgoing: "complement", incoming: "direct"}}};
} else {
  let a, b;
  for (let byte=0; byte<=255; byte++) {
    const outgoing = {opacity: (255-byte)/255}, incoming = {opacity: byte/255};
    a = a ? c.reapply(a,ground,outgoing) : placeholder.on(ground,outgoing);
    b = b ? c.reapply(b,a,incoming) : photo.on(a,incoming);
    stroke = stroke ? c.reapply(stroke,b,boundary) : outline.on(b,boundary);
  }
}
const island = c.fixed("island","#111111").on(c.surface("footer"), {separation: [0.02,2]});
const p = await c.compile({stroke,island}, options);
try {
  const compiled = performance.now();
  let matte = "#121212", footer = "#eeeeee";
  const cold = p.resolve({matte,footer});
  const ready = performance.now();
  assert.deepEqual(cold.values.stroke.rgb, materialOutline.dark);
  const readyMemory = footprint();
  const local = [], fresh = [], repeated = [], first = [];
  for (let i=0; i<updates; i++) {
    footer = i%2 === 0 ? "#cccccc" : "#eeeeee";
    let now = performance.now();
    local.push(stamp(p.resolve({matte,footer}), now));
    // Every dependent change has a different physical matte, including the first.
    const v = 32+i;
    matte = [v,v,v];
    now = performance.now();
    first.push(stamp(p.resolve({matte,footer},{priority:"first-frame"}), now));
    now = performance.now();
    fresh.push(stamp(p.resolve({matte,footer}), now));
    now = performance.now();
    repeated.push(stamp(p.resolve({matte,footer}), now));
  }
  for (const frame of [...local,...fresh,...repeated]) assert.equal(frame.state,"ready");
  const finalMemory = footprint();
  const graphBytes = c.encode({stroke,island}).bytes.length;
  const portableBytes = c.encode({stroke,island}, options).bytes.length;
  console.log(JSON.stringify({variant, node:process.version, graphBytes, portableBytes,
    compileMs:compiled-start, firstReadyMs:ready-start, firstResolveMs:ready-compiled,
    initialMemory, readyMemory, finalMemory, local, fresh, repeated, first}));
} finally {
  p.dispose();
}
