// The ordinary design-system entry point. This is declaration lowering and
// ownership, not a second color engine. All selection uses the existing graph.
import { authoredRgb, authoringError, ColorAuthoringError, createAuthoringGraph, jndRange, prepareAnchorRuntime } from "./authoring.js";
import { isInputMap, pixelCoverage, pixelScene, registerPlacements, retainPixelScene } from "./authoring-pixels.js";

const tokenKeys = ["color", "paint", "on", "as", "large", "strict", "opacity", "tone", "separation", "character", "match", "clean", "shift", "lpc", "prefer"];
const usages = new Map([
  ["decorative", undefined], ["surface", undefined], ["text", "wcag22-text"],
  ["ui", "wcag22-ui"], ["graphic", "wcag22-graphic"],
]);

function entries(value, path, allowed) {
  if (value === null || typeof value !== "object" || Array.isArray(value)) {
    authoringError(path, "expected a named object");
  }
  const pairs = Object.entries(value);
  for (const [key] of pairs) {
    if (allowed && !allowed.includes(key)) authoringError(path + "." + key, "unknown option");
  }
  return pairs;
}

function properties(value, path, allowed) {
  return Object.fromEntries(entries(value, path, allowed));
}

function sameInput(a, b) {
  if (a === b) return true;
  if (Array.isArray(a)) return Array.isArray(b) && a.every((channel, i) => channel === b[i]);
  // contextValue owns and normalizes gradient descriptors. Each observed pixel
  // surface, on the other hand, identifies a particular immutable capture.
  if (a?.kind === "linear-srgb8" || a?.kind === "affine-srgb8") {
    return a.kind === b?.kind && JSON.stringify(a) === JSON.stringify(b);
  }
  return false;
}

function lookup(map, key, path) {
  if (!map.has(key)) authoringError(path, "unknown name: " + String(key));
  return map.get(key);
}

function groups(value, path, tokens, visit, option) {
  if (value === undefined) return;
  if (!Array.isArray(value)) authoringError(path, "expected groups of token names");
  for (const [i, group] of value.entries()) {
    const at = path + "[" + i + "]";
    const options = option && !Array.isArray(group) ? properties(group, at, ["members", option]) : undefined;
    const members = options ? options.members : group;
    const ties = options?.ties;
    if (ties !== undefined && ties !== "allow" && ties !== "forbid") authoringError(at + ".ties", "expected allow or forbid");
    if (!Array.isArray(members) || members.length < 2) authoringError(at, "expected at least two tokens");
    const sets = members.map(name => lookup(tokens, name, at).uses);
    if (new Set(sets).size !== sets.length) authoringError(at, "members must be distinct applications");
    // A singleton is compared to every placement. Shared paints meet on the
    // same actual ground, even through aliases, never by array position.
    const shared = sets.find(uses => uses.length > 1);
    const aligned = sets.map(uses => {
      if (uses.length === 1 || uses === shared) return uses;
      const byGround = new Map(uses.map(use => [use.against, use]));
      if (uses.length !== shared.length || shared.some(use => !byGround.has(use.against))) {
        authoringError(at, "use the same grounds for shared paints or name each application separately");
      }
      return shared.map(use => byGround.get(use.against));
    });
    for (let index = 0; index < (shared?.length ?? 1); index++) {
      visit(aligned.map(uses => uses[index] ?? uses[0]), options, at);
    }
  }
}

function insert(map, name, value, path) {
  if (map.has(name)) authoringError(path + "." + name, "duplicate declaration");
  map.set(name, value);
}

/**
 * Expand a repeated authored recipe, not colors. A single * in a token name
 * stands for its member's name. Pattern references are local to the recipe.
 * The result is ordinary named declarations consumed by createColors.
 */
export function colorFamily(members, variants, options = {}) {
  const palette = new Map(entries(members, "family.palette"));
  if (!palette.size) authoringError("family.palette", "expected at least one member");
  const rules = new Map(entries(variants, "family.tokens"));
  if (!rules.size) authoringError("family.tokens", "expected at least one token pattern");
  for (const member of palette.keys()) {
    if (!/^[A-Za-z_][A-Za-z0-9_-]*$/u.test(member)) authoringError("family.palette." + member, "expected a token identifier");
  }
  for (const pattern of rules.keys()) {
    if (pattern.split("*").length !== 2) authoringError("family.tokens." + pattern, "expected exactly one * for the member name");
  }
  const opts = properties(options, "family.options", ["distinct", "hierarchy", "lightness", "contrastOrder"]);
  const distinct = opts.distinct ?? [];
  if (!Array.isArray(distinct) || new Set(distinct).size !== distinct.length) authoringError("family.distinct", "expected distinct token patterns");
  for (const pattern of distinct) lookup(rules, pattern, "family.distinct");
  // A within-member relation is declared once and uses the ordinary system
  // relation; no color policy is inferred from a pattern's spelling.
  const memberRelations = kind => {
    const declarations = opts[kind];
    if (declarations === undefined) return Object.freeze([]);
    if (!Array.isArray(declarations)) authoringError("family." + kind, "expected groups of token patterns");
    const result = [];
    groups(declarations, "family." + kind,
      new Map([...rules.keys()].map(pattern => [pattern, {uses: [pattern]}])), (patterns, options) => {
        for (const member of palette.keys()) {
          const members = Object.freeze(patterns.map(pattern => pattern.replace("*", member)));
          result.push(options ? Object.freeze({...options, members}) : members);
        }
      }, kind === "contrastOrder" ? "ties" : undefined);
    return Object.freeze(result);
  };
  const expand = (value, member, path) => {
    if (typeof value !== "string") authoringError(path, "expected a token or surface name");
    if (value.includes("*")) lookup(rules, value, path);
    return value.replace("*", member);
  };
  const tokens = new Map();
  for (const member of palette.keys()) {
    for (const [pattern, rule] of rules) {
      const name = pattern.replace("*", member), path = "family.tokens." + pattern;
      if (typeof rule === "string") {
        insert(tokens, name, expand(rule, member, path), "family.tokens");
        continue;
      }
      const spec = properties(rule, path, tokenKeys);
      const ground = name => expand(name, member, path + ".on");
      const on = Array.isArray(spec.on) ? Object.freeze(Array.from(spec.on, ground)) : ground(spec.on);
      const shared = Object.hasOwn(spec, "paint");
      if (shared && Object.hasOwn(spec, "color")) authoringError(path, "choose color or shared paint");
      const source = shared ? {paint: expand(spec.paint, member, path + ".paint")} : {color: spec.color ?? member};
      insert(tokens, name, Object.freeze({...spec, ...source, on}), "family.tokens");
    }
  }
  return Object.freeze({
    palette: Object.freeze(Object.fromEntries(palette)),
    tokens: Object.freeze(Object.fromEntries(tokens)),
    distinct: Object.freeze(distinct.map(pattern => Object.freeze([...palette.keys()].map(member => pattern.replace("*", member)))).filter(group => group.length > 1)),
    hierarchy: memberRelations("hierarchy"),
    lightness: memberRelations("lightness"),
    ...(opts.contrastOrder === undefined ? {} : {contrastOrder: memberRelations("contrastOrder")}),
  });
}

/** Declarations are plain data, so one copy detaches them from the caller. */
export function captureTheme(definition) {
  try { return structuredClone(definition); }
  catch (cause) {
    throw new ColorAuthoringError("color_invalid_definition", "createColors", "expected plain data", {cause});
  }
}

/** Compile one declaration of palette anchors, applications and their environment. */
export async function createTheme(definition, projectLcs) {
  const isPoint = value => value !== null && typeof value === "object" && Object.hasOwn(value, "jp");
  function pigment(value, path) {
    if (!isPoint(value)) return authoredRgb(value, path);
    const point = properties(value, path, ["jp", "u", "v", "viewing"]);
    try { return projectLcs(point); }
    catch (cause) { throw new ColorAuthoringError("color_invalid_definition", path, "invalid LCS point", {cause}); }
  }
  const d = properties(definition, "createColors", ["surfaces", "palette", "tokens", "families", "materials", "distinct", "hierarchy", "lightness", "contrastOrder", "outputs"]);
  const reference = Array.isArray(d.surfaces) ? undefined : Object.fromEntries(entries(d.surfaces, "surfaces")
    .map(([name, value]) => [name, authoredRgb(value, "surfaces." + name)]));
  const tokens = new Map();
  const graph = createAuthoringGraph({ reference }, true, tokens);
  const surfaceNames = reference === undefined ? d.surfaces : Object.keys(reference);
  const surfaces = new Map(Array.from(surfaceNames, name => [name, graph.surface(name)]));
  const palette = new Map(d.palette === undefined ? [] : entries(d.palette, "palette"));
  const declaredTokens = new Map(d.tokens === undefined ? [] : entries(d.tokens, "tokens"));
  const relations = new Map(["distinct", "hierarchy", "lightness", "contrastOrder"].map(kind => {
    if (d[kind] !== undefined && !Array.isArray(d[kind])) authoringError(kind, "expected groups");
    return [kind, [...(d[kind] ?? [])]];
  }));
  if (d.families !== undefined) {
    if (!Array.isArray(d.families)) authoringError("families", "expected color families");
    for (const [index, family] of d.families.entries()) {
      const path = "families[" + index + "]";
      const fragment = properties(family, path, ["palette", "tokens", "distinct", "hierarchy", "lightness", "contrastOrder"]);
      for (const [name, value] of entries(fragment.palette, path + ".palette")) insert(palette, name, value, path + ".palette");
      for (const [name, value] of entries(fragment.tokens, path + ".tokens")) insert(declaredTokens, name, value, path + ".tokens");
      for (const [kind, declarations] of relations) {
        const members = fragment[kind];
        if (members === undefined) continue;
        if (!Array.isArray(members)) authoringError(path + "." + kind, "expected groups");
        declarations.push(...members);
      }
    }
  }
  const roles = new Map(), paletteInputs = new Set();
  for (const [name, value] of palette) {
    const at = "palette." + name;
    const spec = typeof value === "string" || Array.isArray(value) || isPoint(value) ? { color: value }
      : properties(value, at, ["color", "fixed", "input", "identity", "shift", "domain"]);
    const { color: source, fixed, input, ...options } = spec;
    const color = pigment(source, at);
    if (input !== undefined && typeof input !== "boolean") authoringError(at + ".input", "expected a boolean");
    if (input) paletteInputs.add(name);
    if (fixed !== undefined && typeof fixed !== "boolean") authoringError(at + ".fixed", "expected a boolean");
    if (fixed && Object.keys(options).length) authoringError(at, "fixed paints cannot have adaptation options");
    roles.set(name, fixed ? graph.fixed(name, color) : graph.role(name, color, {
      ...options, prefer: reference === undefined ? "pigment" : "hue-and-chroma",
    }));
  }
  const materials = new Map();
  const materialDefaults = {};
  for (const [name, value] of entries(d.materials ?? {}, "materials")) {
    if (surfaces.has(name)) authoringError("materials." + name, "name already identifies a surface");
    const observed = typeof value === "number";
    const handle = observed ? graph.opacity(name, value) : graph.opacity(value);
    materials.set(name, handle);
    if (observed) Object.defineProperty(materialDefaults, name, {value: handle.reference, enumerable: true});
  }
  const declarations = new Map([...declaredTokens].map(([name, value]) => {
    const at = "tokens." + name;
    if (surfaces.has(name) || materials.has(name)) authoringError(at, "name already identifies an input");
    if (typeof value === "string") return [name, {alias: value}];
    const spec = properties(value, at, tokenKeys);
    if (Object.hasOwn(spec, "color") === Object.hasOwn(spec, "paint")) {
      authoringError(at, "declare one color or shared paint and its surface");
    }
    const grounds = Array.isArray(spec.on) ? Array.from(spec.on) : [spec.on];
    if (!grounds.length || grounds.some(name => typeof name !== "string") || new Set(grounds).size !== grounds.length) {
      authoringError(at + ".on", "expected distinct surface names");
    }
    spec.on = grounds;
    if (Object.hasOwn(spec, "paint") && Object.hasOwn(spec, "tone")) authoringError(at + ".tone", "the original application chooses the shared paint's tone");
    if (Object.hasOwn(spec, "paint") && Object.hasOwn(spec, "character")) authoringError(at + ".character", "the original application chooses the shared paint's character");
    if (Object.hasOwn(spec, "color") && !Object.hasOwn(spec, "as")) authoringError(at + ".as", "declare the purpose of this application");
    return [name, spec];
  }));
  // Iterative dependency order, including forward references; cycles are
  // rejected before Core allocation. Aliases do not create an occurrence.
  const active = new Set();
  for (const root of declarations.keys()) {
    const stack = [[root, false]];
    while (stack.length) {
      const [name, finishing] = stack.pop();
      if (tokens.has(name)) continue;
      const at = "tokens." + name;
      const spec = lookup(declarations, name, at);
      if (!finishing) {
        if (active.has(name)) authoringError(at, "cyclic token dependency");
        active.add(name);
        stack.push([name, true]);
        const depend = (dep, path) => {
          lookup(declarations, dep, path);
          if (!tokens.has(dep)) stack.push([dep, false]);
        };
        if (Object.hasOwn(spec, "alias")) depend(spec.alias, at);
        else {
          for (const ground of spec.on) if (!surfaces.has(ground)) depend(ground, at + ".on");
          if (Object.hasOwn(spec, "paint")) depend(spec.paint, at + ".paint");
        }
        continue;
      }
      active.delete(name);
      if (Object.hasOwn(spec, "alias")) {
        tokens.set(name, lookup(tokens, spec.alias, at));
        continue;
      }
      const shared = Object.hasOwn(spec, "paint") ? lookup(tokens, spec.paint, at + ".paint") : undefined;
      const role = shared?.use.role ?? lookup(roles, spec.color, at + ".color");
      const on = spec.on.flatMap(name => surfaces.has(name) ? [surfaces.get(name)] : lookup(tokens, name, at + ".on").uses);
      if (new Set(on).size !== on.length) authoringError(at + ".on", "a surface and its alias are the same ground");
      // The same physical paint can have a new purpose, but by default it
      // retains the purpose (and readability requirement) of its first use.
      const usage = spec.as === undefined ? shared?.usage : spec.as;
      for (const flag of ["large", "strict"]) {
        if (spec[flag] !== undefined && typeof spec[flag] !== "boolean") authoringError(`${at}.${flag}`, "expected a boolean");
      }
      const inherited = spec.as === undefined ? shared : undefined;
      const large = spec.large ?? inherited?.large ?? false;
      const strict = spec.strict ?? inherited?.strict ?? false;
      if ((large || strict) && usage !== "text") authoringError(at + ".as", 'text size and strength flags require as: "text"');
      const contrast = usage === "text"
        ? (strict ? (large ? "wcag22-enhanced-large-text" : "wcag22-enhanced-text")
          : (large ? "wcag22-large-text" : "wcag22-text"))
        : lookup(usages, usage, at + ".as");
      const material = value => typeof value === "string" ? lookup(materials, value, at + ".opacity")
        : value !== null && typeof value === "object" ? graph.opacity(value) : value;
      const opacity = Array.isArray(spec.opacity) ? Array.from(spec.opacity, material) : material(spec.opacity);
      const tone = typeof spec.tone === "object" && spec.tone !== null
        ? { ...spec.tone, ...(spec.tone.from === undefined ? {} : {from: lookup(surfaces, spec.tone.from, at + ".tone.from")}) }
        : spec.tone;
      const { character, match, separation, clean, shift, lpc } = spec;
      const prefer = spec.prefer === undefined ? undefined : lookup(roles, spec.prefer, at + ".prefer");
      if (clean?.within !== undefined && on.length !== 1) authoringError(at + ".clean", "use require for a shared paint on multiple surfaces");
      const policy = { contrast, opacity, tone, character, match, separation, clean, shift, lpc, prefer };
      try {
        const uses = shared ? graph.reapply(shared.use, on, policy) : role.on(on, policy);
        tokens.set(name, { use: uses[0], uses, usage, large, strict });
      } catch (error) {
        if (!(error instanceof ColorAuthoringError)) throw error;
        const path = error.path.replace(/^(role\.on|reapply)\.policy/u, at);
        throw new ColorAuthoringError(error.code, path, error.message.slice(error.path.length + 2), {cause: error});
      }
    }
  }
  const ids = new Map([...new Set([...tokens.values()].flatMap(token => token.uses))].map((use, i) => [use, i]));
  const pairs = new Set();
  groups(relations.get("distinct"), "distinct", tokens, (members, options, at) => {
    const bounds = options ? jndRange(options.jnd, at + ".jnd") : undefined;
    if (!bounds && !reference) authoringError(at, "provide a jnd range or reference surface colors");
    for (let i = 0; i < members.length; i++) for (let j = i + 1; j < members.length; j++) {
      const left = members[i], right = members[j];
      const key = [ids.get(left), ids.get(right)].sort((a, b) => a - b).join(":") + ":" + bounds;
      if (pairs.has(key)) continue;
      pairs.add(key);
      if (bounds) graph.separate(left, right, bounds);
      else graph.separate(left, right);
    }
  }, "jnd");
  groups(relations.get("hierarchy"), "hierarchy", tokens, members => graph.preserveTonalHierarchy(members));
  groups(relations.get("lightness"), "lightness", tokens, members => graph.orderByLightness(members));
  groups(relations.get("contrastOrder"), "contrastOrder", tokens,
    (members, options) => graph.orderByContrast(members, {ties: options?.ties}), "ties");
  const exposed = d.outputs === undefined ? [...declarations.keys()] : d.outputs;
  if (!Array.isArray(exposed) || !exposed.length || new Set(exposed).size !== exposed.length) {
    authoringError("outputs", "expected distinct paint or selected material names");
  }
  const outputs = Object.fromEntries(Array.from(exposed, name => {
    if (tokens.has(name)) return [name, tokens.get(name).use];
    const material = lookup(materials, name, "outputs");
    if (Object.hasOwn(materialDefaults, name)) authoringError("outputs." + name, "expected a selected material, found an observed input");
    return [name, material];
  }));
  const program = await graph.compile(outputs);
  const {colorProgramSource} = await import("./authoring-program.js");
  const {attachThemeScope} = await import("./theme-scope.js");
  const {contextValue, parseColorContext, resolveColorContext} = await import("./authoring-frame.js");

  const defaults = Object.freeze(Object.fromEntries(program.inputs.map(name =>
    [name, surfaces.has(name) ? reference?.[name] : materialDefaults[name]])));
  const activeRoles = new Set(colorProgramSource(program).graph.roleTargets.keys());
  const scopes = new Set();
  let disposed = false, operations = 0;
  function ensureLive() {
    if (disposed) authoringError("colors", "color system is disposed", "color_disposed");
  }

  function proposal(previous, changes = {}, previousAnchors = Object.create(null)) {
    if (!isInputMap(changes)) authoringError("update", "expected named changes", "color_invalid_context");
    const patch = properties(changes, "update", ["surfaces", "palette", "materials", "placements"]);
    for (const [name, value] of Object.entries(patch)) {
      if (value !== undefined && !isInputMap(value)) authoringError("update." + name, "expected named inputs", "color_invalid_context");
    }
    let context = previous;
    function setInput(name, value) {
      if (!Object.hasOwn(defaults, name) || sameInput(previous[name], value)) return;
      if (context === previous) context = {...previous};
      context[name] = value;
    }
    for (const [name, value] of entries(patch.surfaces ?? {}, "update.surfaces")) {
      if (!surfaces.has(name)) authoringError("update.surfaces." + name, "unknown surface", "color_invalid_context");
      const surface = contextValue(value, "update.surfaces." + name);
      setInput(name, surface);
    }
    for (const [name, value] of entries(patch.materials ?? {}, "update.materials")) {
      if (!Object.hasOwn(materialDefaults, name)) authoringError("update.materials." + name, "unknown or non-observed material", "color_invalid_context");
      if (!pixelCoverage(value) && (!Number.isFinite(value) || value < 0 || value > 1)) {
        authoringError("update.materials." + name, "expected an opacity in [0, 1] or registered pixel coverage", "color_invalid_context");
      }
      setInput(name, value);
    }
    let anchors = previousAnchors;
    for (const [name, value] of entries(patch.palette ?? {}, "update.palette")) {
      if (!paletteInputs.has(name)) authoringError("update.palette." + name, "not a declared palette input", "color_invalid_context");
      const rgb = pigment(value, "update.palette." + name);
      if (!activeRoles.has(name)) continue;
      const original = roles.get(name).anchor;
      if (sameInput(rgb, previousAnchors[name] ?? original)) continue;
      if (anchors === previousAnchors) anchors = Object.assign(Object.create(null), previousAnchors);
      if (sameInput(rgb, original)) delete anchors[name];
      else anchors[name] = rgb;
    }
    let scene = pixelScene(previous);
    if (patch.placements !== undefined) {
      const placements = entries(patch.placements, "update.placements").flatMap(([name, area]) => {
        if (!tokens.has(name)) authoringError("update.placements." + name, "unknown token", "color_invalid_context");
        return tokens.get(name).uses.map(use => [use, area]);
      });
      const proposed = placements.length ? registerPlacements(placements) : undefined;
      if (proposed !== scene) {
        const byUse = new Map(placements);
        if (scene?.proposed.length !== byUse.size || !scene.proposed.every(({use, area}) => byUse.get(use) === area)) {
          scene = proposed;
          if (context === previous) context = {...previous};
        }
      }
    }
    return {context: retainPixelScene(Object.freeze(context), scene), anchors, reread: Object.keys(patch).length === 0};
  }

  function outcome(frame, context, preview = false) {
    if (frame.state !== "ready" && !(preview && frame.state === "modeled")) return Object.freeze({ok: false, frame});
    const css = Object.freeze(Object.fromEntries([
      ...context.colors.filter(input => input.css !== undefined).map(({name, css}) => ["--" + name, css]),
      ...Object.entries(frame.values).map(([name, value]) => ["--" + name, value.css]),
      ...Object.entries(frame.materials ?? {}).map(([name, value]) => ["--" + name, String(value)]),
    ]));
    return Object.freeze({ok: true, css, values: frame.values, ...(frame.materials && {materials: frame.materials}), frame});
  }

  function operation(run) {
    ensureLive();
    operations++;
    try { return run(); }
    finally { operations--; }
  }

  // A static calculation has no previous accepted color/anchor state. Reuse
  // the existing Core program factory, not the stateful legacy resolve session.
  function resolve(changes) {
    return operation(() => resolveFresh(changes));
  }
  function resolveFresh(changes) {
    const {context, anchors} = proposal(defaults, changes);
    const source = colorProgramSource(program);
    const runtime = source.createRuntime();
    let edited;
    try {
      edited = prepareAnchorRuntime(runtime, source.graph, {anchors}, "colors.resolve");
      const parsed = parseColorContext(source.graph, context);
      return outcome(resolveColorContext(edited ?? runtime, source.graph, parsed, 1n), parsed);
    } finally { edited?.free(); runtime.free(); }
  }

  function attach(element, changes, options, preview = false) {
    return operation(() => {
      const {graph, reference} = colorProgramSource(program);
      return attachThemeScope({element, options, graph, reference, tokens, scopes,
        initial: proposal(defaults, changes), proposal, outcome, operation, preview});
    });
  }
  return Object.freeze({
    resolve, attach: (element, changes, options) => attach(element, changes, options),
    preview: (element, changes, options) => attach(element, changes, options, true),
    cleaner(changes, observation) {
      return operation(() => {
        const {context, anchors} = proposal(defaults, changes);
        return colorProgramSource(program).chooseCleaner(context, observation, new Map(Object.entries(anchors)), tokens);
      });
    },
    encode() {
      ensureLive();
      const encoded = graph.encode(outputs);
      const anchors = Object.fromEntries(Array.from(paletteInputs, name =>
        [name, Object.hasOwn(encoded.anchors, name) ? encoded.anchors[name] : Object.freeze([])]));
      return Object.freeze({...encoded, anchors: Object.freeze(anchors)});
    },
    dispose() {
      if (disposed) return;
      if (operations) authoringError("colors", "color system is updating", "color_busy");
      for (const scope of scopes) scope.dispose();
      program.dispose();
      disposed = true;
    },
  });
}
