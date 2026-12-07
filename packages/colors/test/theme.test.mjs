import assert from "node:assert/strict";
import test from "node:test";
import { createColors, compileProgramWire, evaluateWcag22 } from "../index.js";

const hex = rgb => "#" + Buffer.from(rgb).toString("hex");
const composite = (paint, backdrop) => paint.rgb.map((v,i)=>Math.round(backdrop[i]+paint.opacity*(v-backdrop[i])));
const readable = (ink, bg) => assert.equal(evaluateWcag22(hex(composite(ink,bg)), hex(bg), "sc-1.4.3-text-default").decision,"pass");

// Real Lab UI light-mode accent anchors (labui 0f3ec59, packages/colors/labui.config.json).
function definition() {
  const tokens = {};
  for (const name of ["brand","danger","warning","success"]) {
    tokens[name] = {color:name,on:"canvas"};
    tokens[name+"Label"] = {color:"ink",on:name,as:"text"};
  }
  tokens.warningTint = {color:"warning",on:"canvas",opacity:.122};
  tokens.warningTintLabel = {color:"warning",on:"warningTint",as:"text"};
  tokens.warningAlias = "warning";
  return {
    surfaces:{canvas:"#ffffff"},
    palette:{ink:"#101010",brand:"#007aff",danger:"#ff3b30",warning:"#ffa100",success:"#34c759"},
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

test("palette colors always describe physical paint; observed and selected materials keep their meaning",async()=>{
  const source=[138,192,240], surface=[255,255,255];
  const d={
    surfaces:{page:surface},
    palette:{mark:{color:source,fixed:true},ink:"#000000"},
    materials:{film:.5,selection:{preferred:.6,alternatives:[.8]}},
    tokens:{mark:{color:"mark",on:"page",opacity:"film"},alt:{paint:"mark",on:"page",opacity:"selection"},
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
    {one:{color:"ink",on:"two"},two:{paint:"one",on:"page"}},
    {one:{color:"nik",on:"page"}},
    {one:{color:"ink",on:"pag"}},
    {page:{color:"ink",on:"page"}},
    {one:{color:"ink",on:"page",as:"tex"}},
  ]) await assert.rejects(createColors({...base,tokens}),{code:"color_invalid_definition"});
  await assert.rejects(createColors({...base,tokens:{one:{color:"ink",on:"page"},alias:"one"},distinct:[["one","alias"]]}),{code:"color_invalid_definition"});
  const f=await createColors({...base,tokens:{label:{color:"ink",on:"panel",as:"text"},panel:{color:"ink",on:"page"}}});
  try{assert.equal(f.resolve().ok,true);}finally{f.dispose();}
  assert.throws(()=>f.resolve(),{code:"color_disposed"});
});
