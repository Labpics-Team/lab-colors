// From an installed consumer: node verify_jspaint_swatch.mjs <JS Paint checkout> [SDK directory]
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { createServer } from "node:http";
import { createRequire } from "node:module";
import { dirname, extname, join, resolve, sep } from "node:path";
import { once } from "node:events";

const fromConsumer = createRequire(join(process.cwd(), "package.json"));
const { chromium } = fromConsumer("playwright-core");
const { PNG } = fromConsumer("pngjs");
const app = resolve(process.argv[2]);
const sdk = process.argv[3] ? resolve(process.argv[3]) : dirname(fromConsumer.resolve("@labpics/colors/package.json"));
const mime = {".html":"text/html",".js":"text/javascript",".mjs":"text/javascript",".wasm":"application/wasm",".css":"text/css",".png":"image/png",".svg":"image/svg+xml"};
// The renderer keeps JS Paint's original CSP. A same-origin frame hosts WASM.
const server = createServer(async (req, res) => {
  try {
    const {pathname} = new URL(req.url, "http://localhost");
    if (pathname === "/engine.html") {
      res.writeHead(200, {"Content-Type":"text/html"}).end("<!doctype html><body>");
      return;
    }
    const root = pathname.startsWith("/sdk/") ? sdk : app;
    const file = resolve(root, decodeURIComponent(pathname.slice(root === sdk ? 5 : 1)) || "index.html");
    if (!file.startsWith(root + sep)) throw Error("invalid asset path");
    const content = await readFile(file);
    res.writeHead(200, {"Content-Type":mime[extname(file)] ?? "application/octet-stream"}).end(content);
  } catch {
    res.writeHead(404).end();
  }
});
server.listen(0,"127.0.0.1");
await once(server,"listening");
let browser;
try {
  browser = await chromium.launch({channel:"chrome", executablePath:process.env.CHROME_PATH,
    args:["--disable-gpu","--num-raster-threads=1","--force-color-profile=srgb"]});
  const page = await browser.newPage({viewport:{width:600,height:400},deviceScaleFactor:1});
  await page.addInitScript(() => {
    localStorage.setItem("jspaint disable seasonal theme","true");
    localStorage.setItem("jspaint theme","classic.css");
  });
  await page.goto("http://127.0.0.1:"+server.address().port+"/", {waitUntil:"domcontentloaded"});
  await page.waitForFunction(() => window.$canvas?.[0] && window.$app?.length);
  await page.evaluate(async () => {
    const frame = document.createElement("iframe");
    frame.name = "engine";
    frame.src = "/engine.html";
    frame.hidden = true;
    document.body.append(frame);
    window.openBitmap = (await import("/src/functions.js")).view_bitmap;
  });
  await page.frameLocator("iframe[name=engine]").locator("body").waitFor({state:"attached"});
  const engine = page.frame({name:"engine"});
  await engine.evaluate(async () => {
    const {init, createColors} = await import("/sdk/index.js");
    await init();
    window.run = async ({color,maxChange,alpha=1,neighbors=false,presentation="isolated-swatch",fixed=false,keepHue=false}) => {
      const canvas = parent.$canvas[0];
      // JS Paint outlines the image in View Bitmap. Extend the source six pixels
      // past every viewport edge so the observer sees the entire uniform stimulus.
      const width = parent.innerWidth, height = parent.innerHeight, margin = 6;
      canvas.width = width + 2*margin;
      canvas.height = height + 2*margin;
      const ctx = canvas.getContext("2d",{willReadFrequently:true});
      const ground = parent.getComputedStyle(parent.document.documentElement).getPropertyValue("--Background").trim();
      const base = ground.match(/\d+/g).map(Number);
      const theme = await createColors({surfaces:{desktop:base},
        palette:{ink:fixed ? {color,fixed:true} : {color,maxChange,...(keepHue ? {} : {identity:{maxHueDeviation:180,chroma:[0,1]}})}},
        tokens:{fill:{color:"ink",on:"desktop",as:"decorative",opacity:alpha}}});
      const observed = [];
      const render = ({values}) => {
        ctx.globalAlpha = 1;
        ctx.fillStyle = ground;
        ctx.fillRect(0,0,canvas.width,canvas.height);
        ctx.globalAlpha = values.fill.opacity;
        ctx.fillStyle = "rgb("+values.fill.rgb.join(",")+")";
        ctx.fillRect(0,0,canvas.width,canvas.height);
        ctx.globalAlpha = 1;
        if (neighbors) {
          ctx.fillStyle = "#334455";
          ctx.fillRect(0,0,canvas.width/2,canvas.height);
        }
        const image = ctx.getImageData(margin,margin,width,height);
        observed.push({source:values.fill.rgb,visible:[...image.data.slice(-4,-1)]});
        return image;
      };
      try {
        const ordinary = theme.resolve();
        if (!ordinary.ok) throw Error(ordinary.frame.state);
        const before = Array.from(render(ordinary).data.slice(-4,-1));
        const result = theme.preferCleaner({}, {presentation,draw:render});
        if (result.state !== "ready") throw Error(result.decision);
        const screen = render(result.rendering);
        if (!result.image.data.every((v,i) => screen.data[i] === v)) throw Error("unreplayable assignment");
        return {before, observed, decision:result.decision, rgb:result.frame.values.fill.rgb,
          alpha:result.frame.values.fill.opacity, first:[...screen.data.slice(0,4)], last:[...screen.data.slice(-4)]};
      } finally { theme.dispose(); }
    };
  });
  const scenarios = [
    {name:"one",color:"#b97a57",maxChange:.30},
    {name:"unordered",color:"#b97a57",maxChange:.36},
    {name:"fixed",color:"#b97a57",fixed:true},
    {name:"neighbors",color:"#b97a57",maxChange:.30,neighbors:true,presentation:"scene"},
    {name:"nonuniform",color:"#b97a57",maxChange:.30,neighbors:true},
    {name:"translucent-success",color:"#c97954",maxChange:.45,alpha:.92},
    {name:"translucent",color:"#cd7952",maxChange:.4,alpha:.9},
    {name:"default-identity",color:"#b97a57",maxChange:.30,keepHue:true}
  ];
  const results = [];
  for (const {name,...options} of scenarios) {
    const state = await engine.evaluate(options => window.run(options), options);
    await page.evaluate(() => window.openBitmap());
    await page.waitForFunction(() => {
      const image = document.querySelector(".bitmap-view img");
      return image?.complete && image.naturalWidth > 0;
    });
    const screen = PNG.sync.read(await page.screenshot());
    const counts = new Map();
    for (let i=0;i<screen.data.length;i+=4) {
      const color = screen.data.subarray(i,i+4).join(",");
      counts.set(color,(counts.get(color)??0)+1);
    }
    assert.equal(screen.width*screen.height,240000);
    assert.equal(counts.size,options.neighbors?2:1);
    assert.equal(counts.get(state.last.join(",")),options.neighbors?120000:240000);
    assert.deepEqual(state.before,[185,122,87]);
    assert.equal(state.alpha,options.alpha??1);
    results.push({name,...state,screen:Object.fromEntries(counts)});
    await page.keyboard.press("Escape");
    await page.waitForFunction(() => !document.querySelector(".bitmap-view"));
  }
  console.log(JSON.stringify({browser:browser.version(),results},null,2));
  const [one,multiple,fixed,neighbors,nonuniform,success,rounded,protectedHue] = results;
  assert.equal(one.decision,"improved");
  assert.deepEqual(one.rgb,[0,163,232]);
  assert.equal(multiple.decision,"ambiguous-composition");
  assert.deepEqual(multiple.rgb,[185,122,87]);
  assert.deepEqual(fixed.rgb,[185,122,87]);
  for (const scene of [neighbors,nonuniform]) {
    assert.equal(scene.decision,"outside-model");
    assert.deepEqual(scene.rgb,[185,122,87]);
  }
  assert.equal(success.decision,"improved");
  assert.deepEqual(success.last,[0,163,232,255]);
  assert.equal(rounded.decision,"outside-model");
  assert.deepEqual(rounded.last,[185,122,87,255]);
  assert.ok(rounded.observed.some(paint => paint.visible.join(",") === "0,164,232"));
  assert.deepEqual(protectedHue.rgb,[185,122,87]);
} finally {
  await browser?.close();
  server.close();
}
