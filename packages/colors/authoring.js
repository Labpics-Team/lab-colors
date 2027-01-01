import { isInputArray, MAX_SECTION_ENTRIES_V1 } from "./program-wire/encoding.js";
import { lowerColorSystem } from "./authoring-graph.js";
export { pixelGrid } from "./authoring-pixels.js";

const surfaces = new WeakMap();
const opacities = new WeakMap();
const roles = new WeakMap();
const uses = new WeakMap();
// String keys on a captured context belong to the consumer's surfaces. Keep the
// same immutable opacity map through replay and object spread without reserving a name.
export const snapshotOpacities = Symbol.for("@labpics/colors.snapshot-opacities.v1");

export function observationInputs(values) {
  return Object.hasOwn(values, snapshotOpacities)
    ? { ...values[snapshotOpacities], ...values }
    : values;
}

const contrastCriteria = new Set([
  "wcag22-text", "wcag22-large-text", "wcag22-ui", "wcag22-graphic",
  "wcag22-enhanced-text", "wcag22-enhanced-large-text",
]);

export class ColorAuthoringError extends Error {
  constructor(code, path, message, options) {
    super(`${path}: ${message}`, options);
    this.name = "ColorAuthoringError";
    this.code = code;
    this.path = path;
  }
}

export function authoringError(path, message, code = "color_invalid_definition") {
  throw new ColorAuthoringError(code, path, message);
}

function read(value, key, path) {
  try { return value[key]; }
  catch { authoringError(path, "property could not be read"); }
}

function record(value, path) {
  if (value === null || typeof value !== "object") authoringError(path, "expected an object");
  return value;
}

function keys(value, path) {
  record(value, path);
  try { return Object.keys(value); }
  catch { authoringError(path, "properties could not be read"); }
}

function allowedKeys(value, allowed, path) {
  for (const key of keys(value, path)) {
    if (!allowed.includes(key)) authoringError(`${path}.${key}`, "unknown option");
  }
}

export function resolutionPriority(options, operation, allowAnchors = false) {
  if (options === undefined) return undefined;
  const path = operation + ".options";
  if (Array.isArray(options)) authoringError(path, "expected an options object");
  allowedKeys(options, allowAnchors ? ["priority", "anchors"] : ["priority"], path);
  const priority = read(options, "priority", path + ".priority");
  if (priority !== undefined && priority !== "quality" && priority !== "first-frame") {
    authoringError(path + ".priority", "expected quality or first-frame");
  }
  return priority;
}

const runtimeAnchors = new WeakMap();
export function acceptedAnchors(runtime) { return runtimeAnchors.get(runtime); }

export function prepareAnchorRuntime(runtime, graph, options, operation) {
  if (options === undefined) return undefined;
  const path = operation + ".options.anchors";
  const changes = read(options, "anchors", path);
  if (changes === undefined) return undefined;
  if (Array.isArray(changes)) authoringError(path, "expected role names and colors");
  const { targets, colors, edits } = colorAnchorEdits(graph, changes, path);
  const changed = targets.length ? runtime.withAnchors(targets, colors) : undefined;
  if (changed) runtimeAnchors.set(changed, new Map([...(acceptedAnchors(runtime) ?? []), ...edits]));
  return changed;
}

function roleTargets(graph) {
  return graph.roleTargets;
}

export function colorAnchorEdits(graph, changes, path) {
  const byRole = roleTargets(graph);
  const targets = [], colors = [], edits = [];
  for (const name of keys(changes, path)) {
    const slots = byRole.get(name), at = path + "." + name;
    if (slots === undefined) authoringError(at, "unknown or unreachable role", "color_invalid_context");
    const rgb = authoredRgb(read(changes, name, at), at);
    edits.push([name, rgb]);
    for (const target of slots) {
      targets.push(target);
      colors.push(...rgb);
    }
  }
  return {targets: Uint32Array.from(targets), colors: Uint8Array.from(colors), edits};
}

function name(value, path) {
  if (typeof value !== "string" || !/^[A-Za-z_][A-Za-z0-9_-]*$/u.test(value)) {
    authoringError(path, "expected a non-empty ASCII identifier");
  }
  return value;
}

function roleId(value) {
  if (typeof value !== "string" || value.length === 0) authoringError("role.id", "expected a non-empty opaque string");
  return value;
}

function number(value, path, min, max) {
  if (typeof value !== "number" || !Number.isFinite(value) || value < min || value > max) {
    authoringError(path, `expected a finite number in [${min}, ${max}]`);
  }
  return value === 0 ? 0 : value;
}

// One shift step is one CSS Color 4 editing step: 0.02 Oklab.
const SHIFT_STEPS = 50;
function shiftValue(value, path) {
  return number(value, path, 0, 100) / SHIFT_STEPS;
}

function array(value, path, minLength, maxLength) {
  if (!isInputArray(value)) authoringError(path, "expected an array");
  const length = read(value, "length", path);
  if (!Number.isInteger(length) || length < minLength || length > maxLength) {
    authoringError(path, "array length is outside the declared domain");
  }
  return Array.from({ length }, (_, i) => read(value, i, `${path}[${i}]`));
}

/** Parsing/encoding only: this layer never computes a color-space value. */
export function authoredRgb(value, path) {
  if (typeof value === "string") {
    if (!/^#[\da-f]{6}$/iu.test(value)) authoringError(path, "expected #RRGGBB without alpha");
    return Object.freeze([1, 3, 5].map((offset) => Number.parseInt(value.slice(offset, offset + 2), 16)));
  }
  const channels = array(value, path, 3, 3);
  for (let i = 0; i < channels.length; i++) {
    if (!Number.isInteger(channels[i]) || channels[i] < 0 || channels[i] > 255) {
      authoringError(`${path}[${i}]`, "expected an integer sRGB8 channel");
    }
  }
  return Object.freeze(channels);
}

function range(value, path, min, max) {
  const bounds = array(value, path, 2, 2).map((item, i) => number(item, `${path}[${i}]`, min, max));
  if (bounds[0] > bounds[1]) authoringError(path, "lower bound must not exceed upper bound");
  return Object.freeze(bounds);
}

function chromaRange(value, path) {
  if (isInputArray(value)) return range(value, path, 0, 1);
  allowedKeys(value, ["relative"], path);
  const relative = read(value, "relative", path);
  return Object.freeze({relative: range(relative, path + ".relative", 0, 1)});
}

function roleOptions(value = {}) {
  const path = "role.options";
  allowedKeys(value, ["domain", "identity", "shift", "prefer"], path);
  const prefer = read(value, "prefer", path);
  if (prefer !== undefined && prefer !== "hue-and-chroma" && prefer !== "pigment") authoringError(`${path}.prefer`, "expected hue-and-chroma or pigment");
  let domain = read(value, "domain", path);
  if (domain !== undefined && domain !== "srgb" && domain !== "neutral") {
    const at = `${path}.domain`;
    allowedKeys(domain, ["palette", "path"], at);
    const samples = read(domain, "path", at);
    if (samples !== undefined && read(domain, "palette", at) !== undefined) authoringError(at, "choose a path or a palette");
    // Samples of a path may be empty: the pigment alone already defines one.
    const [kind, colors, minimum] = samples === undefined ? ["palette", read(domain, "palette", at), 1] : ["path", samples, 0];
    const members = array(colors, `${at}.${kind}`, minimum, MAX_SECTION_ENTRIES_V1)
      .map((color, index) => authoredRgb(color, `${at}.${kind}[${index}]`));
    if (new Set(members.map((color) => color.join(","))).size !== members.length) authoringError(at, `${kind} members must be distinct`);
    domain = Object.freeze({ [kind]: Object.freeze(members) });
  }
  const identity = read(value, "identity", path);
  let copiedIdentity;
  if (identity !== undefined) {
    allowedKeys(identity, ["maxHueDeviation", "chroma", "lightness"], `${path}.identity`);
    const maxHueDeviation = read(identity, "maxHueDeviation", path);
    const chroma = read(identity, "chroma", path);
    const lightness = read(identity, "lightness", path);
    copiedIdentity = Object.freeze({
      ...(maxHueDeviation === undefined ? {} : { maxHueDeviation: number(maxHueDeviation, `${path}.identity.maxHueDeviation`, 0, 180) }),
      ...(chroma === undefined ? {} : { chroma: chromaRange(chroma, `${path}.identity.chroma`) }),
      ...(lightness === undefined ? {} : { lightness: range(lightness, `${path}.identity.lightness`, 0, 1) }),
    });
  }
  const shift = read(value, "shift", path);
  const checkedMaxChange = shift === undefined ? undefined : shiftValue(shift, `${path}.shift`);
  return Object.freeze({ domain, identity: copiedIdentity, maxChange: checkedMaxChange, prefer });
}

function inputSurface(value, owner, path) {
  const node = surfaces.get(value);
  if (node === undefined || node.owner !== owner) authoringError(path, "surface belongs to another declaration", "color_foreign_reference");
  return node;
}

function surface(value, owner, path) {
  const node = surfaces.get(value) ?? uses.get(value);
  if (node === undefined || node.owner !== owner) authoringError(path, "surface belongs to another declaration", "color_foreign_reference");
  return node;
}

function localUse(value, owner, path) {
  const node = uses.get(value);
  if (node === undefined || node.owner !== owner) authoringError(path, "expected a local use", "color_foreign_reference");
  return node;
}

// CSS Color 4 local-MINDE defines one editing step as 0.02 ΔE OK.
export function jndRange(value, path) {
  const step = 0.02;
  const [min, max] = range(value, path, 0, 2 / step);
  return Object.freeze([min * step, max * step]);
}

function separationPolicy(value, path, hasReference) {
  if (value === undefined) return undefined;
  if (Array.isArray(value)) return range(value, path, 0, 2);
  if (Object.hasOwn(record(value, path), "jnd")) {
    allowedKeys(value, ["jnd"], path);
    return jndRange(read(value, "jnd", path), path + ".jnd");
  }
  allowedKeys(value, ["reference"], path);
  if (!hasReference) authoringError(path, "reference separation requires an authored reference context");
  const at = path + ".reference";
  const [minimum, maximum] = array(read(value, "reference", path), at, 2, 2);
  return Object.freeze({ reference: Object.freeze([
    number(minimum, at + "[0]", 0, 1), number(maximum, at + "[1]", 1, Number.MAX_VALUE),
  ]) });
}

export function isAdaptiveUse({role, policy}) {
  return role.adaptive || policy.character !== undefined;
}

/** Sort key only. Core projects the swatches itself. */
function oklabLightness(rgb) {
  const [r, g, b] = rgb.map(v => v / 255).map(v => v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
  return 0.2104542553 * Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b)
    + 0.7936177850 * Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b)
    - 0.0040720468 * Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
}

/**
 * Successive levels as a design system lists them: each swatch is the ground of
 * the next one. White, gray, white alternates; three rising grays keep rising.
 * The result is an ordinary tone curve, so grounds between the listed ones work too.
 */
function layerCurve(value, path) {
  const steps = new Map();
  const shifted = (from, before, after) =>
    Object.freeze(from.map((channel, i) => Math.min(255, Math.max(0, channel + after[i] - before[i]))));
  const add = (from, to, at) => {
    const key = from.join();
    const known = steps.get(key);
    if (known && known[1].join() !== to.join()) authoringError(at, "one ground leads to two different layers");
    if (!known) steps.set(key, Object.freeze([from, to]));
  };
  const ladders = array(value, path, 1, MAX_SECTION_ENTRIES_V1).map((ladder, i) =>
    array(ladder, `${path}[${i}]`, 2, MAX_SECTION_ENTRIES_V1).map((swatch, j) => authoredRgb(swatch, `${path}[${i}][${j}]`)));
  for (const [i, ladder] of ladders.entries()) {
    for (let j = 1; j < ladder.length; j++) add(ladder[j - 1], ladder[j], `${path}[${i}][${j}]`);
  }
  // Nesting can go deeper than the list: repeat the last step.
  for (const ladder of ladders) {
    const [before, last] = ladder.slice(-2);
    if (!steps.has(last.join())) add(last, shifted(last, before, last), path);
  }
  // Core reads a ground by its Oklab lightness and expects grounds in that order.
  const curve = [...steps.values()].map(step => [oklabLightness(step[0]), step]).sort((a, b) => a[0] - b[0])
    .map(([lightness, step], i, sorted) => {
      if (i > 0 && lightness - sorted[i - 1][0] < 1e-9) authoringError(path, "two different grounds have the same lightness");
      return step;
    });
  // The exact ends take the step of the nearest listed ground.
  for (const [end, [from, to]] of [[0, curve[0]], [255, curve.at(-1)]]) {
    const edge = Object.freeze([end, end, end]);
    if (from.join() === edge.join()) continue;
    const stop = Object.freeze([edge, shifted(edge, from, to)]);
    if (end === 0) curve.unshift(stop);
    else curve.push(stop);
  }
  return curve;
}

function usePolicy(value, owner, path, defaultOpacity, hasReference, role) {
  if (value === undefined) value = {};
  allowedKeys(value, ["contrast", "opacity", "tone", "separation", "character", "match", "clean", "shift", "lpc", "prefer"], path);
  let maxChange = read(value, "shift", path);
  if (maxChange !== undefined) {
    if (!role) authoringError(path + ".shift", "only the original application selects the shared paint");
    maxChange = shiftValue(maxChange, path + ".shift");
  }
  let clean = read(value, "clean", path);
  if (clean !== undefined && clean !== "require") {
    const at = path + ".clean";
    if (!role) authoringError(at, "only the original application selects the shared paint");
    allowedKeys(clean, ["within"], at);
    clean = Object.freeze({within: number(read(clean, "within", at), at + ".within", Number.MIN_VALUE, 2)});
  }
  const declaredPreferred = read(value, "prefer", path);
  if (declaredPreferred !== undefined && !role) authoringError(path + ".prefer", "only the original application selects the shared paint");
  const declaredRole = declaredPreferred !== null && typeof declaredPreferred === "object" && !Array.isArray(declaredPreferred)
    ? roles.get(declaredPreferred) : undefined;
  let preferred, preferredRole;
  if (declaredPreferred !== undefined) {
    if (declaredRole === undefined) preferred = authoredRgb(declaredPreferred, path + ".prefer");
    else {
      if (declaredRole.owner !== owner) authoringError(path + ".prefer", "preferred paint belongs to another declaration", "color_foreign_reference");
      preferredRole = declaredPreferred;
    }
  }
  const match = read(value, "match", path);
  if (match !== undefined && match !== "visible" && match !== "pigment") {
    authoringError(path + ".match", "expected visible or pigment");
  }
  if (match !== undefined && !role) authoringError(path + ".match", "the original application chooses the shared paint");
  const declaredLpc = read(value, "lpc", path);
  const lpc = declaredLpc === undefined ? undefined : range(declaredLpc, path + ".lpc", 0, 108);
  const contrast = read(value, "contrast", path);
  if (contrast !== undefined && !contrastCriteria.has(contrast)) authoringError(`${path}.contrast`, "unknown contrast criterion");
  const authoredOpacity = read(value, "opacity", path);
  let opacity = defaultOpacity;
  if (authoredOpacity !== undefined) {
    const at = path + ".opacity";
    const factor = (value, location) => {
      if (typeof value !== "object" || value === null) return number(value, location, 0, 1);
      const material = opacities.get(value);
      if (material?.owner !== owner) authoringError(location, "expected an opacity input of this declaration", "color_foreign_reference");
      return material;
    };
    if (Array.isArray(authoredOpacity)) {
      const factors = array(authoredOpacity, at, 1, MAX_SECTION_ENTRIES_V1)
        .map((value, i) => factor(value, at + "[" + i + "]"));
      opacity = factors.length === 1 ? factors[0] : Object.freeze(factors);
    } else opacity = factor(authoredOpacity, at);
  }
  const declaredTone = read(value, "tone", path);
  const tone = declaredTone === undefined && match === "visible" && hasReference ? "reference" : declaredTone;
  const separation = read(value, "separation", path);
  const character = read(value, "character", path);
  if (match === "visible" && !role.adaptive && character === undefined) {
    authoringError(path + ".match", "a fixed paint cannot adapt to a visible color");
  }
  let prefer = role?.options.prefer;
  if (match === "visible") prefer = undefined;
  // Widening a local paint limit must not switch it to the composite.
  else if (match === "pigment" || maxChange !== undefined && tone !== "reference") prefer = "pigment";
  else if (prefer === undefined && character !== undefined) prefer = "hue-and-chroma";
  let copiedCharacter;
  if (character !== undefined) {
    const characterPath = path + ".character";
    const sample = read(character, "sample", characterPath);
    if (sample !== undefined) {
      allowedKeys(character, ["sample", "from"], characterPath);
      const from = read(character, "from", characterPath);
      copiedCharacter = Object.freeze({
        sample: authoredRgb(sample, characterPath + ".sample"),
        from: from === undefined ? undefined : authoredRgb(from, characterPath + ".from"),
      });
    } else {
      allowedKeys(character, ["strength", "at"], characterPath);
      const at = read(character, "at", characterPath);
      copiedCharacter = Object.freeze({
        strength: number(read(character, "strength", characterPath), characterPath + ".strength", 0, 1),
        at: at === undefined ? undefined : authoredRgb(at, characterPath + ".at"),
      });
    }
  }
  let copiedTone;
  if (tone === "reference") {
    copiedTone = tone;
  } else if (tone !== undefined) {
    allowedKeys(tone, ["from", "curve", "layers"], `${path}.tone`);
    const layers = read(tone, "layers", `${path}.tone`);
    if (layers !== undefined && read(tone, "curve", `${path}.tone`) !== undefined) {
      authoringError(`${path}.tone`, "choose layers or a curve");
    }
    const input = read(tone, "from", `${path}.tone.from`);
    const from = input === undefined ? undefined : inputSurface(input, owner, `${path}.tone.from`);
    const curve = layers !== undefined ? layerCurve(layers, `${path}.tone.layers`)
      : array(read(tone, "curve", path), `${path}.tone.curve`, 2, MAX_SECTION_ENTRIES_V1)
      .map((point, i) => Object.freeze(array(point, `${path}.tone.curve[${i}]`, 2, 2)
        .map((coordinate, j) => {
          const coordinatePath = `${path}.tone.curve[${i}][${j}]`;
          return typeof coordinate === "number"
            ? number(coordinate, coordinatePath, 0, 1)
            : authoredRgb(coordinate, coordinatePath);
        })));
    // Black and white are exact endpoints. Only the ordering of interior
    // swatches requires their projection in Core.
    const endpoint = (input, end) => typeof input === "number"
      ? input === end : input.every(channel => channel === 255 * end);
    if (!endpoint(curve[0][0], 0) || !endpoint(curve.at(-1)[0], 1)) {
      authoringError(`${path}.tone.curve`, "the first input must be 0 or black; the last must be 1 or white");
    }
    if (curve.every(([input]) => typeof input === "number")) {
      for (let i = 1; i < curve.length; i++) {
        if (curve[i - 1][0] >= curve[i][0]) authoringError(`${path}.tone.curve`, "input coordinates must strictly increase");
      }
    }
    copiedTone = Object.freeze({ from, curve: Object.freeze(curve) });
  }
  if ((preferred || preferredRole) && !role.adaptive && !copiedCharacter) authoringError(path + ".prefer", "a fixed paint cannot choose another color");
  return Object.freeze({ contrast, lpc, opacity, clean, maxChange, preferred, preferredRole, match, tone: copiedTone, character: copiedCharacter, prefer,
    separation: separationPolicy(separation, `${path}.separation`, hasReference) });
}

function selectedOpacity(domain, owner) {
  const path = "opacity.domain";
  let reference, choices;
  if (keys(domain, path).includes("fromByte")) {
    allowedKeys(domain, ["fromByte", "throughByte"], path);
    const byte = key => {
      const value = number(read(domain, key, path), path + "." + key, 0, 255);
      if (!Number.isInteger(value)) authoringError(path + "." + key, "expected a byte");
      return value;
    };
    const from = byte("fromByte"), throughByte = byte("throughByte");
    if (from === throughByte) authoringError(path, "expected a distinct alternative");
    reference = from / 255;
    choices = Object.freeze({ throughByte });
  } else {
    allowedKeys(domain, ["preferred", "alternatives"], path);
    reference = number(read(domain, "preferred", path), path + ".preferred", 0, 1);
    const alternatives = array(read(domain, "alternatives", path), path + ".alternatives", 1, MAX_SECTION_ENTRIES_V1)
      .map((value, index) => number(value, path + ".alternatives[" + index + "]", 0, 1));
    if (new Set([reference, ...alternatives]).size !== 1 + alternatives.length) {
      authoringError(path, "opacity preferences must be distinct");
    }
    choices = Object.freeze({ alternatives: Object.freeze(alternatives) });
  }
  const handle = Object.freeze({ reference });
  opacities.set(handle, Object.freeze({ owner, reference, choices }));
  return handle;
}

export function colors(options = {}) {
  return createAuthoringGraph(options, false);
}

function selectedMaterialUses(entries, namedUses, relationsByUse) {
  if (!entries.length) return;
  // Only shared decisions couple consumers. A fixed backdrop or an observed
  // opacity can serve independent branches in the same declaration.
  const neighbors = new Map(), sources = new Map(), variables = new Set();
  function connect(left, right) {
    if (!neighbors.has(left)) neighbors.set(left, []);
    if (!neighbors.has(right)) neighbors.set(right, []);
    neighbors.get(left).push(right);
    neighbors.get(right).push(left);
  }
  const occurrences = new Set();
  for (const {use} of namedUses.values()) {
    const node = uses.get(use);
    occurrences.add(node);
    for (const companion of node.companions ?? []) occurrences.add(companion);
  }
  for (const node of occurrences) {
    const source = sources.get(node.source) ?? node;
    sources.set(node, source);
    if (isAdaptiveUse(source)) {
      variables.add(node);
      if (source !== node) connect(source, node);
    }
    for (const factor of Array.isArray(node.policy.opacity) ? node.policy.opacity : [node.policy.opacity]) {
      if (factor?.choices !== undefined) {
        connect(factor, node);
        variables.add(node);
      }
    }
    if (variables.has(node.against)) {
      connect(node.against, node);
      variables.add(node);
    }
    for (const relation of relationsByUse.get(node) ?? []) connect(node, relation);
  }
  const pending = entries.map(({material}) => material), visited = new Set(), result = [];
  while (pending.length) {
    const next = pending.pop();
    if (visited.has(next)) continue;
    visited.add(next);
    if (occurrences.has(next)) result.push(next);
    for (const other of neighbors.get(next) ?? []) pending.push(other);
  }
  return result;
}

// The ordinary API separates a palette edit from a change of declared intent.
export function createAuthoringGraph(options, stableReference, namedUses) {
  allowedKeys(options, ["cleanliness", "reference"], "colors.options");
  const cleanliness = read(options, "cleanliness", "colors.options.cleanliness");
  if (cleanliness !== undefined && cleanliness !== "nominal-srgb8-v2") {
    authoringError("colors.options.cleanliness", "unknown cleanliness profile");
  }
  const referenceInput = read(options, "reference", "colors.options.reference");
  const reference = referenceInput === undefined ? undefined : new Map(
    keys(referenceInput, "colors.options.reference").map((key) => [
      name(key, "colors.options.reference.input"),
      authoredRgb(read(referenceInput, key, `colors.options.reference.${key}`), `colors.options.reference.${key}`),
    ]),
  );
  const systemOptions = Object.freeze({ cleanliness, reference, stableReference, namedUses: namedUses !== undefined });
  const owner = {};
  const roleAnchors = new Map();
  const surfaceNames = new Set();
  const opacityNames = new Set();
  const relationsByUse = new WeakMap();
  let nextOrdinal = 0;

  function declaration(outputs, operation, compileOptions = {}) {
    allowedKeys(compileOptions, operation === "encode" ? ["materialField", "encoding", "anchors"] : ["materialField"], operation + ".options");
    const encoding = operation === "encode" ? read(compileOptions, "encoding", "encode.options") : undefined;
    if (encoding !== undefined && encoding !== "compact") authoringError("encode.options.encoding", "expected compact");
    const declared = read(compileOptions, "materialField", operation + ".options");
    if (encoding === "compact" && declared === undefined) authoringError("encode.options.materialField", "compact encoding requires a material field");
    let materialField;
    if (declared !== undefined) {
      allowedKeys(declared, ["kind", "coordinate", "opacities"], "materialField");
      const kind = read(declared, "kind", "materialField");
      const coordinate = read(declared, "coordinate", "materialField");
      if (kind !== "unorm8" || typeof coordinate !== "string" || coordinate.length === 0) {
        authoringError("materialField", "expected a named unorm8 coordinate");
      }
      const members = read(declared, "opacities", "materialField.opacities");
      const opacities = Object.fromEntries(keys(members, "materialField.opacities").map(id => {
        const path = "materialField.opacities." + id;
        const mapping = read(members, id, path);
        if (mapping === "direct" || mapping === "complement") return [id, mapping];
        allowedKeys(mapping, ["from", "to"], path);
        const from = number(read(mapping, "from", path + ".from"), path + ".from", 0, 1);
        const to = number(read(mapping, "to", path + ".to"), path + ".to", 0, 1);
        if (from === 0 && to === 1) return [id, "direct"];
        if (from === 1 && to === 0) return [id, "complement"];
        return [id, Object.freeze({from, to})];
      }));
      if (!Object.keys(opacities).length) authoringError("materialField.opacities", "expected at least one observed opacity");
      materialField = Object.freeze({kind, coordinate, opacities: Object.freeze(opacities), stateCount: 256});
    }
    const path = `${operation}.outputs`;
    const paintEntries = [], materialEntries = [];
    const outputKeys = keys(outputs, path);
    for (const key of outputKeys) {
      const checkedKey = name(key, `${operation}.output`);
      const value = read(outputs, key, `${path}.${key}`);
      const material = namedUses && opacities.get(value);
      if (material?.owner === owner && material.choices !== undefined) {
        materialEntries.push({name: checkedKey, material});
      } else {
        paintEntries.push(Object.freeze({name: checkedKey, node: localUse(value, owner, `${path}.${key}`)}));
      }
    }
    if (outputKeys.length === 0 || outputKeys.length > MAX_SECTION_ENTRIES_V1) {
      authoringError(path, "expected a bounded non-empty output map");
    }
    for (const key of reference?.keys() ?? []) {
      if (!surfaceNames.has(key)) authoringError(`colors.options.reference.${key}`, "unknown surface");
    }
    // An asynchronous compilation must use exactly the relations declared at the call.
    const options = Object.freeze({ ...systemOptions, relationsByUse, beforeOrdinal: nextOrdinal, operation, materialField, encoding,
      materialEntries, materialUses: selectedMaterialUses(materialEntries, namedUses, relationsByUse) });
    return { entries: Object.freeze(paintEntries), options };
  }

  function declareRelation(requirement, nodes, details) {
    const relation = Object.freeze({ requirement, nodes: Object.freeze(nodes), ...details, ordinal: nextOrdinal++ });
    for (const node of nodes) {
      const relations = relationsByUse.get(node);
      if (relations === undefined) relationsByUse.set(node, [relation]);
      else relations.push(relation);
    }
  }

  function orderedUses(members, path) {
    const nodes = array(members, path, 2, MAX_SECTION_ENTRIES_V1)
      .map((handle, index) => localUse(handle, owner, `${path}[${index}]`));
    if (new Set(nodes).size !== nodes.length) authoringError(path, "members must be distinct uses");
    return nodes;
  }

  function declareOrder(path, requirement, members, options) {
    const nodes = orderedUses(members, path);
    const at = path + ".options";
    allowedKeys(options, ["ties"], at);
    const ties = read(options, "ties", at);
    if (ties !== undefined && ties !== "allow" && ties !== "forbid") {
      authoringError(at + ".ties", "expected allow or forbid");
    }
    declareRelation(requirement, nodes, {ties: ties ?? "forbid"});
  }

  function declareUse(role, against, parent, policy, source, companions) {
    const use = Object.freeze({ role, against });
    uses.set(use, Object.freeze({ kind: "use", owner, ordinal: nextOrdinal++, handle: use,
      role: roles.get(role), against: parent, policy, source, companions }));
    return use;
  }

  // Only the first occurrence selects the paint. The remaining grounds impose
  // their own visibility constraints even when no separate token exposes them.
  function apply(role, against, policy, source, path) {
    const grouped = Array.isArray(against);
    const grounds = grouped ? array(against, path, 1, MAX_SECTION_ENTRIES_V1) : [against];
    const parents = grounds.map((ground, i) => surface(ground, owner, grouped ? `${path}s[${i}]` : path));
    if (!grouped) return declareUse(role, against, parents[0], policy, source);
    const companions = [];
    const first = declareUse(role, grounds[0], parents[0], policy, source, companions);
    const { opacity, contrast, lpc, separation, clean } = policy;
    const shared = Object.freeze({ opacity, contrast, lpc, separation, clean });
    const applications = [first];
    for (let i = 1; i < grounds.length; i++) {
      const use = declareUse(role, grounds[i], parents[i], shared, uses.get(first));
      companions.push(uses.get(use));
      applications.push(use);
    }
    Object.freeze(companions);
    return Object.freeze(applications);
  }

  const declareRole = (id, anchor, options, adaptive) => {
    const checkedId = roleId(id);
    const copiedAnchor = authoredRgb(anchor, "role.anchor");
    const copiedOptions = roleOptions(options);
    // All caller-owned reads precede mutation; nested declarations cannot be overwritten.
    if (roleAnchors.has(checkedId)) authoringError("role.id", "duplicate role id");
    const handle = Object.freeze({
      id: checkedId,
      anchor: copiedAnchor,
      on(against, policy) {
        const copiedPolicy = usePolicy(policy, owner, "role.on.policy", 1, reference !== undefined, roles.get(handle));
        if (copiedPolicy.clean?.within !== undefined && (!adaptive && !copiedPolicy.character || Array.isArray(against) && against.length > 1)) {
          authoringError("role.on.policy.clean", "a preference needs one adaptive application; use require to constrain every ground");
        }
        if (!adaptive && copiedPolicy.character === undefined && copiedPolicy.tone !== undefined) authoringError("role.on.policy.tone", "a fixed role cannot adapt its tone");
        if (copiedPolicy.tone === "reference" && reference === undefined) {
          authoringError("role.on.policy.tone", "reference tone requires an authored reference context");
        }
        if (copiedPolicy.tone === "reference" && copiedPolicy.prefer === "pigment") {
          authoringError("role.on.policy.tone", 'reference tone follows the visible composition; a pigment role accepts a tone curve');
        }
        return apply(handle, against, copiedPolicy, undefined, "role.on.surface");
      },
    });
    roles.set(handle, Object.freeze({ kind: "role", owner, id: checkedId, anchor: copiedAnchor, adaptive, options: copiedOptions }));
    roleAnchors.set(checkedId, copiedAnchor);
    return handle;
  };

  return Object.freeze({
    surface(id) {
      const checkedId = name(id, "surface.id");
      if (surfaceNames.has(checkedId) || opacityNames.has(checkedId)) authoringError("surface.id", "duplicate input id");
      const handle = Object.freeze({ id: checkedId });
      surfaces.set(handle, Object.freeze({ kind: "input", owner, ordinal: nextOrdinal++, id: checkedId }));
      surfaceNames.add(checkedId);
      return handle;
    },
    opacity(id, reference) {
      if (typeof id === "object" && reference === undefined) return selectedOpacity(id, owner);
      const checkedId = name(id, "opacity.id");
      const checkedReference = number(reference, "opacity.reference", 0, 1);
      if (surfaceNames.has(checkedId) || opacityNames.has(checkedId)) authoringError("opacity.id", "duplicate input id");
      const handle = Object.freeze({ id: checkedId, reference: checkedReference });
      opacities.set(handle, Object.freeze({owner, id: checkedId, reference: checkedReference}));
      opacityNames.add(checkedId);
      return handle;
    },
    role(id, anchor, options) { return declareRole(id, anchor, options, true); },
    fixed(id, anchor) { return declareRole(id, anchor, undefined, false); },
    reapply(application, against, policy) {
      const source = localUse(application, owner, "reapply.application");
      const copied = usePolicy(policy, owner, "reapply.policy", source.policy.opacity, reference !== undefined);
      if (copied.tone !== undefined) authoringError("reapply.policy.tone", "tone belongs to the original selection");
      if (copied.character !== undefined) authoringError("reapply.policy.character", "character belongs to the original selection");
      return apply(application.role, against, copied, source, "reapply.surface");
    },
    separate(left, right, bounds) {
      const first = localUse(left, owner, "separate.left"), second = localUse(right, owner, "separate.right");
      if (first === second) authoringError("separate", "members must be distinct uses");
      if (arguments.length === 2 && reference === undefined) {
        authoringError("separate.range", "provide a range or an authored reference context");
      }
      declareRelation("visible-pair-separation", [first, second], {
        bounds: arguments.length === 2 ? undefined : range(bounds, "separate.range", 0, 2),
      });
    },
    orderByLightness(members, options = {}) {
      declareOrder("orderByLightness", "visible-lightness-order", members, options);
    },
    orderByContrast(members, options = {}) {
      declareOrder("orderByContrast", "visible-contrast-order", members, options);
    },
    preserveTonalHierarchy(members) {
      const path = "preserveTonalHierarchy";
      if (reference === undefined) authoringError(path, "requires an authored reference context");
      const nodes = orderedUses(members, path);
      if (nodes.some((node) => node.against !== nodes[0].against)) authoringError(path, "members must share the same surface");
      // Core derives the visible gaps and validates their direction from the reference composition.
      declareRelation("tonal-hierarchy", nodes);
    },
    encode(outputs, compileOptions) {
      const { entries, options } = declaration(outputs, "encode", compileOptions);
      const compact = options.encoding === "compact";
      const path = "encode.options.anchors";
      const proposed = compileOptions === undefined ? undefined : read(compileOptions, "anchors", path);
      if (Array.isArray(proposed)) authoringError(path, "expected role names and colors");
      const names = proposed === undefined ? [] : keys(proposed, path);
      const edits = new Map();
      for (const name of names) {
        const anchor = roleAnchors.get(name), at = path + "." + name;
        if (!anchor) authoringError(at, "unknown or unreachable role", "color_invalid_context");
        const rgb = authoredRgb(read(proposed, name, at), at);
        if (rgb.some((channel, index) => channel !== anchor[index])) edits.set(name, rgb);
      }
      const graph = lowerColorSystem(entries, { ...options, portableMaterialField: !compact,
        anchors: edits, stableReference: options.stableReference || proposed !== undefined });
      const targets = roleTargets(graph);
      for (const name of names) {
        if (!targets.has(name)) authoringError(path + "." + name, "unknown or unreachable role", "color_invalid_context");
      }
      const placements = Object.create(null);
      if (namedUses) {
        for (const [name, {use}] of namedUses) {
          const occurrence = graph.occurrenceByUse.get(use);
          if (occurrence !== undefined) placements[name] = occurrence;
        }
      }
      return Object.freeze({
        bytes: graph.wire,
        ...(namedUses ? {placements: Object.freeze(placements)} : {}),
        ...(options.materialField ? {materialField: options.materialField} : {}),
        ...(options.materialField && !compact ? {materialConstraintBytes:
          Object.freeze([...graph.constraints].flatMap(([id, constraint]) => {
            const byte = constraint.materialByte;
            return byte === undefined ? [] : [Object.freeze([id, byte])];
          }))} : {}),
        inputs: Object.freeze(graph.inputs.map(({ name, port }) => Object.freeze({ name, port }))),
        anchors: Object.freeze(Object.fromEntries(Array.from(targets,
          ([name, targets]) => [name, Object.freeze([...targets])]))),
        ...(graph.materials.length ? { opacities: Object.freeze(graph.materials.map(({ name, port }) => Object.freeze({ name, port }))) } : {}),
        ...(graph.materialOutputs.length ? {materialOutputs: graph.materialOutputs} : {}),
        outputs: Object.freeze(graph.outputs.map(({ name, slot, node }) => Object.freeze(
          options.materialField ? { name, slot } : { name, slot, occurrence: graph.occurrenceByUse.get(node.handle) }
        ))),
      });
    },
    async compile(outputs, compileOptions) {
      const { entries, options } = declaration(outputs, "compile", compileOptions);
      const { compileColorSystem } = await import("./authoring-program.js");
      return compileColorSystem(entries, options);
    },
  });
}
