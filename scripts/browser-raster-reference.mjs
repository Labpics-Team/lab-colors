/** Exercises the consumer's actual Canvas 2D compositor and the published authoring API. */
export async function verifyRasterRestoration(api, nonce) {
  // A placed observation specializes its original V3 wire for the registered
  // areas. The physical trial must keep that definition and those same areas.
  const grid = api.pixelGrid({width: 3, height: 1});
  const scene = api.colors(), paper = scene.surface("paper");
  const film = scene.fixed("wash", "#ffffff").on(paper, {
    opacity: scene.opacity({preferred: 0, alternatives:[1]}),
  });
  const swatchProgram = await scene.compile({film});
  const rendererFrame = document.body.appendChild(document.createElement("iframe"));
  try {
    const field = grid.scene({paper: [185,122,87]}, [[film,grid.rectangle(grid.region)]]);
    // ImageData from a separately embedded renderer retains its own realm.
    const canvas = new rendererFrame.contentWindow.OffscreenCanvas(3,1);
    const ctx = canvas.getContext("2d", {alpha:false,willReadFrequently:true});
    const draw = input => {
      ctx.fillStyle = "rgb(" + input.context.paper.join(" ") + ")";
      ctx.fillRect(0,0,3,1);
      ctx.fillStyle = input.paint(film).css;
      ctx.fillRect(0,0,3,1);
      return ctx.getImageData(0,0,3,1);
    };
    const ordinary = swatchProgram.preferCleaner(field, {draw});
    if (ordinary.decision !== "outside-model" || ordinary.model !== null || ordinary.frame.values.film.opacity !== 0)
      throw Error("scene presentation was assessed as an isolated swatch");
    const choice = swatchProgram.preferCleaner(field, {presentation:"isolated-swatch", draw});
    if (choice.decision !== "improved" || choice.frame.scope !== "observed-pixel-areas" ||
        choice.frame.values.film.opacity !== 1 || !choice.image.data.every(v => v === 255))
      throw Error("the selected swatch did not preserve its registered placement or physical frame");
  } finally { rendererFrame.remove(); swatchProgram.dispose(); }
  // A selected material has no input name, even when another input is literally "undefined".
  // Draw each trial from the accepted Core frame in both the caller and a live Worker scope.
  const product = await api.createColors({
    surfaces: {paper: "#b97a57"}, materials: {undefined: 1, film: 1, strength: {preferred: 0, alternatives: [1]}},
    palette: {white: {color: "#ffffff", fixed: true}, ink: {color: "#000000", fixed: true}},
    tokens: {coat: {color: "white", on: "paper", as: "surface", opacity: ["undefined", "strength", "film"]},
      mark: {color: "ink", on: "coat", as: "surface"}}, outputs: ["mark", "strength"],
  });
  const host = document.body.appendChild(document.createElement("div"));
  try {
    const ctx = new OffscreenCanvas(3, 1).getContext("2d", {alpha: false, willReadFrequently: true});
    const seen = new Set();
    const draw = input => {
      const gain = input.materials?.strength, scalar = input.opacities.film;
      if (gain !== 0 && gain !== 1) throw Error("missing selected opacity on renderer input");
      seen.add(gain);
      for (let x = 0; x < 3; x++) {
        ctx.fillStyle = "rgb(185 122 87)";
        ctx.fillRect(x, 0, 1, 1);
        const paint = input.paintAt("coat", x, 0);
        if (paint.opacity !== input.pixelOpacities.undefined.alphaAt(x, 0) / 255 * gain * scalar)
          throw Error("physical opacity did not use the selected trial and the registered address");
        ctx.fillStyle = paint.css;
        ctx.fillRect(x, 0, 1, 1);
      }
      return ctx.getImageData(0, 0, 3, 1);
    };
    const full = grid.coverage(Uint8Array.of(255, 255, 255));
    const changes = {materials: {undefined: full, film: 1}};
    const option = {presentation: "isolated-swatch", draw};
    const reduced = {materials: {undefined: full.patch(grid.region, Uint8Array.of(128, 190, 0)), film: 0.75}};
    const check = (decision, materials, expected) => {
      if (decision !== expected || seen.size !== 2 || materials?.strength !== Number(expected === "improved"))
        throw Error("selected material differs between trial paints and published result: " + JSON.stringify([decision, [...seen], materials]));
      seen.clear();
    };
    for (const [args, decision] of [[changes, "improved"], [reduced, "outside-model"]]) {
      const choice = product.preferCleaner(args, option);
      check(choice.decision, choice.rendering.materials, decision);
      if (choice.frame.materials.strength !== choice.rendering.materials.strength) throw Error("selected render frame mismatch");
    }
    const scope = await product.attach(host, changes, {preferCleaner: option, nonce});
    const first = await scope.settled;
    check(first.observation.decision, first.materials, "improved");
    await scope.update(reduced);
    const next = await scope.settled;
    check(next.observation.decision, next.materials, "outside-model");
  } finally { product.dispose(); host.remove(); }
  const paints = api.colors({reference:{paper:"#ffffff"}});
  const source = paints.role("source", "#b97a57", {domain:{palette:["#ffffff","#b97a57"]}});
  const ink = source.on(paints.surface("paper"));
  const pigmentProgram = await paints.compile({ink});
  try {
    const field = grid.scene({paper:[0,0,0]}, [[ink,grid.rectangle(grid.region)]]);
    const ctx = new OffscreenCanvas(3,1).getContext("2d", {alpha:false,willReadFrequently:true});
    const draw = input => {
      ctx.fillStyle = input.paint(ink).css;
      ctx.fillRect(0,0,3,1);
      return ctx.getImageData(0,0,3,1);
    };
    const picked = pigmentProgram.preferCleaner(field, {presentation:"isolated-swatch", draw});
    if (picked.decision !== "improved" || picked.frame.scope !== "observed-pixel-areas" ||
        picked.rendering.paint(ink).opacity !== 1 || !picked.image.data.every(v => v === 255))
      throw Error("an exact source pigment must keep its coverage, material and complete rendered image");
    const replay = pigmentProgram.preferCleaner(field, {reference:"authored", draw});
    if (replay.decision !== "at-reference" || replay.rendering.paint(ink).rgb.join() !== "185,122,87")
      throw Error("a swatch choice must not replace the author's reference pigment");
  } finally { pigmentProgram.dispose(); }
  // Two distinct occurrences share one pigment. Both visible pins may lead to
  // the same complete physical assignment and the same independently drawn field.
  for (const [maxChange, decision] of [[0.30, "improved"], [0.36, "ambiguous-composition"]]) {
    const system = api.colors(), first = system.surface("canvas"), second = system.surface("preview");
    const ink = system.role("ink", "#b97a57", {identity:{maxHueDeviation:180, chroma:[0,1]}, maxChange}).on(first);
    const preview = system.reapply(ink, second);
    const program = await system.compile({ink, previewInk: preview});
    try {
      const ctx = new OffscreenCanvas(2, 1).getContext("2d", {alpha:false, willReadFrequently:true});
      const draw = input => {
        for (const [x, handle] of [ink, preview].entries()) {
          ctx.fillStyle = input.paint(handle).css;
          ctx.fillRect(x, 0, 1, 1);
        }
        return ctx.getImageData(0, 0, 2, 1);
      };
      const selected = program.preferCleaner({canvas:"#008080", preview:"#008080"},
        {presentation:"isolated-swatch", draw});
      const expected = maxChange === 0.30 ? [0,163,232,255] : [185,122,87,255];
      if (selected.decision !== decision || !selected.image.data.every((value,i) => value === expected[i % 4]))
        throw Error("shared pigment selection " + JSON.stringify([maxChange, selected.decision, [...selected.image.data]]));
    } finally { program.dispose(); }
  }
  // Both ordinary paints have already moved from their authored anchor to pass
  // the text constraint. The proposed source comes from the reference frame.
  const captionSystem = api.colors({reference:{paper:"#d4dbe4"}});
  const caption = captionSystem.role("caption", "#969696")
    .on(captionSystem.surface("paper"), {contrast:"wcag22-text"});
  const captionProgram = await captionSystem.compile({caption});
  try {
    const ctx = new OffscreenCanvas(2, 1).getContext("2d", {alpha:false, willReadFrequently:true});
    const selected = captionProgram.preferCleaner({paper:"#d7dfe6"}, {reference:"authored", draw: input => {
      ctx.fillStyle = "rgb(" + input.context.paper.join(" ") + ")";
      ctx.fillRect(0, 0, 2, 1);
      ctx.fillStyle = input.paint(caption).css;
      ctx.fillRect(0, 0, 1, 1);
      return ctx.getImageData(0, 0, 2, 1);
    }});
    if (selected.decision !== "toward-reference" || selected.rendering.paint(caption).rgb.join() !== "96,96,96" ||
        selected.image.data.join() !== "96,96,96,255,215,223,230,255")
      throw Error("the authored physical source must be retried against the current substrate");
  } finally { captionProgram.dispose(); }
  async function verifyCapturedMaterial() {
    const base = [132, 132, 132], surfaces = {base};
    const c = api.colors({reference: surfaces});
    const coat = c.fixed("coat", base).on(c.surface("base"), {opacity: c.opacity({preferred: 0.5, alternatives: [1]})});
    const program = await c.compile({coat});
    const ctx = new OffscreenCanvas(3, 1).getContext("2d", {willReadFrequently: true});
    const draw = frame => {
      ctx.fillStyle = `rgb(${frame.context.base.join(" ")})`;
      ctx.fillRect(0, 0, 3, 1);
      if (frame.context.base[0] !== base[0]) ctx.clearRect(1, 0, 1, 1);
      ctx.fillStyle = frame.values.coat.css;
      ctx.fillRect(0, 0, 3, 1);
      return ctx.getImageData(0, 0, 3, 1);
    };
    let original, updated;
    try {
      original = program.captureRaster(draw);
      const restored = original.resolve({base: [22, 52, 40]}, {sameViewingContext: true});
      if (restored.fieldRelation !== "not-dirtier" || restored.relation !== "restored" ||
          restored.frame.values.coat.opacity !== 1 ||
          !restored.image.data.every((value, i) => value === (i % 4 === 3 ? 255 : 132))) {
        throw Error("an allowed opaque coat must recover the whole captured backing");
      }
      program.resolve(surfaces, {anchors: {coat: "#ff0000"}});
      updated = program.captureRaster(draw);
      for (const [reference, expected] of [[original, "132,132,132"], [updated, "255,0,0"]]) {
        const result = reference.resolve(surfaces, {sameViewingContext: true});
        if (result.relation !== "preserved" || result.frame.values.coat.rgb.join() !== expected) {
          throw Error("a captured raster must keep the accepted paints from its own capture");
        }
      }
    } finally {updated?.dispose(); original?.dispose(); program.dispose();}
  }
  await verifyCapturedMaterial();
  async function verifyHiddenMaterialPaints() {
    const paper = {paper: "#ffffff"};
    const c = api.colors({reference: paper}), base = c.surface("paper");
    const coat = c.fixed("coat", "#404040").on(base, {opacity: c.opacity("fade", 0)});
    const repeat = c.reapply(coat, base);
    const stain = c.fixed("stain", "#000000").on(repeat, {opacity: c.opacity({preferred: 0.5, alternatives: [1]})});
    const label = c.fixed("label", "#090909").on(stain);
    const materialField = {kind: "unorm8", coordinate: "phase", opacities: {fade: "direct"}};
    const p = await c.compile({label}, {materialField});
    const ctx = new OffscreenCanvas(2, 1).getContext("2d", {willReadFrequently: true});
    function paintField(frame, phase, coverage) {
      ctx.globalAlpha = 1;
      ctx.fillStyle = `rgb(${frame.context.paper.join(" ")})`;
      ctx.fillRect(0, 0, 2, 1);
      for (const [x, use] of [coat, repeat].entries()) {
        const paint = phase.paint(use);
        if (paint.rgb.join() !== "32,32,32" || paint.opacity !== phase.byte / 255 || phase.opacities.fade !== paint.opacity) {
          throw Error("hidden pigment, reapplication or registered opacity differs from the accepted declaration");
        }
        ctx.fillStyle = paint.css;
        ctx.fillRect(x, 0, 1, 1);
      }
      const layer = phase.paint(stain);
      ctx.globalAlpha = coverage * layer.opacity;
      ctx.fillStyle = `rgb(${layer.rgb.join(" ")})`;
      ctx.fillRect(0, 0, 2, 1);
      return ctx.getImageData(0, 0, 2, 1);
    }
    const expected = [], seen = new Set();
    let selected;
    try {
      p.resolve(paper, {anchors: {coat: "#202020"}});
      selected = p.compareMaterialRaster(paper, {sameViewingContext: true,
        reference(frame, phase) {
          const image = paintField(frame, phase, 1);
          expected[phase.byte] = image.data;
          return image;
        },
        draw(frame, phase) {
          if (frame.values.label.rgb.join() !== "9,9,9") throw Error("scalar export changed");
          seen.add(phase.paint(stain).opacity);
          return paintField(frame, phase, 0.5);
        }});
      if (selected.relation !== "restored" || selected.fieldRelation !== "not-dirtier" ||
          !seen.has(0.5) || !seen.has(1)) throw Error("identical scalar exports concealed different hidden paints");
      p.resolve(paper, {anchors: {coat: "#bb7755"}});
    } finally { p.dispose(); }
    for (let byte = 0; byte < 256; byte++) {
      const phase = selected.rendering.sample(byte);
      if (phase.paint(stain).opacity !== 1 || paintField(selected.rendering, phase, 0.5).data.some((v, i) => v !== expected[byte][i])) {
        throw Error("replaying the selected field changed its pixels after disposal");
      }
    }
  }
  await verifyHiddenMaterialPaints();
  for (const withChoice of [false, true]) {
    const paper = {paper: "#eeeeee"};
    const c = api.colors({reference: paper}), base = c.surface("paper");
    const incoming = c.opacity("in", 0), outgoing = c.opacity("out", 1);
    const strength = withChoice ? c.opacity({preferred: 0.75, alternatives: [0.5]}) : 0.75;
    const film = c.fixed("film", "#333333").on(base, {opacity: [incoming, strength, outgoing]});
    const outputs = {caption: c.fixed("caption", "#111111").on(film)};
    const materialField = {kind: "unorm8", coordinate: "fade", opacities: {in: "direct", out: "complement"}};
    const p = await c.compile(outputs, {materialField});
    try {
      const ctx = new OffscreenCanvas(1, 1).getContext("2d", {alpha: false, willReadFrequently: true});
      const phases = new Set();
      const draw = (_, phase) => {
        const k = phase.byte;
        const actual = phase.paint(film), expected = (k / 255) * 0.75 * ((255 - k) / 255);
        if (actual.opacity !== expected || actual.rgb.join() !== "51,51,51" ||
            phase.opacities.in !== k / 255 || phase.opacities.out !== (255 - k) / 255)
          throw Error("material factors lost their coordinate at byte " + k);
        phases.add(k);
        ctx.fillStyle = "#eeeeee";
        ctx.fillRect(0, 0, 1, 1);
        ctx.fillStyle = actual.css;
        ctx.fillRect(0, 0, 1, 1);
        return ctx.getImageData(0, 0, 1, 1);
      };
      const chosen = p.compareMaterialRaster(paper, {draw, sameViewingContext: true});
      if (chosen.relation !== "preserved" || phases.size !== 256) throw Error("incomplete material product readback");
    } finally { p.dispose(); }
  }

  async function verifyUnavailableMaterialReference() {
    const reference = {paper: "#e6e6e6"}, current = {paper: "#000000"};
    const c = api.colors({reference});
    const coat = c.fixed("coat", "#000000").on(c.surface("paper"), {opacity: c.opacity("fade", 0)});
    const ink = c.fixed("ink", "#ffffff").on(coat, {contrast: "wcag22-text"});
    const materialField = {kind: "unorm8", coordinate: "phase", opacities: {fade: "direct"}};
    const p = await c.compile({ink}, {materialField});
    const ctx = new OffscreenCanvas(2, 1).getContext("2d", {willReadFrequently: true});
    try {
      const authored = p.resolve(reference);
      const result = p.compareMaterialRaster(current, {draw() { throw Error("the missing reference reached draw"); }});
      if (result.reason !== "reference-unavailable" || result.referenceFrame.state !== authored.state ||
          result.referenceFrame.reason !== authored.reason || result.frame.state !== "ready" ||
          result.fieldRelation !== "unavailable") throw Error("a missing reference lost the usable ordinary frame");
      const phase = result.rendering.sample(37);
      if (phase.paint(coat).opacity !== 37 / 255 || phase.opacities.fade !== 37 / 255) throw Error("compact paint phase was lost");
      ctx.fillStyle = `rgb(${result.rendering.context.paper.join(" ")})`;
      ctx.fillRect(0, 0, 2, 1);
      ctx.fillStyle = phase.paint(coat).css; ctx.fillRect(0, 0, 2, 1);
      ctx.fillStyle = phase.paint(ink).css; ctx.fillRect(1, 0, 1, 1);
      if (ctx.getImageData(0, 0, 2, 1).data.join() !== "0,0,0,255,255,255,255,255") throw Error("ordinary replay changed");
      const unavailable = p.compareMaterialRaster({paper: null}, {draw() { throw Error("unknown input reached draw"); }});
      if (unavailable.state !== "unavailable" || unavailable.rendering !== undefined) throw Error("unknown input exposed paints");
      for (const byte of [-1, 0.5, 256]) {
        try { result.rendering.sample(byte); throw Error("invalid material byte reached replay"); }
        catch (error) { if (error.code !== "color_invalid_context") throw error; }
      }
      try { phase.paint(c.fixed("unused", "#0099cc").on(c.surface("detached"))); throw Error("unregistered paint"); }
      catch (error) { if (error.code !== "color_foreign_reference") throw error; }
    } finally { p.dispose(); }
    const missing = api.colors(), backing = missing.surface("paper");
    const hidden = missing.fixed("hidden", "#333333").on(backing, {opacity: missing.opacity("fade", 0.5)});
    const malformed = await missing.compile({ink: missing.fixed("ink", "#dddddd").on(hidden)}, {materialField});
    try {
      try { malformed.compareMaterialRaster(current, {draw() { throw Error("missing declaration reached draw"); }}); }
      catch (error) { if (error.code === "color_invalid_definition") return; throw error; }
      throw Error("a missing authored declaration must report a definition error");
    } finally { malformed.dispose(); }
  }
  await verifyUnavailableMaterialReference();

  async function verifyMaterialCoordinate() {
    const initial = [158, 172, 196], update = {base: [70, 66, 91]};
    const c = api.colors({reference: {base: initial}}), base = c.surface("base");
    const coat = c.fixed("undercoat", initial).on(base, {opacity: c.opacity({preferred: 0.5, alternatives: [1]})});
    const repeat = c.reapply(coat, base);
    const marker = c.role("marker", "#383838", {domain: "neutral"}).on(coat, {contrast: "wcag22-text"});
    const outgoing = c.fixed("placeholder", "#f1f5f9").on(coat, {opacity: c.opacity("out", 1)});
    const incoming = c.fixed("photo", "#aaa2eb").on(outgoing, {opacity: c.opacity("in", 0)});
    const mark = c.reapply(marker, incoming);
    c.orderByLightness([mark, incoming]);
    c.separate(mark, incoming, [0.12, 2]);
    const materialField = {kind: "unorm8", coordinate: "load", opacities: {out: "complement", in: "direct"}};
    const p = await c.compile({coat, repeat, mark}, {materialField});
    const canvas = new OffscreenCanvas(8, 4);
    const ctx = canvas.getContext("2d", {colorSpace: "srgb", willReadFrequently: true});
    const draw = (frame, {byte, opacities}) => {
      ctx.globalAlpha = 1;
      const ground = frame.context.base;
      if (Array.isArray(ground)) ctx.fillStyle = `rgb(${ground.join(" ")})`;
      else {
        const gradient = ctx.createLinearGradient(0.5, 0, 7.5, 0);
        gradient.addColorStop(0, `rgb(${ground.from.join(" ")})`);
        gradient.addColorStop(1, `rgb(${ground.to.join(" ")})`);
        ctx.fillStyle = gradient;
      }
      ctx.fillRect(0, 0, 8, 4);
      ctx.fillStyle = (frame.values.coat ?? frame.values.repeat).css; ctx.fillRect(0, 0, 6, 4);
      ctx.fillStyle = frame.values.repeat.css; ctx.fillRect(6, 0, 2, 4);
      ctx.globalAlpha = opacities.out; ctx.fillStyle = "#f1f5f9"; ctx.fillRect(0, 0, 8, 4);
      ctx.globalAlpha = opacities.in; ctx.fillStyle = "#aaa2eb"; ctx.fillRect(0, 0, 8, 4);
      ctx.globalAlpha = 1;
      if (byte > 0 && byte < 255) { ctx.fillStyle = frame.values.mark.css; ctx.fillRect(2, 1, 1, 2); }
      return ctx.getImageData(0, 0, 8, 4);
    };
    try {
      const normal = p.resolve(update), authored = p.resolve({base: initial});
      const at = byte => ({byte, opacities: {in: byte / 255, out: (255 - byte) / 255}});
      const differs = byte => {
        const expected = draw(authored, at(byte)).data;
        return draw(normal, at(byte)).data.some((v,i) => v !== expected[i]);
      };
      if (normal.values.coat.opacity !== 0.5 || normal.values.mark.rgb[0] !== 0 ||
          differs(0) || differs(255) || !differs(37)) throw Error("material control must differ only inside its endpoints");
      const referenceBytes = [];
      const reference = (frame, phase) => {
        referenceBytes.push(phase.byte);
        return draw(frame, phase);
      };
      const good = p.compareMaterialRaster(update, {reference, draw, sameViewingContext: true});
      if (good.relation !== "restored" || good.fieldRelation !== "not-dirtier" ||
          referenceBytes.length < 256 || referenceBytes.slice(-256).some((byte,index) => byte !== index) ||
          good.frame.values.coat.opacity !== 1 || good.frame.values.repeat.opacity !== 1 ||
          good.frame.values.mark.rgb.join() !== "56,56,56") throw Error("shared material and upper pigment did not restore the field together");
      const hidden = await c.compile({repeat, mark}, {materialField});
      try {
        const spatial = {base: {kind: "affine-srgb8", coordinate: "x", from: update.base, to: [71, 67, 91]}};
        const reduced = hidden.compareMaterialRaster(spatial, {draw, sameViewingContext: true});
        if (reduced.relation !== "restored" || reduced.fieldRelation !== "not-dirtier" ||
            reduced.frame.state !== "modeled" || reduced.frame.values.repeat.opacity !== 1 ||
            reduced.frame.values.mark.rgb.join() !== "56,56,56" || reduced.frame.opacities !== undefined) {
          throw Error("the exported reapplication must draw the same physical material as its hidden origin over the gradient");
        }
      } finally { hidden.dispose(); }
      const partial = p.compareMaterialRaster(update, {reference: draw, sameViewingContext: true, draw: (frame, phase) => {
        const image = draw(frame, phase);
        if (frame.values.coat.opacity === 0.5 && phase.byte === 255) image.data[3] = 0;
        return image;
      }});
      if (partial.relation !== "restored" || partial.frame.values.coat.opacity !== 1) throw Error("partial ordinary concealed an exact alternative");
      // The actual display is this immutable background plus one opaque patch at
      // a fixed device-pixel origin. Outside pixels cannot depend on the paints.
      const screen = new OffscreenCanvas(72, 48).getContext("2d", {willReadFrequently: true});
      screen.fillStyle = "#20486a"; screen.fillRect(0, 0, 72, 48);
      screen.fillStyle = "#996622"; screen.fillRect(5, 3, 13, 31);
      const shell = await createImageBitmap(screen.canvas);
      const present = (frame, phase, x = 40) => {
        screen.drawImage(shell, 0, 0);
        screen.putImageData(draw(frame, at(phase)), x, 13);
        return screen.getImageData(0, 0, 72, 48).data;
      };
      try {
        for (const byte of [0, 37, 119, 255]) {
          const expected = present(authored, byte), actual = present(good.frame, byte);
          if (actual.some((v, i) => v !== expected[i])) throw Error("displayed backing and patch differ");
        }
        const expected = present(authored, 37);
        if (!present(good.frame, 37, 41).some((v,i) => v !== expected[i])) throw Error("registration control did not move");
      } finally { shell.close(); }
      for (const change of ["pixel", "clock", "coverage"]) {
        const changed = (frame, phase) => {
          const shifted = change === "clock" && phase.byte === 37;
          const image = draw(frame, shifted ? at(119) : phase);
          if (change === "pixel" && phase.byte === 37) image.data[4 * (8 + 4)] ^= 1;
          if (change === "coverage" && phase.byte === 255) image.data[3] = 0;
          return image;
        };
        const result = p.compareMaterialRaster(update, {draw: changed, reference: draw, sameViewingContext: true});
        if (result.relation !== "unavailable" || result.fieldRelation !== (change === "coverage" ? "unavailable" : "incomparable") ||
            result.frame.values.coat.opacity !== 0.5) throw Error("invalid material restoration with " + change);
      }
      if (p.compareMaterialRaster(update, {draw}).fieldRelation !== "unavailable") throw Error("missing common viewing context");
      const fail = () => { throw Error("renderer stopped"); };
      try { p.compareMaterialRaster(update, {draw: fail}); throw Error("renderer exception was lost"); }
      catch (error) { if (error.message !== "renderer stopped") throw error; }
      if (p.compareMaterialRaster({base: initial}, {draw, sameViewingContext: true}).relation !== "preserved") {
        throw Error("a failed comparison changed the next transaction");
      }
      p.resolve({base: initial}, {anchors: {undercoat: "#a9b0c4"}});
      p.resolve({base: initial}, {anchors: {marker: "#222222"}});
      const rejected = p.resolve({base: null}, {anchors: {undercoat: "#ff0000"}});
      if (rejected.state === "ready" || rejected.state === "modeled") throw Error("rejected anchor update required");
      const accepted=p.resolve({base: initial});
      let draws=0;
      const anchored=p.compareMaterialRaster({base: initial}, {draw: (frame,phase) => {
        draws++;
        if (frame.values.coat.rgb.join() !== accepted.values.coat.rgb.join() ||
            frame.values.mark.rgb.join() !== accepted.values.mark.rgb.join()) throw Error("lost an accepted anchor");
        return draw(frame,phase);
      }, sameViewingContext:true});
      if (anchored.relation !== "preserved" || draws !== 512 || anchored.frame.values.coat.rgb.join() !== "169,176,196") {
        throw Error("ordinary comparison did not use the accepted authored revision");
      }
    } finally { p.dispose(); }
  }
  await verifyMaterialCoordinate();
  async function verifyPhysicalOpacity(api) {
    const canvas = document.createElement("canvas");
    canvas.width = 3;
    canvas.height = 1;
    const ctx = canvas.getContext("2d", {willReadFrequently: true});
    const sameView = {sameViewingContext: true};
    for (const policy of ["allowed", "outside-domain", "requires-separation"]) {
      const c = api.colors({reference: {base: "#ffffff"}}), base = c.surface("base");
      const material = c.opacity({preferred: 0.5, alternatives: [policy === "outside-domain" ? 0.25 : 0]});
      const mark = c.fixed("ink", "#000000").on(base, {opacity: material,
        ...(policy === "requires-separation" ? {separation: [0.01, 1]} : {})});
      const repeat = c.reapply(mark, base);
      const neighbor = c.fixed("neighbor", "#0e0e0e").on(base, {opacity: c.opacity("neighborAlpha", 1)});
      const program = await c.compile({mark, repeat, neighbor});
      let reference, outside = false;
      const draw = frame => {
        const input = frame.context.base;
        const backdrop = Array.isArray(input) ? input : input.from;
        ctx.fillStyle = `rgb(${backdrop.join(" ")})`;
        ctx.fillRect(0, 0, 3, 1);
        for (const [x, paint] of [frame.values.mark, frame.values.repeat, frame.values.neighbor].entries()) {
          ctx.fillStyle = x === 2 && outside ? "rgb(15 15 15)" : paint.css;
          ctx.fillRect(x, 0, 1, 1);
        }
        return ctx.getImageData(0, 0, 3, 1);
      };
      try {
        reference = program.captureRaster(draw);
        const original = reference.resolve({base: "#ffffff", neighborAlpha: 1}, sameView);
        const bytes = original.image.data;
        const current = {base: [bytes[0], bytes[1], bytes[2]], neighborAlpha: 1};
        const ordinary = program.resolve(current);
        if (ordinary.state !== "ready" || draw(ordinary).data[0] === bytes[0]) throw Error("expected a changed ordinary bitmap");
        const restored = reference.resolve(current, sameView);
        if (policy !== "allowed") {
          if (restored.relation !== "unavailable" || restored.fieldRelation !== "incomparable"
              || restored.frame.values.mark.opacity !== ordinary.values.mark.opacity) throw Error("raster trial bypassed the declared domain or separation");
          continue;
        }
        for (const answer of [restored, reference.resolve({...current, base: {kind: "affine-srgb8", from: current.base, to: current.base}}, sameView)]) {
          if (answer.relation !== "restored" || answer.fieldRelation !== "not-dirtier"
              || !bytes.every((value, i) => answer.image.data[i] === value)
              || answer.frame.values.mark.opacity !== 0 || answer.frame.values.repeat.opacity !== 0
              || Object.keys(answer.frame.opacities).join() !== "neighborAlpha"
              || Object.keys(answer.frame.context).join() !== "base") throw Error("the fixed RGB and its shared opacity did not restore the full bitmap");
        }
        if (reference.resolve(current).fieldRelation !== "unavailable") throw Error("missing viewing context");
        outside = true;
        const changed = reference.resolve(current, sameView);
        if (changed.relation !== "unavailable" || changed.fieldRelation !== "incomparable"
            || changed.image.data[8] !== 15 || changed.frame.values.mark.opacity !== ordinary.values.mark.opacity) throw Error("changed neighbor was omitted");
      } finally { reference?.dispose(); program.dispose(); }
    }
  }

  await verifyPhysicalOpacity(api);
  const colors = api.colors({ reference: { base: "#a0a0a0" } });
  const base = colors.surface("base");
  const layer = colors.role("film", "#505050", { domain: "neutral", maxChange: 0.25 });
  const program = await colors.compile({ film: layer.on(base, { opacity: 0.5 }) });
  const canvas = document.createElement("canvas");
  canvas.width = 64;
  canvas.height = 40;
  const context = canvas.getContext("2d", { willReadFrequently: true });
  let surround = 230, drawnWidth = 64;
  const draw = (frame) => {
    context.fillStyle = `rgb(${surround} ${surround} ${surround})`;
    context.fillRect(0, 0, 64, 40);
    const base = frame.context.base;
    if (Array.isArray(base)) {
      context.fillStyle = `rgb(${base.join(" ")})`;
    } else {
      const gradient = context.createLinearGradient(5, 0, 53, 0);
      const stops = base.stops ?? [{ at: 0, color: base.from }, { at: 1, color: base.to }];
      for (const { at, color } of stops) gradient.addColorStop(at, `rgb(${color.join(" ")})`);
      context.fillStyle = gradient;
    }
    context.fillRect(5, 6, 48, 23);
    context.fillStyle = frame.values.film.css;
    context.fillRect(5, 6, 48, 23);
    return context.getImageData(0, 0, drawnWidth, 40);
  };
  const count = (a, b) => {
    let pixels = 0;
    for (let i = 0; i < a.length; i += 4) {
      if (a[i] !== b[i] || a[i + 1] !== b[i + 1] || a[i + 2] !== b[i + 2] || a[i + 3] !== b[i + 3]) pixels++;
    }
    return pixels;
  };
  let reference, limited, protectedReference, layered, layeredReference, placedProgram, placedReference;
  let selectedProgram, selectedReference;
  const sameView = { sameViewingContext: true };
  try {
    reference = program.captureRaster(draw);
    const unconfirmed = reference.resolve({ base: "#a0a0a0" });
    const original = reference.resolve({ base: "#a0a0a0" }, sameView);
    const ordinary = program.resolve({ base: "#8c8c8c" });
    const originalBytes = original.image.data;
    const ordinaryChanges = count(originalBytes, draw(ordinary).data);
    const restored = reference.resolve({ base: "#8c8c8c" }, sameView);
    const error = count(originalBytes, restored.image.data);
    surround--;
    const different = reference.resolve({ base: "#8c8c8c" }, sameView);
    const reverted = different.frame.values.film.rgb.join() === ordinary.values.film.rgb.join();
    const unknown = reference.resolve({ base: null }, sameView);
    surround++;
    const repeated = reference.resolve({ base: "#8c8c8c" });
    const order = [original.frame, restored.frame, different.frame, unknown.proposed, repeated.frame]
      .map((frame) => frame.revision);
    if (!order.every((revision, i) => i === 0 || revision === order[i - 1] + 1n)
      || repeated.relation !== "restored") throw new Error("raster resolution lost its current revision");
    drawnWidth = 63;
    const cropped = reference.resolve({ base: "#a0a0a0" }, sameView);
    drawnWidth = 64;
    if (unconfirmed.relation !== "preserved" || unconfirmed.fieldRelation !== "unavailable"
      || original.fieldRelation !== "not-dirtier" || restored.fieldRelation !== "not-dirtier"
      || different.fieldRelation !== "incomparable" || unknown.fieldRelation !== "unavailable"
      || cropped.reason !== "incomparable-bitmap" || cropped.fieldRelation !== "unavailable") {
      throw new Error("the field relation must describe the delivered readback and viewing context");
    }

    const rounded = reference.resolve({ base: "#9f9f9f" });
    if (rounded.relation !== "restored" || rounded.frame.values.film.rgb[0] !== 81
      || count(originalBytes, rounded.image.data) !== 0) throw new Error("canvas quantization lost an exact material");

    const chosen = api.colors({reference: {base: "#a0a0a0"}});
    const substrate = chosen.surface("base");
    const selected = chosen.role("layer", "#505050", {domain: "neutral", maxChange: 0.25}).on(substrate,
      {opacity: chosen.opacity({preferred: 0.5, alternatives: [1]})});
    // Only the repeat is exported. The adaptation evidence belongs to the original use.
    selectedProgram = await chosen.compile({film: chosen.reapply(selected, substrate)});
    selectedReference = selectedProgram.captureRaster(draw);
    const selectedResult = selectedReference.resolve({base: "#8c8c8c"}, sameView);
    if (selectedResult.relation !== "restored" || count(originalBytes, selectedResult.image.data) !== 0) {
      throw new Error("raster restoration lost a selectable source material");
    }

    const affine = reference.resolve({ base: { kind: "affine-srgb8", from: "#a0a0a0", to: "#a0a0a0" } });
    if (affine.relation !== "preserved" || affine.frame.state !== "modeled") {
      throw new Error("the renderer bitmap must remain comparable for a modeled ready frame");
    }

    const piecewise = reference.resolve({ base: { kind: "linear-srgb8", stops: [
      { at: 0, color: "#8c8c8c" }, { at: 0.25, color: "#8c8c8c" }, { at: 1, color: "#8c8c8c" },
    ] } });
    if (piecewise.relation !== "restored" || piecewise.frame.state !== "modeled"
      || piecewise.frame.context.base.stops.length !== 3 || count(originalBytes, piecewise.image.data) !== 0) {
      throw new Error("raster restoration lost the positioned field or its rendered appearance");
    }

    const layers = api.colors({ reference: { base: "#a0a0a0", outside: "#000000" } });
    const outside = layers.surface("outside");
    const film = layers.role("film", "#505050", { domain: "neutral", maxChange: 0.25 });
    const panel = layers.role("panel", "#000000", { domain: "neutral" });
    layered = await layers.compile({ film: film.on(layers.surface("base"), { opacity: 0.5 }),
      panel: panel.on(outside, { opacity: 0.5 }) });
    layeredReference = layered.captureRaster((frame) => {
      context.fillStyle = frame.values.panel.css;
      context.fillRect(0, 0, 64, 40);
      return draw(frame); // The opaque scene covers the panel in this renderer.
    });
    const occluded = layeredReference.resolve({ base: "#8c8c8c", outside: "#ffffff" });
    if (occluded.relation !== "restored" || count(originalBytes, occluded.image.data) !== 0) {
      throw new Error("an unreachable, covered paint blocked restoration of the actual bitmap");
    }

    const placedSystem = api.colors({ reference: { base: "#a0a0a0" } });
    const placedBase = placedSystem.surface("base");
    const materialName = "__proto__";
    const placedFilm = placedSystem.role("film", "#505050", { domain: "neutral", maxChange: 0.25 })
      .on(placedBase, { opacity: placedSystem.opacity(materialName, 0.5) });
    const dot = placedSystem.fixed("dot", "#fafafa").on(placedBase);
    placedProgram = await placedSystem.compile({ film: placedFilm, dot });
    const grid = api.pixelGrid({ width: 3, height: 1 });
    const left = grid.points(new Int32Array([0, 0])), right = grid.points(new Int32Array([1, 0]));
    const placements = [[placedFilm, left], [dot, right]];
    const texture = new ImageData(new Uint8ClampedArray([140, 140, 140, 255, 0, 0, 0, 255, 160, 160, 160, 255]), 3, 1);
    const originalPlane = grid.surface(texture);
    const patchedTexture = new ImageData(new Uint8ClampedArray(texture.data), 3, 1);
    patchedTexture.data.set([40, 40, 40, 255], 8);
    const patched = originalPlane.patch({x: 2, y: 0, width: 1, height: 1}, patchedTexture.data.subarray(8));
    placedReference = placedProgram.captureRaster(frame => {
      if (Array.isArray(frame.context.base)) {
        context.fillStyle = `rgb(${frame.context.base.join(" ")})`;
        context.fillRect(0, 0, 3, 1);
      } else context.putImageData(frame.context.base === patched ? patchedTexture : texture, 0, 0);
      for (const [x, paint] of [frame.values.film, frame.values.dot].entries()) {
        context.fillStyle = paint.css;
        context.fillRect(x, 0, 1, 1);
      }
      return context.getImageData(0, 0, 3, 1);
    });
    const placedResult = placedReference.resolve(grid.scene({ base: originalPlane, [materialName]: 0.5 }, placements), sameView);
    if (placedResult.relation !== "restored" || placedResult.frame.scope !== "observed-pixel-areas"
      || placedResult.frame.placements.length !== placements.length
      || !placements.every(([use, area], i) => placedResult.frame.placements[i].use === use
        && placedResult.frame.placements[i].area === area)
      || placedResult.image.data[0] !== 120 || placedResult.image.data[4] !== 250) {
      throw new Error("raster restoration lost a placed use in the constrained graph");
    }
    const changedOutside = placedReference.resolve(grid.scene({ base: patched, [materialName]: 0.5 }, placements), sameView);
    const replayPlaced = placedReference.resolve(placedResult.frame.context, sameView);
    if (placedResult.fieldRelation !== "not-dirtier" || changedOutside.fieldRelation !== "incomparable"
      || changedOutside.frame.context.base !== patched || changedOutside.image.data[8] !== 40
      || placedResult.image.data[8] !== 160 || replayPlaced.fieldRelation !== "not-dirtier"
      || replayPlaced.frame.opacities[materialName] !== 0.5
      || count(replayPlaced.image.data, placedResult.image.data) !== 0) {
      throw new Error("an outside patch lost the full bitmap or its immutable predecessor");
    }

    const protectedSystem = api.colors({ reference: { base: "#c8c8c8" } });
    const protectedBase = protectedSystem.surface("base");
    limited = await protectedSystem.compile({ film: protectedSystem.role("film", "#000000", { domain: "neutral" })
      .on(protectedBase, { opacity: 0.75, contrast: "wcag22-ui" }) });
    protectedReference = limited.captureRaster(draw);
    const protectedResult = protectedReference.resolve({ base: "#6e6e6e" });
    const paint = limited.resolve({ base: "#6e6e6e" }).values.film.rgb;
    if (protectedResult.relation !== "unavailable" || protectedResult.frame.values.film.rgb.join() !== paint.join()) {
      throw new Error("a raster proposal bypassed the declared WCAG condition");
    }
    const result = {
      original: original.relation, restored: restored.relation, changed: different.relation,
      ordinaryChanges, restoredChanges: error, reverted, unknown: unknown.state,
      originalPaint: original.frame.values.film.rgb[0], ordinaryPaint: ordinary.values.film.rgb[0],
      restoredPaint: restored.frame.values.film.rgb[0], opacity: restored.frame.values.film.opacity,
    };
    if (result.original !== "preserved" || result.restored !== "restored" || result.changed !== "unavailable"
      || ordinaryChanges !== 48 * 23 || error !== 0 || !reverted || result.unknown !== "unavailable"
      || result.ordinaryPaint === result.restoredPaint || result.originalPaint === result.restoredPaint
      || result.opacity !== 0.5) throw new Error(JSON.stringify(result));
    return result;
  } finally {
    selectedReference?.dispose();
    selectedProgram?.dispose();
    placedReference?.dispose();
    placedProgram?.dispose();
    layeredReference?.dispose();
    layered?.dispose();
    protectedReference?.dispose();
    limited?.dispose();
    reference?.dispose();
    program.dispose();
  }
}
