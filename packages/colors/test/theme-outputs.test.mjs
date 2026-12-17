import assert from "node:assert/strict";
import test from "node:test";
import { compileProgramWire, createColors, pixelGrid } from "../index.js";
import { ColorPixelGrid } from "../pkg/labcolors.js";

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

test("a portable theme places hidden text and its shared paint by name", async () => {
  const ui = await createColors({
    surfaces: {paper: "#000000", card: "#000000"},
    palette: {ink: fixed("#ffffff")},
    tokens: {
      line: {on: "paper", color: "ink", as: "text"}, caption: "line",
      mark: {on: "card", paint: "line"}, unused: {on: "card", color: "ink", as: "text"},
    },
    outputs: ["mark"],
  });
  try {
    const {bytes, inputs, outputs, placements} = ui.encode();
    assert.deepEqual(outputs.map(({name}) => name), ["mark"]);
    assert.deepEqual(Object.keys(placements).sort(), ["caption", "line", "mark"]);
    assert.equal(placements.caption, placements.line);
    assert.notEqual(placements.mark, placements.line);
    assert.equal(placements.mark, outputs[0].occurrence);

    const runtime = compileProgramWire(bytes, 1);
    const grid = new ColorPixelGrid(0, 0, 2, 1);
    const left = grid.rectangle(0, 0, 1, 1), right = grid.rectangle(1, 0, 1, 1);
    const planes = {paper: grid.rgba8(Uint8Array.of(0,0,0,255, 255,255,255,255)),
      card: grid.rgba8(Uint8Array.of(255,255,255,255, 0,0,0,255))};
    try {
      for (const [revision, area, state] of [[1n, left, "ready"], [2n, right, "unsatisfied"]]) {
        const scene = grid.observation(new Uint8Array(3 * inputs.length));
        try {
          inputs.forEach(({name}, index) => scene.bind(index, planes[name]));
          scene.place(placements.caption, area);
          scene.place(placements.mark, right);
          const snapshot = scene.update(runtime, revision);
          try {
            assert.equal(snapshot.state, state);
            if (state === "ready") assert.equal(snapshot.outputCount(), 1);
          } finally { snapshot.free(); }
        } finally { scene.free(); }
      }
    } finally {
      planes.paper.free(); planes.card.free(); left.free(); right.free(); grid.free(); runtime.free();
    }
  } finally { ui.dispose(); }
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

test("a registered scrim preserves one authored reference across the occupied title pixels", async () => {
  const grid = pixelGrid({width: 3, height: 1});
  const paper = grid.surface(Uint8Array.of(255,255,255,255, 255,255,255,255, 255,255,255,255));
  const title = grid.mask(Uint8Array.of(255, 255, 0));
  const ink = async (reference, policy = {}) => {
    const ui = await createColors({
      surfaces: {paper: "#ffffff"}, materials: {scrim: reference},
      palette: {black: fixed("#000000"), ink: {color: "#ffffff", domain: "neutral"}},
      tokens: {
        glass: {color: "black", on: "paper", as: "surface", opacity: "scrim"},
        title: {color: "ink", on: "glass", as: "text", ...policy},
      }, outputs: ["title"],
    });
    try {
      const at = value => ui.resolve({surfaces: {paper}, placements: {title},
        materials: {scrim: typeof value === "number" ? value : grid.coverage(Uint8Array.from(value))}});
      // Uniform coverage on the letters agrees with the same scalar; the gap has alpha 0.
      assert.deepEqual(at([239,239,0]).values.title.rgb, at(239/255).values.title.rgb);
      return at([239,223,0]);
    } finally { ui.dispose(); }
  };
  const faint = await ink(.09), strong = await ink(.87);
  assert.ok(faint.values.title.rgb[0] < strong.values.title.rgb[0]);
  const tone = await ink(.6, {tone: {curve: [[0,.8],[1,.2]]}});
  const character = await ink(.6, {character: {strength: 0, at: "#e0e0e0"}});
  assert.notDeepEqual(tone.values.title.rgb, character.values.title.rgb);
});
