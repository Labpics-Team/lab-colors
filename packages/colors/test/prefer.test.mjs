import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import init, { compileProgramWire, createColors, evaluateWcag22 } from "../index.js";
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

test("a preference cannot add an unapproved ink to a closed palette", async () => {
  const approved = ["#ddddee", "#eeeedd"];
  for (const white of ["#ffffff", approved[0]]) {
    const ui = await createColors({
      surfaces: { page: "#000000" },
      palette: { ink: { color: approved[1], domain: { palette: approved } }, white },
      tokens: { label: { color: "ink", on: "page", as: "text", prefer: "white" } },
    });
    try {
      const { values } = ui.resolve();
      assert.equal(hex(values.label.rgb), approved.includes(white) ? white : approved[1]);
    } finally { ui.dispose(); }
  }
});

test("an unavailable label cannot starve other preferences on the same card", async () => {
  const tokens = {
    card: { color: "paper", on: "page", as: "surface", tone: { layers: [
      ["#ffffff", "#f7f8fa"], ["#101012", "#1c1c1e"],
    ] } },
    warn: { color: "yellow", on: "card", as: "surface" },
    warnLabel: { color: "ink", on: "warn", as: "text", prefer: "white" },
    send: { color: "green", on: "card", as: "surface" },
    sendLabel: { color: "ink", on: "send", as: "text", prefer: "white" },
  };
  for (const order of [tokens, Object.fromEntries(Object.entries(tokens).reverse())]) {
    const ui = await createColors({
      surfaces: { page: "#ffffff" },
      palette: { paper: "#ffffff", ink: "#101012", white: "#ffffff", yellow: "#ffd000", green: "#34c759" },
      tokens: order,
    });
    try {
      for (const page of ["#ffffff", "#101012"]) {
        const { values } = ui.resolve({ surfaces: { page } });
        assert.deepEqual(values.warn.rgb, rgb("#ffd000"));
        assert.ok(reads(values.warnLabel.rgb, values.warn.rgb));
        assert.deepEqual(values.sendLabel.rgb, rgb("#ffffff"), page);
        assert.ok(reads(values.sendLabel.rgb, values.send.rgb));
      }
    } finally { ui.dispose(); }
  }
});

test("a preferred paint follows a palette edit even when no token paints it", async () => {
  const ui = await createColors({
    surfaces: { page: "#000000" },
    palette: { ink: "#777777", light: { color: "#ffffff", input: true } },
    tokens: { label: { color: "ink", on: "page", as: "text", prefer: "light" } },
  });
  try {
    assert.ok(ui.encode().anchors.light.length > 0);
    assert.deepEqual(ui.resolve().values.label.rgb, rgb("#ffffff"));
    const amber = ui.resolve({ palette: { light: "#ffd000" } });
    assert.equal(amber.ok, true);
    assert.deepEqual(amber.values.label.rgb, rgb("#ffd000"));
    assert.deepEqual(ui.resolve({ palette: { light: "#ffffff" } }).values.label.rgb, rgb("#ffffff"));
    assert.deepEqual(ui.resolve().values.label.rgb, rgb("#ffffff"));
    const wire = ui.encode(), runtime = compileProgramWire(wire.bytes, 1);
    let snapshot, edited;
    try {
      edited = runtime.withAnchors(Uint32Array.from(wire.anchors.light), Uint8Array.from(wire.anchors.light.flatMap(() => [255, 208, 0])));
      snapshot = edited.updateObserved(1n, Uint32Array.of(wire.inputs[0].port), Uint8Array.of(0, 0, 0), 1);
      assert.equal(snapshot.state, "ready");
      const {slot} = wire.outputs.find(({name}) => name === "label");
      const outputs = new Map(Array.from({length: snapshot.outputCount()}, (_, i) => [snapshot.outputSlot(i), Array.from(snapshot.outputRgb(i))]));
      assert.deepEqual(outputs.get(slot), rgb("#ffd000"));
    } finally { snapshot?.free(); edited?.free(); runtime.free(); }
  } finally { ui.dispose(); }
});

test("a shared ink can still move a ground seen through a second application", async () => {
  const ui = await createColors({
    surfaces: { page: "#ffffff" },
    materials: { cover: 1 },
    palette: {
      paper: { color: "#ffffff", domain: { palette: ["#000000", "#ffffff"] } },
      black: "#000000", ink: "#101012", white: "#ffffff",
    },
    tokens: {
      card: { color: "paper", on: "page", as: "surface", maxChange: 2 },
      tile: { color: "black", on: "page", as: "surface", maxChange: 0 },
      film: { paint: "tile", on: "card", opacity: "cover" },
      label: { color: "ink", on: ["tile", "film"], as: "text", prefer: "white" },
    },
  });
  try {
    for (const cover of [1, 0.35, 1]) {
      const { ok, values } = ui.resolve({ materials: { cover } });
      assert.ok(ok, `cover ${cover}`);
      const { card, tile, film, label } = values;
      assert.deepEqual(card.rgb, rgb(cover === 1 ? "#ffffff" : "#000000"));
      assert.deepEqual(film.rgb, tile.rgb);
      assert.deepEqual(label.rgb, rgb("#ffffff"));
      assert.ok(reads(label.rgb, tile.rgb));
      assert.ok(reads(label.rgb, card.rgb.map((c, i) => Math.round(c + cover * (film.rgb[i] - c)))));
    }
  } finally { ui.dispose(); }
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
