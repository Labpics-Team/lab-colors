// The ordinary design-system entry point. This is declaration lowering and
// ownership, not a second color engine. All selection uses the existing graph.
import { authoredRgb, authoringError, ColorAuthoringError, createAuthoringGraph, prepareAnchorRuntime } from "./authoring.js";

const usages = new Map([
  ["decorative", undefined], ["surface", undefined], ["text", "wcag22-text"], ["large-text", "wcag22-large-text"],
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

function lookup(map, key, path) {
  if (!map.has(key)) authoringError(path, "unknown name: " + String(key));
  return map.get(key);
}

function groups(value, path, tokens, visit) {
  if (value === undefined) return;
  if (!Array.isArray(value)) authoringError(path, "expected groups of token names");
  for (const [i, members] of value.entries()) {
    const at = path + "[" + i + "]";
    if (!Array.isArray(members) || members.length < 2) authoringError(at, "expected at least two tokens");
    const nodes = members.map(name => lookup(tokens, name, at).use);
    if (new Set(nodes).size !== nodes.length) authoringError(at, "members must be distinct applications");
    visit(nodes);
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
  const opts = properties(options, "family.options", ["distinct", "hierarchy", "lightness"]);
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
      new Map([...rules.keys()].map(pattern => [pattern, {use: pattern}])), patterns => {
      for (const member of palette.keys()) {
        result.push(Object.freeze(patterns.map(pattern => pattern.replace("*", member))));
      }
    });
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
      const spec = properties(rule, path, ["color", "paint", "on", "as", "opacity", "tone", "separation", "character"]);
      const on = expand(spec.on, member, path + ".on");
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
  });
}

/** Compile a single named declaration; palette colors always mean physical paints. */
export async function createColors(definition) {
  const d = properties(definition, "createColors", ["surfaces", "palette", "tokens", "families", "materials", "distinct", "hierarchy", "lightness"]);
  const reference = Object.fromEntries(entries(d.surfaces, "surfaces")
    .map(([name, value]) => [name, authoredRgb(value, "surfaces." + name)]));
  const graph = createAuthoringGraph({ reference }, true);
  const surfaces = new Map(Object.keys(reference).map(name => [name, graph.surface(name)]));
  const palette = new Map(d.palette === undefined ? [] : entries(d.palette, "palette"));
  const declaredTokens = new Map(d.tokens === undefined ? [] : entries(d.tokens, "tokens"));
  const relations = new Map(["distinct", "hierarchy", "lightness"].map(kind => {
    if (d[kind] !== undefined && !Array.isArray(d[kind])) authoringError(kind, "expected groups");
    return [kind, [...(d[kind] ?? [])]];
  }));
  if (d.families !== undefined) {
    if (!Array.isArray(d.families)) authoringError("families", "expected color families");
    for (const [index, family] of d.families.entries()) {
      const path = "families[" + index + "]";
      const fragment = properties(family, path, ["palette", "tokens", "distinct", "hierarchy", "lightness"]);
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
    const spec = typeof value === "string" || Array.isArray(value) ? { color: value }
      : properties(value, at, ["color", "fixed", "input", "identity", "maxChange", "domain"]);
    const { color, fixed, input, ...options } = spec;
    if (input !== undefined && typeof input !== "boolean") authoringError(at + ".input", "expected a boolean");
    if (input) paletteInputs.add(name);
    if (fixed !== undefined && typeof fixed !== "boolean") authoringError(at + ".fixed", "expected a boolean");
    if (fixed && Object.keys(options).length) authoringError(at, "fixed paints cannot have adaptation options");
    roles.set(name, fixed ? graph.fixed(name, color) : graph.role(name, color, {...options, prefer: "hue-and-chroma"}));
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
    const spec = properties(value, at, ["color", "paint", "on", "as", "opacity", "tone", "separation", "character"]);
    if (typeof spec.on !== "string" || (Object.hasOwn(spec, "color") === Object.hasOwn(spec, "paint"))) {
      authoringError(at, "declare one color or shared paint and its surface");
    }
    if (Object.hasOwn(spec, "paint") && Object.hasOwn(spec, "tone")) authoringError(at + ".tone", "the original application chooses the shared paint's tone");
    if (Object.hasOwn(spec, "paint") && Object.hasOwn(spec, "character")) authoringError(at + ".character", "the original application chooses the shared paint's character");
    if (Object.hasOwn(spec, "color") && !Object.hasOwn(spec, "as")) authoringError(at + ".as", "declare the purpose of this application");
    return [name, spec];
  }));
  // Iterative dependency order, including forward references; cycles are
  // rejected before Core allocation. Aliases do not create an occurrence.
  const tokens = new Map();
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
        const deps = Object.hasOwn(spec, "alias") ? [spec.alias]
          : [...(surfaces.has(spec.on) ? [] : [spec.on]), ...(Object.hasOwn(spec, "paint") ? [spec.paint] : [])];
        for (const dep of new Set(deps)) if (!tokens.has(dep)) stack.push([dep, false]);
        continue;
      }
      active.delete(name);
      if (Object.hasOwn(spec, "alias")) {
        tokens.set(name, lookup(tokens, spec.alias, at));
        continue;
      }
      const shared = Object.hasOwn(spec, "paint") ? lookup(tokens, spec.paint, at + ".paint") : undefined;
      const role = shared?.use.role ?? lookup(roles, spec.color, at + ".color");
      const on = surfaces.get(spec.on) ?? lookup(tokens, spec.on, at + ".on").use;
      // The same physical paint can have a new purpose, but by default it
      // retains the purpose (and readability requirement) of its first use.
      const usage = spec.as === undefined ? shared?.usage : spec.as;
      const contrast = lookup(usages, usage, at + ".as");
      const opacity = typeof spec.opacity === "string" ? lookup(materials, spec.opacity, at + ".opacity")
        : spec.opacity !== undefined && spec.opacity !== null && typeof spec.opacity === "object" ? graph.opacity(spec.opacity) : spec.opacity;
      const tone = typeof spec.tone === "object" && spec.tone !== null
        ? { ...spec.tone, ...(spec.tone.from === undefined ? {} : {from: lookup(surfaces, spec.tone.from, at + ".tone.from")}) }
        : spec.tone;
      const policy = { ...(contrast === undefined ? {} : {contrast}),
        ...(opacity === undefined ? {} : {opacity}), ...(tone === undefined ? {} : {tone}),
        ...(spec.character === undefined ? {} : {character: spec.character}),
        ...(spec.separation === undefined ? {} : {separation: spec.separation}) };
      try {
        tokens.set(name, { use: shared ? graph.reapply(shared.use, on, policy) : role.on(on, policy), usage });
      } catch (error) {
        if (!(error instanceof ColorAuthoringError)) throw error;
        throw new ColorAuthoringError(error.code, at, error.message, {cause: error});
      }
    }
  }
  const ids = new Map([...new Set([...tokens.values()].map(v => v.use))].map((use, i) => [use, i]));
  const pairs = new Set();
  groups(relations.get("distinct"), "distinct", tokens, members => {
    for (let i=0; i<members.length; i++) for (let j=i+1; j<members.length; j++) {
      const key = [ids.get(members[i]), ids.get(members[j])].sort((a,b) => a-b).join(":");
      if (!pairs.has(key)) { pairs.add(key); graph.separate(members[i], members[j]); }
    }
  });
  groups(relations.get("hierarchy"), "hierarchy", tokens, members => graph.preserveTonalHierarchy(members));
  groups(relations.get("lightness"), "lightness", tokens, members => graph.orderByLightness(members));
  const outputs = Object.fromEntries([...declarations.keys()].map(name => [name, tokens.get(name).use]));
  const program = await graph.compile(outputs);
  const {colorProgramSource} = await import("./authoring-program.js");
  const {cssContextValue, parseColorContext, resolveColorContext} = await import("./authoring-frame.js");

  const defaults = Object.freeze(Object.fromEntries(program.inputs.map(name =>
    [name, Object.hasOwn(reference, name) ? reference[name] : materialDefaults[name]])));
  const activeRoles = new Set([...tokens.values()].map(({use}) => use.role.id));
  const scopes = new Set();
  let disposed = false, operations = 0;
  function ensureLive() {
    if (disposed) authoringError("colors", "color system is disposed", "color_disposed");
  }

  function proposal(previous, changes = {}) {
    const patch = properties(changes, "update", ["surfaces", "palette", "materials"]);
    const context = {...previous};
    for (const [name, value] of entries(patch.surfaces ?? {}, "update.surfaces")) {
      if (!surfaces.has(name) || !Object.hasOwn(defaults, name)) authoringError("update.surfaces." + name, "unknown or unused surface", "color_invalid_context");
      Object.defineProperty(context, name, {value: authoredRgb(value, "update.surfaces." + name), enumerable: true, writable: true, configurable: true});
    }
    for (const [name, value] of entries(patch.materials ?? {}, "update.materials")) {
      if (!Object.hasOwn(materialDefaults, name) || !Object.hasOwn(defaults, name)) authoringError("update.materials." + name, "unknown or non-observed material", "color_invalid_context");
      if (!Number.isFinite(value) || value < 0 || value > 1) authoringError("update.materials." + name, "expected an opacity in [0, 1]", "color_invalid_context");
      Object.defineProperty(context, name, {value, enumerable: true, writable: true, configurable: true});
    }
    const anchors = Object.fromEntries(entries(patch.palette ?? {}, "update.palette").map(([name, value]) => {
      if (!activeRoles.has(name) || !paletteInputs.has(name)) authoringError("update.palette." + name, "not a declared palette input", "color_invalid_context");
      return [name, authoredRgb(value, "update.palette." + name)];
    }));
    return { context: Object.freeze(context), anchors };
  }

  function outcome(frame) {
    if (frame.state !== "ready") return Object.freeze({ok: false, frame});
    const css = Object.freeze(Object.fromEntries([
      ...Object.entries(frame.context).map(([name, value]) => ["--" + name, cssContextValue(value)]),
      ...Object.entries(frame.values).map(([name, value]) => ["--" + name, value.css]),
    ]));
    return Object.freeze({ok: true, css, values: frame.values, frame});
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
      const parsed = parseColorContext(source.graph, context, undefined, "colors.resolve");
      return outcome(resolveColorContext(edited ?? runtime, source.graph, parsed, 1n));
    } finally { edited?.free(); runtime.free(); }
  }

  function attach(element, changes, options) {
    return operation(() => attachScope(element, changes, options));
  }
  function attachScope(element, changes, options) {
    const initial = proposal(defaults, changes);
    const view = program.attach(element, undefined, options);
    const realm = element.ownerDocument.defaultView;
    // In a browser the first admissible frame may be installed immediately.
    // The same ordinary quality policy follows automatically, once per accepted
    // input. In a synchronous host use that policy from the beginning.
    const schedule = typeof realm.requestIdleCallback === "function" && typeof realm.cancelIdleCallback === "function"
      ? task => { const id = realm.requestIdleCallback(task); return () => realm.cancelIdleCallback(id); }
      : typeof realm.requestAnimationFrame === "function" && typeof realm.cancelAnimationFrame === "function"
        ? task => {
            let id = realm.requestAnimationFrame(() => { id = realm.requestAnimationFrame(task); });
            return () => realm.cancelAnimationFrame(id);
          }
        : undefined;
    let current, accepted = defaults, closed = false, busy = false, pending, settled;
    function cancelQuality() {
      if (!pending) return;
      const task = pending;
      pending = undefined;
      task.cancel();
      task.resolve(current);
    }
    function finishQuality(early) {
      settled = Promise.resolve(current);
      if (!early || current.frame.optimality !== "unfinished" || !schedule) return;
      let resolve, reject;
      settled = new Promise((yes, no) => { resolve = yes; reject = no; });
      // A caller that only consumes CSS need not register a promise handler;
      // callers awaiting settled still observe a host failure.
      settled.catch(() => {});
      const task = { resolve, cancel: undefined };
      pending = task;
      task.cancel = schedule(() => {
        if (closed || pending !== task) return;
        pending = undefined;
        busy = true;
        try {
          operation(() => {
            const update = view.refine();
            if (update?.state === "committed") current = outcome(update.frame);
          });
          resolve(current);
        } catch (error) { reject(error); }
        finally { busy = false; }
      });
    }
    function apply(next) {
      // A search limit is not an unsatisfiable declaration.
      let early = schedule !== undefined;
      let update = view.set(next.context, {anchors: next.anchors, ...(early ? {priority: "first-frame"} : {})});
      if (early && update.state === "rejected" && update.proposed.state === "unresolved") {
        early = false;
        update = view.set(next.context, {anchors: next.anchors});
      }
      if (update.state === "committed") {
        cancelQuality();
        accepted = next.context;
        current = outcome(update.frame);
        finishQuality(early);
        return current;
      }
      return outcome(update.proposed);
    }
    let first;
    try { first = apply(initial); }
    catch (error) { view.dispose(); throw error; }
    if (!first.ok) {
      view.dispose();
      const reason = first.frame.diagnostics?.find(d => d.kind === "requirement" || d.kind === "relation");
      const detail = reason?.kind === "requirement"
        ? reason.requirement + " for " + (reason.outputs.join(", ") || reason.role)
        : reason?.requirement ?? first.frame.state;
      throw new ColorAuthoringError("color_unavailable", "attach", "no admissible initial frame: " + detail,
        {cause: first.frame});
    }
    const scope = Object.freeze({
      get current() {
        if (closed) authoringError("scope", "scope is disposed", "color_disposed");
        return current;
      },
      get settled() {
        if (closed) authoringError("scope", "scope is disposed", "color_disposed");
        return settled;
      },
      update(changes) {
        if (closed) authoringError("scope", "scope is disposed", "color_disposed");
        if (busy) authoringError("scope", "scope is already updating", "color_busy");
        busy = true;
        try { return operation(() => apply(proposal(accepted, changes))); }
        finally { busy = false; }
      },
      dispose() {
        if (closed) return;
        if (busy) authoringError("scope", "scope is already updating", "color_busy");
        cancelQuality();
        view.dispose();
        closed = true;
        scopes.delete(scope);
      },
    });
    scopes.add(scope);
    return scope;
  }
  return Object.freeze({
    resolve, attach,
    preferCleaner(changes, observation) {
      return operation(() => {
        const {context, anchors} = proposal(defaults, changes);
        return colorProgramSource(program).chooseCleaner(context, observation, new Map(Object.entries(anchors)));
      });
    },
    encode() { ensureLive(); return graph.encode(outputs); },
    dispose() {
      if (disposed) return;
      if (operations) authoringError("colors", "color system is updating", "color_busy");
      for (const scope of scopes) scope.dispose();
      program.dispose();
      disposed = true;
    },
  });
}
