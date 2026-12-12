import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFile } from "node:fs/promises";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

const root = resolve(process.argv[2] ?? "packages/colors");
const api = await import(pathToFileURL(resolve(root, "index.js")));
const wasm = await readFile(resolve(root, "pkg/labcolors_bg.wasm"));
await api.default({ module_or_path: wasm });
const bindings = await import(pathToFileURL(resolve(root, "pkg/labcolors.js")));
const { memory } = await bindings.default();
const c = api.colors({ reference: { map: "#ffffff" } });
const map = c.surface("map");
const anchors = ["#800026", "#fc4e2a", "#feb24c"];
const names = ["high", "middle", "low"];
const uses = anchors.map((anchor, index) =>
  c.role(String(index), anchor).on(map, { opacity: 0.7, tone: "reference" }));
const program = await c.compile(Object.fromEntries(names.map((name, index) => [name, uses[index]])));
const frames = [];
try {
  for (const level of [255, 114, 112, 20, 255]) {
    const start = performance.now();
    const frame = program.resolve({ map: [level, level, level] });
    const resolveMs = performance.now() - start;
    assert.equal(frame.state, "ready");
    const paints = names.map((name) => frame.values[name]);
    assert.ok(paints.every(({ opacity }) => opacity === 0.7));
    frames.push({ level, resolveMs, rgb: paints.map(({ rgb }) => rgb), optimality: frame.optimality,
      wasmMemoryBytes: memory.buffer.byteLength });
  }
  assert.deepEqual(frames[0].rgb, frames.at(-1).rgb);
} finally {
  program.dispose();
}
console.log(JSON.stringify({ node: process.version, v8: process.versions.v8,
  wasmSha256: createHash("sha256").update(wasm).digest("hex"), frames }));
