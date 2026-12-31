import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import init, { createColors, evaluateWcag22 } from "../index.js";
import { oklabDistance } from "./helpers/oklab.mjs";

await init({ module_or_path: readFileSync(new URL("../pkg/labcolors_bg.wasm", import.meta.url)) });

const hex = (rgb) => "#" + Buffer.from(rgb).toString("hex");
const rgb = (color) => [...Buffer.from(color.slice(1), "hex")];
const reads = (ink, ground) => evaluateWcag22(hex(ink), hex(ground), "sc-1.4.3-text-default").decision === "pass";
const path = (color) => ({ color, domain: { path: [] } });

/** One button which changes its color, and the one label it keeps. */
async function button(fills, { shift, prefer = "white" } = {}) {
  const ui = await createColors({
    surfaces: ["page"],
    palette: { ...Object.fromEntries(Object.entries(fills).map(([name, color]) => [name + "Paint", path(color)])), ink: path("#101012"), white: "#ffffff" },
    tokens: {
      ...Object.fromEntries(Object.keys(fills).map((name) => [name, { color: name + "Paint", on: "page", as: "surface", maxChange: shift }])),
      label: { color: "ink", prefer, on: Object.keys(fills), as: "text" },
    },
  });
  return {
    on(page) {
      const result = ui.resolve({ surfaces: { page } });
      assert.equal(result.ok, true, result.frame.state);
      return Object.fromEntries(Object.entries(result.values).map(([name, value]) => [name, [...value.rgb]]));
    },
    dispose: () => ui.dispose(),
  };
}

const states = { brand: "#007aff", success: "#34c759", danger: "#ff3b30" };

test("a button keeps one white label while its fills can give way to it", async () => {
  const ui = await button(states, { shift: 0.2 });
  try {
    for (const page of ["#ffffff", "#808080", "#101012"]) {
      const paints = ui.on(page);
      assert.deepEqual(paints.label, [255, 255, 255], page);
      for (const [name, color] of Object.entries(states)) {
        assert.ok(reads(paints.label, paints[name]), `${name} on ${page}`);
        assert.ok(oklabDistance(paints[name], rgb(color)) <= 0.2);
      }
    }
  } finally { ui.dispose(); }
});

test("when one fill cannot give way, the whole button returns to its ordinary label and colors", async () => {
  const ui = await button(states, { shift: 0.06 });
  try {
    const paints = ui.on("#ffffff");
    assert.notDeepEqual(paints.label, [255, 255, 255]);
    for (const [name, color] of Object.entries(states)) {
      assert.deepEqual(paints[name], rgb(color), `${name} moved for nothing`);
      assert.ok(reads(paints.label, paints[name]), name);
    }
  } finally { ui.dispose(); }
});

test("a preferred label cannot spend more color than its grounds have", async () => {
  const ui = await createColors({
    surfaces: { page: "#ffffff" },
    palette: { brand: { color: "#007aff", input: true }, ink: "#101012", white: "#ffffff" },
    tokens: {
      fill: { color: "brand", on: "page", as: "surface" },
      label: { color: "ink", prefer: "white", on: "fill", as: "text" },
      link: { color: "brand", on: "page", as: "text" },
      wash: { color: "brand", on: "page", as: "surface", opacity: 0.2, match: "pigment" },
    },
  });
  try {
    for (const brand of ["#007aff", "#ffd000", "#34c759", "#cccccc", "#5ac8fa", "#ff3b30", "#ffd000"]) {
      const { ok, values } = ui.resolve({ palette: { brand } });
      assert.ok(ok, brand);
      const { fill, label, link, wash } = values;
      assert.ok(reads(label.rgb, fill.rgb), brand);
      assert.ok(reads(link.rgb, [255, 255, 255]), brand);
      assert.deepEqual(wash.rgb, rgb(brand));
      if (["#ffd000", "#cccccc", "#5ac8fa"].includes(brand)) {
        assert.deepEqual(fill.rgb, rgb(brand));
        assert.notDeepEqual(link.rgb, fill.rgb);
      } else {
        assert.equal(hex(label.rgb), "#ffffff", brand);
      }
    }
  } finally { ui.dispose(); }
});

test("an explicit allowance can opt into a deeper fill; a preference never defeats the ink limit", async () => {
  for (const shift of [0.5, 2]) {
    const ui = await button({ fill: "#ffd000" }, { shift });
    try {
      const { label, fill } = ui.on("#ffffff");
      assert.equal(hex(label), "#ffffff", `maxChange: ${shift}`);
      assert.ok(reads(label, fill));
    } finally { ui.dispose(); }
  }
  const locked = await createColors({
    surfaces: { page: "#ffffff" }, palette: { ink: "#101012", white: "#ffffff", brand: "#007aff" },
    tokens: {
      fill: { color: "brand", on: "page", as: "surface" },
      label: { color: "ink", on: "fill", as: "text", prefer: "white", maxChange: 0 },
    },
  });
  try {
    const { values } = locked.resolve();
    assert.equal(hex(values.label.rgb), "#101012");
    assert.equal(hex(values.fill.rgb), "#007aff");
  } finally { locked.dispose(); }
});

test("an independent button does not follow the failure of its neighbour", async () => {
  const ui = await createColors({
    surfaces: ["page"],
    palette: { blue: path("#007aff"), yellow: path("#ffd000"), ink: path("#101012"), white: "#ffffff" },
    tokens: {
      send: { color: "blue", on: "page", as: "surface", maxChange: 0.1 },
      sendLabel: { color: "ink", prefer: "white", on: "send", as: "text" },
      warn: { color: "yellow", on: "page", as: "surface", maxChange: 0.1 },
      warnLabel: { color: "ink", prefer: "white", on: "warn", as: "text" },
    },
  });
  try {
    const { values } = ui.resolve({ surfaces: { page: "#ffffff" } });
    assert.deepEqual([...values.sendLabel.rgb], [255, 255, 255]);
    assert.deepEqual([...values.warn.rgb], [255, 208, 0]);
    assert.deepEqual([...values.warnLabel.rgb], [16, 16, 18]);
  } finally { ui.dispose(); }
});
