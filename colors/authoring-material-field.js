import { authoringError } from "./authoring.js";
import { MAX_SECTION_ENTRIES_V1, PROGRAM_WIRE_TOO_MANY_ENTRIES, ProgramWireError } from "./program-wire/encoding.js";

/** The LCMF document binds the coordinate before a runtime can open its V3 graph. */
export function encodeMaterialField(wire, observed, directions) {
  const count = directions.size;
  const ranged = [...directions.values()].some(mapping => typeof mapping === "object");
  const entrySize = ranged ? 20 : 8;
  const graphOffset = 12 + entrySize * count;
  const document = new Uint8Array(graphOffset + wire.length);
  document.set([0x4c, 0x43, 0x4d, 0x46]); // LCMF
  const header = new DataView(document.buffer);
  header.setUint32(4, ranged ? 2 : 1, true);
  header.setUint32(8, count, true);
  let offset = 12;
  for (const {port, name} of observed) {
    const direction = directions.get(name);
    if (direction === undefined) continue;
    header.setUint32(offset, port, true);
    if (ranged) {
      header.setFloat64(offset + 4, opacityAt(direction, 0), true);
      header.setFloat64(offset + 12, opacityAt(direction, 255), true);
    } else {
      header.setUint32(offset + 4, direction === "direct" ? 1 : 2, true);
    }
    offset += entrySize;
  }
  document.set(wire, graphOffset);
  return document;
}

// Use the same ascending interpolation in both directions, including exact endpoints.
export function opacityAt(mapping, byte) {
  if (mapping === "direct") return byte / 255;
  if (mapping === "complement") return (255 - byte) / 255;
  const {from, to} = mapping;
  if (byte === 0) return from;
  if (byte === 255) return to;
  const lower = Math.min(from, to), upper = Math.max(from, to);
  const index = from <= to ? byte : 255 - byte;
  return lower + (upper - lower) * (index / 255);
}

function changesOverField({mapping}) {
  return typeof mapping === "string" || mapping.from !== mapping.to;
}

function atPhase(opacity, bindings, byte) {
  if (!Array.isArray(opacity)) return opacityAt(bindings[0].mapping, byte);
  const factors = opacity.slice();
  for (const {index, mapping} of bindings) factors[index] = opacityAt(mapping, byte);
  return factors;
}

/** Identify the affected uses once for validation, diagnostics and portable V3. */
export function analyzeMaterialField(nodes, relations, entries, field, options) {
  const directions = new Map(Object.entries(field.opacities));
  const touchedPorts = new Set();
  const varying = new Set();
  const visible = new Set();
  const direct = new Map();
  const opaque = new Set();
  // The expanded graph can express a pigment progressively revealed by a
  // reapplication. A compact coordinate needs one invariant pigment preference.
  const repeated = new Map(), varyingExposure = new Set(), opaqueRepeats = new Set();
  for (const node of nodes) {
    if (node.kind !== "use") continue;
    const opacity = node.policy.opacity;
    const factors = Array.isArray(opacity) ? opacity : [opacity];
    const bindings = [];
    let alwaysOpaque = true;
    for (const [index, factor] of factors.entries()) {
      const name = factor.id, mapping = directions.get(name);
      if (mapping !== undefined) {
        bindings.push({index, name, mapping});
        touchedPorts.add(name);
      }
      if (factor !== 1 && !(mapping?.from === 1 && mapping.to === 1)) alwaysOpaque = false;
    }
    const changes = bindings.some(changesOverField);
    if (bindings.length) direct.set(node, bindings);
    if (alwaysOpaque) opaque.add(node);
    if (options.encoding === "compact" && node.source && !options.reference) {
      const original = repeated.get(node.source) ?? node.source;
      repeated.set(node, original);
      if (original.role.adaptive && !original.role.options.prefer && original.policy.character === undefined && !opaque.has(original)) {
        if (changes) varyingExposure.add(original);
        else if (alwaysOpaque) opaqueRepeats.add(original);
      }
    }
    if (!changes && !visible.has(node.against)) continue;
    varying.add(node);
    if (node.policy.separation?.reference !== undefined) {
      authoringError("materialField", "a changing separation derived from the reference needs a per-state reference", "color_unsupported_context");
    }
    // An opaque occurrence still tests contrast/separation against its own
    // backdrop. Its shared pigment, however, covers that backdrop for all children.
    if (!alwaysOpaque) visible.add(node);
    // V3 reapplication shares physical RGB. Opaque adaptive pigments retain
    // exactly their own identity and displacement at every occurrence. A
    // changing visible target or tone would require a per-state objective.
    if (node.source === undefined && (node.role.adaptive || node.policy.character !== undefined) &&
        (!alwaysOpaque || options.reference !== undefined || node.policy.tone !== undefined)) {
      authoringError("materialField", "a varying adaptive appearance requires a per-state selection objective", "color_unsupported_context");
    }
  }
  for (const name of directions.keys()) {
    if (!touchedPorts.has(name)) authoringError("materialField.opacities." + name, "expected a reachable observed opacity input");
  }
  if ([...varyingExposure].some(original => !opaqueRepeats.has(original))) {
    authoringError("encode.options.encoding", "a varying reapplication of a translucent adaptive pigment requires expanded material states", "color_unsupported_context");
  }
  for (const {name, node} of entries) {
    if (direct.get(node)?.some(changesOverField)) authoringError(options.operation + ".outputs." + name,
      "a field-varying opacity cannot be projected as a scalar paint", "color_unsupported_context");
  }
  const changingRelations = new Set(relations.filter(relation => {
    const comparesBackdrops = relation.requirement === "tonal-hierarchy" || relation.requirement === "visible-contrast-order";
    const dependencies = comparesBackdrops ? varying : visible;
    return relation.nodes.some(node => dependencies.has(node));
  }));
  for (const relation of changingRelations) {
    if (relation.requirement === "tonal-hierarchy" || (relation.requirement === "visible-pair-separation" && relation.bounds === undefined)) {
      authoringError("materialField", "a changing relation derived from the reference needs a per-state reference", "color_unsupported_context");
    }
  }
  return {directions, direct, varying, visible, changingRelations};
}

/** Older runtimes consume the same shared pigments through row-specific occurrences. */
export function expandMaterialField(nodes, relations, entries, {direct, varying, visible, changingRelations}) {
  const occurrenceCount = nodes.reduce((total, node) => total + Number(node.kind === "use"), 0) + 255 * varying.size;
  if (occurrenceCount > MAX_SECTION_ENTRIES_V1 || relations.length + 255 * changingRelations.size > MAX_SECTION_ENTRIES_V1) {
    throw new ProgramWireError(PROGRAM_WIRE_TOO_MANY_ENTRIES, "material states exceed the V3 section capacity");
  }
  const expanded = [], expandedRelations = [];
  const first = new Map(), current = new Map();
  // Independent nodes can depend on a shared base pigment of an earlier
  // varying use. The first pass remains in original topological order.
  for (let byte = 0; byte <= 255; byte++) {
    for (const node of byte === 0 ? nodes : varying) {
      const bindings = direct.get(node);
      const changes = varying.has(node);
      // Surface inputs keep their identity. Every use edge (also in a
      // stationary subtree) points into this row's already emitted graph.
      const instance = node.kind === "input" ? node : {...node,
        against: current.get(node.against),
        source: first.get(node) ?? current.get(node.source),
        ...(changes ? {materialByte: byte, visibleMaterialByte: visible.has(node) ? byte : undefined} : {}),
        policy: bindings === undefined ? node.policy : {...node.policy, opacity: atPhase(node.policy.opacity, bindings, byte)}};
      if (changes && byte === 0) first.set(node, instance);
      current.set(node, instance);
      expanded.push(instance);
    }
    for (const relation of byte === 0 ? relations : changingRelations) {
      const changes = changingRelations.has(relation);
      expandedRelations.push({...relation, nodes: relation.nodes.map(node => current.get(node)),
        ...(changes ? {materialByte: byte} : {})});
    }
  }
  return {nodes: expanded, relations: expandedRelations,
    entries: entries.map(({name, node}) => ({name, node: current.get(node)}))};
}
