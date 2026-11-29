// Browser fixture only; no simulated response can enter observer mode.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const os = require("node:os");
const { pathToFileURL } = require("node:url");
const { execFileSync } = require("node:child_process");
const { createHash } = require("node:crypto");
const { chromium } = require(process.env.PLAYWRIGHT_MODULE || "playwright");
const script = path.join(__dirname, "cleanliness_observer_pilot.py");
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "colors-browser-fixture-"));
const python = process.env.PYTHON || "python";
function run(args) {
  return execFileSync(python, [script,...args], {encoding:"utf8",stdio:["ignore","pipe","pipe"]});
}
async function open(browser, file, dpr, viewport={width:1000,height:800}) {
  const context = await browser.newContext({deviceScaleFactor:dpr,viewport,acceptDownloads:true});
  const requests=[];
  await context.route(/^https?:\/\//, route=>{requests.push(route.request().url());return route.abort()});
  const page=await context.newPage();
  const errors=[];
  page.on("pageerror", e=>errors.push(String(e)));
  await page.goto(pathToFileURL(file).href);
  assert.equal(await page.locator("#fixture").isVisible(), true);
  assert.equal(await page.locator("#prepare").isEnabled(),false);
  await page.locator("#consent").check();
  await page.locator("#prepare").click();
  await page.locator("#setup").waitFor({state:"visible",timeout:10000});
  await page.locator("#prepared").check();
  await page.locator("#width").fill("60");
  await page.locator("#distance").fill("60");
  await page.setViewportSize({width:viewport.width-10,height:viewport.height});
  await page.waitForFunction(()=>!document.getElementById("prepared").checked);
  assert.equal(await page.locator("#width").inputValue(),"");
  assert.equal(await page.locator("#distance").inputValue(),"");
  await page.locator("#prepared").check();
  await page.locator("#width").fill("60");
  await page.locator("#start").click();
  assert.match(await page.locator("#calError").textContent(),/оба измерения/);
  await page.locator("#distance").fill("60");
  await page.locator("#start").click();
  await page.locator("#test").waitFor({state:"visible",timeout:10000});
  await page.waitForFunction(()=>!document.querySelector('[data-answer="left"]').disabled);
  assert.equal(await page.locator("#pair").evaluate(c=>[c.width,c.height].join("x")),"576x256");
  return {context,page,requests,errors};
}
(async()=>{
  const dir=path.join(tmp,"issued");
  const seed=Number(execFileSync(python,["-c","import sys;sys.path.insert(0,sys.argv[1]);from cleanliness_observer_pilot import first_seed;print(first_seed(1347))",__dirname],{encoding:"utf8"}));
  run(["issue",dir,"--seed",String(seed),"--count","4","--fixture"]);
  const rosterPath=path.join(dir,"PRIVATE-roster.json");
  const roster=JSON.parse(fs.readFileSync(rosterPath,"utf8"));
  const entries=Object.values(roster.issued).sort((a,b)=>a.file.localeCompare(b.file));
  run(["verify",rosterPath,"--fixtures"]);
  const browser=await chromium.launch({headless:true,
    ...(process.env.PILOT_BROWSER?{executablePath:process.env.PILOT_BROWSER}:{})});
  try {
    for(const [dpr,index] of [[1,0],[1.25,1],[2,3]]) {
      const entry=entries[index], spec=entry.design, form=spec.form;
      const {context,page,requests,errors}=await open(browser,path.join(dir,entry.file),dpr);
      const answers=["left","tie","right","missing"];
      for(let i=0;i<20;i++){
        await page.waitForFunction(n=>document.getElementById("progress").value===n&&!document.querySelector('[data-answer="left"]').disabled,i);
        const pixels=await page.locator("#pair").evaluate(c=>{
          const ctx=c.getContext("2d");
          return [0,320].map(x=>Array.from(ctx.getImageData(x,0,256,256).data.filter((_,i)=>i%4!==3)));
        });
        const trial=spec.trials[i];
        assert.deepEqual(pixels.map(p=>createHash("sha256").update(Buffer.from(p)).digest("hex")),
                         [spec.pixel_hashes[trial.left],spec.pixel_hashes[trial.right]]);
        await page.locator('[data-answer="'+answers[i%4]+'"]').click();
        // Repeated clicks while transitioning must be ignored.
        await page.evaluate(()=>document.querySelector('[data-answer="left"]').click());
      }
      await page.locator("#finish").waitFor({state:"visible",timeout:10000});
      const downloadPromise=page.waitForEvent("download");
      await page.locator("#export").click();
      const download=await downloadPromise;
      const out=path.join(tmp,"export-"+dpr+".json");
      await download.saveAs(out);
      const r=JSON.parse(fs.readFileSync(out,"utf8"));
      assert.equal(r.mode,"fixture");assert.equal(r.form,form);
      assert.equal(r.participant_id,spec.participant_id);
      assert.equal(r.packet_id,spec.packet_id);
      assert.equal(r.conditions.dpr,dpr);assert.equal(r.conditions.width_mm,60);
      assert.deepEqual(r.responses.map(x=>x.response),Array.from({length:20},(_,i)=>answers[i%4]));
      assert.equal(JSON.parse(run(["analyze",rosterPath,out,"--partition","development","--fixtures"])).session_count,1);
      assert.throws(()=>run(["analyze",rosterPath,out,"--partition","development"]));
      assert.deepEqual(requests,[]);assert.deepEqual(errors,[]);
      console.log("PASS full browser export and import DPR",dpr,"form",form);
      await context.close();
    }
    const {context,page,requests,errors}=await open(browser,path.join(dir,entries[2].file),1);
    await page.setViewportSize({width:980,height:800});
    await page.locator("#invalid").waitFor({state:"visible"});
    assert.equal(await page.locator("#export").isVisible(),false);
    assert.deepEqual(requests,[]);assert.deepEqual(errors,[]);
    console.log("PASS changed geometry cannot export");
    await context.close();
  } finally {await browser.close()}
})().catch(e=>{console.error(e);process.exitCode=1}).finally(()=>fs.rmSync(tmp,{recursive:true,force:true}));
