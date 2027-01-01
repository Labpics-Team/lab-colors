import {
  ProgramWireBuilderV3,
  WCAG22_SC143_TEXT_DEFAULT_V1,
  WCAG22_SC143_TEXT_LARGE_SCALE_V1,
  WCAG22_SC1411_UI_COMPONENT_OR_STATE_V1,
  WCAG22_SC1411_GRAPHICAL_OBJECT_V1,
  WCAG22_SC146_TEXT_DEFAULT_V1,
  WCAG22_SC146_TEXT_LARGE_SCALE_V1,
} from "./program-wire/abi-v3.js";
import { authoringError, isAdaptiveUse } from "./authoring.js";
import { analyzeMaterialField, encodeMaterialField, expandMaterialField } from "./authoring-material-field.js";

const criteria = Object.freeze({
  "wcag22-text": WCAG22_SC143_TEXT_DEFAULT_V1,
  "wcag22-large-text": WCAG22_SC143_TEXT_LARGE_SCALE_V1,
  "wcag22-ui": WCAG22_SC1411_UI_COMPONENT_OR_STATE_V1,
  "wcag22-graphic": WCAG22_SC1411_GRAPHICAL_OBJECT_V1,
  "wcag22-enhanced-text": WCAG22_SC146_TEXT_DEFAULT_V1,
  "wcag22-enhanced-large-text": WCAG22_SC146_TEXT_LARGE_SCALE_V1,
});

const isPairOrder = relation =>
  relation.requirement === "visible-lightness-order" || relation.requirement === "visible-contrast-order";

/** Only topology, identity maps and encoding: numerical work belongs to Program. */
export function lowerColorSystem(entries, options, rasterProposal) {
  const builder = new ProgramWireBuilderV3();
  let nextId = 1;
  const id = () => nextId++;
  const inputs = [], reachable = new Set();
  const reachableRelations = new Set();
  const pending = entries.map((entry) => entry.node);
  if (options.materialUses) for (const node of options.materialUses) pending.push(node);
  // Iterative traversal also admits deeply nested client graphs without a JS call-stack limit.
  while (pending.length > 0) {
    const node = pending.pop();
    if (reachable.has(node)) continue;
    reachable.add(node);
    if (node.kind === "use") {
      pending.push(node.against);
      if (node.source !== undefined) pending.push(node.source);
      if (node.companions) for (const companion of node.companions) pending.push(companion);
      if (typeof node.policy.tone === "object" && node.policy.tone.from !== undefined) pending.push(node.policy.tone.from);
      for (const relation of options.relationsByUse?.get(node) ?? []) {
        if (relation.ordinal >= options.beforeOrdinal) break;
        if (reachableRelations.has(relation)) continue;
        reachableRelations.add(relation);
        for (const member of relation.nodes) pending.push(member);
      }
    }
  }
  // A use can only refer to already-created handles. Declaration order is therefore
  // topological and keeps graph IDs and legacy reference order independent of exported aliases.
  const declaredOrder = (a, b) => a.ordinal - b.ordinal;
  let declaredNodes = [...reachable].sort(declaredOrder);
  let relations = [...reachableRelations].sort(declaredOrder);
  if (options.materialField && options.portableMaterialField) {
    // Each neighbouring pair is a distinct V3 condition. Keep its own phase support.
    relations = relations.flatMap(r => isPairOrder(r) && r.nodes.length > 2
      ? r.nodes.slice(1).map((node, i) => ({...r, nodes: [r.nodes[i], node]})) : [r]);
  }
  const field = options.materialField && analyzeMaterialField(declaredNodes, relations, entries, options.materialField, options);
  const compact = field && !options.portableMaterialField;
  if (field && !compact) {
    ({nodes: declaredNodes, relations, entries} = expandMaterialField(declaredNodes, relations, entries, field));
  }

  const nodes = new Map(), sources = new Map(), constraints = new Map(), targets = new Map(), occurrences = new Map();
  const roleTargets = new Map(), preferredAnchors = new Map();
  const registerTarget = (roleId, target) => {
    let list = roleTargets.get(roleId);
    if (list === undefined) roleTargets.set(roleId, list = []);
    list.push(target);
  };
  for (const node of declaredNodes) {
    if (node.kind !== "use" || node.policy?.preferredRole === undefined) continue;
    const preference = node.policy.preferredRole;
    if (preferredAnchors.has(preference.id)) continue;
    // A preferred palette paint keeps its own editable anchor, so withAnchors
    // can change the wish without rebuilding the declaration.
    const target = id(), source = id();
    builder.source(source, options.anchors?.get(preference.id) ?? preference.anchor);
    builder.fixedTarget(target, source);
    preferredAnchors.set(preference.id, target);
    registerTarget(preference.id, target);
  }
  const adaptive = [], materials = new Map(), opacityPortIndices = new Map();
  let opacityPortCount = 0;
  const relationReference = options.stableReference && (
    declaredNodes.some(node => node.policy?.separation?.reference !== undefined) ||
    relations.some(r => r.requirement === "tonal-hierarchy" || (r.requirement === "visible-pair-separation" && r.bounds === undefined))
  ) ? [] : undefined;
  const asSurface = (node) => {
    const compiled = nodes.get(node);
    if (compiled.surface === undefined) {
      compiled.surface = id();
      builder.occurrenceSurface(compiled.surface, compiled.occurrence);
    }
    return compiled.surface;
  };
  for (const node of declaredNodes) {
    if (node.kind === "input") {
      const input = { name: node.id, port: id(), surface: id() };
      inputs.push(input);
      nodes.set(node, input);
      builder.surfaceInputPort(input.port).inputSurface(input.surface, input.port);
      continue;
    }
    const { role, policy } = node;
    let basePaint, occurrence;
    if (node.source === undefined) {
      const anchor = options.anchors?.get(role.id) ?? role.anchor;
      const target = id();
      registerTarget(role.id, target);
      relationReference?.push([target, role.anchor]);
      basePaint = id();
      occurrence = id();
      if (isAdaptiveUse(node)) {
        const character = policy.character?.sample === undefined
          ? policy.character : {...policy.character, from: policy.character.from ?? role.anchor};
        const { prefer, preferred, preferredRole, match } = policy;
        const preferredTarget = preferredRole === undefined ? undefined : preferredAnchors.get(preferredRole.id);
        // A pigment path limits the paint, not the visible swatch. An explicit
        // domain always wins; otherwise let a composite or a derived character
        // find its own source, even when it is off the original pigment path.
        const followsPigment = options.namedUses && !role.options.identity && !character && match !== "visible";
        const domain = role.options.domain ?? (followsPigment || preferred !== undefined || preferredTarget !== undefined ? { path: [] } : "srgb");
        builder.colorTarget(target, anchor, {
          ...role.options, domain,
          maxChange: policy.maxChange ?? role.options.maxChange,
          character, prefer, cleanRadius: policy.clean?.within,
          ...(preferredTarget === undefined ? { preferred } : { preferredTarget }),
          ...(options.reference === undefined || prefer === "pigment" ? { appearance: occurrence } : { referenceAppearance: occurrence }),
          tone: typeof policy.tone === "object"
            ? {
              from: policy.tone.from === undefined ? undefined : nodes.get(policy.tone.from).port,
              curve: policy.tone.curve,
            }
            : policy.tone,
        });
        adaptive.push(target);
      } else {
        let source = sources.get(role);
        if (source === undefined) {
          source = id();
          sources.set(role, source);
          builder.source(source, anchor);
        }
        builder.fixedTarget(target, source);
      }
      builder.solidPaint(basePaint, target);
      targets.set(target, node);
    } else {
      basePaint = nodes.get(node.source).basePaint;
      occurrence = id();
    }
    let paint = basePaint;
    for (const material of Array.isArray(policy.opacity) ? policy.opacity : [policy.opacity]) {
      if (material === 1) continue;
      let opacity = materials.get(material)?.port;
      if (opacity === undefined) {
        opacity = id();
        const portIndex = opacityPortCount++;
        if (typeof material === "number") builder.opacityInput(opacity, material);
        else {
          builder.opacityInput(opacity, material.reference);
          opacityPortIndices.set(material, portIndex);
          materials.set(material, Object.freeze({ name: material.id, reference: material.reference, choices: material.choices, port: opacity, basePaint }));
        }
      }
      const inner = paint;
      paint = id();
      builder.opacityPaint(paint, inner, opacity);
    }
    builder.pointOccurrence(occurrence, paint, asSurface(node.against));
    const compiled = { basePaint, paint, occurrence, node };
    nodes.set(node, compiled);
    occurrences.set(occurrence, node);
    const requested = rasterProposal?.paints.get(node.handle);
    if (requested !== undefined) {
      // An opaque occurrence of the same base paint pins the actual source,
      // including when the declared use subsequently applies material opacity.
      let checked = occurrence;
      if (rasterProposal.kind === "try-inverse" && paint !== basePaint) {
        checked = id();
        builder.pointOccurrence(checked, basePaint, asSurface(node.against));
      }
      const constraint = id();
      builder.exactVisibleUnary(true, constraint, checked, [requested >>> 16, (requested >>> 8) & 255, requested & 255]);
      constraints.set(constraint, { node, requirement: "visible-reference" });
    }
    if (policy.contrast !== undefined) {
      const constraint = id();
      builder.wcag22VisibleUnary(true, constraint, occurrence, criteria[policy.contrast]);
      constraints.set(constraint, { node, requirement: "contrast", materialByte: node.materialByte });
    }
    if (policy.lpc !== undefined) {
      const constraint = id();
      builder.visibleLpcHard(constraint, occurrence, ...policy.lpc);
      constraints.set(constraint, { node, requirement: "lpc", materialByte: node.materialByte });
    }
    if (policy.separation !== undefined) {
      const constraint = id();
      const reference = policy.separation.reference;
      if (reference === undefined) builder.visibleSeparationHard(constraint, occurrence, ...policy.separation);
      else builder.referenceBackdropSeparationHard(constraint, occurrence, ...reference);
      constraints.set(constraint, { node, requirement: "separation", materialByte: node.materialByte });
    }
    if ((policy.clean === "require" || options.cleanliness !== undefined) &&
        (node.materialByte === undefined || node.materialByte === 0 || node.visibleMaterialByte !== undefined)) {
      // Each declared use is an observable point on its actual backdrop. The
      // appearance may equal its backdrop; conformance does not require a
      // causal change to that pixel or terminal materialization authority.
      const constraint = id();
      builder.nominalSrgb8Visible(true, constraint, occurrence);
      constraints.set(constraint, { node, requirement: "cleanliness", materialByte: node.visibleMaterialByte });
    }
  }
  for (const relation of relations) {
    const members = relation.nodes.map((node) => nodes.get(node).occurrence);
    if (isPairOrder(relation)) {
      const order = relation.requirement === "visible-contrast-order" ? "visibleContrastOrderHard" : "visibleLightnessOrderHard";
      for (let i = 1; i < members.length; i++) {
        const constraint = id();
        builder[order](constraint, members[i - 1], members[i], relation.ties);
        constraints.set(constraint, { requirement: relation.requirement, ties: relation.ties, materialByte: relation.materialByte,
          nodes: [relation.nodes[i - 1], relation.nodes[i]] });
      }
      continue;
    }
    const constraint = id();
    if (relation.requirement === "tonal-hierarchy") builder.preserveTonalHierarchy(constraint, members);
    else builder.visiblePairSeparationHard(constraint, members[0], members[1], ...(relation.bounds ?? []));
    constraints.set(constraint, relation);
  }
  const reference = options.reference === undefined ? undefined : inputs.map((input) => {
    const rgb = options.reference.get(input.name);
    if (rgb === undefined) authoringError(`colors.options.reference.${input.name}`, "missing authored surface color");
    return [input.port, rgb];
  });
  // Even an all-fixed declaration gets one complete tuple check under V3.
  const observed = [...materials.values()].filter(material => material.choices === undefined);
  // Canonical observed port order. A scalar stays an ordinary input, even when
  // its name matches the coordinate label.
  const materialInputs = Object.freeze(compact ? observed.filter(({name}) => !field.directions.has(name)) : observed);
  const selected = [...materials.values()].filter(material => material.choices !== undefined)
    .map(({ port, choices }) => [port, choices]);
  if (compact && options.encoding === "compact" && selected.length) {
    authoringError("encode.options.encoding", "selectable opacity requires expanded material states", "color_unsupported_context");
  }
  // A renderer trial supplies the selected tuple through the same actual-input
  // transport. Every port retains its original reference for derived conditions.
  const trial = rasterProposal?.kind === "try-opacity";
  const ports = (trial ? [...materials.values()] : observed).map(input => input.port);
  const choices = trial ? [] : selected;
  if (reference === undefined) builder.compose(adaptive, { opacities: ports, selectedOpacities: choices });
  else builder.composeReference(adaptive, reference, ports, choices, relationReference);

  const outputNodes = new Map();
  for (const node of [...new Set(entries.map((entry) => entry.node))].sort(declaredOrder)) {
    const use = nodes.get(node), slot = id();
    // Intermediate paints are legitimate values. This path does not request terminal sink authority.
    builder.output(slot, use.paint);
    outputNodes.set(node, { slot, node });
  }
  const outputs = entries.map(({ name, node }) => {
    if (inputs.some((input) => input.name === name) || materialInputs.some(input => input.name === name)) authoringError(`${options.operation}.outputs.${name}`, "output aliases must not shadow input names");
    return Object.freeze({ name, ...outputNodes.get(node) });
  });
  // Existing V3 outputs carry a physical opacity. Keep the selected factor
  // separate from any other factor, including registered coverage at each site.
  const materialOutputs = Object.freeze((options.materialEntries ?? []).map(({name, material}) => {
    const binding = materials.get(material);
    if (!binding) authoringError(`${options.operation}.outputs.${name}`, "selected material has no declared application");
    const paint = id(), slot = id();
    builder.opacityPaint(paint, binding.basePaint, binding.port).output(slot, paint);
    return Object.freeze({name, slot});
  }));
  // Compile aliases once; frame projection stays linear in the number of uses.
  const namesByUse = new Map();
  const outputNames = new Map();
  for (const node of declaredNodes) {
    if (node.kind !== "use") continue;
    const names = namesByUse.get(node.handle) ?? [];
    namesByUse.set(node.handle, names);
    outputNames.set(node, names);
  }
  for (const { name, node } of outputs) {
    outputNames.get(node).push(name);
    if (node.companions && options.namedUses) {
      for (const companion of node.companions) namesByUse.get(companion.handle).push(name);
    }
  }
  for (const names of namesByUse.values()) Object.freeze(names);
  for (const list of roleTargets.values()) Object.freeze(list);
  const wire = builder.finish();
  return {
    wire: compact ? encodeMaterialField(wire, observed, field.directions) : wire, materialField: options.materialField,
    inputs: Object.freeze(inputs.map(Object.freeze)),
    materials: materialInputs,
    opacityPortIndices,
    inputNames: Object.freeze([...inputs, ...materialInputs].map(input => input.name)),
    outputs: Object.freeze(outputs),
    materialOutputs,
    materialPhaseUses: field?.direct,
    constraints,
    targets,
    roleTargets,
    occurrences,
    outputNames,
    occurrenceByUse: new Map([...occurrences].map(([id, node]) => [node.handle, id])),
  };
}
