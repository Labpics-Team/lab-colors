import assert from "node:assert/strict";
import {spawnSync} from "node:child_process";
import test from "node:test";

async function checkReadback(entry, wasm) {
  const {default: assert} = await import("node:assert/strict");
  const {readFileSync} = await import("node:fs");
  const {runInNewContext} = await import("node:vm");
  let refuseSnapshot = false;
  const Pixels = globalThis.Uint8ClampedArray;
  globalThis.Uint8ClampedArray = new Proxy(Pixels, {construct(target, args) {
    if (refuseSnapshot && args.length === 1 && args[0] instanceof Pixels)
      throw new RangeError("host cannot allocate the alias snapshot");
    return Reflect.construct(target, args);
  }});
  const {default: init, colors, compileProgramWire, isProgramError} = await import(entry);
  // The generated module has captured the constructor used for renderer snapshots.
  globalThis.Uint8ClampedArray = Pixels;
  await init({module_or_path: readFileSync(new URL(wasm))});
  const c = colors(), paper = c.surface("paper");
  const white = c.fixed("coating", "#ffffff").on(paper, {opacity:c.opacity({preferred:0, alternatives:[1]})});
  const program = compileProgramWire(c.encode({white}).bytes, 1);
  const ordinary = {}, alternative = {};
  const choose = (base, trial) => program.preferCleanerMaterial("isolated-swatch", ordinary, undefined,
    ports => ports[1] === 0 ? ordinary : alternative,
    frame => frame === ordinary ? base : trial);
  const exhausted = error => isProgramError(error) && error.code === "program_resource_exhausted";
  const brown = [185,122,87,255];
  const raster = (width, height, pixel) => {
    const data = new Uint8ClampedArray(width * height * 4);
    const word = new Uint32Array(Uint8Array.from(pixel).buffer)[0];
    new Uint32Array(data.buffer).fill(word);
    return [width, height, data];
  };
  try {
    // A complete host readback may itself be a view of this instance's memory.
    // Growing WASM to retain the image must preserve the bytes and the runtime.
    const {default: initialized} = await import(new URL("./pkg/labcolors.js", entry));
    const memory = (await initialized()).memory;
    const aliased = new Uint8ClampedArray(memory.buffer);
    const bytes = aliased.byteLength;
    refuseSnapshot = true;
    assert.throws(() => choose([bytes / 4, 1, aliased], undefined), exhausted);
    refuseSnapshot = false;
    const retained = program.preferCleanerMaterial("scene", ordinary, undefined,
      () => assert.fail("scene must retain the ordinary input"), () => [bytes / 4, 1, aliased]);
    assert.equal(retained[1], "outside-model");
    assert.equal(retained[6].byteLength, bytes);
    assert.equal(aliased.byteLength, 0);

    const oversized = raster(2048, 1024, brown);
    assert.throws(() => choose(oversized, oversized), exhausted);

    // Each image fits on its own. Their combined size exceeds the 96 WASM pages.
    const base = raster(1024, 832, brown), trial = raster(1024, 832, [255,255,255,255]);
    trial[2][0] = 254;
    assert.equal(choose(base, trial)[1], "outside-model");
    trial[2][0] = 255;
    assert.throws(() => choose(base, trial), exhausted);

    const small = raster(2, 1, brown), white = raster(2, 1, [255,255,255,255]);
    white[2][7] = 254;
    assert.equal(choose(small, white)[1], "outside-model");
    white[2][7] = 255;
    const result = choose(small, white);
    assert.equal(result[1], "improved");
    assert.deepEqual(result[6], white[2]);

    const foreign = runInNewContext("[2, 1, new Uint8ClampedArray(8).fill(255)]");
    assert.equal(choose(small, foreign)[1], "improved");
    assert.deepEqual(program.compareMaterialRasters(false, true, undefined,
      () => assert.fail("identical complete fields need no alternative"), () => foreign),
      ["preserved", "not-dirtier", 0]);
    const impostor = new Uint8Array(8).fill(255);
    Object.defineProperty(impostor, Symbol.toStringTag, {value:"Uint8ClampedArray"});
    assert.throws(() => choose(small, [2, 1, impostor]), /expected RGBA8 pixels/);
  } finally { program.free(); }
}

test("swatch readback can reject a trial by one pixel and recovers after memory exhaustion", () => {
  const entry = new URL("../index.js", import.meta.url).href;
  const wasm = new URL("../pkg/labcolors_bg.wasm", import.meta.url).href;
  const run = spawnSync(process.execPath, ["--wasm-max-mem-pages=96", "--input-type=module", "--eval",
    `await (${checkReadback})(${JSON.stringify(entry)}, ${JSON.stringify(wasm)})`],
  {encoding:"utf8", timeout:15000});
  assert.equal(run.status, 0, run.stderr || String(run.error));
});


test("wire composition readback carries intrinsic pigment pins independently of scalar material ranks", async () => {
  const {readFileSync} = await import("node:fs");
  const {default:init, colors, compileProgramWire} = await import("../index.js");
  await init({module_or_path:readFileSync(new URL("../pkg/labcolors_bg.wasm",import.meta.url))});
  const ordinary = {}, alternative = {};
  const pigments = colors();
  const source = pigments.role("source", "#b97a57", {domain:{palette:["#ffffff", "#b97a57"]}});
  const ink = source.on(pigments.surface("sheet"));
  const palette = compileProgramWire(pigments.encode({ink}).bytes, 1);
  try {
    const seen = new Set();
    const prepare = (ports, pins) => {
      assert.equal(ports.length, 0);
      assert.equal(pins.length, 2);
      seen.add(pins[1]);
      return pins[1] === 0xffffff ? alternative : ordinary;
    };
    const render = input => [1,1,new Uint8ClampedArray(input === ordinary ? [185,122,87,255] : [255,255,255,255])];
    const reference = palette.captureRasterReference(...render(alternative));
    try {
      const suspended = fn => async (...args) => {
        await new Promise(resolve => setImmediate(resolve));
        return fn(...args);
      };
      for (const [pick, expected] of [
        [() => palette.preferCleanerComposition("isolated-swatch", ordinary, undefined, prepare, render), "improved"],
        [() => palette.preferReferenceComposition(reference, ordinary, undefined, prepare, render), "toward-reference"],
        [() => palette.preferCleanerCompositionAsync("isolated-swatch", ordinary, undefined, suspended(prepare), suspended(render)), "improved"],
        [() => palette.preferReferenceCompositionAsync(reference, ordinary, undefined, suspended(prepare), suspended(render)), "toward-reference"],
      ]) {
        seen.clear();
        const selected = await pick();
        assert.equal(selected[0], alternative);
        assert.equal(selected[1], expected);
        assert.deepEqual(seen, new Set([0xb97a57, 0xffffff]));
        assert.deepEqual([...selected[6]], [255,255,255,255]);
      }
      for (const [choose, args] of [
        [palette.preferCleanerCompositionAsync, ["isolated-swatch", ordinary, undefined, prepare, render]],
        [palette.preferReferenceCompositionAsync, [reference, ordinary, undefined, prepare, render, undefined]],
      ]) {
        const full = await choose.call(palette, ...args);
        const frame = await choose.call(palette, ...args, false);
        assert.deepEqual(frame, full.slice(0, 4));
        assert.deepEqual(full.slice(4), [1, 1, Uint8ClampedArray.of(255, 255, 255, 255)]);
      }
      const failure = new Error("observation cancelled");
      await assert.rejects(palette.preferCleanerCompositionAsync("isolated-swatch", ordinary, undefined, prepare,
        suspended(frame => { if (frame === alternative) throw failure; return render(frame); })), error => error === failure);
    } finally { reference.free(); }
  } finally { palette.free(); }
});

test("a path proposes the authored paint, a palette tries only its listed paints", async () => {
  const {readFileSync} = await import("node:fs");
  const {default:init, compileProgramWire} = await import("../index.js");
  const {ProgramWireBuilderV3} = await import("../program-wire/abi-v3.js");
  await init({module_or_path:readFileSync(new URL("../pkg/labcolors_bg.wasm",import.meta.url))});
  const image = gray => [1,1,new Uint8ClampedArray([gray,gray,gray,255])];
  const registration = [new Uint32Array([62,0]),new Float64Array([0x606060,1]),new Float64Array([0x626262,1])];
  for (const domain of [{path:[]}, {path:[[50,60,70],[96,96,96]]}, {palette:[[97,97,97],[98,98,98]]}]) {
    const wire = new ProgramWireBuilderV3().colorTarget(12,[98,98,98],{appearance:62,domain})
      .surfaceInputPort(31).solidPaint(42,12).inputSurface(51,31).pointOccurrence(62,42,51)
      .output(92,42).compose([12]).finish();
    const program = compileProgramWire(wire,1);
    const reference = program.captureRasterReference(...image(96));
    const proposals = [];
    try {
      const selected = program.preferReferenceComposition(reference, {gray:98}, undefined, (_ports,pins) => {
        assert.equal(pins[0],12);
        proposals.push(pins[1]);
        return {gray:pins[1] & 255};
      }, frame => image(frame.gray), registration);
      assert.equal(selected[1],"toward-reference");
      assert.equal(selected[0].gray,domain.path ? 96 : 97);
      assert.deepEqual(new Set(proposals),new Set(domain.path ? [0x606060] : [0x616161,0x626262]));
    } finally { reference.free(); program.free(); }
  }
});

test("authored source paints survive WASM memory growth during renderer readback", async () => {
  const {readFileSync} = await import("node:fs");
  const {default:init, compileProgramWire} = await import("../index.js");
  const {default:wasm} = await import("../pkg/labcolors.js");
  const {ProgramWireBuilderV3} = await import("../program-wire/abi-v3.js");
  await init({module_or_path:readFileSync(new URL("../pkg/labcolors_bg.wasm",import.meta.url))});
  const {memory} = await wasm();
  const wire = new ProgramWireBuilderV3().colorTarget(12,[96,96,96],{appearance:62})
    .surfaceInputPort(31).solidPaint(42,12).inputSurface(51,31).pointOccurrence(62,42,51)
    .output(92,42).compose([12]).finish();
  const program = compileProgramWire(wire,1);
  const ordinary = {}, authored = {};
  const image = frame => [1,1,new Uint8ClampedArray(frame === authored ? [96,96,96,255] : [98,98,98,255])];
  const reference = program.captureRasterReference(...image(authored));
  try {
    // Use a new page outside the allocator's live data for the renderer-owned views.
    const offset = memory.grow(1) * 65_536;
    const registration = new Uint32Array(memory.buffer,offset,2);
    const original = new Float64Array(memory.buffer,offset+8,2);
    const current = new Float64Array(memory.buffer,offset+24,2);
    registration.set([62,0]);
    original.set([0x606060,1]);
    current.set([0x626262,1]);
    const selected = program.preferReferenceComposition(reference,ordinary,undefined,(_ports,pins) => {
      assert.deepEqual([...pins],[12,0x606060]);
      return authored;
    }, frame => {
      if (frame === ordinary) memory.grow(1);
      return image(frame);
    },[registration,original,current]);
    assert.equal(registration.byteLength,0);
    assert.equal(selected[0],authored);
    assert.equal(selected[1],"toward-reference");
  } finally { reference.free(); program.free(); }
});

test("capturing a ready composition preserves aliased pixels and material ports across heap growth", async () => {
  const {readFileSync} = await import("node:fs");
  const {default:init, compileColorProgram} = await import("../index.js");
  const {default:wasm} = await import("../pkg/labcolors.js");
  const {ProgramWireBuilderV3} = await import("../program-wire/abi-v3.js");
  await init({module_or_path:readFileSync(new URL("../pkg/labcolors_bg.wasm",import.meta.url))});
  const {memory} = await wasm();
  const wire = new ProgramWireBuilderV3().colorTarget(12,[96,96,96],{appearance:62})
    .surfaceInputPort(31).solidPaint(42,12).inputSurface(51,31).pointOccurrence(62,42,51)
    .output(92,42).compose([12]).finish();
  const program = compileColorProgram(wire,1);
  const snapshot = program.updateObserved(1n,Uint32Array.of(1),Uint8Array.of(245,245,245),1);
  const capture = (pixels, ports) => program.captureCompositionReference(pixels.length/4, 1, pixels,
    snapshot, snapshot, ports, true, () => assert.fail("capturing a reference does not request a trial"));
  try {
    // Grow beyond the previous heap; the appended pages have no live allocations.
    // The deliberately invalid opacity must still be read after copying the image.
    const pages = memory.buffer.byteLength / 65536 + 1;
    const start = memory.grow(pages)*65536;
    const ports = new Float64Array(memory.buffer, start, 2);
    ports.set([13, 2]);
    const rgba = new Uint8ClampedArray(memory.buffer, start+16, pages*65536-16);
    rgba.fill(255);
    assert.throws(() => capture(rgba, ports), error => error.code === "program_update");
    assert.equal(ports.byteLength, 0);
    assert.equal(rgba.byteLength, 0);
    for (const bytes of [Uint8Array, Uint8ClampedArray]) {
      const reference = capture(bytes.of(96,96,96,255), undefined);
      assert.ok(reference);
      reference.free();
    }
  } finally { snapshot.free(); program.free(); }
});

test("a suspended reference comparison owns its source projection and releases the live program", async () => {
  const {readFileSync} = await import("node:fs");
  const {default:init, compileProgramWire} = await import("../index.js");
  const {ProgramWireBuilderV3} = await import("../program-wire/abi-v3.js");
  await init({module_or_path:readFileSync(new URL("../pkg/labcolors_bg.wasm",import.meta.url))});
  const wire = new ProgramWireBuilderV3().colorTarget(12,[96,96,96],{appearance:62})
    .surfaceInputPort(31).solidPaint(42,12).inputSurface(51,31).pointOccurrence(62,42,51)
    .output(92,42).compose([12]).finish();
  const program = compileProgramWire(wire,1);
  const ordinary = {}, authored = {};
  const image = frame => [1,1,new Uint8ClampedArray(frame === authored ? [96,96,96,255] : [98,98,98,255])];
  const reference = program.captureRasterReference(...image(authored));
  const authoredRows = Float64Array.of(0x606060,1);
  let start, resume;
  const started = new Promise(resolve => { start = resolve; });
  const waiting = new Promise(resolve => { resume = resolve; });
  const pending = program.preferReferenceCompositionAsync(reference, ordinary, undefined, async (_ports, pins) => {
    assert.deepEqual([...pins], [12,0x606060]);
    return authored;
  }, async frame => {
    if (frame === ordinary) {
      start();
      await waiting;
    }
    return image(frame);
  }, [Uint32Array.of(62,0), authoredRows, Float64Array.of(0x626262,1)]);
  try {
    await Promise.race([started, pending.then(() => assert.fail("comparison completed before readback"))]);
    authoredRows[0] = 0;
  } finally {
    reference.free();
    program.free();
    resume();
  }
  const [frame, decision, , , , , rgba] = await pending;
  assert.equal(frame, authored);
  assert.equal(decision, "toward-reference");
  assert.deepEqual([...rgba], [96,96,96,255]);
});
