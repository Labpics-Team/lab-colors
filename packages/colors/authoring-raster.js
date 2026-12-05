import { rasterPaintProposal } from "./pkg/labcolors.js";
import { acceptWithRasterRows } from "./program-transaction.js";
import { ProgramWireError, PROGRAM_WIRE_TOO_MANY_ENTRIES } from "./program-wire/encoding.js";
import { authoringError } from "./authoring.js";
import { compositionPaints, copyColorFrame, cssColor, parseColorContext, rebindColorContext, resolveColorContext, updateColorSnapshot } from "./authoring-frame.js";

function readBitmap(image) {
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
    if (material.choices !== undefined) {
      // The new proposal can select a different opacity, including on an unexported use.
      visible.set(use, desired);
      continue;
    }
    const opacity = typeof material === "number" ? material : frame.opacities[material.id];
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

function authoredContext(authoredReference, graph) {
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
    authoringError("raster.reference", "the authored reference has no ready composition", "color_invalid_context");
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
    let next;
    try { next = { paints, ...constrained({ kind, paints }) }; }
    catch (error) {
      if (error instanceof ProgramWireError && error.code === PROGRAM_WIRE_TOO_MANY_ENTRIES) return null;
      throw error;
    }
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

// Each authored use has one physical pigment and at most one local opacity on
// that pigment. All uses of a phase port share its 256 values. An expanded V3
// document supplies separate occurrence ids for those same values.
function rasterLayout(graph) {
  const phaseNames = new Map();
  for (const node of graph.materialPhaseUses.keys()) phaseNames.set(node.handle, node.policy.opacity.id);
  const uses = new Map(), phases = new Map(), rows = [];
  for (const [id, node] of graph.occurrences) {
    let use = uses.get(node.handle);
    if (!use) {
      const name = phaseNames.get(node.handle);
      const offset = rows.length;
      rows.push(id, 0);
      let phase = phases.get(name);
      if (name !== undefined && phase === undefined) {
        phase = {handle: node.handle, offset};
        phases.set(name, phase);
        for (let byte = 1; byte < 256; byte++) rows.push(id, byte);
      }
      use = {offset, phase};
      uses.set(node.handle, use);
    }
    if (node.materialByte !== undefined && use.phase?.handle === node.handle) {
      rows[use.phase.offset + 2 * node.materialByte] = id;
    }
  }
  return {uses, phases, rows: new Uint32Array(rows)};
}

function rasterRendering({uses, phases}, rows, values, {context, opacities}) {
  return Object.freeze({context, values, ...(opacities === undefined ? {} : {opacities}),
    sample(byte) {
      if (!Number.isInteger(byte) || byte < 0 || byte > 255) {
        authoringError("raster.sample", "expected a material byte from 0 through 255", "color_invalid_context");
      }
      const opacities = Object.fromEntries([...phases].map(([name, phase]) => [name, rows[phase.offset + 2 * byte + 1]]));
      return Object.freeze({byte, opacities: Object.freeze(opacities), paint(handle) {
        const use = uses.get(handle);
        if (!use) authoringError("raster.paint", "expected a reachable use of this program", "color_foreign_reference");
        const packed = rows[use.offset];
        const opacity = rows[(use.phase ? use.phase.offset + 2 * byte : use.offset) + 1];
        const rgb = Object.freeze([packed >>> 16, (packed >>> 8) & 255, packed & 255]);
        return Object.freeze({rgb, opacity, css: cssColor(rgb, opacity)});
      }});
    },
  });
}

function rasterFrame(runtime, graph, registration, context, revision, commit, environment) {
  let snapshot, frame, rows;
  try {
    const accept = acceptWithRasterRows(registration.rows, (proposal, physical) => {
      snapshot = proposal;
      frame = copyColorFrame(proposal, graph, context);
      rows = physical;
      return commit;
    });
    const returned = updateColorSnapshot(runtime, graph, context, revision, accept);
    // Unknown observations return a snapshot directly without host acceptance.
    if (!snapshot) {
      snapshot = returned;
      frame = copyColorFrame(snapshot, graph, context);
    }
    if (frame.state !== "ready" && frame.state !== "modeled") return {frame};
    if (!rows) authoringError("raster.paint", "Core omitted the verified physical paints", "color_core_contract");
    return {frame, rows, rendering: rasterRendering(registration, rows, frame.values, environment ?? frame)};
  } finally { snapshot?.free(); }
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
        try { session = constrained({kind, paints}); }
        catch (error) {
          if (error instanceof ProgramWireError && error.code === PROGRAM_WIRE_TOO_MANY_ENTRIES) return "proposal-limit";
          throw error;
        }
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
export function matchComposition(reference, values, graph, runtime, constrained) {
  const before = parseColorContext(graph, reference), current = parseColorContext(graph, values);
  if (before.scene || before.pixels.length || current.scene || current.pixels.length) {
    authoringError("composition", "use a registered raster comparison for observed pixels", "color_unsupported_context");
  }
  const original = resolveColorContext(runtime, graph, before, 1n);
  const usable = frame => frame.state === "ready" || frame.state === "modeled";
  const unavailable = (source, proposed) => Object.freeze({state: "unavailable", source, proposed, fieldRelation: "unavailable"});
  if (!usable(original)) return unavailable("reference", original);
  const ordinary = resolveColorContext(runtime, graph, current, 2n);
  if (!usable(ordinary) && ordinary.state !== "unresolved") return unavailable("current", ordinary);

  const grounds = [], ids = new Map();
  const register = context => new Map(context.colors.map(({name, value}) => {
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
  const handles = [...graph.compositionSlots.keys()];
  const slots = new Map(handles.map((node, slot) => [node, slot]));
  const roots = [...new Set(graph.outputs.map(({node}) => node))];
  const rootIndices = new Map(roots.map((node,i) => [node,i]));
  const usePaths = roots.map(node => {
    const path = [];
    while (node.kind === "use") {
      path.push(node);
      node = node.against;
    }
    return {path: path.reverse(), input: node.id};
  });
  const passes = (registered, paint) => usePaths.map(({path, input}) => {
    const row = [registered.get(input)];
    for (const node of path) {
      const [value, alpha] = paint(node);
      row.push(value, alpha);
    }
    return row;
  });
  let candidate, previous;
  const read = slot => {
    const frame = slot === -1 ? original : slot === 0 ? ordinary : candidate;
    const paints = compositionPaints.get(frame);
    return passes(slot === -1 ? referenceGrounds : currentGrounds, node => {
      const {rgb, opacity} = paints.get(node.handle);
      return [(rgb[0] << 16) | (rgb[1] << 8) | rgb[2], opacity];
    });
  };
  const structure = ports => {
    const byPort = new Map();
    for (let i = 0; i < ports.length; i += 2) byPort.set(ports[i], ports[i + 1]);
    return passes(currentGrounds, node => {
      const material = node.policy.opacity;
      const alpha = typeof material === "number" ? material : byPort.get(graph.compositionMaterials.get(material).port);
      return [slots.get(node), alpha];
    });
  };
  const prepare = (ports, pins) => {
    const paints = new Map();
    for (let i = 0; i < pins.length; i += 2) paints.set(handles[pins[i]].handle, pins[i + 1]);
    if (!previous || !samePaints(previous.paints, paints)) {
      let session;
      try { session = constrained({kind: "composition", paints}); }
      catch (error) {
        if (error instanceof ProgramWireError && error.code === PROGRAM_WIRE_TOO_MANY_ENTRIES) return "proposal-limit";
        throw error;
      }
      previous?.runtime.free();
      const portIds = new Map([...graph.compositionMaterials].map(([material,{port}]) =>
        [port, session.graph.compositionMaterials.get(material).port]));
      previous = {...session, paints, portIds};
    }
    const opacities = ports.slice();
    for (let i = 0; i < opacities.length; i += 2) opacities[i] = previous.portIds.get(opacities[i]);
    const placed = {...current, opacities};
    let snapshot, status;
    try {
      updateColorSnapshot(previous.runtime, previous.graph, placed, 2n, proposal => {
        snapshot = proposal;
        if (proposal.state === "ready") {
          candidate = copyColorFrame(proposal, previous.graph, placed);
          status = "ready";
        } else status = proposal.reason === "limit" ? "search-limit" : "not-ready";
        return false;
      });
      return status;
    } finally { snapshot?.free(); }
  };
  try {
    const [action, slot, selected] = runtime.matchSourceOver(usable(ordinary), current.opacities, read, structure, prepare);
    if (selected === undefined) return unavailable("current", ordinary);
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
    const result = {state: "ready", scope: "declared-source-over", frame: slot === 0 ? ordinary : candidate,
      composition, fieldRelation: "unavailable"};
    return Object.freeze(action === "preserved" || action === "restored"
      ? {...result, relation: action, basis: "identical-composition-inputs"}
      : {...result, relation: "unavailable", reason: action});
  } finally { previous?.runtime.free(); }
}
