// From an external installation: node /path/to/this/script.mjs [local SDK directory].
import assert from "node:assert/strict";
import {createRequire} from "node:module";
import {dirname, join, resolve, sep} from "node:path";

const consumer = createRequire(join(process.cwd(), "package.json"));
const {chromium} = consumer("playwright-core");
const sdk = process.argv[2] ? resolve(process.argv[2]) : dirname(consumer.resolve("@labpics/colors/package.json"));
const browser = await chromium.launch({channel:"chrome", executablePath:process.env.CHROME_PATH,
  args:["--force-color-profile=srgb"]});
try {
  const page = await browser.newPage();
  await page.route("http://swatch.test/**", route => {
    const path = new URL(route.request().url()).pathname;
    if (path === "/") return route.fulfill({contentType:"text/html", body:"<!doctype html>"});
    const file = resolve(sdk, "." + path);
    if (!file.startsWith(sdk + sep)) return route.abort();
    return route.fulfill({path:file, contentType:path.endsWith(".wasm") ? "application/wasm" : "text/javascript"});
  });
  await page.goto("http://swatch.test/");
  const report = await page.evaluate(async () => {
    const {colors, createColors} = await import("/index.js");
    const rgb = a => "rgb(" + a.join(" ") + ")";
    document.body.style.background = "#797979";
    const preview = document.createElement("canvas");
    preview.width = 37;
    preview.height = 29;
    document.body.append(preview);
    const swatch = "isolated-swatch", gray = "gray-surround-swatch";
    const brown = [185,122,87], white = [255,255,255], blue = [70,106,144], brighterBlue = [57,142,217];
    const canvas = new OffscreenCanvas(37,29);
    const ctx = canvas.getContext("2d", {alpha:false, colorSpace:"srgb", willReadFrequently:true});
    async function run(ink, base, from, through, {presentation = swatch, defect, hard = false, endpoints = false} = {}) {
      const c = colors(), surface = c.surface("base");
      const opacity = c.opacity(endpoints ? {preferred: from/255, alternatives:[through/255]} : {fromByte:from, throughByte:through});
      const field = c.fixed("paint", ink).on(surface, {opacity});
      const outputs = {field};
      if (hard) outputs.label = c.fixed("label", white).on(field, {
        contrast: typeof hard === "string" ? hard : "wcag22-large-text",
      });
      const p = await c.compile(outputs);
      try {
        let draws = 0;
        const before = p.resolve({base});
        const start = performance.now();
        const draw = input => {
          const paint = input.values.field;
          const physical = input.paint(field);
          if (paint.opacity !== physical.opacity || paint.rgb.some((v,i) => v !== physical.rgb[i])) {
            throw Error("named renderer values must describe the same physical trial as the ColorUse");
          }
          draws++;
          ctx.globalAlpha = 1;
          ctx.fillStyle = rgb(input.context.base);
          ctx.fillRect(0,0,canvas.width,canvas.height);
          ctx.globalAlpha = paint.opacity;
          ctx.fillStyle = rgb(paint.rgb);
          ctx.fillRect(0,0,canvas.width,canvas.height);
          if (defect && paint.opacity !== before.values.field.opacity) {
            ctx.globalAlpha = 1;
            ctx.fillStyle = "#000";
            ctx.fillRect(canvas.width-1,canvas.height-1,1,1);
          }
          return ctx.getImageData(0,0,canvas.width,canvas.height);
        };
        const result = p.preferCleaner({base}, {presentation, draw});
        const elapsedMs = performance.now()-start;
        if (result.state !== "ready") throw Error(result.decision);
        const sample = [...result.image.data.slice(0,4)];
        const uniform = result.image.data.every((v,i) => v === sample[i%4]);
        const verification = {draws, elapsedMs};
        assertPixels(draw(result.rendering).data, result.image.data);
        if (result.decision === "suggested") {
          const presenter = preview.getContext("2d", { alpha:false, colorSpace:"srgb" });
          presenter.putImageData(result.image,0,0);
          assertPixels(presenter.getImageData(0,0,preview.width,preview.height).data,result.image.data);
        }
        const resolved = p.resolve({base}).values.field;
        return {decision:result.decision, model:result.model, ordinaryRgb:result.ordinaryRgb,
          selectedRgb:result.selectedRgb, opacity:result.frame.values.field.opacity, pigment:result.frame.values.field.rgb,
          unmodified:resolved.opacity === before.values.field.opacity && resolved.rgb.every((v,i) => v === ink[i]),
          sample, uniform, ...verification};
      } finally { p.dispose(); }
    }
    async function palettePreview() {
      const theme = await createColors({
        surfaces: {base: blue}, palette: {brand: {color:blue, fixed:true, input:true}},
        materials: {coat: {preferred:0, alternatives:[1]}},
        tokens: {field: {color:"brand", on:"base", as:"surface", opacity:"coat"}},
      });
      const observation = {presentation:gray, draw({context, values}) {
        ctx.globalAlpha = 1;
        ctx.fillStyle = rgb(context.base);
        ctx.fillRect(0,0,canvas.width,canvas.height);
        ctx.globalAlpha = values.field.opacity;
        ctx.fillStyle = rgb(values.field.rgb);
        ctx.fillRect(0,0,canvas.width,canvas.height);
        return ctx.getImageData(0,0,canvas.width,canvas.height);
      }};
      try {
        const edited = theme.preferCleaner({palette:{brand:brighterBlue}}, observation);
        const initial = theme.preferCleaner({}, observation);
        return {decision:edited.decision, selected:edited.selectedRgb, ordinary:edited.ordinaryRgb,
          next:initial.decision, original:theme.resolve().values.field.rgb};
      } finally { theme.dispose(); }
    }
    async function referenceField() {
      // Two series share one ink coverage. Their new papers swap places;
      // the legend, frame and readable label belong to the same bitmap.
      const a = [64,128,192], b = [192,128,64];
      const theme = await createColors({
        surfaces:{paper:"#f4f4f4", west:b, east:a},
        palette:{warm:{color:b, fixed:true}, cool:{color:a, fixed:true}, ink:{color:"#161616", fixed:true}},
        materials:{coverage:{preferred:0.5, alternatives:[0.25,0.75]}},
        tokens:{warmBar:{color:"warm",on:"west",as:"surface",opacity:"coverage"},
          coolBar:{color:"cool",on:"east",as:"surface",opacity:"coverage"},
          caption:{color:"ink",on:"paper",as:"text"}},
      });
      const changes = {surfaces:{west:a, east:b, paper:"#ededed"}};
      const draw = ({context, values}, spill = false) => {
        ctx.globalAlpha = 1;
        ctx.fillStyle = rgb(context.paper);
        ctx.fillRect(0,0,37,29);
        ctx.fillStyle = values.caption.css;
        ctx.font = "10px sans-serif";
        ctx.fillText("A / B",2,10);
        for (const [x,paper,ink] of [[2,context.west,values.warmBar],[20,context.east,values.coolBar]]) {
          ctx.fillStyle = rgb(paper); ctx.fillRect(x,13,15,12);
          ctx.fillStyle = ink.css; ctx.fillRect(x,13,15,12);
        }
        if (spill && values.warmBar.opacity !== 0.5) {
          ctx.fillStyle = "#161616"; ctx.fillRect(36,28,1,1);
        }
        return ctx.getImageData(0,0,37,29);
      };
      try {
        const reference = draw(theme.resolve().frame), ordinary = draw(theme.resolve(changes).frame);
        const trials = [];
        const start = performance.now();
        const result = theme.preferCleaner(changes, {reference:"authored", draw(input) {
          const image = draw(input);
          trials.push({opacity:input.values.warmBar.opacity, image});
          return image;
        }});
        const elapsedMs = performance.now() - start;
        if (result.decision !== "toward-reference") throw Error("expected toward-reference, received " + result.decision);
        assertPixels(draw(result.rendering).data,result.image.data);
        const screen = preview.getContext("2d",{alpha:false,colorSpace:"srgb"});
        screen.putImageData(result.image,0,0);
        assertPixels(screen.getImageData(0,0,37,29).data,result.image.data);
        const before = ordinary.data, target = reference.data;
        const changed = field => field.data.filter((v,i) => v !== before[i]).length;
        const residual = field => field.data.reduce((sum,v,i) => sum + Math.abs(v-target[i]),0);
        const distance = field => field.data.reduce((sum,v,i) => sum + Math.abs(v-before[i]),0);
        const histogram = field => {
          const bins = new Map();
          for (let i=0;i<field.data.length;i+=4) {
            const key = field.data.slice(i,i+4).join(",");
            bins.set(key,(bins.get(key) ?? 0)+1);
          }
          return JSON.stringify([...bins].sort());
        };
        const low = trials.find(t=>t.opacity===0.25).image, high = trials.find(t=>t.opacity===0.75).image;
        const spill = theme.preferCleaner(changes, {reference:"authored",draw:input=>draw(input,true)});
        const reused = new ImageData(37,29);
        const replay = theme.preferCleaner(changes, {reference:"authored",draw(input) {
          reused.data.set(draw(input).data);
          return reused;
        }});
        assertPixels(replay.image.data,result.image.data);
        const at = theme.preferCleaner({}, {reference:"authored",draw});
        const scene = theme.preferCleaner(changes, {draw});
        return {decision:result.decision, model:result.model, opacity:result.frame.values.warmBar.opacity,
          matchedHistograms:histogram(low)===histogram(high), changedChannels:[changed(low),changed(high)],
          cost:[distance(low),distance(high)], error:[residual(ordinary),residual(low),residual(high)],
          bounded:result.image.data.every((v,i)=>Math.min(before[i],target[i])<=v && v<=Math.max(before[i],target[i])),
          spill:spill.decision, at:at.decision, noReference:scene.decision,
          stillOrdinary:theme.resolve(changes).values.warmBar.opacity, draws:trials.length,elapsedMs};
      } finally { theme.dispose(); }
    }
    async function fieldLabel(usage) {
      // The same fixed ink passes 4.5:1 on both endpoint papers, not on a gray mix.
      const theme = await createColors({surfaces:{paper:"#000000"},palette:{
        coat:{color:"#000000",fixed:true}, label:{color:"#757575",fixed:true}, key:{color:"#134080",fixed:true}},
        materials:{coverage:{preferred:0, alternatives:[0.5]}},tokens:{
          plate:{color:"coat",on:"paper",as:"surface",opacity:"coverage"},
          text:{color:"label",on:"plate",as:usage}, key:{color:"key",on:"plate",as:"decorative"}}});
      try {
        const drawn = [];
        const result = theme.preferCleaner({surfaces:{paper:"#ffffff"}},{reference:"authored",draw({context,values}){
          drawn.push(values.plate.opacity);
          ctx.fillStyle=rgb(context.paper); ctx.fillRect(0,0,37,29);
          ctx.fillStyle=values.plate.css; ctx.fillRect(0,0,37,29);
          ctx.fillStyle=values.text.css; ctx.fillText("Label",2,12);
          ctx.fillStyle=values.key.css; ctx.fillRect(2,20,12,5);
          return ctx.getImageData(0,0,37,29);
        }});
        return {decision:result.decision,opacity:result.frame.values.plate.opacity,drawn};
      } finally {theme.dispose();}
    }
    async function layers(shared) {
      const c = colors(), base = c.surface("base");
      const first = c.opacity({preferred:0, alternatives:[1]});
      const second = shared ? first : c.opacity({preferred:0, alternatives:[1]});
      const wash = c.fixed("paper",white).on(base,{opacity:first});
      const top = c.fixed("ink",[0,163,232]).on(wash,{opacity:second});
      const p = await c.compile({top});
      const draw = input => {
          ctx.globalAlpha=1;
          ctx.fillStyle=rgb(input.context.base);
          ctx.fillRect(0,0,canvas.width,canvas.height);
          for(const use of [wash,top]) {
            const value=input.paint(use);
            ctx.fillStyle=rgb(value.rgb);
            ctx.globalAlpha=value.opacity;
            ctx.fillRect(0,0,canvas.width,canvas.height);
          }
          return ctx.getImageData(0,0,canvas.width,canvas.height);
      };
      let result;
      try { result = p.preferCleaner({base:brown},{presentation:swatch,draw}); }
      finally {p.dispose()}
      const replay = draw(result.rendering);
      assertPixels(replay.data, result.image.data);
      return {decision:result.decision, selected:result.selectedRgb,
        values:[result.rendering.paint(wash).opacity,result.frame.values.top.opacity]};
    }
    function assertPixels(actual, expected) {
      if (actual.length !== expected.length || actual.some((v, i) => v !== expected[i]))
        throw Error("replaying a hidden layer changed the selected image after disposal");
    }
    return {
      referenceField:await referenceField(),
      freeField:await fieldLabel("decorative"), protectedField:await fieldLabel("text"),
      palettePreview:await palettePreview(),
      up:await run(white,brown,0,255), down:await run(brown,white,255,0),
      mixture:await run([254,243,0],[181,115,93],16,255),
      scene:await run(white,brown,0,255,{presentation:"scene"}),
      incompleteField:await run(white,brown,0,255,{defect:true}),
      protected:await run(white,brown,0,255,{hard:true,endpoints:true}),
      unregistered:await run(white,[185,122,86],0,255),
      incomparable:await run([254,242,0],white,0,255,{endpoints:true}),
      identical:await run(white,white,0,255,{endpoints:true}),
      separate:await layers(false), shared:await layers(true),
      advisory:await run(brighterBlue,blue,0,255,{presentation:gray,endpoints:true}),
      advisoryOnNewBackdrop:await run(brighterBlue,[57,95,135],0,255,{presentation:gray,endpoints:true}),
      advisoryReverse:await run(blue,brighterBlue,0,255,{presentation:gray,endpoints:true}),
      advisoryProtected:await run(brighterBlue,blue,0,255,{presentation:gray,endpoints:true,hard:"wcag22-text"}),
      advisoryPartial:await run(brighterBlue,blue,0,255,{presentation:gray,endpoints:true,defect:true}),
      advisoryWrongContext:await run(brighterBlue,blue,0,255,{presentation:"scene",endpoints:true}),
    };
  });
  const field = report.referenceField;
  assert.equal(field.decision,"toward-reference");
  assert.equal(field.model,null);
  assert.equal(field.opacity,0.75);
  assert.equal(field.matchedHistograms,true);
  assert.equal(field.cost[0],field.cost[1]);
  assert.ok(field.cost[0]>0);
  assert.equal(field.changedChannels[0],field.changedChannels[1]);
  assert.ok(0<field.error[2] && field.error[2]<field.error[0] && field.error[0]<field.error[1]);
  assert.equal(field.bounded,true);
  assert.equal(field.spill,"incomparable");
  assert.equal(field.at,"at-reference");
  assert.equal(field.noReference,"outside-model");
  assert.equal(field.stillOrdinary,0.5);
  assert.deepEqual(report.freeField,{decision:"toward-reference",opacity:0.5,drawn:[0,0,0.5]});
  assert.deepEqual(report.protectedField,{decision:"no-alternative",opacity:0,drawn:[0,0]});
  assert.deepEqual(report.palettePreview, {decision:"suggested", selected:[57,142,217],
    ordinary:[70,106,144], next:"identical", original:[70,106,144]});
  for (const [key,opacity] of [["up",1],["down",0]]) {
    const result = report[key];
    assert.equal(result.decision, "improved");
    assert.deepEqual(result.ordinaryRgb, [185,122,87]);
    assert.deepEqual(result.selectedRgb, [255,255,255]);
    assert.equal(result.opacity, opacity);
    assert.deepEqual(result.sample, [255,255,255,255]);
    assert.equal(result.uniform, true);
  }
  assert.equal(report.scene.model,null);
  assert.equal(report.mixture.decision,"improved");
  assert.deepEqual(report.mixture.ordinaryRgb,[185,122,87]);
  assert.deepEqual(report.mixture.selectedRgb,[254,242,0]);
  assert.ok(report.mixture.opacity > 16/255 && report.mixture.opacity < 1);
  assert.equal(report.scene.decision,"outside-model");
  assert.equal(report.scene.draws,1);
  assert.equal(report.incompleteField.decision,"outside-model");
  assert.equal(report.incompleteField.opacity,0);
  assert.equal(report.protected.opacity,0);
  assert.equal(report.protected.decision,"no-alternative");
  assert.equal(report.protected.draws,1);
  assert.equal(report.unregistered.decision,"outside-model");
  assert.equal(report.incomparable.decision,"incomparable");
  assert.equal(report.identical.decision,"identical");
  assert.equal(report.separate.decision,"ambiguous-material");
  assert.deepEqual(report.separate.values,[0,0]);
  assert.equal(report.shared.decision,"improved");
  assert.deepEqual(report.shared.selected,[0,163,232]);
  assert.deepEqual(report.shared.values,[1,1]);
  for (const [key, base] of [["advisory", [70,106,144]], ["advisoryOnNewBackdrop", [57,95,135]]]) {
    const result = report[key];
    assert.equal(result.decision,"suggested");
    assert.equal(result.model,"sato-gray-swatch-direction-v1");
    assert.deepEqual(result.ordinaryRgb,base);
    assert.deepEqual(result.selectedRgb,[57,142,217]);
    assert.deepEqual(result.pigment,[57,142,217]);
    assert.equal(result.opacity,1);
    assert.equal(result.uniform,true);
    assert.equal(result.unmodified,true);
  }
  for (const [key, decision, draws] of [
    ["advisoryReverse","ordinary-preferred",2], ["advisoryProtected","no-alternative",1],
    ["advisoryPartial","outside-model",2], ["advisoryWrongContext","outside-model",1],
  ]) {
    const result = report[key];
    assert.equal(result.decision,decision);
    assert.equal(result.opacity,0);
    assert.equal(result.draws,draws);
    assert.equal(result.unmodified,true);
  }
  console.log(JSON.stringify({browser:browser.version(),pixels:37*29, ...report},null,2));
} finally {await browser.close();}
