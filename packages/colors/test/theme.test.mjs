import assert from "node:assert/strict";
import test from "node:test";
import { compileColorProgram } from "../pkg/labcolors.js";
import { ProgramWireBuilderV3 } from "../program-wire/abi-v3.js";
import { createColors, colorFamily, colors, compileProgramWire, evaluateWcag22, init, pixelGrid } from "../index.js";
import { oklab } from "./helpers/oklab.mjs";
import { WCAG22_SC143_TEXT_DEFAULT_V1 } from "../program-wire/abi-v3.js";

const hex = rgb => "#" + Buffer.from(rgb).toString("hex");
const composite = (paint, backdrop) => paint.rgb.map((v,i)=>Math.round(backdrop[i]+paint.opacity*(v-backdrop[i])));
const readable = (ink, bg) => assert.equal(evaluateWcag22(hex(composite(ink,bg)), hex(bg), "sc-1.4.3-text-default").decision,"pass");

test("named surface inputs use only the current scene, like an unreferenced Core program", async () => {
  const policy = {character:{strength:0.12}};
  const c = colors();
  const paper = c.surface("paper");
  const ink = c.role("brand", "#0067f4", {prefer:"pigment"});
  const label = ink.on(paper, {...policy, contrast:"wcag22-text"});
  const direct = await c.compile({label});
  const ui = await createColors({surfaces:["paper","unused"], palette:{brand:"#0067f4"},
    tokens:{label:{color:"brand", on:"paper", as:"text", ...policy}}});
  try {
    assert.deepEqual(ui.encode().bytes, c.encode({label}).bytes);
    assert.deepEqual(ui.resolve().frame.diagnostics, [{kind:"unknown-input", input:"paper"}]);
    assert.throws(() => ui.cleaner({surfaces:{paper:"#333333"}},
      {reference:"authored", draw:() => { throw new Error("unexpected renderer"); }}), /requires an authored reference/);
    for (const background of ["#646464","#ffffff","#303030","#646464"]) {
      const actual = ui.resolve({surfaces:{paper:background}});
      assert.equal(actual.ok, true);
      assert.deepEqual(actual.values.label.rgb, direct.resolve({paper:background}).values.label.rgb);
    }
  } finally { ui.dispose(); direct.dispose(); }
});

test("actual-surface orders and numeric separation need only their visible uses", async () => {
  const definition = {surfaces:["paper","aside"], palette:{dark:{color:"#000000",fixed:true},gray:{color:"#777777",fixed:true}},
    tokens:{strong:{color:"dark",on:"paper",as:"decorative"}, weak:{color:"gray",on:"aside",as:"decorative",separation:[0,1]}}};
  const ordered = await createColors({...definition, lightness:[["strong","weak"]], contrastOrder:[["strong","weak"]]});
  try {
    assert.equal(ordered.resolve({surfaces:{paper:"#ffffff",aside:"#ffffff"}}).ok, true);
    assert.equal(ordered.resolve({surfaces:{paper:"#000000",aside:"#ffffff"}}).frame.state, "conflict");
  } finally { ordered.dispose(); }
  for (const [relation, message] of [["distinct", /jnd range or reference surface colors/], ["hierarchy", /authored reference/]]) {
    await assert.rejects(createColors({...definition, [relation]:[["strong","weak"]]}), message);
  }
  for (const policy of [{tone:"reference"}, {separation:{reference:[0.5,1]}}]) {
    await assert.rejects(createColors({...definition, palette:{...definition.palette, dark:"#000000"}, tokens:{...definition.tokens,
      strong:{...definition.tokens.strong,...policy}}}), /authored reference/);
  }
  await assert.rejects(createColors({...definition,surfaces:["paper","paper"]}), /duplicate input/);
});

test("selected material outputs preserve the constraints above their coatings and the portable scalar", async () => {
  const definition = {surfaces:{paper:"#000000", other:"#ffffff"},
    palette:{white:{color:"#ffffff",fixed:true}}, materials:{shape:.2, strength:{preferred:1, alternatives:[.5,0]}},
    tokens:{
      coat:{color:"white",on:"paper",as:"surface",opacity:["shape","strength"]},
      title:{color:"white",on:"coat",as:"text"}, toString:"title",
      unrelated:{color:"white",on:"other",as:"text"},
    }};
  for (const outputs of [["strength"],["toString","strength"]]) {
    const ui = await createColors({...definition, outputs});
    const wire = ui.encode();
    const runtime = compileProgramWire(wire.bytes, 1);
    try {
      assert.deepEqual(wire.outputs.map(({name}) => name), outputs.filter(name => name !== "strength"));
      assert.deepEqual(Object.keys(wire.placements).sort(), ["coat", "title", "toString"]);
      assert.equal(wire.placements.toString, wire.placements.title);
      const [{name,slot}] = wire.materialOutputs;
      assert.equal(name, "strength");
      assert.deepEqual(wire.inputs.map(({name}) => name), ["paper"]);
      for (const [shape, expected] of [[.2,1],[.8,.5],[1,0]]) {
        const result = ui.resolve({materials:{shape}});
        assert.equal(result.ok, true);
        assert.deepEqual(result.materials, {strength:expected});
        assert.equal(result.materials, result.frame.materials);
        assert.equal(result.css["--strength"], String(expected));
        assert.deepEqual(Object.keys(result.values), wire.outputs.map(({name}) => name));
        const snap = runtime.updateObserved(BigInt(Math.round(shape*10)), new Uint32Array([1]), new Uint8Array(3), 1,
          Float64Array.of(wire.opacities[0].port,shape));
        try {
          const table = snap.copyOutputTable();
          const index = Array.from({length:table.length/5}, (_,row) => row*5).find(i => table[i] === slot);
          assert.equal(table[index+4], expected);
        } finally { snap.free(); }
      }
    } finally { runtime.free(); ui.dispose(); }
  }
  await assert.rejects(createColors({...definition,outputs:["shape"]}), /observed input/);
  await assert.rejects(createColors({...definition,materials:{...definition.materials, unused:{preferred:1,alternatives:[0]}},
    outputs:["unused"]}), /no declared application/);
});

test("a scalar output respects another application of its shared adaptive paint in either declaration order", async () => {
  const uses = {
    original:{color:"pigment",on:"paper",as:"surface"},
    selected:{paint:"original",on:"paper",opacity:"strength"},
    linked:{paint:"original",on:"other",as:"text"},
    unrelated:{color:"pigment",on:"independent",as:"text"},
  };
  for (const tokens of [uses, Object.fromEntries(Object.entries(uses).reverse())]) {
    const ui = await createColors({surfaces:{paper:"#000000",other:"#ffffff",independent:"#ffffff"},
      palette:{pigment:{color:"#ffffff",domain:{palette:["#ffffff"]}}},
      materials:{strength:{preferred:.5,alternatives:[1]}},tokens,outputs:["strength"]});
    try {
      assert.deepEqual(new Set(ui.encode().inputs.map(({name}) => name)), new Set(["paper","other"]));
      assert.equal(ui.resolve().frame.state, "conflict");
      const accepted = ui.resolve({surfaces:{other:"#000000"}});
      assert.equal(accepted.ok, true);
      assert.deepEqual(accepted.materials, {strength:.5});
    } finally { ui.dispose(); }
  }
});

test("enhanced text uses the declared size and the composited paint", async () => {
  await init();
  const passes = async (usage, opacity) => {
    const ui = await createColors({
      surfaces: {paper: "#ffffff"}, palette: {ink: {color: "#000000", fixed: true}},
      tokens: {caption: {color: "ink", on: "paper", opacity, ...usage}},
    });
    try {
      return ui.resolve().ok;
    } finally {
      ui.dispose();
    }
  };
  // At 137/255 the reference is #767676. Raster emission also admits #797979.
  const large = "sc-1.4.6-text-large-scale";
  assert.equal(evaluateWcag22("#767676", "#ffffff", large).decision, "pass");
  assert.equal(evaluateWcag22("#797979", "#ffffff", large).decision, "fail");
  for (const usage of [{as: "text"}, {as: "text", large: true, strict: true}]) {
    assert.equal(await passes(usage, 137 / 255), false);
    assert.equal(await passes(usage, 139 / 255), false);
    assert.equal(await passes(usage, 140 / 255), true);
  }
  assert.equal(await passes({as: "text", strict: true}, 140 / 255), false);
  assert.equal(await passes({as: "text", strict: true}, 169 / 255), true);
  await assert.rejects(createColors({surfaces: {paper: "#ffffff"}, palette: {ink: {color: "#000000", fixed: true}},
    tokens: {caption: {color: "ink", on: "paper", as: "large-text"}}}), {path: "tokens.caption.as"});
  await assert.rejects(createColors({surfaces: {paper: "#ffffff"}, palette: {ink: {color: "#000000", fixed: true}},
    tokens: {caption: {color: "ink", on: "paper", as: "surface", large: true}}}), {path: "tokens.caption.as"});
});

test("one named declaration checks complete gradients and observed surface pixels", async () => {
  const ui = await createColors({surfaces:{paper:"#ffffff"}, palette:{ink:{color:"#000000",fixed:true}},
    tokens:{label:{on:"paper",color:"ink",as:"text"},caption:"label"}});
  try {
    const field = {kind:"linear-srgb8", stops:[{at:0,color:"#eeeeee"},{at:.45,color:"#ffffff"},{at:1,color:"#dddddd"}]};
    const modeled = ui.resolve({surfaces:{paper:field}});
    assert.equal(modeled.ok, false);
    assert.equal(modeled.frame.state, "modeled");
    assert.equal(modeled.frame.coverage.model, "complete");
    assert.equal(modeled.frame.coverage.rendering, "unknown");
    assert.equal(modeled.frame.field.domain, "whole-field");
    const grid = pixelGrid({width:2,height:1});
    const paper = grid.surface(Uint8Array.of(255,255,255,255, 239,238,237,255));
    const observed = ui.resolve({surfaces:{paper}});
    assert.equal(observed.ok, true);
    assert.equal(observed.frame.scope, "observed-pixels");
    assert.equal(observed.frame.context.paper, paper);
    assert.deepEqual(Object.keys(observed.css), ["--label", "--caption"]);
    const patched = paper.patch({x:1,y:0,width:1,height:1}, Uint8Array.of(0,0,0,255));
    const failure = ui.resolve({surfaces:{paper:patched}});
    assert.equal(failure.ok, false);
    assert.ok(failure.frame.diagnostics.some(d => d.pixelWitness?.x === 1));
    const white = grid.mask(Uint8Array.of(255,0)), black = grid.mask(Uint8Array.of(0,255));
    const at = placements => ui.resolve({surfaces:{paper:patched},placements});
    const visible = at({caption:white});
    assert.equal(visible.ok, true);
    assert.equal(visible.frame.scope, "observed-pixel-areas");
    assert.equal(visible.frame.placements[0].area, white);
    assert.equal(visible.values.label, visible.values.caption);
    assert.ok(at({label:black}).frame.diagnostics.some(d => d.pixelWitness?.x === 1));
    assert.throws(() => at({label:white,caption:black}), {code:"color_invalid_context"});
    assert.throws(() => at({wrong:white}), {code:"color_invalid_context"});
    const other = pixelGrid({width:2,height:1});
    assert.throws(() => at({label:other.mask(Uint8Array.of(255,0))}), {code:"color_unsupported_context"});
  } finally { ui.dispose(); }
});

// Real Lab UI light-mode accent anchors (labui 0f3ec59, packages/colors/labui.config.json).
function definition() {
  const tokens = {};
  for (const name of ["brand","danger","warning","success"]) {
    tokens[name] = {color:name,on:"canvas", as:"surface"};
    tokens[name+"Label"] = {color:"ink",on:name,as:"text"};
  }
  tokens.warningTint = {color:"warning",on:"canvas", as:"surface",opacity:.122};
  tokens.warningTintLabel = {color:"warning",on:"warningTint",as:"text"};
  tokens.warningAlias = "warning";
  return {
    surfaces:{canvas:"#ffffff"},
    palette:{ink:"#101010",brand:{color:"#007aff",input:true},danger:"#ff3b30",warning:"#ffa100",success:"#34c759"},
    tokens,distinct:[["brand","danger","warning","success"]],
  };
}

test("one palette yields linked Lab UI badges, readable labels, a tint and aliases", async () => {
  const d=definition(), ui=await createColors(d);
  try {
    const light=ui.resolve(), dark=ui.resolve({surfaces:{canvas:"#181818"}});
    for (const frame of [light,dark]) {
      assert.equal(frame.ok,true);
      assert.equal(frame.values.warningAlias,frame.values.warning);
      for (const name of ["brand","danger","warning","success"]) {
        const fill=composite(frame.values[name],frame.frame.context.canvas);
        readable(frame.values[name+"Label"],fill);
      }
      const tint=composite(frame.values.warningTint,frame.frame.context.canvas);
      readable(frame.values.warningTintLabel,tint);
      assert.equal(frame.css["--warning"],frame.values.warning.css);
      assert.ok(Object.isFrozen(frame.css));
      assert.ok(Object.isFrozen(frame.values));
    }
    const edited=ui.resolve({palette:{brand:"#8855dd"}});
    assert.equal(edited.ok,true);
    assert.notDeepEqual(edited.values.brand.rgb,light.values.brand.rgb);
    assert.deepEqual(ui.resolve().css,light.css,"static calculations cannot inherit a previous rebrand");
    // Encoding has the same source graph for an independently loaded native runtime.
    const wire=ui.encode(), runtime=compileProgramWire(wire.bytes,1);
    let snap;
    try {
      assert.deepEqual(wire.inputs.map(i=>i.name),["canvas"]);
      snap=runtime.updateObserved(1n,Uint32Array.of(1),Uint8Array.of(255,255,255),1);
      assert.equal(snap.state,"ready");
      const rgbBySlot=new Map(Array.from({length:snap.outputCount()},(_,i)=>[snap.outputSlot(i),Array.from(snap.outputRgb(i))]));
      for (const {name,slot} of wire.outputs) assert.deepEqual(rgbBySlot.get(slot),light.values[name].rgb,name);
    } finally {snap?.free();runtime.free();}
  } finally {ui.dispose();}
});

test("sharing a text paint cannot silently discard readability, but a different purpose is explicit",async()=>{
  const base={
    surfaces:{paper:"#ffffff",card:"#000000"},
    palette:{ink:{color:"#000000",fixed:true}},
    tokens:{label:{color:"ink",on:"paper",as:"text"},copy:{paint:"label",on:"card"}},
  };
  const theme=await createColors(base);
  try {
    const result=theme.resolve();
    assert.equal(result.ok,false);
    assert.ok(result.frame.diagnostics.some(x=>x.requirement==="contrast"&&x.outputs.includes("copy")));
    assert.equal("css" in result,false);
  }finally{theme.dispose();}
  const explicit=await createColors({...base,tokens:{...base.tokens,copy:{...base.tokens.copy,as:"decorative"}}});
  try {const f=explicit.resolve();assert.equal(f.ok,true);assert.deepEqual(f.values.label.rgb,f.values.copy.rgb);}
  finally{explicit.dispose();}
});

test("a component can take a complete theme patch with declared inputs it never paints", async () => {
  const ui = await createColors({
    surfaces: {page:"#ffffff", rail:"#f0f0f0"},
    palette: {ink:"#000000", brand:{color:"#007aff", input:true}},
    materials: {film:0.7},
    tokens: {label:{color:"ink", on:"page", as:"text"}},
  });
  try {
    const patch = {surfaces:{page:"#121212", rail:"#111111"}, palette:{brand:"#8855dd"}, materials:{film:0.5}};
    const expected = ui.resolve({surfaces:{page:"#121212"}});
    assert.equal(expected.ok, true);
    assert.deepEqual(ui.resolve(patch).css, expected.css);
    assert.deepEqual(ui.encode().inputs.map(input => input.name), ["page"]);
    assert.throws(() => ui.resolve({materials:{film:2}}), {code:"color_invalid_context"});
    assert.throws(() => ui.resolve({surfaces:{raill:"#000000"}}), {code:"color_invalid_context"});
    assert.throws(() => ui.resolve({surfaces:{rail:"wrong"}}));
    assert.throws(() => ui.resolve({palette:{brand:"wrong"}}));
  } finally { ui.dispose(); }
});

test("an adaptive pigment keeps its identity before the material is applied to the actual surface", async () => {
  const ui = await createColors({
    surfaces: ["paper"],
    palette: { ink: {color: "#808080", input: true, shift: 0} },
    materials: {strength: 1},
    tokens: {
      film: {color: "ink", on: "paper", as: "surface", opacity: [0.5, "strength"]},
      copy: {paint: "film", on: "paper", opacity: 0.25},
    },
  });
  try {
    for (const paper of ["#5577aa", "#d04080"]) {
      for (const strength of [0, 0.5, 1]) {
        for (const ink of [[128,128,128], [19,93,117]]) {
          const frame = ui.resolve({surfaces: {paper}, palette: {ink}, materials: {strength}});
          assert.equal(frame.ok, true);
          assert.deepEqual(frame.values.film.rgb, ink);
          assert.deepEqual(frame.values.copy.rgb, ink);
          assert.equal(frame.values.film.opacity, 0.5 * strength);
          assert.equal(frame.values.copy.opacity, 0.25);
        }
      }
    }
  } finally { ui.dispose(); }
});

test("a material reads the actual backdrop for tone and keeps contrast on its visible text", async () => {
  const ui = await createColors({
    surfaces: ["paper"],
    palette: {ink: "#808080"},
    tokens: {label: {color: "ink", on: "paper", as: "text", opacity: 0.5,
      tone: {curve: [[0,0.75], [1,0.35]]}}},
  });
  try {
    const dark = ui.resolve({surfaces: {paper: "#000000"}});
    assert.equal(dark.ok, true);
    readable(dark.values.label, [0,0,0]);
    assert.equal(ui.resolve({surfaces: {paper: "#ffffff"}}).frame.state, "conflict");
  } finally { ui.dispose(); }
});

test("a translucent use can match a visible swatch or the pigment before mixing", async () => {
  const paper = [240, 212, 182];
  const swatch = [185, 193, 196];
  const brand = [19, 93, 117];
  const opacity = 0.238;
  const application = {color: "brand", on: "paper", as: "surface", opacity};
  const declaration = {
    surfaces: ["paper"],
    palette: {brand: {color: swatch, input: true, shift: 0}},
    tokens: {film: {...application, match: "visible"}, pigment: {...application, match: "pigment"}},
  };
  const ui = await createColors(declaration);
  try {
    const actual = ui.resolve({surfaces: {paper}});
    assert.equal(actual.ok, true);
    assert.deepEqual(composite(actual.values.film, paper), swatch);
    assert.deepEqual(actual.values.pigment.rgb, swatch);
    const unreachable = ui.resolve({surfaces: {paper}, palette: {brand}});
    assert.equal(unreachable.frame.state, "conflict");
  } finally { ui.dispose(); }

  const reference = await createColors({...declaration, surfaces: {paper},
    palette: {brand: {color: brand, shift: 0}}, tokens: {film: {...application, match: "visible"}}});
  try {
    const approved = composite({rgb: brand, opacity}, paper);
    for (const ground of [paper, [245, 217, 187]]) {
      const actual = reference.resolve({surfaces: {paper: ground}});
      assert.equal(actual.ok, true);
      assert.deepEqual(composite(actual.values.film, ground), approved);
    }
  } finally { reference.dispose(); }
});

test("a visible film follows the rebranded character at its authored tone", async () => {
  const paper = [240, 212, 182];
  const film = {color: "brand", on: "paper", as: "surface", opacity: 0.238,
    match: "visible", tone: {curve: [[0, 0.16], [1, 0.9]]}};
  // On this paper these coatings can show a neutral, a muted or a full tint of either brand.
  const coatings = ["#308aea", "#208cf0", "#0090ff", "#5084c0", "#ff5000"];
  const ui = await createColors({surfaces: ["paper"],
    palette: {brand: {color: "#135d75", input: true, domain: {palette: coatings}}},
    tokens: {muted: {...film, character: {strength: 0.15}}, full: film}});
  try {
    for (const [brand, muted, full] of [
      ["#135d75", "#bec3c4", "#b7c4c7"],
      ["#c57121", "#cac1b8", "#f4b58b"],
    ]) {
      const actual = ui.resolve({surfaces: {paper}, palette: {brand}});
      assert.equal(actual.ok, true);
      assert.equal(hex(composite(actual.values.muted, paper)), muted);
      assert.equal(hex(composite(actual.values.full, paper)), full);
    }
  } finally { ui.dispose(); }
});

test("moving a translucent pigment to another part of the same image changes its local tone", async () => {
  const ui = await createColors({
    surfaces: ["paper"], palette: {ink: "#808080"}, materials: {coat: 1},
    tokens: {film: {color: "ink", on: "paper", as: "surface", opacity: "coat",
      tone: {curve: [[0, 0.8], [1, 0.3]]}}},
  });
  try {
    const grid = pixelGrid({width: 2, height: 1});
    const paper = grid.surface(Uint8Array.of(0, 0, 0, 255, 255, 255, 255, 255));
    for (const coat of [1, 0.999, 0.5]) {
      for (const [coverage, background] of [[[255, 0], "#000000"], [[0, 255], "#ffffff"]]) {
        const local = ui.resolve({surfaces: {paper}, materials: {coat},
          placements: {film: grid.mask(Uint8Array.from(coverage))}});
        const uniform = ui.resolve({surfaces: {paper: background}, materials: {coat}});
        assert.equal(local.ok, true);
        assert.deepEqual(local.values.film.rgb, uniform.values.film.rgb);
      }
    }
  } finally { ui.dispose(); }
});

test("palette colors always describe physical paint; observed and selected materials keep their meaning",async()=>{
  const source=[138,192,240], surface=[255,255,255];
  const d={
    surfaces:{page:surface},
    palette:{mark:{color:source,fixed:true},ink:"#000000"},
    materials:{film:.5,selection:{preferred:.6,alternatives:[.8]}},
    tokens:{mark:{color:"mark",on:"page", as:"surface",opacity:"film"},alt:{paint:"mark",on:"page",opacity:"selection"},
            label:{color:"ink",on:"alt",as:"text"}},
  };
  const theme=await createColors(d);
  source.fill(0);surface.fill(0);d.tokens.mark.opacity=1;
  try {
    const f=theme.resolve();
    assert.equal(f.ok,true);
    assert.deepEqual(f.values.mark.rgb,[138,192,240]);
    assert.deepEqual(composite(f.values.mark,f.frame.context.page),[197,224,248]);
    assert.equal(f.values.mark.opacity,.5);
    assert.deepEqual(f.values.mark.rgb,f.values.alt.rgb);
    const changed=theme.resolve({materials:{film:.25}});
    assert.equal(changed.ok,true);assert.equal(changed.values.mark.opacity,.25);
    assert.equal(theme.resolve().values.mark.opacity,.5);
    assert.throws(()=>theme.resolve({materials:{selection:.3}}),{code:"color_invalid_context"});
  }finally{theme.dispose();}
});

test("named declaration rejects cycles, unknown references, duplicate physical members and input/output collisions",async()=>{
  const base={surfaces:{page:"#ffffff"},palette:{ink:"#000000"}};
  for(const tokens of [
    {one:"two",two:"one"},
    {one:{color:"ink",on:"two", as:"surface"},two:{paint:"one",on:"page"}},
    {one:{color:"nik",on:"page", as:"surface"}},
    {one:{color:"ink",on:"pag", as:"surface"}},
    {page:{color:"ink",on:"page", as:"surface"}},
    {one:{color:"ink",on:"page",as:"tex"}},
    {one:{color:"ink",on:"page",as:"surface",match:"opaque"}},
    {one:{color:"ink",on:"page",as:"surface"},two:{paint:"one",on:"page",match:"visible"}},
  ]) await assert.rejects(createColors({...base,tokens}),{code:"color_invalid_definition"});
  await assert.rejects(createColors({...base,tokens:{one:{color:"ink",on:"page", as:"surface"},alias:"one"},distinct:[["one","alias"]]}),{code:"color_invalid_definition"});
  const f=await createColors({...base,tokens:{label:{color:"ink",on:"panel",as:"text"},panel:{color:"ink",on:"page", as:"surface"}}});
  try{assert.equal(f.resolve().ok,true);}finally{f.dispose();}
  assert.throws(()=>f.resolve(),{code:"color_disposed"});
});

test("a family declares all uses once, preserving purpose and stable source intent", async () => {
  const members = { brand: {color:"#007aff", input:true, fixed:true},
    warning: {color:"#ffa100", fixed:true}, danger: {color:"#ff3b30", fixed:true} };
  const variants = {
    "badge-fill-*": {on:"canvas", as:"surface"},
    "badge-label-*": {color:"ink", on:"badge-fill-*", as:"text"},
    "badge-tint-*": {paint:"badge-fill-*", on:"canvas", opacity:.122},
  };
  const family = colorFamily(members, variants, {distinct:["badge-fill-*"]});
  assert.equal(Object.keys(family.tokens).length,9);
  assert.equal(Object.keys(colorFamily({...members, success:"#34c759"},variants).tokens).length,12);
  const ui=await createColors({surfaces:{canvas:"#ffffff"},palette:{ink:"#101010"},tokens:{},families:[family]});
  try {
    const initial=ui.resolve();
    assert.equal(initial.ok,true);
    for(const name of Object.keys(members)) {
      readable(initial.values["badge-label-"+name], initial.values["badge-fill-"+name].rgb);
    }
    assert.throws(()=>ui.resolve({palette:{warning:"#ff3b30"}}),{code:"color_invalid_context"});
    const collision=ui.resolve({palette:{brand:"#ff3b30"}});
    assert.equal(collision.ok,false);
    assert.ok(collision.frame.diagnostics.some(x=>x.kind==="relation"));
    assert.deepEqual(ui.resolve().css,initial.css);
  } finally {ui.dispose();}
  await assert.rejects(createColors({surfaces:{canvas:"#ffffff"},palette:{ink:"#101010"},tokens:{},families:[family,family]}),{code:"color_invalid_definition"});
  assert.throws(()=>colorFamily(members,{"label":variants["badge-fill-*"]}),{code:"color_invalid_definition"});
  await assert.rejects(createColors({surfaces:{canvas:"#ffffff"},palette:{ink:"#101010"},tokens:{label:{color:"ink",on:"canvas"}}}),{code:"color_invalid_definition"});
});

test("the short theme vocabulary rejects removed names", async () => {
  const base = {surfaces: {page: "#ffffff"}, palette: {ink: "#000000"}};
  await assert.rejects(createColors({...base,
    tokens: {label: {color: "ink", on: "page", as: "text", maxChange: 0}}}), {path: "tokens.label.maxChange"});
  await assert.rejects(createColors({...base,
    palette: {ink: {color: "#000000", maxChange: 0}},
    tokens: {label: {color: "ink", on: "page", as: "text"}}}), {path: "palette.ink.maxChange"});
  const ui = await createColors({...base, tokens: {label: {color: "ink", on: "page", as: "text"}}});
  try {
    assert.equal("preferCleaner" in ui, false);
    assert.equal(typeof ui.cleaner, "function");
  } finally { ui.dispose(); }
});

test("a declaration error points to the bad reference or value, not a missing declaration", async () => {
  const label = {color: "ink", on: "page", as: "text"};
  const declare = token => createColors({surfaces: ["page"], palette: {ink: "#000000"}, tokens: {label: token}});
  await assert.rejects(declare({...label, on: "pgae"}), {path: "tokens.label.on", message: /pgae/});
  await assert.rejects(declare({...label, opacity: 10}), {path: "tokens.label.opacity", message: /0.*1/});
  const ui = await declare(label);
  try {
    for (const surfaces of [null, new Map(), []]) {
      assert.throws(() => ui.resolve({surfaces}), {code: "color_invalid_context", path: "update.surfaces"});
    }
  } finally { ui.dispose(); }
});

test("portable reference relations retain original paints across anchor updates", async () => {
  const ui=await createColors({surfaces:{canvas:"#ffffff"},palette:{
    first:{color:"#000000",fixed:true,input:true},second:{color:"#ff0000",fixed:true}},
    tokens:{a:{color:"first",on:"canvas",as:"surface"},b:{color:"second",on:"canvas",as:"surface"}},distinct:[["a","b"]]});
  const wire=ui.encode();
  ui.dispose();
  const build=refs=>new ProgramWireBuilderV3().source(1,[0,0,0]).source(2,[255,0,0])
    .fixedTarget(11,1).fixedTarget(12,2).surfaceInputPort(31).solidPaint(41,11).solidPaint(42,12)
    .inputSurface(51,31).pointOccurrence(61,41,51).pointOccurrence(62,42,51)
    .visiblePairSeparationHard(81,61,62).output(91,41).output(92,42)
    .composeReference([],[[31,[255,255,255]]],undefined,undefined,refs).finish();
  const runtime=compileColorProgram(build([[11,[0,0,0]],[12,[255,0,0]]]),1);
  let snapshot, edited;
  try {
    snapshot=runtime.updateObserved(1n,Uint32Array.of(1),Uint8Array.of(255,255,255),1);
    assert.equal(snapshot.state,"ready");
    snapshot.free();snapshot=undefined;
    edited=runtime.withAnchors(Uint32Array.of(11),Uint8Array.of(255,0,0));
    snapshot=edited.updateObserved(2n,Uint32Array.of(1),Uint8Array.of(255,255,255),1);
    assert.equal(snapshot.state,"unsatisfied");
  } finally {snapshot?.free();edited?.free();runtime.free();}
  for(const refs of [[[11,[0,0,0]]],[[11,[0,0,0]],[12,[0,0,0]]],[[11,[0,0,0]],[12,[255,0,0]],[13,[0,0,0]]]]) {
    assert.throws(()=>compileProgramWire(build(refs),1));
  }
  const portable=compileProgramWire(wire.bytes,1);portable.free();
});

const chroma = rgb => Math.hypot(...oklab(rgb).slice(1));
const hueDifference = (a,b) => {
  const x = oklab(a), y = oklab(b);
  return Math.abs(Math.atan2(Math.sin(Math.atan2(x[2],x[1])-Math.atan2(y[2],y[1])),
    Math.cos(Math.atan2(x[2],x[1])-Math.atan2(y[2],y[1])))*180/Math.PI);
};
const luminance = rgb => rgb.map(x=>x/255).map(x=>x<=.04045?x/12.92:((x+.055)/1.055)**2.4)
  .reduce((sum,x,i)=>sum+x*[.2126,.7152,.0722][i],0);

test("one authored chromatic character drives related text, icons and links across themes", async()=>{
  // Lab UI normal light anchors; Radix step 9 anchors from the public palette.
  for(const palette of [
    {blue:"#1f6ded",red:"#ff3b30",green:"#34c759",orange:"#ed6e00",indigo:"#5856d6"},
    {tomato:"#e54d2e",amber:"#ffc53d",grass:"#46a758",cyan:"#00a2c7",plum:"#ab4aba"},
  ]){
    const members=Object.fromEntries(Object.entries(palette).map(([name,color])=>[name,{color,fixed:true}]));
    const family=colorFamily(members,{
      "fill-*":{on:"canvas",as:"surface"},
      "label-*":{on:"fill-*",as:"text",character:{strength:.12,at:"#101012"}},
      "icon-*":{on:"fill-*",as:"graphic",character:{strength:.32,at:"#303030"}},
      "tint-*":{paint:"fill-*",on:"canvas",as:"surface",opacity:.12},
      "link-*":{on:"tint-*",as:"text",character:{strength:.7}},
    },{hierarchy:[["label-*","icon-*"]]});
    const ui=await createColors({surfaces:{canvas:"#ffffff"},palette:{},tokens:{},families:[family]});
    try{
      for(const canvas of [[255,255,255],[53,48,74],[242,234,222]]){
        const f=ui.resolve({surfaces:{canvas}});
        assert.equal(f.ok,true);
        for(const [name,source] of Object.entries(palette)){
          const fill=f.values["fill-"+name],label=f.values["label-"+name],icon=f.values["icon-"+name],link=f.values["link-"+name];
          assert.equal(hex(fill.rgb),source);
          readable(label,fill.rgb);
          readable(link,composite(f.values["tint-"+name],canvas));
          assert.equal(evaluateWcag22(hex(icon.rgb),hex(fill.rgb),"sc-1.4.11-graphical-object").decision,"pass");
          assert.equal(Math.sign(luminance(label.rgb)-luminance(fill.rgb)),Math.sign(luminance(icon.rgb)-luminance(fill.rgb)));
          assert.ok(Math.abs(luminance(label.rgb)-luminance(fill.rgb))>Math.abs(luminance(icon.rgb)-luminance(fill.rgb)));
          assert.ok(new Set(label.rgb).size>1, name);
          assert.ok(chroma(label.rgb)<chroma(fill.rgb)*.15,name);
          assert.ok(hueDifference(label.rgb,fill.rgb)<20,name);
          assert.ok(chroma(icon.rgb)>chroma(label.rgb),name);
        }
      }
    }finally{ui.dispose();}
  }
});

test("one chroma fraction follows the current brand through muted and achromatic rebrands", async () => {
  const ui = await createColors({
    surfaces: ["page"],
    palette: {brand: {color: "#1fc0ff", input: true, identity: {chroma: {relative: [2 / 3, 1]}}}, ink: "#222222"},
    tokens: {
      action: {color: "brand", on: "page", as: "ui", tone: {curve: [[0, 1], [.25, 1], [1, 0]]}},
      label: {color: "ink", on: "action", as: "text"},
    },
  });
  try {
    for (const brand of [[31, 192, 255], [170, 185, 192], [119, 119, 119]]) {
      for (const page of ["#16191e", "#f3f4f6"]) {
        const frame = ui.resolve({palette: {brand}, surfaces: {page}});
        assert.equal(frame.ok, true);
        const action = frame.values.action.rgb;
        if (new Set(brand).size === 1) {
          assert.equal(new Set(action).size, 1);
        } else {
          assert.ok(chroma(action) >= chroma(brand) * 2 / 3 - 1e-7);
          assert.ok(chroma(action) <= chroma(brand) + 1e-7);
        }
        assert.equal(evaluateWcag22(hex(action), page, "sc-1.4.11-graphical-object").decision, "pass");
        readable(frame.values.label, action);
      }
    }
  } finally { ui.dispose(); }
});

test("one approved pigment and sample carry a family across brand edits", async () => {
  const blue = "#0090ff", plum = "#ab4aba", ink = "#113264";
  const ui = await createColors({
    surfaces: {paper: "#ffffff"},
    families: [colorFamily({brand: {color: blue, input: true}, alternate: plum}, {
      "ink-*": {on: "paper", as: "text", character: {from: blue, sample: ink}},
    })],
    tokens: {
      label: {color: "brand", on: "paper", as: "text", character: {sample: ink}},
      copy: {paint: "label", on: "paper"},
    },
  });
  try {
    const original = ui.resolve();
    assert.equal(original.ok, true);
    assert.equal(hex(original.values.label.rgb), ink);
    const changed = ui.resolve({palette: {brand: plum}});
    assert.equal(changed.ok, true);
    const migrated = changed.values.label.rgb;
    assert.notDeepEqual(migrated, original.values.label.rgb);
    for (const name of ["ink-brand", "ink-alternate", "copy"]) {
      assert.deepEqual(changed.values[name].rgb, migrated);
    }
    readable(changed.values.label, [255, 255, 255]);
    assert.deepEqual(ui.resolve({palette: {brand: blue}}).css, original.css);
  } finally { ui.dispose(); }
});

test("character derives from the current authored pigment, not stale generated hex",async()=>{
  const family=colorFamily({brand:{color:"#007aff",fixed:true,input:true}},{
    "fill-*":{on:"canvas",as:"surface"},
    "label-*":{on:"fill-*",as:"text",character:{strength:.12,at:"#101012"}},
    "icon-*":{on:"fill-*",as:"graphic",character:{strength:.32,at:"#303030"}},
    "copy-*":{paint:"label-*",on:"fill-*"},
    "neutral-*":{on:"fill-*",as:"text",character:{strength:0,at:"#101012"}},
  },{hierarchy:[["label-*","icon-*"]]});
  const ui=await createColors({surfaces:{canvas:"#ffffff"},palette:{
    unused:{color:"#122130",input:true}, constant:"#333333",
  },tokens:{},families:[family]});
  try {
    const first=ui.resolve();
    assert.equal(first.ok,true);
    for(const brand of ["#8855dd","#008b64","#e5a509","#202020","#ffffff","#000000"]){
      const f=ui.resolve({palette:{brand}});
      assert.equal(f.ok,true,brand);
      const fill=f.values["fill-brand"],label=f.values["label-brand"];
      assert.equal(hex(fill.rgb),brand);
      readable(label,fill.rgb);
      assert.deepEqual(f.values["copy-brand"].rgb,label.rgb);
      assert.equal(new Set(f.values["neutral-brand"].rgb).size,1);
      if(new Set(fill.rgb).size>1) {
        assert.ok(new Set(label.rgb).size>1);
        assert.ok(hueDifference(label.rgb,fill.rgb)<20);
        assert.ok(chroma(label.rgb)<chroma(fill.rgb)*.15);
      }else assert.equal(new Set(label.rgb).size,1);
      assert.deepEqual(ui.resolve().css,first.css);
    }
    const wire=ui.encode();
    const groups=JSON.parse(JSON.stringify(wire.anchors));
    assert.deepEqual(Object.keys(groups).sort(),["brand","unused"]);
    assert.deepEqual(groups.unused,[]);
    assert.equal(groups.brand.length,4);
    const runtime=compileColorProgram(wire.bytes,1);
    let snap, edited;
    try{
      snap=runtime.updateObserved(1n,Uint32Array.of(1),Uint8Array.of(255,255,255),1);
      assert.equal(snap.state,"ready");
      const bySlot=new Map(Array.from({length:snap.outputCount()},(_,i)=>[snap.outputSlot(i),Array.from(snap.outputRgb(i))]));
      for(const {name,slot} of wire.outputs) assert.deepEqual(bySlot.get(slot),first.values[name].rgb);
      snap.free();snap=undefined;
      const brand=[52,199,89], expected=ui.resolve({palette:{brand}}).values;
      edited=runtime.withAnchors(Uint32Array.from(groups.brand),Uint8Array.from(groups.brand.flatMap(()=>brand)));
      snap=edited.updateObserved(1n,Uint32Array.of(1),Uint8Array.of(255,255,255),1);
      assert.equal(snap.state,"ready");
      const changed=new Map(Array.from({length:snap.outputCount()},(_,i)=>[snap.outputSlot(i),Array.from(snap.outputRgb(i))]));
      for(const {name,slot} of wire.outputs) assert.deepEqual(changed.get(slot),expected[name].rgb);
    }finally{snap?.free();edited?.free();runtime.free();}
  }finally{ui.dispose();}
});

test("native wire derives an edited source and retains the original relation reference",async()=>{
  const base=[255,59,48], revised=[52,199,89];
  const wire=new ProgramWireBuilderV3().source(1,base).fixedTarget(11,1)
    .colorTarget(12,base,{referenceAppearance:62,prefer:"hue-and-chroma",character:{strength:.12,at:[16,16,18]}})
    .surfaceInputPort(31).solidPaint(41,11).solidPaint(42,12).inputSurface(51,31)
    .pointOccurrence(61,41,51).occurrenceSurface(52,61).pointOccurrence(62,42,52)
    .wcag22VisibleUnary(true,81,62,WCAG22_SC143_TEXT_DEFAULT_V1)
    .visiblePairSeparationHard(82,61,62)
    .output(91,41).output(92,42)
    .composeReference([12],[[31,[255,255,255]]],undefined,undefined,[[11,base],[12,base]]).finish();
  const runtime=compileColorProgram(wire,1);
  let snapshot, edited;
  try{
    snapshot=runtime.updateObserved(1n,Uint32Array.of(1),Uint8Array.of(255,255,255),1);
    assert.equal(snapshot.state,"ready");
    const old=Array.from(snapshot.outputRgb(1));assert.ok(hueDifference(old,base)<20);
    snapshot.free();snapshot=undefined;
    edited=runtime.withAnchors(Uint32Array.of(11,12),Uint8Array.from([...revised,...revised]));
    snapshot=edited.updateObserved(2n,Uint32Array.of(1),Uint8Array.of(255,255,255),1);
    assert.equal(snapshot.state,"ready");
    assert.deepEqual(Array.from(snapshot.outputRgb(0)),revised);
    const color=Array.from(snapshot.outputRgb(1));
    assert.notDeepEqual(color,old);
    assert.ok(hueDifference(color,revised)<20);
    assert.ok(chroma(color)<chroma(revised)*.15);
    assert.equal(evaluateWcag22(hex(color),hex(revised),"sc-1.4.3-text-default").decision,"pass");
  }finally{snapshot?.free();edited?.free();runtime.free();}
});

test("character is an authored application, not an implicit mutation of shared paint",async()=>{
  const base={surfaces:{canvas:"#ffffff"},palette:{brand:"#007aff"}};
  for(const character of [{strength:1.1},{strength:-.1},{strength:NaN},{strength:.12,at:"#fff"},{}]){
    await assert.rejects(createColors({...base,tokens:{label:{color:"brand",on:"canvas",as:"text",character}}}),{code:"color_invalid_definition"});
  }
  await assert.rejects(createColors({...base,tokens:{
    label:{color:"brand",on:"canvas",as:"text"},
    copy:{paint:"label",on:"canvas",character:{strength:.12}},
  }}),{code:"color_invalid_definition"});
  assert.throws(()=>colorFamily({brand:"#007aff"},{"fill-*":{on:"canvas",as:"surface"}},{hierarchy:[["fill-*","missing-*"]]}),{code:"color_invalid_definition"});
});

test("an extreme tone sample does not erase the authored chromatic reference",async()=>{
  for(const at of ["#000000","#ffffff"]){
    const ui=await createColors({surfaces:{canvas:"#ff3b30"},palette:{red:"#ff3b30"},tokens:{
      text:{color:"red",on:"canvas",as:"text",character:{strength:.12,at}},
    }});
    try{
      const f=ui.resolve();
      assert.equal(f.ok,true);
      readable(f.values.text,[255,59,48]);
      assert.ok(new Set(f.values.text.rgb).size>1,at);
      assert.ok(hueDifference(f.values.text.rgb,[255,59,48])<20,at);
    }finally{ui.dispose();}
  }
});
test("one physical ink may select only its declared pigments jointly across surfaces", async () => {
  await init();
  const declaration = palette => ({
    surfaces: { sheet: "#ffffff", card: "#eeeeee" },
    palette: {
      ink: { color: "#777777", input: true, domain: { palette } },
      graphic: "#336699",
    },
    tokens: {
      ink: { color: "ink", on: "sheet", as: "text" },
      heading: { paint: "ink", on: "card", as: "text" },
      mark: { color: "graphic", on: "sheet", as: "graphic" },
    },
  });
  const ink = "#101012", paper = "#f6f8fa";
  const ui = await createColors(declaration([ink, paper]));
  const reversed = await createColors(declaration([paper, ink]));
  try {
    assert.deepEqual(ui.encode().bytes, reversed.encode().bytes);
    for (const [surface, selected] of [["#ffffff", ink], ["#000000", paper]]) {
      const view = ui.resolve({ surfaces: { sheet: surface, card: surface }, palette: { ink: "#aa8833" } });
      assert.equal(view.ok, true);
      assert.equal(hex(view.values.ink.rgb), selected);
      assert.equal(hex(view.values.heading.rgb), selected);
    }
    assert.equal(ui.resolve({ surfaces: { sheet: "#000000", card: "#ffffff" } }).ok, false);
  } finally { ui.dispose(); reversed.dispose(); }
  for (const palette of [[], [ink, ink], ["anchor-name"]]) {
    await assert.rejects(() => createColors(declaration(palette)));
  }
});
