import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import init, { colorFamily, compileProgramWire, createColors } from "@labpics/colors";

// This is the only color declaration. Consumers import its bytes and names,
// never rebuild palette, applications, constraints, or output ids.
const definition = {
  surfaces: { backdrop: "#14181c", rail: "#e8ecf0" },
  palette: { ink: { color: "#202020", domain: "neutral" } },
  materials: { coverage: 0.5, lettering: 1 },
  tokens: {
    panel: "wash-tint",
    label: { color: "ink", on: "panel", as: "text", opacity: "lettering" },
    echo: { paint: "label", on: "rail", as: "decorative", opacity: 0.25 },
  },
  families: [colorFamily({tint: {color: "#b7cbda", input: true, fixed: true}}, {
    "wash-*": {on: "backdrop", as: "surface", opacity: "coverage"},
    "glyph-*": {on: "rail", as: "decorative", character: {strength: 0.32, at: "#303030"}},
  })],
};

const require = createRequire(import.meta.url);
await init({ module_or_path: readFileSync(require.resolve("@labpics/colors/pkg/labcolors_bg.wasm")) });
const theme = await createColors(definition);
try {
  const initial = theme.resolve();
  assert.equal(initial.ok, true);
  const {bytes, inputs, opacities, outputs, anchors} = theme.encode();
  const staticPaints = Object.fromEntries(Object.entries(initial.values).map(([name, paint]) =>
    [name, [...paint.rgb, paint.opacity]]));
  const runtime = compileProgramWire(bytes, 1);
  const region = { x: -2, y: 7, width: 3, height: 2 };
  const rgba = colors => colors.flatMap(rgb => [...rgb, 255]);
  const repeat = (rgb, count) => Array.from({length: count}, () => rgb);
  const base = Object.fromEntries(inputs.map(({name}) => [name, initial.frame.context[name]]));
  const solids = inputs.flatMap(({name}) => base[name]);
  const planeSlots = [inputs.findIndex(({name}) => name === "backdrop")];
  const oldBackdrop = rgba(repeat(base.backdrop, region.width * region.height));
  const liveBackdrop = rgba([[241, 232, 224], [242, 236, 226], [246, 238, 234],
    [252, 250, 248], [220, 230, 242], [224, 238, 248]]);
  // A point sampled anywhere except the last pixel misses the conflict.
  const badBackdrop = [...liveBackdrop.slice(0, -4), 0, 0, 0, 255];
  const changed = {coverage: 0.25, lettering: 0.9};
  const frames = [
    {rgba: oldBackdrop, materials: definition.materials, action: "initial"},
    {rgba: liveBackdrop, materials: changed, action: "veto"},
    {rgba: liveBackdrop, materials: changed, action: "apply"},
    {rgba: badBackdrop, materials: changed, action: "conflict"},
    {rgba: oldBackdrop, materials: changed, action: "retry"},
  ];
  function readPaints(snapshot) {
    const table = snapshot.copyOutputTable(), bySlot = new Map();
    for (let i = 0; i < table.length; i += 5) {
      bySlot.set(table[i], Array.from(table.subarray(i + 1, i + 5)));
    }
    return Object.fromEntries(outputs.map(({name, slot}) => {
      assert.ok(bySlot.has(slot));
      return [name, bySlot.get(slot)];
    }));
  }
  let installed, revision = 1n;
  try {
    for (const frame of frames) {
      const before = installed;
      const accepted = frame.action !== "veto" && frame.action !== "conflict";
      let proposed, invoked = 0;
      const accept = snapshot => {
        assert.equal(++invoked, 1);
        proposed = snapshot;
        assert.equal(snapshot.revision, revision);
        assert.deepEqual(snapshot.observedPixelRegion(), region);
        if (snapshot.state !== "ready") {
          assert.equal(frame.action, "conflict");
          assert.equal(snapshot.state, "unsatisfied");
          const witness = {x: region.x + region.width - 1, y: region.y + region.height - 1};
          assert.deepEqual(snapshot.observedPixelWitness(0), witness);
          frame.witness = witness;
          return false;
        }
        assert.notEqual(frame.action, "conflict");
        const paints = readPaints(snapshot);
        assert.equal(Object.keys(paints).length, outputs.length);
        assert.deepEqual(paints.label.slice(0, 3), paints.echo.slice(0, 3));
        assert.equal(paints.panel[3], frame.materials.coverage);
        assert.equal(paints.echo[3], definition.tokens.echo.opacity);
        assert.equal(paints.label[3], frame.materials.lettering);
        frame.expected = paints;
        if (frame.action === "veto") return false;
        installed = {revision, rgba: [...frame.rgba], paints};
        return true;
      };
      try {
        const snapshot = runtime.updateObservedPixelsWith(revision,
          Float64Array.of(region.x, region.y, region.width, region.height), Uint8Array.from(solids),
          Uint32Array.from(planeSlots), Uint8Array.from(frame.rgba), accept,
          Float64Array.from(opacities.flatMap(({name, port}) => [port, frame.materials[name]])));
        assert.equal(invoked, 1);
        if (accepted) {
          assert.equal(snapshot, proposed);
          assert.deepEqual(installed, {revision, rgba: frame.rgba, paints: frame.expected});
          revision++;
        } else {
          assert.equal(snapshot, undefined);
          assert.equal(installed, before);
        }
        console.log(`JS ${frame.action}: installed revision ${installed.revision}, label ${installed.paints.label}`);
      } finally { proposed?.free(); }
    }
    assert.deepEqual(frames[0].expected, staticPaints);
    assert.deepEqual(frames[1].expected, frames[2].expected);
    assert.notDeepEqual(frames[2].expected.label.slice(0, 3), staticPaints.label.slice(0, 3));
    // Same material observations: only the registered backdrop changed.
    assert.notDeepEqual(frames[4].expected.label.slice(0, 3), frames[2].expected.label.slice(0, 3));
    assert.deepEqual(frames[2].expected.panel.slice(0, 3), staticPaints.panel.slice(0, 3));
    const palette = {tint: [240, 101, 67]};
    const edited = theme.resolve({palette});
    assert.equal(edited.ok, true);
    const rebranded = Object.fromEntries(Object.entries(edited.values).map(([name, paint]) =>
      [name, [...paint.rgb, paint.opacity]]));
    assert.deepEqual(rebranded.panel.slice(0, 3), palette.tint);
    assert.deepEqual(rebranded["wash-tint"], rebranded.panel);
    assert.notDeepEqual(rebranded["glyph-tint"], staticPaints["glyph-tint"]);
    const scene = {bytes: Buffer.from(bytes).toString("base64"), region, inputs, opacities, outputs, anchors,
      palette, rebranded,
      planeSlots, solids, staticCss: initial.css, staticPaints, frames};
    const [path] = process.argv.slice(2);
    assert.ok(path, "pass a path for the portable scene artifact");
    writeFileSync(path, JSON.stringify(scene, null, 2) + "\n", {flag: "wx"});
    console.log("Installed JS/WASM portable scene: static tokens, registered pixels, material update, veto, conflict, retry");
  } finally { runtime.free(); }
} finally { theme.dispose(); }
