import { cleanlinessPresentationModel, rasterPaintProposal } from "./pkg/labcolors.js";
import { acceptWithRasterRows } from "./program-transaction.js";
import { ProgramWireError, PROGRAM_WIRE_TOO_MANY_ENTRIES } from "./program-wire/encoding.js";
import { authoringError, ColorAuthoringError } from "./authoring.js";
import { opacityAt } from "./authoring-material-field.js";
import { copyColorFrame, cssColor, describeUnavailableFrame, parseColorContext, rebindColorContext, resolveColorContext, updateColorSnapshot } from "./authoring-frame.js";

export function readBitmap(image) {
  const prototype = globalThis.ImageData?.prototype;
  const read = (key) => Object.getOwnPropertyDescriptor(prototype, key).get.call(image);
  let width, height, data, colorSpace;
  try {
    width = read("width");
    height = read("height");
    data = read("data");
    colorSpace = read("colorSpace");
  } catch {
    authoringError("raster.draw", "expected ImageData from the renderer", "color_invalid_context");
  }
  const typedArray = Object.getPrototypeOf(Uint8ClampedArray.prototype);
  const tag = Object.getOwnPropertyDescriptor(typedArray, Symbol.toStringTag).get.call(data);
  if (colorSpace !== "srgb" || tag !== "Uint8ClampedArray") {
    authoringError("raster.draw", "expected an sRGB rgba-unorm8 bitmap", "color_unsupported_context");
  }
  if (Object.getOwnPropertyDescriptor(typedArray, "length").get.call(data) !== width * height * 4) {
    authoringError("raster.draw", "the rendered pixel buffer is detached", "color_invalid_context");
  }
  return { width, height, data };
}

function retain({ width, height, data }) {
  return new ImageData(new Uint8ClampedArray(data), width, height, { colorSpace: "srgb" });
}

function project(relation, fieldRelation, image, frame, reason) {
  return Object.freeze({ state: "ready", scope: "renderer-bitmap", relation, fieldRelation, image, frame,
    ...(reason === undefined ? { basis: "exact-bitmap-identity" } : { reason }) });
}

function paintProposals(expectations, frame) {
  const inverse = new Map(), visible = new Map();
  for (const { use, cases } of frame.reference) {
    const { rgb, material, variableBackdrop } = expectations.get(use);
    const desired = (rgb[0] << 16) | (rgb[1] << 8) | rgb[2];
    const factors = Array.isArray(material) ? material : [material];
    if (factors.some(factor => factor.choices !== undefined ||
        (typeof factor.id === "string" && frame.pixelOpacities?.[factor.id] !== undefined))) {
      // The new proposal can select a different opacity, including on an unexported use.
      visible.set(use, desired);
      continue;
    }
    const opacity = factors.reduce((alpha, factor) =>
      alpha * (typeof factor === "number" ? factor : frame.opacities[factor.id]), 1);
    // The first physical case supplies a seed only. Core checks the whole
    // declared domain and all original hard conditions for either proposal.
    const first = rasterPaintProposal(rgb, cases[0].actualBackdrop, opacity);
    if (first !== undefined) inverse.set(use, first);
    if (variableBackdrop || (first !== undefined && cases.slice(1).every(({ actualBackdrop }) =>
      rasterPaintProposal(rgb, actualBackdrop, opacity) !== undefined))) {
      visible.set(use, desired);
    }
  }
  return { "try-inverse": inverse, "try-visible": visible };
}

function samePaints(left, right) {
  if (left.size !== right.size) return false;
  for (const [use, rgb] of left) if (right.get(use) !== rgb) return false;
  return true;
}

function materialTrial(constrained, kind, paints) {
  try { return constrained({kind, paints}); }
  catch (error) {
    if (error instanceof ProgramWireError && error.code === PROGRAM_WIRE_TOO_MANY_ENTRIES) return null;
    throw error;
  }
}

export function authoredContext(authoredReference, graph) {
  if (authoredReference === undefined) {
    authoringError("raster.reference", "the program requires an authored reference", "color_invalid_definition");
  }
  const inputs = Object.fromEntries([
    ...graph.inputs.map(({ name }) => [name, authoredReference.get(name)]),
    ...graph.materials.map(({ name, reference }) => [name, reference]),
  ]);
  return parseColorContext(graph, inputs);
}

function paintExpectations(graph, original) {
  const declarations = new Map([...graph.targets.values()].map((node) => [node.handle, node]));
  return new Map(original.reference.map(({ use, cases }) => {
    const node = declarations.get(use);
    return [use, { rgb: cases[0].actualVisible, material: node.policy.opacity, variableBackdrop: node.against.kind === "use" }];
  }));
}

export function captureRasterReference(draw, authoredReference, graph, runtime, constrained) {
  if (typeof draw !== "function") authoringError("raster.draw", "expected a renderer");
  let revision = 1n;
  const original = resolveColorContext(runtime, graph, authoredContext(authoredReference, graph), 1n);
  if (original.state !== "ready") {
    throw new ColorAuthoringError("color_invalid_context", "raster.reference",
      "the authored reference has no ready composition: " + describeUnavailableFrame(original), {cause: original});
  }
  const expectations = paintExpectations(graph, original);
  const reference = readBitmap(draw(original));
  const field = runtime.captureRasterReference(reference.width, reference.height, reference.data);
  if (field === undefined) {
    authoringError("raster.reference", "the reference requires its full opaque backdrop", "color_unsupported_context");
  }
  const sessions = new Map();
  const noPaints = new Map();
  let busy = false, disposed = false;
  function proposalSession(kind, paints) {
    const cached = sessions.get(kind);
    if (cached && samePaints(cached.paints, paints)) return cached;
    const session = materialTrial(constrained, kind, paints);
    if (!session) return null;
    const next = {paints, ...session};
    cached?.runtime.free();
    sessions.set(kind, next);
    return next;
  }
  return Object.freeze({
    resolve(values, options = {}) {
      if (disposed) authoringError("raster.resolve", "reference is disposed", "color_disposed");
      if (busy) authoringError("raster.resolve", "raster resolution is in progress", "color_busy");
      busy = true;
      let choice;
      try {
        if (options === null || typeof options !== "object") {
          authoringError("raster.resolve.options", "expected an options object", "color_invalid_context");
        }
        const { sameViewingContext = false } = options;
        if (typeof sameViewingContext !== "boolean") {
          authoringError("raster.resolve.sameViewingContext", "expected a boolean", "color_invalid_context");
        }
        const current = parseColorContext(graph, values);
        const ordinary = resolveColorContext(runtime, graph, current, ++revision);
        if (ordinary.state !== "ready" && ordinary.state !== "modeled") {
          return Object.freeze({ state: "unavailable", proposed: ordinary, fieldRelation: "unavailable" });
        }
        const normal = readBitmap(draw(ordinary));
        choice = field.start(normal.width, normal.height, normal.data, expectations.size !== 0);
        let plans, retainedNormal, candidate, image;
        for (let action = choice.action(); ; action = choice.action()) {
          if (action !== "try-inverse" && action !== "try-visible" && action !== "try-opacity") {
            const fieldRelation = choice.fieldRelation(sameViewingContext);
            if (action === "restored") return project(action, fieldRelation, retain(image), candidate);
            const selectedImage = retainedNormal ?? retain(normal);
            if (action === "preserved") return project(action, fieldRelation, selectedImage, ordinary);
            return project("unavailable", fieldRelation, selectedImage, ordinary, action);
          }
          const physical = action === "try-opacity";
          const paints = physical ? noPaints : (plans ??= paintProposals(expectations, ordinary))[action];
          if (!physical && paints.size === 0) {
            choice.refused(false);
            continue;
          }
          const session = proposalSession(action, paints);
          if (session === null) {
            choice.proposalLimit();
            continue;
          }
          const placed = physical ? { ...current, opacities: choice.opacityTrial(current.opacities) }
            : rebindColorContext(session.graph, current);
          // All proposals refer to this revision. Release each private preparation
          // without committing it so the same session can try a different tuple.
          let snapshot;
          try {
            updateColorSnapshot(session.runtime, session.graph, placed, revision, proposal => {
              snapshot = proposal;
              if (proposal.state !== "ready") {
                choice.refused(proposal.reason === "limit");
              } else {
                candidate = copyColorFrame(proposal, session.graph, placed);
                retainedNormal ??= retain(normal);
                image = readBitmap(draw(candidate));
                choice.inspect(image.width, image.height, image.data);
              }
              return false;
            });
          } finally { snapshot?.free(); }
        }
      } finally {
        choice?.free();
        busy = false;
      }
    },
    dispose() {
      if (busy) authoringError("raster.dispose", "raster resolution is in progress", "color_busy");
      if (!disposed) {
        for (const session of sessions.values()) session.runtime.free();
        runtime.free();
        field.free();
        disposed = true;
      }
    },
  });
}

// A row carries the effective paint. A phase port can contribute to several
// different products, so its value alone does not identify a paint row.
export function rasterLayout(graph, tokens) {
  const varyingUses = new Set();
  const uses = new Map(), phases = new Map(), rows = [];
  for (const [node, bindings] of graph.materialPhaseUses ?? []) {
    for (const {name, mapping} of bindings) {
      phases.set(name, mapping);
      if (opacityAt(mapping, 0) !== opacityAt(mapping, 255)) varyingUses.add(node.handle);
    }
  }
  for (const [id, node] of graph.occurrences) {
    let use = uses.get(node.handle);
    if (!use) {
      const offset = rows.length;
      const varying = varyingUses.has(node.handle);
      for (let byte = 0; byte < (varying ? 256 : 1); byte++) rows.push(id, byte);
      const opacity = node.policy.opacity;
      use = {offset, varying, factors: Array.isArray(opacity) ? opacity : [opacity]};
      uses.set(node.handle, use);
    }
    if (use.varying && node.materialByte !== undefined) {
      rows[use.offset + 2 * node.materialByte] = id;
    }
  }
  for (const [name, token] of tokens ?? []) {
    const row = uses.get(token.use);
    if (row) uses.set(name, row);
  }
  return {uses, phases, rows: new Uint32Array(rows), portIndices: graph.opacityPortIndices};
}

function rasterRendering(registration, rows, {values, materials}, {context, opacities, pixelOpacities}) {
  const {uses, phases, portIndices} = registration;
  return Object.freeze({context, values, ...(materials && {materials}),
    ...(opacities === undefined ? {} : {opacities}), ...(pixelOpacities && {pixelOpacities}),
    sample(byte) {
      if (!Number.isInteger(byte) || byte < 0 || byte > 255) {
        authoringError("raster.sample", "expected a material byte from 0 through 255", "color_invalid_context");
      }
      const phaseOpacities = Object.fromEntries([...phases].map(([name, mapping]) => [name, opacityAt(mapping, byte)]));
      function readPaint(handle, at, x, y) {
        const use = uses.get(handle);
        if (!use) authoringError("raster.paint", "expected a reachable use of this program", "color_foreign_reference");
        const packed = rows[use.offset];
        let opacity = rows[use.offset + (use.varying ? 2 * byte : 0) + 1];
        if (opacity < 0) {
          if (!at) authoringError("raster.paint", "use paintAt for a spatial opacity", "color_unsupported_context");
          opacity = 1;
          for (const factor of use.factors) {
            if (typeof factor === "number") { opacity *= factor; continue; }
            const plane = typeof factor.id === "string" ? pixelOpacities?.[factor.id] : undefined;
            if (plane === undefined) {
              const scalar = rows[registration.rows.length + portIndices.get(factor)];
              if (!(scalar >= 0 && scalar <= 1)) authoringError("raster.paintAt", "missing selected material", "color_core_contract");
              opacity *= scalar;
            } else {
              const alpha = plane.alphaAt(x, y);
              if (alpha === undefined) authoringError("raster.paintAt", "expected a pixel inside the registered opacity field", "color_invalid_context");
              opacity *= alpha / 255;
            }
          }
        }
        const rgb = Object.freeze([packed >>> 16, (packed >>> 8) & 255, packed & 255]);
        return Object.freeze({rgb, opacity, css: cssColor(rgb, opacity)});
      }
      return Object.freeze({byte, opacities: Object.freeze(phaseOpacities),
        paint: handle => readPaint(handle, false), paintAt: (handle, x, y) => readPaint(handle, true, x, y)});
    },
  });
}

function rasterFrame(runtime, graph, registration, context, revision, commit, environment, readyOnly = false, retainSnapshot = false) {
  let snapshot, frame, rows, failure;
  try {
    const accept = acceptWithRasterRows(registration.rows, (proposal, physical) => {
      snapshot = proposal;
      if (readyOnly && proposal.state !== "ready") {
        failure = proposal.reason === "limit" ? "search-limit" : "not-ready";
        return false;
      }
      frame = copyColorFrame(proposal, graph, context);
      rows = physical;
      return commit;
    }, registration.includeOpacities);
    const returned = updateColorSnapshot(runtime, graph, context, revision, accept);
    if (failure) return {failure};
    // Unknown observations return a snapshot directly without host acceptance.
    if (!snapshot) {
      snapshot = returned;
      frame = copyColorFrame(snapshot, graph, context);
    }
    if (frame.state !== "ready" && frame.state !== "modeled") return {frame};
    if (!rows) authoringError("raster.paint", "Core omitted the verified physical paints", "color_core_contract");
    const result = {frame, rows, rendering: rasterRendering(registration, rows, frame, environment ?? frame)};
    if (retainSnapshot) {
      result.snapshot = snapshot;
      snapshot = undefined;
    }
    return result;
  } finally { snapshot?.free(); }
}

export const physicalPaintRows = Symbol.for("@labpics/colors.physical-paint-rows.v1");

export function fieldObservation(observation) {
  const {presentation = "scene", draw, reference, sameViewingContext = false} = observation ?? {};
  if (typeof draw !== "function" || typeof presentation !== "string") {
    authoringError("preferCleaner", "expected a renderer and a registered presentation", "color_invalid_context");
  }
  if (reference !== undefined && (reference !== "authored" || presentation !== "scene")) {
    authoringError("preferCleaner.reference", "expected an authored reference for the complete scene", "color_invalid_context");
  }
  if (typeof sameViewingContext !== "boolean" || (sameViewingContext && !reference)) {
    authoringError("preferCleaner.sameViewingContext", "expected a boolean for an authored field", "color_invalid_context");
  }
  let model;
  try { model = cleanlinessPresentationModel(presentation) ?? null; }
  catch (error) {
    if (error !== "unknown field presentation") throw error;
    authoringError("preferCleaner", error, "color_invalid_context");
  }
  return {presentation, draw, reference, sameViewingContext, model};
}

export function fieldRenderInput(registration, rows, frame) {
  const {context, values, materials, opacities, pixelOpacities} = frame;
  const {paint, paintAt} = rasterRendering(registration, rows, frame, frame).sample(0);
  return Object.freeze({context, values, ...(materials && {materials}), opacities,
    ...(pixelOpacities && {pixelOpacities}), paint, paintAt});
}

// Reuse a private pinned graph while varying its material. Preparation never
// commits a candidate to the ordinary runtime.
export function compositionTrials(runtime, evaluate) {
  let session;
  return {
    prepare(ports, pins, visible) {
      if (!session || pins.length !== session.pins.length || !pins.every((v, i) => v === session.pins[i]) ||
          visible?.[0] !== session.visible?.[0] || visible?.[1] !== session.visible?.[1]) {
        const trial = runtime.compositionTrialWithVisible(pins, visible);
        if (!trial) return "proposal-limit";
        session?.runtime.free();
        session = {pins, visible, runtime: trial};
      }
      return evaluate(session.runtime, ports);
    },
    restore(trial, ports) {
      try { return evaluate(trial, ports); }
      finally { trial.free(); }
    },
    dispose() { session?.runtime.free(); },
  };
}

export function preferCleaner(values, observation, graph, runtime, authoredReference, tokens) {
  const {presentation, draw, reference, model, sameViewingContext} = fieldObservation(observation);
  const registration = rasterLayout(graph, tokens), current = parseColorContext(graph, values);
  const originalContext = reference === "authored" ? authoredContext(authoredReference, graph) : null;
  // Include raw material ports in physical equality: a shared port can be
  // hidden in every occurrence while remaining a distinct material choice.
  registration.includeOpacities = true;
  const ordinary = rasterFrame(runtime, graph, registration, current, 1n, true, undefined, false, !!originalContext);
  if (!ordinary.rendering) {
    return Object.freeze({state:"unavailable", decision:"unavailable", model, fieldRelation:"unavailable", frame:ordinary.frame,
      ordinaryRgb:null, selectedRgb:null, image:null, rendering:null});
  }
  ordinary[physicalPaintRows] = ordinary.rows;
  const trials = compositionTrials(runtime, (trialRuntime, ports) => {
    const trial = rasterFrame(trialRuntime, graph, registration,
      {...current, opacities:ports}, 1n, false, ordinary.rendering, true);
    if (!trial.rendering) return trial.failure ?? "not-ready";
    // Every physical paint the draw callback can read is present in these rows.
    trial[physicalPaintRows] = trial.rows;
    return trial;
  });
  const render = choice => {
    choice.input = fieldRenderInput(registration, choice.rows, choice.rendering);
    const image = readBitmap(draw(choice.input));
    return [image.width, image.height, image.data];
  };
  let referenceField, referencePaints;
  try {
    if (originalContext) {
      const original = rasterFrame(runtime, graph, registration, originalContext, 2n, false, undefined, false, true);
      try {
        if (original.rendering) {
          referenceField = runtime.captureCompositionReference(...render(original), original.snapshot, ordinary.snapshot,
            current.opacities, sameViewingContext, trials.restore);
          referencePaints = [registration.rows, original.rows, ordinary.rows];
        }
      } finally { original.snapshot?.free(); }
      if (!referenceField) {
        const [width, height, data] = render(ordinary);
        return Object.freeze({state:"ready", model, decision:"reference-unavailable", fieldRelation:"unavailable", frame:ordinary.frame,
          rendering:ordinary.input, ordinaryRgb:null, selectedRgb:null, image:retain({width, height, data})});
      }
    }
    const [selected,decision,original,chosen,width,height,data,fieldRelation = "unavailable"] = referenceField
      ? runtime.preferReferenceComposition(referenceField, ordinary, current.opacities, trials.prepare, render, referencePaints)
      : runtime.preferCleanerComposition(presentation, ordinary, current.opacities, trials.prepare, render);
    const rgb = value => value === null ? null : Object.freeze(Array.from(value));
    return Object.freeze({state:"ready", model, decision, fieldRelation, frame:selected.frame, rendering:selected.input,
      ordinaryRgb:rgb(original), selectedRgb:rgb(chosen), image:new ImageData(data,width,height,{colorSpace:"srgb"})});
  } finally { ordinary.snapshot?.free(); referenceField?.free(); trials.dispose(); }
}

/** Compare the two renderer inputs now, at each common physical material byte. */
export function compareMaterialRaster(values, renderers, authoredReference, graph, runtime, constrained) {
  const { draw, reference = draw, sameViewingContext = false } = renderers ?? {};
  if (typeof draw !== "function" || typeof reference !== "function" || typeof sameViewingContext !== "boolean") {
    authoringError("raster.material", "expected bitmap renderers and a boolean viewing context", "color_invalid_context");
  }
  const registration = rasterLayout(graph);
  const original = rasterFrame(runtime, graph, registration, authoredContext(authoredReference, graph), 1n, true);
  const current = parseColorContext(graph, values);
  const ordinary = rasterFrame(runtime, graph, registration, current, 2n, true);
  if (!ordinary.rendering) {
    return Object.freeze({state: "unavailable", proposed: ordinary.frame, fieldRelation: "unavailable"});
  }
  const ready = {state: "ready", scope: "renderer-material-coordinate"};
  if (!original.rendering) {
    return Object.freeze({...ready, frame: ordinary.frame, rendering: ordinary.rendering,
      relation: "unavailable", reason: "reference-unavailable", fieldRelation: "unavailable", referenceFrame: original.frame});
  }
  const expectations = paintExpectations(graph, original.frame);
  const choices = new Map([[0, ordinary]]), sessions = new Map();
  let plans;
  try {
    const prepare = (kind, ports, slot) => {
      const physical = kind === "try-opacity";
      const paints = physical ? new Map() : (plans ??= paintProposals(expectations, ordinary.frame))[kind];
      if (!physical && !paints.size) return "not-ready";
      let session = sessions.get(kind);
      if (!session) {
        session = materialTrial(constrained, kind, paints);
        if (!session) return "proposal-limit";
        sessions.set(kind, session);
        session.registration = rasterLayout(session.graph);
      }
      const placed = physical ? {...current, opacities: ports} : rebindColorContext(session.graph, current);
      const trial = rasterFrame(session.runtime, session.graph, session.registration, placed, 2n, false, ordinary.rendering);
      if (!trial.rendering) return trial.frame.reason === "search-limit" ? "search-limit" : "not-ready";
      // Geometry and external observations are common. These rows cover every reachable
      // physical paint in the same authored order, including layers without scalar exports.
      for (const [key, prior] of choices) {
        if (prior.rows.length === trial.rows.length && prior.rows.every((value, i) => value === trial.rows[i])) return key;
      }
      choices.set(slot, trial);
      return slot;
    };
    const render = (slot, byte) => {
      const choice = slot < 0 ? original : choices.get(slot);
      const renderer = slot < 0 ? reference : draw;
      const {width, height, data} = readBitmap(renderer(choice.rendering, choice.rendering.sample(byte)));
      return [width, height, data];
    };
    const [action, fieldRelation, slot] = runtime.compareMaterialRasters(expectations.size !== 0,
      sameViewingContext, current.opacities, prepare, render);
    const {frame, rendering} = choices.get(slot);
    const result = {...ready, fieldRelation, frame, rendering};
    return Object.freeze(action === "preserved" || action === "restored"
      ? {...result, relation: action, basis: "exact-bitmap-identity"}
      : {...result, relation: "unavailable", reason: action});
  } finally {
    for (const session of sessions.values()) session.runtime.free();
  }
}

/** Compare registered, replayable source-over passes derived from the program itself. */
export function matchComposition(reference, values, graph, runtime) {
  const before = parseColorContext(graph, reference), current = parseColorContext(graph, values);
  if (before.scene || before.pixels.length || current.scene || current.pixels.length) {
    authoringError("composition", "use a registered raster comparison for observed pixels", "color_unsupported_context");
  }
  const registration = rasterLayout(graph);
  const original = rasterFrame(runtime, graph, registration, before, 1n, true);
  const ordinary = rasterFrame(runtime, graph, registration, current, 2n, true);
  const unavailable = reason => Object.freeze({state: "unavailable", proposed: ordinary.frame, fieldRelation: "unavailable",
    ...(reason ? {reason} : {})});
  if (!ordinary.rendering && (!original.rendering || ordinary.frame.state !== "unresolved")) return unavailable();

  const grounds = [], ids = new Map();
  const register = context => new Map(context.colors.map(({name, value}) => {
    // Two admitted endpoint stops describe exactly the affine command. Use
    // that command for both comparison and playback, independent of API spelling.
    if (!Array.isArray(value) && value.kind === "linear-srgb8" && value.stops.length === 2) {
      value = Object.freeze({kind: "affine-srgb8",
        ...(value.coordinate === undefined ? {} : {coordinate: value.coordinate}),
        from: value.stops[0].color, to: value.stops[1].color});
    }
    // The validated descriptor includes every stop and its coordinate.
    // Unnamed moving fields are registered by their own input port.
    const key = JSON.stringify([name, value]);
    if (!ids.has(key)) {
      ids.set(key, grounds.length);
      grounds.push(Object.freeze({input: name, value}));
    }
    return [name, ids.get(key)];
  }));
  const referenceGrounds = register(before), currentGrounds = register(current);
  const roots = [...new Set(graph.outputs.map(({node}) => node))];
  const rootIndices = new Map(roots.map((node,i) => [node,i]));
  // Only registration crosses the transport. Core recovers backdrop edges,
  // shared pigments and composed opacity factors from its accepted V3 graph.
  const layout = [
    Uint32Array.from(roots, node => graph.occurrenceByUse.get(node.handle)),
    registration.rows.filter((_, i) => i % 2 === 0),
    Uint32Array.from(graph.inputs, ({port}) => port),
    Uint32Array.from(graph.inputs, ({name}) => referenceGrounds.get(name) ?? 0),
    Uint32Array.from(graph.inputs, ({name}) => currentGrounds.get(name) ?? 0),
  ];
  let candidate, previous;
  const read = slot => (slot === -1 ? original : slot === 0 ? ordinary : candidate).rows;
  const prepare = (ports, pins) => {
    if (!previous || pins.length !== previous.pins.length || !pins.every((value,i) => value === previous.pins[i])) {
      const trial = runtime.compositionTrial(pins);
      if (!trial) return "proposal-limit";
      previous?.runtime.free();
      previous = {runtime: trial, pins};
    }
    candidate = rasterFrame(previous.runtime, graph, registration, {...current, opacities: ports}, 2n, false, undefined, true);
    return candidate.failure ?? "ready";
  };
  try {
    const [action, slot, selected] = runtime.matchSourceOver(Boolean(original.rendering), Boolean(ordinary.rendering),
      current.opacities, read, layout, prepare);
    if (selected === undefined) return unavailable(action);
    const selectedPasses = selected.map(([base, ...steps]) => {
      const coats = [];
      for (let j = 0; j < steps.length; j += 2) {
        const packed = steps[j];
        const rgb = Object.freeze([packed >>> 16, (packed >>> 8) & 255, packed & 255]);
        coats.push(Object.freeze({rgb, opacity: steps[j + 1]}));
      }
      return Object.freeze({backdrop: base === null ? null : grounds[base], coats: Object.freeze(coats) });
    });
    const composition = Object.freeze(Object.fromEntries(graph.outputs.map(({name, node}) => [name, selectedPasses[rootIndices.get(node)]])));
    const result = {state: "ready", scope: "declared-source-over", frame: (slot === 0 ? ordinary : candidate).frame,
      composition, fieldRelation: "unavailable"};
    return Object.freeze(action === "preserved" || action === "restored"
      ? {...result, relation: action, basis: "identical-composition-inputs"}
      : {...result, relation: "unavailable", reason: action, ...(original.rendering ? {} : {referenceFrame: original.frame})});
  } finally { previous?.runtime.free(); }
}
