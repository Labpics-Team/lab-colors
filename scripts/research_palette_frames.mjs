// Research fixture: actual public authoring SDK, no semantic role names passed to the selector.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { pathToFileURL } from "node:url";
import { resolve } from "node:path";
import { performance } from "node:perf_hooks";

const [lightPath, darkPath, sdkPath = "packages/colors", verificationPath] = process.argv.slice(2);
const sdk = pathToFileURL(resolve(sdkPath) + "/");
const { default: init, colors, evaluateWcag22 } = await import(new URL("index.js", sdk));
await init({ module_or_path: readFileSync(new URL("pkg/labcolors_bg.wasm", sdk)) });

const rgb = h => Array.from(Buffer.from(h.slice(1), "hex"));
const hex = rgb => "#" + Buffer.from(rgb).toString("hex");
const gray = v => [v,v,v];
const mix = (paint, backdrop, alpha) => paint.map((v, i) => Math.round(backdrop[i]+alpha*(v-backdrop[i])));
const criterion = n => n === 3 ? "wcag22-ui" : "wcag22-text";
const passes = (ink, bg, n) => evaluateWcag22(hex(ink), hex(bg),
  n===3 ? "sc-1.4.11-ui-component-or-state" : "sc-1.4.3-text-default").decision === "pass";
const named = path => Object.fromEntries([...readFileSync(path,"utf8").matchAll(/\b([a-z]+)(9|11): "(#[\da-f]{6})"/gi)]
  .map(m => [m[1]+m[2], rgb(m[3])]));
const sources = {light: named(lightPath), dark:named(darkPath)};
const groups = [
  ["blue","red","orange","green"],
  ["indigo","red","amber","green"],
  ["purple","tomato","yellow","jade"],
  ["tomato","red","orange","green"],
  ["jade","red","amber","green"],
];
const refCases = [
  {theme:"light",step:11,bg:gray(255),ratio:4.5},
  {theme:"dark",step:11,bg:gray(17),ratio:4.5},
  {theme:"light",step:9,bg:gray(17),ratio:3},
];
const grounds = [0,45,80,108,124,145,185,225,255].map(gray)
  .concat([[48,53,70],[226,218,206]]);
const rows = [];
const movable = verificationPath === "--movable";
if (verificationPath && !movable) {
  const cases=JSON.parse(readFileSync(verificationPath,"utf8"));
  for (const row of cases) {
    const selected = row.coupled ?? (row.candidate ? {paints:row.candidate,support:row.support ?? row.ground} : null);
    if (!selected) continue;
    const c=colors(), ground=c.surface("ground");
    const support=c.fixed("panel",selected.support).on(ground);
    const out=Object.fromEntries(selected.paints.map((p,i)=>["ink"+i,c.fixed("p"+i,p)
      .on(support,{opacity:row.alpha,contrast:criterion(row.ratio)})]));
    out.panel=support;
    const p=await c.compile(out);
    try {
      const f=p.resolve({ground:row.ground},{priority:"first-frame"});
      assert.equal(f.state,"ready",JSON.stringify(row));
      assert.deepEqual(f.values.panel.rgb,selected.support);
      for(let i=0;i<selected.paints.length;i++) {
        assert.deepEqual(f.values["ink"+i].rgb,selected.paints[i]);
        assert.ok(passes(mix(selected.paints[i],selected.support,row.alpha),selected.support,row.ratio));
      }
    } finally {p.dispose();}
    rows.push({id:row.id,verified:true});
  }
} else for(const family of groups) for(const ref of refCases) for(const alpha of movable ? [1] : [1,0.8]) {
  const anchors=family.map(name=>sources[ref.theme][name+ref.step]);
  if(anchors.some(a=>!a||!passes(mix(a,ref.bg,alpha),ref.bg,ref.ratio))) continue;
  const c=colors({reference:{ground:ref.bg,stable:gray(255)}});
  const ground=c.surface("ground");
  const panel=movable ? c.role("panel",ref.bg,{domain:"neutral"}).on(ground,{tone:{curve:[[0,0],[1,1]]}}) : ground;
  const uses=anchors.map((a,i)=>c.role("p"+i,a,{prefer:"hue-and-chroma"}).on(panel,{opacity:alpha,contrast:criterion(ref.ratio)}));
  const out=Object.fromEntries(uses.map((x,i)=>["ink"+i,x]));
  if(movable)out.panel=panel;
  out.stableInk=c.fixed("unchanged",gray(0)).on(c.surface("stable"),{contrast:"wcag22-text"});
  const p=await c.compile(out);
  try {
    assert.equal(p.resolve({ground:ref.bg,stable:gray(255)},{priority:"first-frame"}).state,"ready");
    for(const bg of movable ? grounds.filter(x=>new Set(x).size===1) : grounds) {
      const t=performance.now();
      const f=p.resolve({ground:bg,stable:gray(255)},{priority:"first-frame"});
      const row={id:[family.join("-"),ref.theme,ref.step,alpha,hex(bg)].join("/"),
        anchors,reference:ref.bg,ground:bg,alpha,ratio:ref.ratio,state:f.state,ms:performance.now()-t};
      if(f.state==="ready") {
        assert.deepEqual(f.values.stableInk.rgb,gray(0));
        row.paints=uses.map((_,i)=>f.values["ink"+i].rgb);
        row.support=movable ? f.values.panel.rgb : bg;
        for(const a of row.paints)assert.ok(passes(mix(a,row.support,alpha),row.support,ref.ratio));
      }
      rows.push(row);
    }
  } finally {p.dispose();}
}
process.stdout.write(JSON.stringify(rows));
