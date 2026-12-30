import { authoringError, authoredRgb, observationInputs, snapshotOpacities } from "./authoring.js";
import { isInputMap, observedPixelScope, pixelCoverage, pixelObservation, pixelScene, retainPixelScene, updateObservedPixels } from "./authoring-pixels.js";

export function contextValue(value, path) {
  try {
    if (pixelObservation(value)) return value;
    if (value === null || typeof value !== "object" || Array.isArray(value)) return authoredRgb(value, path);
    const own = (key) => Object.hasOwn(value, key) ? value[key] : undefined;
    const kind = own("kind"), gradient = kind === "linear-srgb8";
    if (!gradient && kind !== "affine-srgb8") authoringError(path + ".kind", "expected linear-srgb8 or affine-srgb8", "color_invalid_context");
    const allowed = gradient ? ["kind", "stops", "coordinate"] : ["kind", "from", "to", "coordinate"];
    for (const key of Object.keys(value)) {
      if (!allowed.includes(key)) authoringError(path + "." + key, "unknown field option", "color_invalid_context");
    }
    const coordinate = own("coordinate");
    if (coordinate !== undefined && (typeof coordinate !== "string" || coordinate.length === 0)) {
      authoringError(path + ".coordinate", "expected a non-empty coordinate name", "color_invalid_context");
    }
    const axis = coordinate === undefined ? {} : { coordinate };
    if (gradient) {
      const source = own("stops");
      if (!Array.isArray(source) || source.length < 2) authoringError(path + ".stops", "expected at least two stops", "color_invalid_context");
      const stops = [];
      for (let i = 0, count = source.length; i < count; i++) {
        const stop = Object.hasOwn(source, i) ? source[i] : null;
        const where = path + ".stops[" + i + "]";
        if (stop === null || typeof stop !== "object" || !Object.hasOwn(stop, "at") || !Object.hasOwn(stop, "color")
            || Object.keys(stop).some(key => key !== "at" && key !== "color")) {
          authoringError(where, "expected {at, color}", "color_invalid_context");
        }
        const at = stop.at;
        if (!Number.isFinite(at) || (i === 0 ? at !== 0 : at <= stops[i - 1].at) || (i === count - 1 && at !== 1)) {
          authoringError(where + ".at", "positions must increase from 0 to 1", "color_invalid_context");
        }
        stops.push(Object.freeze({ at: at === 0 ? 0 : at, color: authoredRgb(stop.color, where + ".color") }));
      }
      return Object.freeze({ kind, ...axis, stops: Object.freeze(stops) });
    }
    return Object.freeze({ kind, ...axis,
      from: authoredRgb(own("from"), `${path}.from`), to: authoredRgb(own("to"), `${path}.to`) });
  } catch (error) {
    if (error?.code === "color_invalid_definition") error.code = "color_invalid_context";
    if (error?.code === "color_invalid_context") throw error;
    authoringError(path, "input could not be read", "color_invalid_context");
  }
}

function placedUses(graph, placed) {
  return placed.proposed.map(({use, area, data}) => {
    const occurrence = graph.occurrenceByUse.get(use);
    if (occurrence === undefined) authoringError("context.scene", "expected a reachable use of this program", "color_foreign_reference");
    return {use, occurrence, area, data};
  });
}

export function rebindColorContext(graph, context) {
  if (!context.scene && !context.opacities && !context.pixelOpacities) return context;
  // A raster proposal adds constraints while lowering; its local wire ids
  // can differ even though the authored inputs and their order are shared.
  const opacities = packScalarOpacities(graph.materials, context.materialValues);
  const pixels = context.pixelOpacities
    ? context.pixels.map(pixel => pixel.port === undefined ? pixel : {...pixel, port: graph.materials[pixel.materialIndex].port})
    : context.pixels;
  const scene = context.scene && {...context.scene, placements: placedUses(graph, context.scene.definition)};
  return {...context, opacities, pixels, scene};
}

function packScalarOpacities(materials, values) {
  if (!values) return undefined;
  const pairs = new Float64Array(Object.keys(values).length * 2);
  let offset = 0;
  for (const {name, port} of materials) {
    if (!Object.hasOwn(values, name)) continue;
    pairs[offset++] = port;
    pairs[offset++] = values[name];
  }
  return pairs;
}

export function parseColorContext(graph, values) {
  if (!isInputMap(values)) authoringError("context", "expected an object with named inputs", "color_invalid_context");
  const placed = pixelScene(values);
  let keys;
  try {
    values = observationInputs(values);
    keys = Object.keys(values);
  }
  catch { authoringError("context", "input names could not be read", "color_invalid_context"); }
  const names = new Set(graph.inputNames);
  for (const key of keys) {
    if (!names.has(key)) authoringError(`context.${key}`, "unknown input", "color_invalid_context");
  }
  const rgb = new Uint8Array(graph.inputs.length * 3), colors = [], unknown = [];
  const fields = [], pixels = [];
  const scalars = graph.materials.length ? Object.create(null) : undefined;
  let namedCoordinates, scene, coverages;
  if (placed) {
    const placements = placedUses(graph, placed);
    scene = {definition: placed, region: placed.region, storage: placed.storage, placements,
      readout: Object.freeze(placements.map(({use, area}) => Object.freeze({use, area})))};
  }
  for (const [index, name] of graph.inputNames.entries()) {
    let value;
    try { value = Object.hasOwn(values, name) ? values[name] : undefined; }
    catch { authoringError(`context.${name}`, "input could not be read", "color_invalid_context"); }
    if (value === undefined || value === null) {
      unknown.push(name);
      continue;
    }
    const materialIndex = index - graph.inputs.length;
    const observation = materialIndex >= 0 ? pixelCoverage(value) : pixelObservation(value);
    if (observation !== undefined) {
      if ((scene ?? pixels[0]) && (scene ?? pixels[0]).region !== observation.region) {
        authoringError(`context.${name}`, "pixel inputs and placements must share one registered grid", "color_unsupported_context");
      }
      if (materialIndex >= 0) {
        (coverages ??= Object.create(null))[name] = value;
        pixels.push({materialIndex, port: graph.materials[materialIndex].port, ...observation});
      } else {
        colors.push(Object.freeze({name, value}));
        pixels.push({inputIndex: index, ...observation});
      }
      continue;
    }
    if (materialIndex >= 0) {
      if (!Number.isFinite(value) || value < 0 || value > 1) authoringError("context." + name,
        "expected a finite opacity in [0, 1] or registered pixel coverage", "color_invalid_context");
      scalars[name] = value === 0 ? 0 : value;
      continue;
    }
    const copied = contextValue(value, `context.${name}`);
    if (!Array.isArray(copied)) {
      const field = { inputIndex: index, name, descriptor: copied };
      if (copied.coordinate !== undefined) {
        namedCoordinates ??= new Map();
        const firstInput = namedCoordinates.get(copied.coordinate) ?? index;
        namedCoordinates.set(copied.coordinate, firstInput);
        field.coordinateInputIndex = firstInput;
      }
      fields.push(Object.freeze(field));
    }
    // The varying slot is ignored by Core admission; endpoints travel separately.
    rgb.set(Array.isArray(copied) ? copied : copied.from ?? copied.stops[0].color, index * 3);
    colors.push(Object.freeze({ name, value: copied, css: cssContextValue(copied) }));
  }
  if (graph.materialField && (scene || pixels.length || fields.some(({descriptor}) => descriptor.coordinate === graph.materialField.coordinate))) {
    authoringError("context", "the byte material coordinate requires an independent declared gradient or point surfaces", "color_unsupported_context");
  }
  if ((scene || pixels.length) && fields.length) {
    authoringError("context", "declared gradients and observed pixels have no shared physical coordinates", "color_unsupported_context");
  }
  const materialValues = scalars && Object.freeze({...scalars});
  return { rgb, opacities: packScalarOpacities(graph.materials, materialValues), materialValues,
    pixelOpacities: coverages && Object.freeze(coverages),
    colors: Object.freeze(colors), unknown: Object.freeze(unknown), fields: Object.freeze(fields), pixels, scene };
}

/** Transport only. Core derives physical cases and selects one assignment. */
export function updateColorField(runtime, revision, context, accept, priority) {
  if (context.fields.length > 1) {
    const inputs = new Uint32Array(context.fields.length), coordinates = new Uint32Array(inputs.length);
    const offsets = new Uint32Array(inputs.length + 1);
    let count = 0;
    for (const [i, {inputIndex, coordinateInputIndex, descriptor}] of context.fields.entries()) {
      inputs[i] = inputIndex;
      coordinates[i] = coordinateInputIndex ?? inputIndex;
      offsets[i] = count;
      count += descriptor.stops?.length ?? 2;
    }
    offsets[inputs.length] = count;
    const positions = new Float64Array(count), colors = new Uint8Array(count * 3);
    for (const [i, {descriptor}] of context.fields.entries()) {
      let offset = offsets[i];
      if (descriptor.stops === undefined) {
        positions[offset + 1] = 1;
        colors.set(descriptor.from, offset * 3);
        colors.set(descriptor.to, (offset + 1) * 3);
      } else for (const stop of descriptor.stops) {
        positions[offset] = stop.at;
        colors.set(stop.color, offset++ * 3);
      }
    }
    const args = [revision, context.rgb, inputs, coordinates, offsets, positions, colors];
    try {
      return accept === undefined ? runtime.updateCoordinateGradients(...args, context.opacities, priority) : runtime.updateCoordinateGradientsWith(...args, accept, context.opacities, priority);
    } catch (error) {
      if (error?.code === "program_field_correlation_required") authoringError("context", "related gradients require a shared coordinate", "color_unsupported_context");
      throw error;
    }
  }
  const [{ inputIndex, descriptor }] = context.fields;
  const args = [revision, context.rgb, inputIndex];
  if (descriptor.kind === "affine-srgb8") {
    args.push(new Uint8Array(descriptor.from), new Uint8Array(descriptor.to));
    return accept === undefined ? runtime.updateDeclaredField(...args, context.opacities, priority) : runtime.updateDeclaredFieldWith(...args, accept, context.opacities, priority);
  }
  const positions = new Float64Array(descriptor.stops.length), colors = new Uint8Array(positions.length * 3);
  for (const [i, { at, color }] of descriptor.stops.entries()) {
    positions[i] = at;
    colors.set(color, i * 3);
  }
  return accept === undefined ? runtime.updateGradient(...args, positions, colors, context.opacities, priority)
    : runtime.updateGradientWith(...args, positions, colors, accept, context.opacities, priority);
}

export function cssColor(rgb, opacity) {
  return `rgb(${rgb[0]} ${rgb[1]} ${rgb[2]} / ${opacity})`;
}

/** Serialization of the authored source, never an expansion into support samples. */
export function cssContextValue(value) {
  if (value.kind === "linear-srgb8") {
    const stops = value.stops.map(({at, color}) => {
      // Keep the authored double's round-trip spelling. Multiplying adjacent
      // binary64 positions by 100 in JS can round them to the same percentage.
      const position = at === 0 ? "0%" : at === 1 ? "100%" : "calc(" + at + " * 100%)";
      return cssColor(color, 1) + " " + position;
    });
    return "linear-gradient(90deg in srgb, " + stops.join(", ") + ")";
  }
  if (!Array.isArray(value)) {
    return `linear-gradient(90deg in srgb, ${cssColor(value.from, 1)} 0%, ${cssColor(value.to, 1)} 100%)`;
  }
  return cssColor(value, 1);
}

function copiedContext(context) {
  const surfaces = Object.fromEntries(context.colors.map(({ name, value }) => [name, value]));
  const opacities = context.materialValues;
  const {pixelOpacities} = context;
  if (opacities) surfaces[snapshotOpacities] = pixelOpacities ? Object.freeze({...opacities, ...pixelOpacities}) : opacities;
  const captured = retainPixelScene(Object.freeze(surfaces), context.scene?.definition);
  return {context: captured, ...(opacities && {opacities}), ...(pixelOpacities && {pixelOpacities})};
}

function declaredContext(context) {
  return context.fields.length || context.pixels.length || context.scene ? copiedContext(context) : {};
}

export function unknownColorFrame(revision, inputs, context) {
  return Object.freeze({ state: "unknown", revision,
    ...(context === undefined ? {} : declaredContext(context)),
    diagnostics: Object.freeze(inputs.map((input) => Object.freeze({ kind: "unknown-input", input }))) });
}

function copyFieldAssessment(snapshot, context) {
  if (context.fields.length === 0) return undefined;
  if (context.fields.length === 1) return copyInputField(snapshot.fieldAssessment?.(), context.fields[0]);
  const reports = snapshot.fieldAssessments();
  if (reports.length !== context.fields.length) authoringError("resolution.field", "Core omitted a declared field", "color_core_contract");
  const fields = Object.freeze(context.fields.map((field, i) => copyInputField(reports[i], field)));
  let sharedRegions;
  if (reports.some(report => report.sharedRegions !== undefined)) {
    const members = new Map(context.fields.map(field => [field.inputIndex, field]));
    sharedRegions = Object.create(null);
    for (const [i, report] of reports.entries()) {
      if (report.sharedRegions !== undefined) {
        const field = context.fields[i];
        sharedRegions[field.descriptor.coordinate] = copySharedRegions(report, field, members);
      }
    }
    Object.freeze(sharedRegions);
  }
  const shared = reports.some(report => report.coordinateInputIndex !== report.inputIndex);
  return Object.freeze({ fields, ...(sharedRegions === undefined ? {} : { sharedRegions }), sourceModel: shared ? "coordinate-opaque-srgb8-fields-v1" : "independent-opaque-srgb8-fields-v1" });
}

function copySharedRegions(report, field, members) {
  const invalid = () => authoringError("resolution.field", "Core returned an invalid shared gradient region", "color_core_contract");
  if (field.descriptor.coordinate === undefined || report.coordinateInputIndex !== field.inputIndex ||
      !Array.isArray(report.sharedRegions) || report.sharedRegions.length !== report.witnesses.length) invalid();
  const event = (value) => {
    const member = members.get(value?.inputIndex);
    if (member === undefined || member.coordinateInputIndex !== field.inputIndex ||
        !Number.isSafeInteger(value.segmentIndex) || value.segmentIndex < 0 ||
        value.segmentIndex >= (member.descriptor.stops?.length ?? 2) - 1 ||
        !Array.isArray(value.coordinate) || value.coordinate.length !== 2) invalid();
    const [n, d] = value.coordinate;
    if (!Number.isSafeInteger(n) || !Number.isSafeInteger(d) || d <= 0 || n < 0 || n > d) invalid();
    return Object.freeze({ input: member.name, segmentIndex: value.segmentIndex, coordinate: Object.freeze([n, d]) });
  };
  return Object.freeze(report.sharedRegions.map(region => {
    if (region?.kind === "at") return Object.freeze({ kind: "at", at: event(region.at) });
    if (region?.kind === "between") return Object.freeze({ kind: "between", lower: event(region.lower), upper: event(region.upper) });
    return invalid();
  }));
}

function copyInputField(report, field) {
  const { inputIndex, descriptor } = field;
  const stops = descriptor.stops;
  const piecewise = stops !== undefined && stops.length > 2;
  const same = (rgb, expected) => expected?.length === 3 && rgb.every((byte, i) => byte === expected[i]);
  if (report === null || report === undefined || report.inputIndex !== inputIndex
    || report.coordinateInputIndex !== (field.coordinateInputIndex ?? inputIndex)
    || report.sourceModel !== (piecewise ? "opaque-piecewise-affine-encoded-srgb8-half-up-v1" : "opaque-affine-encoded-srgb8-half-up-v1")
    || report.domain !== "whole-field" || report.rendering !== "unknown"
    || !same(stops?.[0].color ?? descriptor.from, report.from)
    || !same(stops?.at(-1).color ?? descriptor.to, report.to)
    || (piecewise && (report.stops?.length !== stops.length
      || !stops.every((stop, i) => stop.at === report.stops[i].at && same(stop.color, report.stops[i].color))))) {
    authoringError("resolution.field", "Core omitted the current declared source assessment", "color_core_contract");
  }
  return Object.freeze({ input: field.name, sourceModel: report.sourceModel,
    ...(descriptor.coordinate === undefined ? {} : { coordinate: descriptor.coordinate }),
    caseOffset: report.caseOffset, domain: report.domain, rendering: report.rendering, regionCount: report.regionCount,
    witnesses: Object.freeze(report.witnesses.map((witness) => Object.freeze({
      ...(piecewise ? { segmentIndex: witness.segmentIndex } : {}),
      coordinate: Object.freeze([...witness.coordinate]), nominal: Object.freeze([...witness.nominal]),
    }))) });
}

function fieldScope(field, model) {
  if (field?.fields) return { scope: "nominal-model", fields: field.fields,
    ...(field.sharedRegions === undefined ? {} : { sharedRegions: field.sharedRegions }),
    coverage: Object.freeze({ model, rendering: "unknown", sourceModel: field.sourceModel }) };
  return field === undefined ? {} : { scope: "nominal-model", field,
    coverage: Object.freeze({ model, rendering: field.rendering, sourceModel: field.sourceModel }) };
}

function authoredUse(node, graph) {
  return Object.freeze({ role: node.role.id, use: node.handle, outputs: graph.outputNames.get(node) });
}

export function copyReadyColorFrame(snapshot, graph, context, field = copyFieldAssessment(snapshot, context)) {
  const optimality = snapshot.optimality;
  if (optimality !== "exact" && optimality !== "unfinished") {
    authoringError("resolution.optimality", "Core did not report selection completion", "color_core_contract");
  }
  const cleanliness = snapshot.cleanlinessAssessment();
  if (cleanliness === null) {
    authoringError("resolution.cleanliness", "Core omitted the current quality assessment", "color_core_contract");
  }
  const selections = snapshot.referenceSelections();
  if (selections === null) {
    authoringError("resolution.reference", "Core omitted the current adaptation evidence", "color_core_contract");
  }
  const reference = Object.freeze(selections.map((selection) => {
    const node = graph.targets.get(selection.targetId);
    if (node === undefined || graph.occurrences.get(selection.occurrenceId) !== node) {
      authoringError("resolution.reference", "Core evidence refers to an undeclared use", "color_core_contract");
    }
    return Object.freeze({ role: node.role.id, use: node.handle, outputs: graph.outputNames.get(node),
      preference: selection.preference, ...(selection.prefer === undefined ? {} : { prefer: selection.prefer }),
      capacity: selection.capacity, cases: selection.cases });
  }));
  const components = snapshot.selectionComponents();
  if (components === null) {
    authoringError("resolution.selection", "Core omitted the component selection modes", "color_core_contract");
  }
  const selection = Object.freeze(components.map((component) => Object.freeze({
    mode: component.mode,
    uses: Object.freeze(component.targets.map((target) => {
      const node = graph.targets.get(target);
      if (node === undefined) {
        authoringError("resolution.selection", "Core selection refers to an undeclared use", "color_core_contract");
      }
      return authoredUse(node, graph);
    })),
  })));
  const table = snapshot.copyOutputTable();
  const bySlot = new Map();
  for (let i = 0; i < table.length; i += 5) {
    const rgb = Object.freeze([table[i + 1], table[i + 2], table[i + 3]]), opacity = table[i + 4];
    bySlot.set(table[i], Object.freeze({ rgb, opacity, css: cssColor(rgb, opacity) }));
  }
  const pairs = graph.outputs.map(({ name, slot }) => {
    const value = bySlot.get(slot);
    if (value === undefined) authoringError(`resolution.${name}`, "Core omitted a declared output", "color_core_contract");
    return [name, value];
  });
  const materials = graph.materialOutputs?.length ? Object.freeze(Object.fromEntries(graph.materialOutputs.map(({name, slot}) => {
    const value = bySlot.get(slot);
    if (!value) authoringError(`resolution.${name}`, "Core omitted a selected material output", "color_core_contract");
    return [name, value.opacity];
  }))) : undefined;
  return Object.freeze({ state: field === undefined ? "ready" : "modeled", revision: snapshot.revision,
    optimality, cleanliness, reference, selection, ...(graph.materialField ? {materialField: graph.materialField} : {}), ...fieldScope(field, "complete"), ...observedPixelScope(snapshot, context),
    ...(field === undefined ? {} : {
      contextCss: Object.freeze(Object.fromEntries(context.colors.filter(input => input.css !== undefined).map(({ name, css }) => [name, css]))),
    }),
    ...copiedContext(context),
    ...(materials && {materials}), values: Object.freeze(Object.fromEntries(pairs)) });
}

const scenario = new Uint32Array([1]);

export function updateColorSnapshot(runtime, graph, context, revision, accept, priority) {
  if (context.unknown.length > 0) return runtime.updateUnknown(revision, 1);
  if (context.scene || context.pixels.length) return updateObservedPixels(runtime, revision, context, accept, priority);
  if (context.fields.length) return updateColorField(runtime, revision, context, accept, priority);
  return accept === undefined ? runtime.updateObserved(revision, scenario, context.rgb, graph.inputs.length, context.opacities, priority)
    : runtime.updateObservedWith(revision, scenario, context.rgb, graph.inputs.length, accept, context.opacities, priority);
}

export function resolveColorContext(runtime, graph, context, revision, priority) {
  const snapshot = updateColorSnapshot(runtime, graph, context, revision, undefined, priority);
  try { return copyColorFrame(snapshot, graph, context); }
  finally { snapshot.free(); }
}

export function copyColorFrame(snapshot, graph, context) {
  if (snapshot.state === "ready") return copyReadyColorFrame(snapshot, graph, context);
  const revision = snapshot.revision;
  if (snapshot.state === "waiting") return unknownColorFrame(revision, context.unknown, context);
  if (snapshot.state === "stale") return Object.freeze({ state: "stale", revision,
    ...declaredContext(context),
    diagnostics: Object.freeze([
      ...context.unknown.map((input) => Object.freeze({ kind: "unknown-input", input })),
      Object.freeze({ kind: "stale-context", revision }),
    ]) });
  const field = copyFieldAssessment(snapshot, context);
  const pixelScope = observedPixelScope(snapshot, context);
  const coreReason = snapshot.state === "incomplete" ? snapshot.reason : undefined;
  const reason = coreReason === "limit" ? "search-limit" : coreReason;
  if (snapshot.state === "incomplete" && reason !== "ambiguous-preference" && reason !== "search-limit") {
    authoringError("resolution.reason", "Core omitted a supported incomplete reason", "color_core_contract");
  }
  const diagnostics = copyDiagnostics(snapshot, graph, field, pixelScope.region, context.scene, reason);
  if (snapshot.state === "incomplete") return Object.freeze({ state: "unresolved", reason, revision, diagnostics,
    ...(graph.materialField ? {materialField: graph.materialField} : {}), ...declaredContext(context), ...fieldScope(field, "incomplete"), ...pixelScope });
  if (snapshot.state === "unsatisfied" || snapshot.state === "failed") {
    return Object.freeze({ state: "conflict", revision, diagnostics,
      ...(graph.materialField ? {materialField: graph.materialField} : {}), ...declaredContext(context), ...fieldScope(field, "violated"), ...pixelScope });
  }
  authoringError("resolution.state", "Core returned an unknown lifecycle state", "color_core_contract");
}

// The state describes the whole search. A witness describes just one candidate.
export function describeUnavailableFrame(frame) {
  switch (frame.state) {
    case "unresolved": return frame.reason === "search-limit"
      ? "search-limit reached before finding a solution; requirements may still be compatible"
      : "ambiguous-preference: no unique choice";
    case "unknown": return "missing input " + frame.diagnostics.map(d => d.input).join(", ");
    case "modeled": return "gradient model only; use preview() to display it";
    case "conflict": return frame.diagnostics.length
      ? "conflicting requirements; error.cause.diagnostics shows a rejected candidate, not the cause of the conflict"
      : "conflicting requirements";
    default: return frame.state;
  }
}

const pixelEndpoints = new WeakMap();

// Wire ids are unique across constraints and targets. Keep only the authored
// endpoints a violation can refer to, also when it crosses a Worker boundary.
export function pixelDiagnosticEndpoints(graph) {
  let endpoints = pixelEndpoints.get(graph);
  if (!endpoints) {
    endpoints = new Map();
    const id = node => graph.occurrenceByUse.get(node.handle);
    for (const [key, node] of graph.targets) endpoints.set(key, [id(node)]);
    for (const [key, constraint] of graph.constraints) {
      endpoints.set(key, (constraint.nodes ?? [constraint.node]).map(id));
    }
    pixelEndpoints.set(graph, endpoints);
  }
  return endpoints;
}

export function violationOccurrences(violation, endpoints) {
  if (violation.kind === "tonal-hierarchy") return [violation.strongerOccurrenceId, violation.weakerOccurrenceId];
  const ids = endpoints.get(violation.constraintId ?? violation.targetId);
  if (!ids) authoringError("resolution.diagnostics", "Core witness refers to an undeclared requirement", "color_core_contract");
  return ids;
}

function copyDiagnostics(snapshot, graph, field, pixelRegion, scene, reason) {
  const report = snapshot.diagnostics();
  const items = [];
  if (reason === "ambiguous-preference") items.push(Object.freeze({kind: reason}));
  if (reason === "search-limit" && report !== null) {
    items.push(Object.freeze({ kind: reason, visited: report.searchVisited, budget: report.searchBudget,
      ...(report.stoppedAfter === undefined ? {} : { stoppedAfter: report.stoppedAfter }) }));
  }
  for (const [index, violation] of (report?.witness?.violations ?? []).entries()) {
    let coordinates = {};
    if (pixelRegion && !scene && violation.caseIndex !== undefined) {
      const pixelWitness = snapshot.observedPixelWitness(index);
      if (!pixelWitness) authoringError("resolution.diagnostics", "Core omitted the observed pixel for this violation", "color_core_contract");
      coordinates = { pixelWitness };
    }
    if (violation.fieldCase !== null && violation.fieldCase !== undefined) {
      const { inputIndex, caseIndex } = violation.fieldCase;
      const name = Number.isSafeInteger(inputIndex) && inputIndex >= 0 ? graph.inputs[inputIndex]?.name : undefined;
      if (name === undefined) authoringError("resolution.diagnostics", "Core witness refers to an unknown input", "color_core_contract");
      const source = field?.fields?.find((entry) => entry.input === name) ?? (field?.input === name ? field : undefined);
      const witness = Number.isSafeInteger(caseIndex) && caseIndex >= 0 ? source?.witnesses[caseIndex] : undefined;
      if (witness === undefined) authoringError("resolution.diagnostics", "Core witness refers to an unknown field coordinate", "color_core_contract");
      const group = source.coordinate === undefined ? undefined : field.fields?.filter(entry => entry.coordinate === source.coordinate);
      if (group?.length > 1) {
        const sharedRegion = field.sharedRegions?.[source.coordinate]?.[caseIndex];
        coordinates = { ...(sharedRegion === undefined ? {} : { sharedRegion }), fieldWitnesses: Object.freeze(group.map(entry => {
          const peer = entry.witnesses[caseIndex];
          if (peer === undefined || (sharedRegion === undefined && (peer.segmentIndex !== witness.segmentIndex ||
              peer.coordinate[0] !== witness.coordinate[0] || peer.coordinate[1] !== witness.coordinate[1]))) {
            authoringError("resolution.diagnostics", "Core returned inconsistent shared coordinates", "color_core_contract");
          }
          return Object.freeze({ input: entry.input, ...peer });
        })) };
      } else {
        coordinates = { fieldWitness: Object.freeze({ input: source.input, ...witness }) };
      }
    } else if (field !== undefined && violation.caseIndex !== undefined && violation.fieldCase !== null) {
      authoringError("resolution.diagnostics", "Core omitted diagnostic dependency provenance", "color_core_contract");
    }
    const constraint = violation.kind === "hard-constraint" || violation.kind === "tonal-hierarchy"
      ? graph.constraints.get(violation.constraintId) : undefined;
    const materialByte = violation.materialByte ?? constraint?.materialByte;
    if (materialByte !== undefined) coordinates.materialWitness = Object.freeze({coordinate: graph.materialField.coordinate, byte: materialByte});
    if (scene && violation.caseIndex !== undefined) {
      const witnesses = violationOccurrences(violation, pixelDiagnosticEndpoints(graph)).map(occurrence => {
        const node = graph.occurrences.get(occurrence);
        const pixel = snapshot.placedPixelWitness(index, occurrence);
        if (!node || !pixel) authoringError("resolution.diagnostics", "Core omitted the device position of a placed use", "color_core_contract");
        return Object.freeze({use: node.handle, x: pixel.x, y: pixel.y});
      });
      coordinates = witnesses.length === 1
        ? {pixelWitness: Object.freeze({x: witnesses[0].x, y: witnesses[0].y})}
        : {pixelWitnesses: Object.freeze(witnesses)};
    }
    if (violation.kind === "tonal-hierarchy") {
      const stronger = graph.occurrences.get(violation.strongerOccurrenceId);
      const weaker = graph.occurrences.get(violation.weakerOccurrenceId);
      if (constraint?.requirement !== "tonal-hierarchy" || stronger === undefined || weaker === undefined
        || !constraint.nodes.includes(stronger) || !constraint.nodes.includes(weaker)) {
        authoringError("resolution.diagnostics", "Core witness refers to an undeclared relation", "color_core_contract");
      }
      items.push(Object.freeze({ kind: "relation", requirement: "tonal-hierarchy", evidence: "candidate-witness",
        stronger: authoredUse(stronger, graph), weaker: authoredUse(weaker, graph), caseIndex: violation.caseIndex,
        ...coordinates,
        requiredRatio: violation.requiredRatio, actualRatio: violation.actualRatio,
        requiredGap: violation.requiredGap, actualGap: violation.actualGap,
        strongerPolarity: violation.strongerPolarity, weakerPolarity: violation.weakerPolarity }));
      continue;
    }
    if (constraint?.requirement === "visible-pair-separation") {
      const [left, right] = constraint.nodes;
      const range = constraint.bounds ?? violation.separationRange;
      if (range === undefined) authoringError("resolution.diagnostics", "Core omitted the reference separation bounds", "color_core_contract");
      items.push(Object.freeze({ kind: "relation", requirement: constraint.requirement, evidence: "candidate-witness",
        left: authoredUse(left, graph), right: authoredUse(right, graph), range: Object.freeze(range),
        caseIndex: violation.caseIndex, ...coordinates }));
      continue;
    }
    if (constraint?.requirement === "visible-contrast-order") {
      const [stronger, weaker] = constraint.nodes;
      items.push(Object.freeze({ kind: "relation", requirement: constraint.requirement, evidence: "candidate-witness",
        stronger: authoredUse(stronger, graph), weaker: authoredUse(weaker, graph), ties: constraint.ties,
        caseIndex: violation.caseIndex, ...coordinates }));
      continue;
    }
    if (constraint?.requirement === "visible-lightness-order") {
      const [darker, lighter] = constraint.nodes;
      items.push(Object.freeze({ kind: "relation", requirement: constraint.requirement, evidence: "candidate-witness",
        darker: authoredUse(darker, graph), lighter: authoredUse(lighter, graph), ties: constraint.ties,
        caseIndex: violation.caseIndex, ...coordinates }));
      continue;
    }
    const node = constraint?.node ?? graph.targets.get(violation.targetId);
    const requirement = constraint?.requirement ?? {
      "target-domain": "output-domain", "color-identity": "identity", "max-change": "max-change",
    }[violation.kind];
    if (node === undefined || requirement === undefined) {
      authoringError("resolution.diagnostics", "Core witness refers to an undeclared requirement", "color_core_contract");
    }
    const actual = violation.actual ?? violation.source;
    items.push(Object.freeze({
      kind: "requirement", evidence: "candidate-witness", requirement,
      role: node.role.id, use: node.handle,
      outputs: graph.outputNames.get(node),
      ...coordinates,
      ...(violation.caseIndex === undefined ? {} : { caseIndex: violation.caseIndex }),
      ...(actual === undefined ? {} : { actual: Object.freeze([...actual]) }),
      ...(violation.kind === "max-change" ? { distanceSquared: violation.distanceSquared, maximumDistance: violation.maximumDistance } : {}),
    }));
  }
  return Object.freeze(items);
}
