import assert from "node:assert/strict";
import test from "node:test";
import { createColors, pixelGrid } from "../index.js";

const fixed = color => ({color, fixed: true});
const declaration = {
  surfaces: {paper: "#ffffff"},
  palette: {ink: fixed("#000000"), mark: fixed("#ff0000"), extra: {...fixed("#808080"), input: true}},
  tokens: {
    line: {color: "ink", on: "paper", as: "text"},
    mark: {color: "mark", on: "line", as: "decorative"},
    unused: {color: "extra", on: "paper", as: "decorative"},
  },
};

test("one named output keeps the physical placement of its hidden text requirement", async () => {
  const ui = await createColors({...declaration, outputs: ["mark"]});
  try {
    const grid = pixelGrid({width: 2, height: 1});
    const paper = grid.surface(Uint8Array.of(255,255,255,255, 0,0,0,255));
    const white = grid.mask(Uint8Array.of(255, 0)), black = grid.mask(Uint8Array.of(0, 255));
    const at = placements => ui.resolve({surfaces: {paper}, placements, palette: {extra: "#cccccc"}});
    assert.deepEqual(ui.encode().outputs.map(({name}) => name), ["mark"]);
    assert.deepEqual(ui.encode().anchors.extra, []);
    const accepted = at({line: white});
    assert.equal(accepted.ok, true);
    assert.deepEqual(Object.keys(accepted.values), ["mark"]);
    assert.deepEqual(Object.keys(accepted.css), ["--mark"]);
    assert.equal(at({line: black}).ok, false);
    assert.throws(() => at({unused: black}), {code: "color_foreign_reference"});
  } finally { ui.dispose(); }
  for (const outputs of [[], ["mark", "mark"], ["missing"]]) {
    await assert.rejects(createColors({...declaration, outputs}), {code: "color_invalid_definition"});
  }
});

test("the named observed material samples the coat at each occupied letter", async () => {
  const ui = await createColors({
    surfaces: {photo: "#ffffff"}, materials: {scrim: .5},
    palette: {black: fixed("#000000"), white: fixed("#ffffff")},
    tokens: {
      glass: {color: "black", on: "photo", as: "surface", opacity: "scrim"},
      title: {color: "white", on: "glass", as: "text"},
    }, outputs: ["title"],
  });
  try {
    const grid = pixelGrid({width: 2, height: 1});
    const photo = grid.surface(Uint8Array.of(255,255,255,255, 255,255,255,255));
    const scrim = grid.coverage(Uint8Array.of(255,0));
    const at = glyph => ui.resolve({surfaces: {photo}, materials: {scrim}, placements: {title: grid.mask(glyph)}});
    const dark = at(Uint8Array.of(255, 0));
    assert.equal(dark.ok, true);
    assert.deepEqual(Object.keys(dark.values), ["title"]);
    assert.equal(at(Uint8Array.of(0, 255)).ok, false);
  } finally { ui.dispose(); }
});
