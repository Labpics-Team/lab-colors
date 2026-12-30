import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import init, { colorFamily, compileProgramWire, createColors, evaluateWcag22 } from "@labpics/colors";
import { oklabDistance } from "./helpers/oklab.mjs";

await init({ module_or_path: readFileSync(new URL(import.meta.resolve("@labpics/colors/pkg/labcolors_bg.wasm"))) });

const rgb = hex => Array.from(Buffer.from(hex.slice(1), "hex"));
const hex = bytes => "#" + Buffer.from(bytes).toString("hex");
// Independent centred CAM16-UCS oracle: use the sample J′ and multiply the
// pigment's (u,v) by 0.12 / 0.32 before inversion. All six anchors are in gamut.
const reference = {
  brand: ["#007aff", "#0e1015", "#273042"],
  warning: ["#ffa100", "#140f0a", "#3d2d19"],
  success: ["#34c759", "#0d120d", "#243525"],
};
const anchors = Object.fromEntries(Object.entries(reference).map(([name, [fill]]) => [name, fill]));
const names = Object.keys(reference);
const strengths = rgb => rgb.reduce((sum, channel, i) => {
  const x = channel / 255;
  return sum + [0.2126, 0.7152, 0.0722][i] * (x <= 0.04045 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4);
}, 0) + 0.05;

test("refining a tinted graphic on a fixed fill keeps the first frame's polarity", async () => {
  for (const color of ["#3e63dd", "#5856d6", "#34c759", "#8e4ec6"]) {
    for (const character of [
      { strength: 0.12, at: "#101012" }, { strength: 0.32, at: "#303030" },
      { strength: 0.7, at: "#303030" }, { strength: 0.12 },
    ]) {
      const ui = await createColors({
        surfaces: { page: "#ffffff" }, palette: { accent: { color, fixed: true }, seed: color },
        tokens: {
          fill: { color: "accent", on: "page", as: "surface" },
          icon: { color: "seed", on: "fill", as: "graphic", character },
        },
      });
      const wire = ui.encode();
      const runtime = compileProgramWire(wire.bytes, 1);
      const early = runtime.updateObserved(1n, Uint32Array.of(1), Uint8Array.of(255, 255, 255), 1, undefined, "first-frame");
      try {
        assert.equal(early.state, "ready");
        const slot = wire.outputs.find(output => output.name === "icon").slot;
        const index = Array.from({ length: early.outputCount() }, (_, i) => i).find(i => early.outputSlot(i) === slot);
        assert.notEqual(index, undefined);
        const first = Array.from(early.outputRgb(index));
        // Resolve independently so a cached early frame cannot hide a jump.
        const refined = ui.resolve().values.icon.rgb;
        for (const paint of [first, refined]) {
          assert.equal(evaluateWcag22(hex(paint), color, "sc-1.4.11-graphical-object").decision, "pass");
        }
        assert.ok(oklabDistance(first, refined) < .02, `${color}: ${first} → ${refined}`);
      } finally { early.free(); runtime.free(); ui.dispose(); }
    }
  }
});

function assertComposition(values, canvas) {
  const fills = [];
  for (const name of names) {
    const [fill, label, icon] = ["fill", "label", "icon"].map(role => values[`${role}-${name}`]);
    assert.ok(new Set(label).size > 1, `${canvas}: ${name} retains its separately authored label tint`);
    fills.push(fill);
    for (const [paint, ground, criterion] of [
      [fill, canvas, "sc-1.4.11-graphical-object"],
      [label, hex(fill), "sc-1.4.3-text-default"],
      [icon, hex(fill), "sc-1.4.11-graphical-object"],
    ]) {
      assert.equal(evaluateWcag22(hex(paint), ground, criterion).decision, "pass", `${canvas}: ${name} ${criterion}`);
    }
    const [background, strong, weak] = [fill, label, icon].map(strengths);
    const [, refLabel, refIcon] = reference[name];
    const required = strengths(rgb(refIcon)) / strengths(rgb(refLabel));
    const side = Math.sign(strong - background);
    assert.notEqual(side, 0);
    assert.equal(side, Math.sign(weak - background));
    // A shared backdrop cancels from this ratio. The oracle allows only
    // numerical roundoff in its independent WCAG luminance calculation.
    assert.ok((side < 0 ? weak / strong : strong / weak) >= required - 1e-12, `${canvas}: ${name} hierarchy`);
  }
  for (let i = 0; i < fills.length; i++) for (let j = i + 1; j < fills.length; j++) {
    const required = oklabDistance(rgb(anchors[names[i]]), rgb(anchors[names[j]]));
    assert.ok(oklabDistance(fills[i], fills[j]) >= required - 1e-12, `${canvas}: ${names[i]} vs ${names[j]}`);
  }
}

test("joint selection gives a checked frame for adaptable graphic fills and their native-wire first frame", async () => {
  const family = colorFamily({ ...anchors, brand: { color: anchors.brand, input: true } }, {
    "fill-*":  { on: "canvas", as: "graphic" },
    "label-*": { on: "fill-*", as: "text", character: { strength: 0.12, at: "#101012" } },
    "icon-*": { on: "fill-*", as: "graphic", character: { strength: 0.32, at: "#303030" } },
  }, { hierarchy: [["label-*", "icon-*"]], distinct: ["fill-*"] });
  const ui = await createColors({ surfaces: { canvas: "#ffffff" }, palette: {}, tokens: {}, families: [family] });
  const wire = ui.encode();
  const runtime = compileProgramWire(wire.bytes, 1);
  try {
    // The reference composition supplies the relations, not an exemption
    // from hard contrast: both of these anchor paints already fail on white.
    for (const name of ["warning", "success"]) {
      assert.equal(evaluateWcag22(anchors[name], "#ffffff", "sc-1.4.11-graphical-object").decision, "fail");
    }
    for (const [i, canvas] of ["#101012", "#ffffff", "#484848", "#777777", "#35304a"].entries()) {
      const frame = ui.resolve({ surfaces: { canvas } });
      const initial = runtime.updateObserved(BigInt(i + 1), Uint32Array.of(1), Uint8Array.from(rgb(canvas)), 1,
        undefined, "first-frame");
      try {
        if (canvas === "#484848") {
          assert.equal(frame.ok, false);
          assert.ok(["unresolved", "conflict"].includes(frame.frame.state));
          assert.equal("values" in frame, false);
          assert.notEqual(initial.state, "ready");
          continue;
        }
        assert.equal(frame.frame.state, "ready", canvas);
        assertComposition(Object.fromEntries(Object.entries(frame.values).map(([key, paint]) => {
          assert.equal(paint.opacity, 1);
          return [key, paint.rgb];
        })), canvas);
        assert.equal(initial.state, "ready", canvas);
        const bySlot = new Map(Array.from({ length: initial.outputCount() }, (_, i) =>
          [initial.outputSlot(i), Array.from(initial.outputRgb(i))]));
        assertComposition(Object.fromEntries(wire.outputs.map(({ name, slot }) => [name, bySlot.get(slot)])), canvas);
      } finally { initial.free(); }
    }
  } finally { runtime.free(); ui.dispose(); }
});
