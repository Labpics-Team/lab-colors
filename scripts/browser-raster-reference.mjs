/** Exercises the consumer's actual Canvas 2D compositor and the published authoring API. */
export async function verifyRasterRestoration(api) {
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
