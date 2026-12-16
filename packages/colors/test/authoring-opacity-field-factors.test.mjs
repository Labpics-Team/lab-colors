import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import test from "node:test";
import init, {colors, compileProgramWire} from "../index.js";
import {analyzeMaterialField, expandMaterialField} from "../authoring-material-field.js";

await init({module_or_path:readFileSync(new URL("../pkg/labcolors_bg.wasm", import.meta.url))});

test("one coordinate replaces only the bound factors in each portable physical row", () => {
  const paper = {kind:"input", id:"paper"};
  const phase = {id:"phase"}, fading = {id:"fading"}, flat = {id:"flat"};
  const scalar = {id:"opacity"}, chosen = {reference:0.8, choices:{alternatives:[1]}};
  const factors = [scalar, phase, 0.5, chosen, fading, phase, flat];
  const ink = {kind:"use", role:{adaptive:false}, against:paper, policy:{opacity:factors}};
  const title = {kind:"use", role:{adaptive:false}, against:ink, policy:{opacity:1}};
  const nodes = [paper, ink, title], outputs = [{name:"title", node:title}];
  const field = {opacities:{phase:"direct", fading:"complement", flat:{from:0.3,to:0.3}}};
  const layout = analyzeMaterialField(nodes, [], outputs, field, {operation:"encode"});
  assert.deepEqual(layout.direct.get(ink).map(({index,name}) => [index,name]),
    [[1,"phase"],[4,"fading"],[5,"phase"],[6,"flat"]]);
  for (const node of expandMaterialField(nodes, [], outputs, layout).nodes) {
    if (node.role !== ink.role) continue;
    const k = node.materialByte;
    assert.deepEqual(node.policy.opacity, [scalar,k/255,0.5,chosen,(255-k)/255,k/255,0.3]);
    assert.strictEqual(node.policy.opacity[0], scalar);
    assert.strictEqual(node.policy.opacity[3], chosen);
  }
  assert.deepEqual(ink.policy.opacity, factors);
});

test("a shared byte coordinate has the same failures as the scalar product at that byte", async () => {
  const c = colors(), paper = c.surface("paper");
  const a = c.opacity("a", 0), b = c.opacity("b", 1), strength = c.opacity("strength", 1);
  const film = c.fixed("film", "#ffffff").on(paper, {opacity:[a,strength,b]});
  const title = c.fixed("title", "#909090").on(film, {contrast:"wcag22-text"});
  const materialField = {kind:"unorm8",coordinate:"height",opacities:{a:"direct",b:"complement"}};
  const scalar = colors();
  const layer = scalar.fixed("film", "#ffffff").on(scalar.surface("paper"), {opacity:scalar.opacity("fraction",0)});
  const shadow = scalar.fixed("title", "#909090").on(layer, {contrast:"wcag22-text"});
  const point = await scalar.compile({title:shadow});
  try {
    for (const strengthValue of [0.1,1]) {
      const failed = new Set();
      for (let k = 0; k < 256; k++) {
        const opacity = (k / 255) * strengthValue * ((255 - k) / 255);
        if (point.resolve({paper:"#000000",fraction:opacity}).state === "conflict") failed.add(k);
      }
      assert.equal(failed.size !== 0, strengthValue === 1);
      assert.ok(!failed.has(0) && !failed.has(255));
      for (const encoding of [undefined, "compact"]) {
        const wire = c.encode({title}, {materialField,encoding});
        assert.deepEqual(wire.opacities.map(({name})=>name), ["strength"]);
        const runtime = compileProgramWire(wire.bytes, 1);
        try {
          const frame = runtime.updateObserved(1n, Uint32Array.of(1), new Uint8Array(3), 1,
            Float64Array.of(wire.opacities[0].port,strengthValue));
          try { assert.equal(frame.state, failed.size ? "unsatisfied" : "ready"); }
          finally { frame.free(); }
        } finally { runtime.free(); }
      }
    }
  } finally { point.dispose(); }
});
