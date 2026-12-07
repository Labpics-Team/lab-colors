// The ordinary design-system entry point. This is declaration lowering and
// ownership, not a second color engine. All selection uses the existing graph.
import { authoredRgb, authoringError, ColorAuthoringError, colors, prepareAnchorRuntime } from "./authoring.js";

const usages = new Map([
  ["decorative", undefined], ["text", "wcag22-text"], ["large-text", "wcag22-large-text"],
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

/** Compile a single named declaration; palette colors always mean physical paints. */
export async function createColors(definition) {
  const d = properties(definition, "createColors", ["surfaces", "palette", "tokens", "materials", "distinct", "hierarchy", "lightness"]);
  const reference = Object.fromEntries(entries(d.surfaces, "surfaces")
    .map(([name, value]) => [name, authoredRgb(value, "surfaces." + name)]));
  const graph = colors({ reference });
  const surfaces = new Map(Object.keys(reference).map(name => [name, graph.surface(name)]));
  const roles = new Map();
  for (const [name, value] of entries(d.palette, "palette")) {
    const at = "palette." + name;
    const spec = typeof value === "string" || Array.isArray(value) ? { color: value }
      : properties(value, at, ["color", "fixed", "identity", "maxChange", "domain"]);
    const { color, fixed, ...options } = spec;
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
  const declarations = new Map(entries(d.tokens, "tokens").map(([name, value]) => {
    const at = "tokens." + name;
    if (surfaces.has(name) || materials.has(name)) authoringError(at, "name already identifies an input");
    if (typeof value === "string") return [name, {alias: value}];
    const spec = properties(value, at, ["color", "paint", "on", "as", "opacity", "tone", "separation"]);
    if (typeof spec.on !== "string" || (Object.hasOwn(spec, "color") === Object.hasOwn(spec, "paint"))) {
      authoringError(at, "declare one color or shared paint and its surface");
    }
    if (Object.hasOwn(spec, "paint") && Object.hasOwn(spec, "tone")) authoringError(at + ".tone", "the original application chooses the shared paint's tone");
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
      const usage = spec.as === undefined ? (shared?.usage ?? "decorative") : spec.as;
      const contrast = lookup(usages, usage, at + ".as");
      const opacity = typeof spec.opacity === "string" ? lookup(materials, spec.opacity, at + ".opacity")
        : spec.opacity !== undefined && spec.opacity !== null && typeof spec.opacity === "object" ? graph.opacity(spec.opacity) : spec.opacity;
      const tone = typeof spec.tone === "object" && spec.tone !== null
        ? { ...spec.tone, ...(spec.tone.from === undefined ? {} : {from: lookup(surfaces, spec.tone.from, at + ".tone.from")}) }
        : spec.tone;
      const policy = { ...(contrast === undefined ? {} : {contrast}),
        ...(opacity === undefined ? {} : {opacity}), ...(tone === undefined ? {} : {tone}),
        ...(spec.separation === undefined ? {} : {separation: spec.separation}) };
      tokens.set(name, { use: shared ? graph.reapply(shared.use, on, policy) : role.on(on, policy), usage });
    }
  }
  const ids = new Map([...new Set([...tokens.values()].map(v => v.use))].map((use, i) => [use, i]));
  const pairs = new Set();
  groups(d.distinct, "distinct", tokens, members => {
    for (let i=0; i<members.length; i++) for (let j=i+1; j<members.length; j++) {
      const key = [ids.get(members[i]), ids.get(members[j])].sort((a,b) => a-b).join(":");
      if (!pairs.has(key)) { pairs.add(key); graph.separate(members[i], members[j]); }
    }
  });
  groups(d.hierarchy, "hierarchy", tokens, members => graph.preserveTonalHierarchy(members));
  groups(d.lightness, "lightness", tokens, members => graph.orderByLightness(members));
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
      if (!activeRoles.has(name)) authoringError("update.palette." + name, "unknown or unused palette color", "color_invalid_context");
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
    let current, accepted = defaults, closed = false, busy = false;
    function apply(next) {
      // Prefer a complete admissible early frame for an interactive surface.
      // An exhausted early search is not an unsatisfiable declaration.
      let update = view.set(next.context, {anchors: next.anchors, priority: "first-frame"});
      if (update.state === "rejected" && update.proposed.state === "unresolved") {
        update = view.set(next.context, {anchors: next.anchors});
      }
      if (update.state === "committed") {
        accepted = next.context;
        current = outcome(update.frame);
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
