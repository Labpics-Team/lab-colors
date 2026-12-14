import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import init, { createColors, colorFamily, evaluateWcag22 } from "../packages/colors/index.js";

// Run against the actual consumer checkout, not a copied set of expected colors.
// node scripts/replay-labui-family.mjs ../labui/packages/colors/labui.config.json
const cfg=JSON.parse(readFileSync(process.argv[2],"utf8").replace(/^\uFEFF/,""));
await init({module_or_path:readFileSync(new URL("../packages/colors/pkg/labcolors_bg.wasm",import.meta.url))});
const names=["brand","danger","warning","success","info"];
const members=Object.fromEntries(names.map(name=>[name,cfg.anchors[name].light]));
const variants={};
for(const [key,value] of Object.entries(cfg.roles)) if(typeof value !== "string" && /^(label|fill|border)-brand-/.test(key)){
  const pattern=key.replace("-brand-","-*-");
  variants[pattern]={on:"canvas",as:key.startsWith("label-")?"text":key.startsWith("fill-")?"surface":"decorative",opacity:value.opacity};
}
const family=colorFamily(members,variants);
let matches=0;
for(const [key,value] of Object.entries(family.tokens)){
  const actual=cfg.roles[key];
  assert.equal(actual.anchor,value.color,key);
  assert.equal(actual.opacity,value.opacity,key);
  matches++;
}
const aliases=Object.fromEntries(Object.entries(cfg.roles).filter(([k,v])=>/^(label|fill|border)-(brand|danger|warning|success|info)-/.test(k)&&typeof v==="string"));
for (const [name,alias] of Object.entries(aliases)) assert.ok(Object.hasOwn(family.tokens,alias.slice(1)),name);
assert.equal(matches+Object.keys(aliases).length,Object.keys(cfg.roles).filter(k=>/^(label|fill|border)-(brand|danger|warning|success|info)-/.test(k)).length);
const hex=rgb=>"#"+Buffer.from(rgb).toString("hex");
const contrast=(a,b)=>evaluateWcag22(hex(a),hex(b),"sc-1.4.3-text-default").decision;
const impossible=Object.entries(family.tokens).filter(([,v])=>v.as==="text"&&contrast([255,255,255].map(b=>Math.round(b*(1-v.opacity))),[255,255,255])!=="pass").map(([key])=>key);
console.log(JSON.stringify({recipeEntries:Object.keys(variants).length,matchedConsumerRoles:matches,aliases:Object.keys(aliases),impossibleAtTextAAOnWhite:impossible}));
// A candidate accessible badge composition; this is not a claim that the
// consumer's original authored blend equations have been migrated unchanged.
const matrix=process.argv.includes("--matrix");
const subsets=matrix ? [["warning"],["brand","warning"],["brand","danger","warning"],names] : [names];
const backgrounds=[["light",cfg.anchors.paper],["dark",cfg.anchors.ink]];
if(matrix) backgrounds.push(...[["gray-72",[72,72,72]],["gray-119",[119,119,119]],["gray-181",[181,181,181]],["blue-gray",[51,68,85]]]);
for(const subset of subsets){
  const badges=colorFamily(Object.fromEntries(subset.map(name=>[name,members[name]])),{
    "badge-fill-*":{as:"surface",on:"canvas"},
    "badge-label-on-*":{as:"text",color:"ink",on:"badge-fill-*"},
    "badge-tint-*":{as:"surface",on:"canvas",opacity:cfg.roles["fill-brand-primary"].opacity},
    "badge-label-*":{as:"text",color:"ink",on:"badge-tint-*"},
  },{distinct:["badge-fill-*"]});
  const ui=await createColors({surfaces:{canvas:cfg.anchors.paper},palette:{ink:cfg.anchors.ink},tokens:{},families:[badges]});
  try {
    for(const [theme,bg] of backgrounds){
      const start=performance.now(),f=ui.resolve({surfaces:{canvas:bg}});
      const elapsedMs=performance.now()-start;
      assert.equal(f.ok,true,theme+JSON.stringify(f.frame.diagnostics));
      const results=[];
      for(const n of subset){
        const fill=f.values["badge-fill-"+n],tint=f.values["badge-tint-"+n];
        const composite=p=>p.rgb.map((v,i)=>Math.round(bg[i]+p.opacity*(v-bg[i])));
        const solid=contrast(f.values["badge-label-on-"+n].rgb,composite(fill));
        const tinted=contrast(f.values["badge-label-"+n].rgb,composite(tint));
        assert.equal(solid,"pass",theme+" "+n);
        assert.equal(tinted,"pass",theme+" "+n+" tint");
        results.push({name:n,fill:hex(fill.rgb),solid,tinted});
      }
      console.log(JSON.stringify({theme,members:subset,elapsedMs,optimality:f.frame.optimality,results,...(matrix?{values:f.values}:{})}));
    }
  } finally {ui.dispose();}
}
