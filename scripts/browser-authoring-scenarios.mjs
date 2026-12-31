import { verifyRasterRestoration } from "./browser-raster-reference.mjs";
import { verifyObservedPixels } from "./browser-observed-pixels.mjs";

const NONCE = "Y29sb3JzLWF1dGhvcmluZy1wcm9vZg==";
const CHECKS = {
  ownership: ["independent-modules", "independent-roots", "independent-dispose",
    "cascade-rollback", "cascade-recovery", "important-rollback", "important-recovery", "managed-first-frame", "simple-theme", "theme-refinement", "observed-theme", "joint-authored-restoration", "theme-field-rollback", "theme-pixel-areas", "registered-coating"],
  csp: ["csp-refusal"],
  nonce: ["nonce-acceptance", "field-preview", "positioned-preview", "preview-solid-update", "raster-reference", "observed-pixels"],
};

/** The same installed tarball is served under two complete module URL trees. */
export function authoringBrowserCases(browserCleanup) {
  return Object.keys(CHECKS).map((mode) => ({
    name: mode,
    fixture: {
      html: '<!doctype html><link rel="stylesheet" href="/browser-fixture.css"><body></body>',
      stylesheet: '[data-authoring-proof]{color:var(--ink);background:var(--canvas)}',
      packageAlias: "/independent-copy",
      ...(mode === "ownership" ? {} : {
        contentSecurityPolicy: "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; "
          + "connect-src 'self'; style-src 'self'"
          + (mode === "nonce" ? ` 'nonce-${NONCE}'` : ""),
      }),
    },
    scenario(origin) {
      return `const done=arguments[arguments.length-1];
        const browserCleanup=${browserCleanup.toString()};
        (${browserAuthoringConsumer.toString()})(${JSON.stringify(origin)},${JSON.stringify(mode)},${JSON.stringify(NONCE)},browserCleanup,${verifyRasterRestoration.toString()},${verifyObservedPixels.toString()},${verifyManagedFirstFrame.toString()},${verifySimpleTheme.toString()},${verifyThemeRefinement.toString()},${verifyObservedTheme.toString()},${verifyThemeFieldRollback.toString()},${verifyThemePixelAreas.toString()},${verifyJointAuthoredRestoration.toString()},${verifyRegisteredCoating.toString()})
          .then(proof=>done({proof}),error=>done({proof:browserCleanup(error,[])}));`;
    },
  }));
}

async function browserAuthoringConsumer(origin, mode, nonce, cleanup, verifyRaster, verifyPixels, verifyFirstFrame, verifyTheme, verifyRefinement, verifyObservation, verifyFieldRollback, verifyPixelAreas, verifyJointRestoration, verifyCoating) {
  const resources = [];
  const evidence = { acquired: [], released: [], readback: {} };
  const result = { mode, checks: [] };
  let primary;
  const own = (name, handle, release, readback) => {
    evidence.acquired.push(name);
    resources.push({ name, release() { release(); evidence.released.push(name); }, readback });
    return handle;
  };
  const check = (name, condition, detail) => {
    if (!condition) throw new Error(`authoring ${name}: ${JSON.stringify(detail)}`);
    result.checks.push(name);
  };
  const read = (element) => {
    const computed = getComputedStyle(element);
    return { color: computed.color, canvas: computed.getPropertyValue("--canvas").trim(),
      ink: computed.getPropertyValue("--ink").trim(), scope: element.getAttribute("data-lab-colors-scope") };
  };
  const styleFor = (element) => [...document.querySelectorAll("style[data-lab-colors]")]
    .find((style) => style.getAttribute("data-lab-colors") === element.getAttribute("data-lab-colors-scope"));
  const makeProgram = async (factory, source, name) => {
    const colors = factory(), canvas = colors.surface("canvas");
    const program = await colors.compile({ ink: colors.fixed("ink", source).on(canvas) });
    return own(name, program, () => program.dispose(), () => {
      try { program.resolve({ canvas: "#ffffff" }); return false; }
      catch (error) { return error.code === "color_disposed"; }
    });
  };
  const attach = (program, element, name, options) => {
    const view = program.attach(element, { canvas: "#ffffff" }, options);
    return own(name, view, () => view.dispose(), () => view.current === null
      && !element.hasAttribute("data-lab-colors-scope") && styleFor(element) === undefined);
  };
  try {
    const host = document.createElement("div");
    document.body.appendChild(host);
    own("authoring-host", host, () => host.remove(), () => !host.isConnected);
    const first = document.createElement("section"), second = document.createElement("section");
    first.id = "authoring-first"; second.id = "authoring-second";
    first.setAttribute("data-authoring-proof", ""); second.setAttribute("data-authoring-proof", "");
    host.append(first, second);
    const api = await import(`${origin}/index.js`);
    const program = await makeProgram(api.colors, "#ff0000", "authoring-program");
    if (mode === "ownership") {
      const firstView = attach(program, first, "authoring-first-view");
      const independent = await import(`${origin}/independent-copy/index.js`);
      check("independent-modules", api.colors !== independent.colors);
      const otherProgram = await makeProgram(independent.colors, "#0000ff", "authoring-other-program");
      const secondView = attach(otherProgram, second, "authoring-second-view");
      const firstValue = read(first), secondValue = read(second);
      check("independent-roots", firstValue.color === "rgb(255, 0, 0)"
        && secondValue.color === "rgb(0, 0, 255)" && firstValue.scope !== secondValue.scope
        && firstView.current.values.ink.rgb.join() === "255,0,0"
        && secondView.current.values.ink.rgb.join() === "0,0,255", { firstValue, secondValue });
      const secondFrame = secondView.current;
      firstView.dispose();
      check("independent-dispose", firstView.current === null && read(first).scope === null
        && secondView.current === secondFrame && read(second).color === "rgb(0, 0, 255)");
      const external = document.createElement("style");
      document.head.appendChild(external);
      own("authoring-external-style", external, () => external.remove(), () => !external.isConnected);
      for (const important of [false, true]) {
        const name = important ? "important" : "cascade";
        const canvas = important ? "#ffffff" : "#000000";
        const expectedCanvas = important ? "rgb(255 255 255 / 1)" : "rgb(0 0 0 / 1)";
        const frame = secondView.current, lastUpdate = secondView.lastUpdate;
        const style = styleFor(second), text = style.textContent;
        external.textContent = `#authoring-second{--ink:rgb(0 128 0 / 1)${important ? "!important" : ""}}`;
        let rejection;
        try { secondView.set({ canvas }); } catch (error) { rejection = error; }
        check(`${name}-rollback`, read(second).color === "rgb(0, 128, 0)"
          && rejection?.code === "color_host_changed" && secondView.current === frame
          && secondView.lastUpdate === lastUpdate && style.textContent === text,
        { rejection: rejection?.code, actual: read(second) });
        external.textContent = "";
        const update = secondView.set({ canvas });
        check(`${name}-recovery`, update.state === "committed" && secondView.current !== frame
          && read(second).canvas === expectedCanvas && read(second).color === "rgb(0, 0, 255)", read(second));
      }
      check("managed-first-frame", await verifyFirstFrame(api, host));
      check("simple-theme", await verifyTheme(api, host));
      check("theme-refinement", await verifyRefinement(api, host));
      check("observed-theme", await verifyObservation(api, host));
      check("joint-authored-restoration", await verifyJointRestoration(api, host));
      check("theme-field-rollback", await verifyFieldRollback(api, host));
      check("theme-pixel-areas", await verifyPixelAreas(api, host));
      check("registered-coating", await verifyCoating(api, host));
    } else if (mode === "csp") {
      let rejection;
      try { attach(program, first, "authoring-unexpected-view"); } catch (error) { rejection = error; }
      check("csp-refusal", rejection?.code === "color_host_changed" && read(first).scope === null
        && document.querySelectorAll("style[data-lab-colors]").length === 0,
      { rejection: rejection?.code, actual: read(first) });
    } else {
      const view = attach(program, first, "authoring-nonce-view", { nonce });
      const style = styleFor(first);
      check("nonce-acceptance", view.lastUpdate.state === "committed"
        && view.current.values.ink.rgb.join() === "255,0,0" && read(first).color === "rgb(255, 0, 0)"
        && style.nonce === nonce && style.sheet !== null && !style.sheet.disabled, read(first));
      const field = { kind: "affine-srgb8", from: "#f4eadb", to: "#d7c5a8" };
      const preview = program.preview(second, { canvas: field }, { nonce });
      own("authoring-preview", preview, () => preview.dispose(), () => preview.current === null && !styleFor(second));
      const computed = getComputedStyle(second);
      check("field-preview", preview.lastUpdate.state === "committed" && preview.current.state === "modeled"
        && preview.current.coverage.rendering === "unknown" && computed.backgroundImage.startsWith("linear-gradient(")
        && read(second).canvas === preview.current.contextCss.canvas && computed.color === "rgb(255, 0, 0)", read(second));
      const oldFrame = preview.current;
      const positioned = preview.set({canvas: {kind: "linear-srgb8", stops: [
        {at: 0, color: "#ffffff"}, {at: 0.5, color: "#c6b8af"},
        {at: 0.5000000000000001, color: "#80736c"}, {at: 1, color: "#ffffff"},
      ]}});
      check("positioned-preview", positioned.state === "committed" && positioned.frame.state === "modeled"
        && positioned.frame.context.canvas.stops[2].at === 0.5000000000000001
        && positioned.frame.coverage.rendering === "unknown" && computed.backgroundImage.includes("128, 115, 108")
        && oldFrame.context.canvas.kind === "affine-srgb8", computed.backgroundImage);
      const solid = preview.set({ canvas: "#ffffff" });
      check("preview-solid-update", solid.frame.state === "ready" && computed.backgroundImage === "none"
        && computed.backgroundColor === "rgb(255, 255, 255)", read(second));
      const raster = await verifyRaster(api, nonce);
      check("raster-reference", raster.restored === "restored", raster);
      const pixels = await verifyPixels(api, host, nonce);
      check("observed-pixels", pixels.scope === "observed-pixels", pixels);
    }
  } catch (error) { primary = error; }
  const outcome = cleanup(primary, resources.toReversed());
  for (const resource of resources) evidence.readback[resource.name] = resource.readback();
  evidence.readback["authoring-styles"] = document.querySelectorAll("style[data-lab-colors]").length === 0;
  return { ...result, ...outcome, ...evidence };
}

export function verifyBrowserAuthoring(result, mode) {
  const expected = CHECKS[mode];
  if (result.error || result.cleanupError || result.mode !== mode || expected === undefined
    || JSON.stringify(result.checks) !== JSON.stringify(expected)
    || JSON.stringify(result.released) !== JSON.stringify(result.acquired?.toReversed())
    || result.acquired.some((name) => result.readback?.[name] !== true)
    || result.readback?.["authoring-styles"] !== true) {
    throw new Error(`Program browser proof: authoring ${mode} failed: ${JSON.stringify(result)}`);
  }
}

async function verifyManagedFirstFrame(api, host) {
  const element = document.createElement("section");
  host.appendChild(element);
  const c = api.colors({ reference: { map: "#ffffff" } }), map = c.surface("map");
  const ink = c.role("ink", "#800026").on(map, { opacity: c.opacity("alpha", 0.7), tone: "reference" });
  const program = await c.compile({ ink });
  let view, replacement, blocked;
  try {
    const options = { priority: "first-frame" };
    const inputs = { map: [112, 112, 112], alpha: 0.7 };
    const expected = program.resolve(inputs);
    view = program.attach(element);
    if (view.refine() !== null) return false;
    view.set({ map: "#505050", alpha: 0.4 }, options);
    const early = view.set(inputs, options);
    if (early.state !== "committed" || early.frame.optimality !== "exact" ||
        early.frame.values.ink.css !== expected.values.ink.css || view.refine() !== null) return false;
    const sheet = document.querySelector(`style[data-lab-colors="${element.getAttribute("data-lab-colors-scope")}"]`);
    const before = sheet.textContent;
    inputs.map.fill(0);
    inputs.alpha = 0;
    const rejected = view.set({}, options);
    // Either mark can change opacity to separate them. The declaration gives
    // both the same preference, so no shared early update can break the tie.
    const pigment = c.fixed("mark", "#000000");
    const mark = () => pigment.on(map, { opacity: c.opacity({preferred: 0.5, alternatives: [1]}) });
    const left = mark(), right = mark();
    c.separate(left, right, [0.05, 2]);
    blocked = await c.compile({ left, right });
    const unavailable = view.replace(blocked, { map: "#666666" }, options);
    if (rejected.state !== "rejected" || unavailable.state !== "rejected"
        || unavailable.proposed.state !== "unresolved" || unavailable.proposed.reason !== "ambiguous-preference"
        || "values" in unavailable.proposed
        || view.current !== early.frame || sheet.textContent !== before) return false;
    const next = { map: "#606060", alpha: 0.6 };
    element.style.setProperty("--ink", "red");
    let refused;
    try { view.set(next, options); } catch (error) { refused = error.code; }
    element.style.removeProperty("--ink");
    if (refused !== "color_host_changed" || view.current !== early.frame || sheet.textContent !== before
        || view.current.context.map.join() !== "112,112,112" || view.current.opacities.alpha !== 0.7
        || getComputedStyle(element).getPropertyValue("--ink").trim() !== expected.values.ink.css
        || view.refine() !== null) return false;
    const swapped = view.replace(program, next, options);
    if (swapped.state !== "committed" || swapped.frame.values.ink.css !== program.resolve(next).values.ink.css) return false;
    replacement = swapped.view;
    const disposedError = (old) => {
      try { old.refine(); return false; } catch (error) { return error.code === "color_disposed"; }
    };
    if (!disposedError(view) || replacement.current.context.map.join() !== "96,96,96"
        || replacement.refine() !== null) return false;
    replacement.dispose();
    return disposedError(replacement);
  } finally {
    replacement?.dispose();
    view?.dispose();
    blocked?.dispose();
    program.dispose();
    element.remove();
  }
}

async function verifySimpleTheme(api, host) {
  const actual = await api.createColors({surfaces:["canvas"], palette:{brand:"#0067f4"},
    tokens:{ink:{color:"brand",on:"canvas",as:"text",character:{strength:.12}}}});
  const actualHost = document.createElement("section");
  host.append(actualHost);
  try {
    const missing = await actual.attach(actualHost).then(() => null, error => error);
    if (!missing?.message.includes("missing input canvas") || missing.cause?.state !== "unknown" ||
        missing.cause.diagnostics[0]?.input !== "canvas" ||
        actualHost.hasAttribute("data-lab-colors-scope")) return false;
    const noReference = await actual.attach(actualHost, {surfaces:{canvas:"#333333"}},
      {preferCleaner:{reference:"authored", draw:() => { throw new Error("unexpected renderer"); }}})
      .then(() => null, error => error);
    if (!noReference?.message.includes("requires an authored reference")) return false;
    for (const start of ["#ffffff","#303030"]) {
      const scene = {surfaces:{canvas:start}};
      const scope = await actual.attach(actualHost, scene);
      if (scope.current.css["--canvas"] !== actual.resolve(scene).css["--canvas"]) return false;
      const shown = await scope.settled;
      if (shown.css["--ink"] !== actual.resolve(scene).css["--ink"] ||
          actualHost.ownerDocument.defaultView.getComputedStyle(actualHost).getPropertyValue("--ink").trim() !== shown.css["--ink"]) return false;
      const end = {surfaces:{canvas:"#646464"}};
      await scope.update(end);
      if ((await scope.settled).css["--ink"] !== actual.resolve(end).css["--ink"]) return false;
      scope.dispose();
    }
  } finally { actual.dispose(); actualHost.remove(); }

  const ui = await api.createColors({
    surfaces: { canvas: "#ffffff", card: "#eeeeee" },
    palette: { ink: { color: "#000000", fixed: true }, accent: {color:"#007aff",input:true},
      edge: {color:"#334455",fixed:true,input:true} },
    materials: { tint: 0.5 },
    tokens: {
      ink: { color: "ink", on: "canvas", as: "text" },
      fill: { color: "accent", on: "card", as:"surface", opacity: "tint" },
      alias: "fill",
      edge: {color:"edge", on:"card", as:"surface"},
    },
  });
  const a = document.createElement("section"), b = document.createElement("section");
  const c = document.createElement("section");
  host.append(a, b, c);
  try {
    const detached = new AbortController();
    const attachingFirst = ui.attach(a, undefined, {signal:detached.signal}).catch(error => error.name);
    detached.abort();
    const mounted = new AbortController();
    const [first, second] = await Promise.all([ui.attach(a, undefined, {signal:mounted.signal}), ui.attach(b)]);
    if (await attachingFirst !== "AbortError") return false;
    mounted.abort();
    if (!first.current.ok || !a.hasAttribute("data-lab-colors-scope")) return false;
    const original = await first.settled;
    const reentry = {get surfaces() { ui.dispose(); return {}; }};
    let busy;
    try { await first.update(reentry); } catch (error) { busy = error.code; }
    if (busy !== "color_busy" || first.current !== original) return false;
    let failed;
    try { await ui.attach(c, {surfaces:{canvas:"#000000"}}); } catch (error) { failed = error; }
    if (failed?.code !== "color_unavailable" || failed.cause?.state !== "conflict" ||
        !failed.message.includes("conflict") || failed.message.includes("for ink") ||
        c.hasAttribute("data-lab-colors-scope")) return false;
    const rejected = await first.update({surfaces:{canvas:"#000000"},palette:{accent:"#8855dd"}});
    const diagnostic = rejected.frame.diagnostics.find(d => d.kind === "requirement" && d.outputs.includes("ink"));
    if (rejected.ok || first.current !== original || typeof diagnostic?.use.role.on !== "function") return false;
    const abandoned = first.update({surfaces:{card:"#443322"}}).catch(error => error.name);
    const edited = await first.update({palette:{accent:"#8855dd"},materials:{tint:.25}});
    if (await abandoned !== "AbortError" || !edited.ok || edited.frame.context.card.join() !== "238,238,238") return false;
    const beforeHostFailure = await first.settled;
    a.style.setProperty("--fill", "red");
    let hostError;
    try { await first.update({palette:{accent:"#00aacc"}}); } catch (error) { hostError = error.code; }
    a.style.removeProperty("--fill");
    if (hostError !== "color_host_changed" || first.current !== beforeHostFailure) return false;
    const retained = await first.update({surfaces:{card:"#dddddd"}});
    const expected = ui.resolve({surfaces:{card:"#dddddd"},palette:{accent:"#8855dd"},materials:{tint:.25}});
    if (!retained.ok || !expected.ok || retained.values.fill.opacity !== .25 ||
        (await first.settled).values.fill.css !== expected.values.fill.css) return false;
    if (second.current.values.fill.css !== original.values.fill.css ||
        first.current.values.alias !== first.current.values.fill ||
        first.current.frame.context.canvas.join() !== "255,255,255" ||
        ui.resolve().values.fill.css !== original.values.fill.css) return false;
    for (const [name, value] of Object.entries(first.current.css))
      if (getComputedStyle(a).getPropertyValue(name).trim() !== value) return false;
    const gradient = {kind:"affine-srgb8",from:"#eeeeee",to:"#ffffff"};
    const modeled = await first.update({surfaces:{canvas:gradient}});
    if (modeled.ok || modeled.frame.state !== "modeled" || first.current.frame.state !== "ready") return false;
    const preview = await ui.preview(c, {surfaces:{canvas:gradient}});
    const shown = await preview.settled;
    if (!shown.ok || shown.frame.state !== "modeled" || shown.frame.coverage.rendering !== "unknown" ||
        !getComputedStyle(c).getPropertyValue("--canvas").includes("linear-gradient")) return false;
    const conflict = await preview.update({surfaces:{canvas:{...gradient,from:"#000000"}}});
    if (conflict.ok || !conflict.frame.diagnostics.some(d => d.fieldWitness?.input === "canvas") ||
        preview.current !== shown) return false;
    if ((await preview.update({surfaces:{canvas:"#ffffff"}})).frame.state !== "ready") return false;
    preview.dispose();
    // Reset one override while another remains on the already accepted runtime.
    const edge = await first.update({palette:{edge:"#776655"}});
    if (!edge.ok) return false;
    const withEdge = await first.settled;
    const superseded = first.update({palette:{edge:"#aa344a"}})
      .then(() => false, error => error.name === "AbortError");
    const rejectedPair = await first.update({surfaces:{canvas:"#000000"},palette:{accent:"#007aff"}});
    if (!await superseded || rejectedPair.frame.state !== "conflict" || first.current !== withEdge) return false;
    const repainted = await first.update({surfaces:{canvas:"#f8f8f8"}});
    const settled = await first.settled;
    if (!repainted.ok || repainted.values.edge.rgb.join() !== "119,102,85" ||
        settled.css["--edge"] !== withEdge.css["--edge"] ||
        getComputedStyle(a).getPropertyValue("--edge").trim() !== withEdge.css["--edge"]) {
      throw new Error("Updating the surface lost the last accepted pigment after a superseded edit and a conflict");
    }
    const partial = await first.update({palette:{accent:"#007aff"}});
    const one = ui.resolve({surfaces:{card:"#dddddd"},palette:{edge:"#776655"},materials:{tint:.25}});
    const partialFinal = await first.settled;
    if (!partial.ok || partialFinal.css["--edge"] !== one.css["--edge"] ||
        partialFinal.css["--fill"] !== one.css["--fill"]) return false;
    const restored = await first.update({palette:{edge:"#334455"}});
    const defaults = ui.resolve({surfaces:{card:"#dddddd"},materials:{tint:.25}});
    const reset = await first.settled;
    if (!restored.ok || reset.values.fill.css !== defaults.values.fill.css ||
        reset.values.edge.css !== original.values.edge.css) return false;
    const unfinished = first.update({surfaces:{card:"#eeeeee"}}).catch(error => error.name);
    const attaching = ui.attach(c).catch(error => error.name);
    ui.dispose();
    if (await unfinished !== "AbortError" || await attaching !== "AbortError") return false;
    return [a,b,c].every(element => !element.hasAttribute("data-lab-colors-scope"));
  } finally { ui.dispose(); a.remove(); b.remove(); c.remove(); }
}

async function verifyThemeRefinement(api, host) {
  const ui = await api.createColors({
    surfaces: { canvas: "#ffffff" }, palette: { ink: "#8ac0f0" },
    tokens: { ink: { color: "ink", on: "canvas", as: "text", opacity: 0.5 } },
  });
  const element = document.createElement("section");
  host.append(element);
  const dark = { surfaces: { canvas: "#000000" } };
  const BrowserWorker = window.Worker;
  try {
    const scope = await ui.attach(element, dark);
    const early = scope.current;
    const quality = await scope.settled;
    if (early.frame.optimality !== "exact" || early !== quality ||
        quality !== scope.current || quality.values.ink.css !== ui.resolve(dark).values.ink.css ||
        getComputedStyle(element).getPropertyValue("--ink").trim() !== quality.values.ink.css) return false;
    const changed = await scope.update({ surfaces: { canvas: "#010101" } });
    if (!changed.ok) return false;
    const refining = scope.settled;
    let starts = 0;
    window.Worker = class extends BrowserWorker {
      constructor(...args) { super(...args); starts++; }
    };
    const superseded = ["#020202", "#030303", "#040404", "#050505"].map(canvas =>
      scope.update({surfaces:{canvas}}).then(() => false, error => error.name === "AbortError"));
    const latest = scope.update(dark);
    if (await refining !== changed || !(await Promise.all(superseded)).every(Boolean)) return false;
    const current = await latest;
    if (starts > 2) throw new Error(`A burst on one mounted scope started ${starts} workers`);
    const last = scope.settled;
    scope.dispose();
    return await last === current && !element.hasAttribute("data-lab-colors-scope");
  } finally { window.Worker = BrowserWorker; ui.dispose(); element.remove(); }
}

// The hidden canvas renders candidates. Only the scope owns the displayed DOM.
async function verifyObservedTheme(api, host) {
  const element = host.appendChild(document.createElement("div"));
  element.style.backgroundColor = "var(--fill)";
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = 2;
  const ctx = canvas.getContext("2d", {willReadFrequently:true});
  const brown = "#b97a57", blue = "rgb(0, 163, 232)", black = "rgb(0, 0, 0)";
  const ui = await api.createColors({
    surfaces:{desk:"#008080"},
    palette:{ink:{color:brown,input:true,maxChange:0.30,identity:{maxHueDeviation:180,chroma:[0,1]}}},
    tokens:{fill:{color:"ink",on:"desk",as:"decorative"}},
  });
  let held = Promise.withResolvers(), started = Promise.withResolvers(), scope, draws = 0, neighbor = false, drawError;
  async function draw({context,values}, signal) {
    draws++;
    if (drawError) throw drawError;
    const next = held;
    if (next) {
      held = null;
      started.resolve(signal);
      await next.promise; // Deliberately finish even if this request was aborted.
    }
    ctx.fillStyle = "rgb(" + context.desk.join(",") + ")";
    ctx.fillRect(0,0,2,2);
    ctx.fillStyle = values.fill.css;
    ctx.fillRect(0,0,2,2);
    if (neighbor) { ctx.fillStyle = "#334455"; ctx.fillRect(0,0,1,2); }
    return ctx.getImageData(0,0,2,2);
  }
  try {
    const first = held;
    scope = await ui.attach(element, {}, {preferCleaner:{presentation:"isolated-swatch",draw}});
    if (getComputedStyle(element).backgroundColor !== "rgb(185, 122, 87)") return false;
    await started.promise;
    first.resolve();
    const accepted = await scope.settled;
    if (accepted !== scope.current || accepted.observation?.decision !== "improved" ||
        accepted.values.fill.rgb.join() !== "0,163,232" || getComputedStyle(element).backgroundColor !== blue) return false;
    try { await scope.update({}, {sameViewingContext: false}); return false; }
    catch (error) { if (error.code !== "color_invalid_context" || scope.current !== accepted) return false; }

    const before = draws;
    const same = await scope.update({surfaces:{desk:[0,128,128]},palette:{ink:[185,122,87]}});
    if (same !== accepted || await scope.settled !== accepted || draws !== before) return false;
    element.style.setProperty("--fill", "red");
    let conflict;
    try { await scope.update({palette:{ink:brown}}); } catch (error) { conflict = error; }
    element.style.removeProperty("--fill");
    if (conflict?.code !== "color_host_changed" || scope.current !== accepted || draws !== before) return false;

    drawError = new Error("renderer failed");
    let failed;
    try { await scope.update(); } catch (error) { failed = error; }
    if (failed !== drawError || scope.current !== accepted || getComputedStyle(element).backgroundColor !== blue) return false;
    drawError = undefined;

    // A neighbor entered the renderer independently of the declared inputs.
    neighbor = true;
    started = Promise.withResolvers();
    const refreshed = held = Promise.withResolvers();
    const redisplay = scope.update();
    await started.promise;
    const preserved = scope.current === accepted && getComputedStyle(element).backgroundColor === blue;
    refreshed.resolve();
    await redisplay;
    const observed = await scope.settled;
    if (!preserved || draws === before || observed.observation?.decision !== "outside-model"
        || getComputedStyle(element).backgroundColor !== "rgb(185, 122, 87)") return false;
    neighbor = false;
    await scope.update({});
    if ((await scope.settled).observation?.decision !== "improved" || getComputedStyle(element).backgroundColor !== blue) return false;

    started = Promise.withResolvers();
    const obsolete = held = Promise.withResolvers();
    const pendingRefresh = scope.update({});
    pendingRefresh.catch(() => {});
    const signal = await started.promise;
    const latest = scope.update({palette:{ink:"#000000"}});
    const aborted = signal.aborted;
    obsolete.resolve();
    await latest;
    const chosen = await scope.settled;
    if (!aborted || chosen !== scope.current || chosen.values.fill.rgb.join() !== "0,0,0"
      || getComputedStyle(element).backgroundColor !== black) return false;
  } finally { held?.resolve(); scope?.dispose(); ui.dispose(); element.remove(); }

  const previewRoot = host.appendChild(document.createElement("div"));
  const caption = await api.createColors({surfaces:{paper:"#d4dbe4"}, palette:{ink:"#969696"},
    tokens:{caption:{color:"ink",on:"paper",as:"text"}}});
  const changes = {surfaces:{paper:{kind:"affine-srgb8",from:"#d7dfe6",to:"#d9dfe6"}}};
  try {
    let transparentReference = false;
    const renderCaption = ({context, values}) => {
      const original = Array.isArray(context.paper);
      ctx.clearRect(0,0,2,2);
      if (!original || !transparentReference) {
        const toCss = rgb => "rgb(" + rgb.join(" ") + ")";
        if (original) ctx.fillStyle = toCss(context.paper);
        else {
          const gradient = ctx.createLinearGradient(0,0,2,0);
          gradient.addColorStop(0,toCss(context.paper.from));
          gradient.addColorStop(1,toCss(context.paper.to));
          ctx.fillStyle = gradient;
        }
        ctx.fillRect(0,0,2,2);
      }
      ctx.fillStyle = values.caption.css;
      ctx.fillRect(0,0,1,2);
      return ctx.getImageData(0,0,2,2);
    };
    const observation = {reference:"authored",draw:renderCaption};
    const compare = caption.preferCleaner(changes, observation);
    if (compare.decision !== "toward-reference" || compare.frame.state !== "modeled" ||
        compare.frame.values.caption.rgb.join() !== "96,96,96") return false;
    const preview = await caption.preview(previewRoot, changes, {preferCleaner:observation});
    const accepted = await preview.settled;
    if (accepted.frame.state !== "modeled" || accepted.frame.coverage.rendering !== "unknown" ||
        accepted.observation?.decision !== compare.decision ||
        getComputedStyle(previewRoot).getPropertyValue("--caption").trim() !== compare.frame.values.caption.css) return false;
    transparentReference = true;
    await preview.update({});
    const unavailable = await preview.settled;
    const ordinary = caption.resolve(changes).frame;
    return unavailable.observation?.decision === "reference-unavailable" &&
      caption.preferCleaner(changes, observation).decision === "reference-unavailable" &&
      unavailable.values.caption.css === ordinary.values.caption.css;
  } finally { caption.dispose(); previewRoot.remove(); }
}

// One translucent coating, two physical pigments, and a neighbor outside both.
async function verifyJointAuthoredRestoration(api, host) {
  const reference = {base: "#a0a0a0"}, surfaces = {base: "#8c8c8c"};
  const identity = {maxHueDeviation: 180, chroma: [0, 1]};
  const declaration = {
    surfaces: reference,
    palette: {film: {color: "#505050", domain: "neutral", maxChange: 0.25},
      stamp: {color: "#3e5377", maxChange: 0.30, identity}},
    materials: {coat: 0.5},
    tokens: {film: {color: "film", on: "base", as: "surface", opacity: "coat"},
      stamp: {color: "stamp", on: "base", as: "surface", opacity: "coat"}},
  };
  const ui = await api.createColors(declaration);
  const c = api.colors({reference}), base = c.surface("base"), opacity = c.opacity("coat", 0.5);
  const film = c.role("film", "#505050", {domain: "neutral", maxChange: 0.25, prefer: "hue-and-chroma"}).on(base, {opacity});
  const stamp = c.role("stamp", "#3e5377", {maxChange: 0.30, prefer: "hue-and-chroma", identity}).on(base, {opacity});
  const element = host.appendChild(document.createElement("section"));
  const canvas = document.createElement("canvas");
  canvas.width = 64; canvas.height = 40;
  const ctx = canvas.getContext("2d", {willReadFrequently: true});
  let changedNeighbor = false, program, capture, scope, protectedSystem, protectedScope;
  const draw = ({context, values}) => {
    ctx.fillStyle = "#e6e6e6"; ctx.fillRect(0, 0, 64, 40);
    const ground = "rgb(" + context.base.join(" ") + ")";
    ctx.fillStyle = ground; ctx.fillRect(5, 6, 48, 23);
    ctx.fillStyle = values.film.css; ctx.fillRect(5, 6, 48, 23);
    ctx.fillStyle = ground; ctx.fillRect(8, 9, 4, 4);
    ctx.fillStyle = values.stamp.css; ctx.fillRect(8, 9, 4, 4);
    if (changedNeighbor && context.base[0] === 140) {
      ctx.fillStyle = "#e5e6e6"; ctx.fillRect(0, 0, 1, 1);
    }
    return ctx.getImageData(0, 0, 64, 40);
  };
  try {
    const outputs = {film, stamp}, encoded = ui.encode().bytes, low = c.encode(outputs).bytes;
    if (encoded.length !== low.length || !encoded.every((x, i) => x === low[i])) return false;
    program = await c.compile(outputs);
    capture = program.captureRaster(draw);
    const current = {...surfaces, coat: 0.5}, same = {sameViewingContext: true};
    const observation = {reference: "authored", draw, ...same};
    const expected = draw(ui.resolve({}).frame).data;
    const equal = image => image.data.every((value, i) => value === expected[i]);
    const restored = capture.resolve(current, same);
    if (restored.fieldRelation !== "not-dirtier" || !equal(restored.image)) return false;
    let drawFailure;
    scope = await ui.attach(element, {}, {preferCleaner: {...observation, draw(input) {
      if (drawFailure) throw drawFailure;
      return draw(input);
    }}});
    if ((await scope.settled).observation.fieldRelation !== "not-dirtier") return false;
    for (const invalid of [{sameViewingContext: "yes"}, {sameViewingContexts: true}]) {
      try { await scope.update({}, invalid); return false; }
      catch (error) { if (error.code !== "color_invalid_context") return false; }
    }
    await scope.update({}, {sameViewingContext: false});
    if ((await scope.settled).observation.fieldRelation !== "unavailable") return false;

    // An ordinary color frame can be installed before the renderer accepts its comparison.
    drawFailure = new Error("field renderer failed");
    await scope.update({surfaces}, same);
    try { await scope.settled; return false; }
    catch (error) { if (error !== drawFailure) return false; }
    drawFailure = undefined;
    for (const pendingViewing of [true, false]) {
      const superseded = scope.update({}, {sameViewingContext: pendingViewing}).then(() => "", error => error.name);
      await scope.update({surfaces}); // No-op color edit withdraws the pending viewing claim.
      if (await superseded !== "AbortError" ||
          (await scope.settled).observation.fieldRelation !== (pendingViewing ? "unavailable" : "not-dirtier")) return false;
      await scope.update({}, {sameViewingContext: pendingViewing});
    }

    await scope.update({surfaces}, same);
    for (const result of [ui.preferCleaner({surfaces}, observation), await scope.settled]) {
      const verdict = result.observation ?? result, {film, stamp} = result.frame.values;
      if (verdict.decision !== "restored" || verdict.fieldRelation !== "not-dirtier" ||
          film.opacity !== 0.5 || stamp.opacity !== film.opacity || !equal(draw(result.frame))) return false;
    }
    const installed = getComputedStyle(element);
    const values = Object.fromEntries(["film","stamp"].map(name =>
      [name, {css: installed.getPropertyValue("--" + name).trim()}]));
    if (Object.values(values).some(paint => !paint.css) ||
        !equal(draw({context: scope.current.frame.context, values}))) return false;
    if (ui.preferCleaner({surfaces}, {reference:"authored", draw}).fieldRelation !== "unavailable") return false;
    changedNeighbor = true;
    await scope.update();
    for (const result of [ui.preferCleaner({surfaces}, observation), await scope.settled]) {
      const verdict = result.observation ?? result;
      if (verdict.fieldRelation !== "incomparable" || verdict.decision === "restored" ||
          draw(result.frame).data[0] !== 229) return false;
    }
    if (capture.resolve(current, same).fieldRelation !== "incomparable") return false;
    scope.dispose();
    changedNeighbor = false;
    protectedSystem = await api.createColors({...declaration,
      palette: {...declaration.palette, stamp: {color: "#3e5377", fixed: true}}});
    protectedScope = await protectedSystem.attach(element, {surfaces}, {preferCleaner: observation});
    for (const result of [protectedSystem.preferCleaner({surfaces}, observation), await protectedScope.settled]) {
      const verdict = result.observation ?? result;
      if (verdict.fieldRelation !== "incomparable" || verdict.decision === "restored" ||
          result.frame.values.stamp.rgb.join() !== "62,83,119") return false;
    }
    return true;
  } finally {
    protectedScope?.dispose(); protectedSystem?.dispose(); scope?.dispose();
    capture?.dispose(); program?.dispose(); ui.dispose(); element.remove();
  }
}

async function verifyThemeFieldRollback(api, host) {
  const ui = await api.createColors({
    surfaces: { canvas: "#ffffff" }, palette: { ink: {color:"#7799ac", input:true} },
    tokens: { ink: {on:"canvas", color:"ink", as:"text"} },
  });
  const element = document.createElement("section");
  host.append(element);
  try {
    const scope = await ui.attach(element, {palette:{ink:"#8ac0f0"}});
    const accepted = await scope.settled;
    const refused = await scope.update({
      palette: {ink:"#9b2d37"},
      surfaces: {canvas:{kind:"affine-srgb8", from:"#000000", to:"#020202"}},
    });
    if (refused.ok || refused.frame.state !== "modeled" || scope.current !== accepted ||
        await scope.settled !== accepted) return false;
    const replay = await scope.update({});
    return replay.ok && replay.values.ink.css === accepted.values.ink.css &&
      getComputedStyle(element).getPropertyValue("--ink").trim() === accepted.values.ink.css;
  } finally { ui.dispose(); element.remove(); }
}

async function verifyRegisteredCoating(api, host) {
  const ui = await api.createColors({
    surfaces:{paper:"#ffffff"}, materials:{scrim:1},
    palette:{black:{color:"#000000", fixed:true}, white:{color:"#ffffff", fixed:true}},
    tokens:{glass:{color:"black", as:"surface", on:"paper", opacity:"scrim"}, shade:"glass",
      label:{color:"white", as:"text", on:"shade"}}, outputs:["label"],
  });
  const grid = api.pixelGrid({x:-2, y:9, width:3, height:1});
  const cover = grid.coverage(Uint8Array.of(255, 128, 0));
  const glyph = grid.rectangle({x:-2,y:9,width:1,height:1});
  const initial = {materials:{scrim:cover}, placements:{label:glyph}};
  const element = document.createElement("section");
  host.append(element);
  const canvas = document.createElement("canvas");
  canvas.width = 3; canvas.height = 1;
  const ctx = canvas.getContext("2d", {willReadFrequently:true});
  let painted, reads = 0;
  const draw = input => {
    ctx.fillStyle = "white";
    ctx.fillRect(0,0,3,1);
    for (let x = 0; x < 3; x++) {
      const paint = input.paintAt("shade", x - 2, 9);
      if (paint.opacity * 255 !== input.pixelOpacities.scrim.alphaAt(x - 2, 9) ||
          paint.css !== input.paintAt("glass", x - 2, 9).css) throw new Error("Incorrect physical coating or alias");
      ctx.fillStyle = paint.css;
      ctx.fillRect(x,0,1,1);
    }
    let error;
    try { input.paint("glass"); } catch (e) { error = e; }
    if (error?.code !== "color_unsupported_context") throw new Error("A local opacity was exposed as a scalar");
    ctx.fillStyle = input.paint("label").css;
    ctx.fillRect(0,0,1,1);
    reads++;
    return painted = ctx.getImageData(0,0,3,1);
  };
  try {
    const result = ui.preferCleaner(initial, {draw});
    if (result.state !== "ready" || result.image.data[4] !== 127 || result.image.data[8] !== 255 || !reads)
      throw new Error("Static readback lost the registered coating");
    reads = 0;
    const scope = await ui.attach(element, initial, {preferCleaner:{draw}});
    const accepted = await scope.settled;
    if (!reads || painted.data[4] !== 127 || Object.hasOwn(accepted.css,"--glass") ||
        accepted.frame.pixelOpacities.scrim !== cover) throw new Error("Worker registration lost a hidden layer");
    const outside = cover.patch({x:0,y:9,width:1,height:1}, Uint8Array.of(255));
    await scope.update({materials:{scrim:outside}});
    const patched = await scope.settled;
    if (painted.data[8] !== 0 || patched.frame.pixelOpacities.scrim !== outside || cover.alphaAt(0,9) !== 0)
      throw new Error("An unoccupied coating edit failed to reach the renderer");
    const refused = await scope.update({materials:{scrim:outside.patch({x:-2,y:9,width:1,height:1}, Uint8Array.of(0))}});
    if (refused.ok || scope.current !== patched || getComputedStyle(element).getPropertyValue("--label").trim() !== patched.css["--label"])
      throw new Error("An inadmissible coating replaced the accepted label");
    return true;
  } finally { ui.dispose(); element.remove(); }
}

async function verifyThemePixelAreas(api, host) {
  const grid = api.pixelGrid({x:-1, y:9, width:5, height:1});
  const canvas = document.createElement("canvas");
  canvas.width = 5;
  canvas.height = 1;
  const draw = canvas.getContext("2d", {willReadFrequently:true});
  draw.fillStyle = "white";
  draw.fillRect(0, 0, 5, 1);
  draw.fillStyle = "black";
  for (const x of [1, 4]) draw.fillRect(x, 0, 1, 1);
  const captured = grid.surface(draw.getImageData(0, 0, 5, 1));
  const glyph = grid.mask(Uint8Array.of(64,0,0,0,0));
  const first = grid.rectangle({x:0, y:9, width:2, height:1});
  const second = grid.points(Int32Array.of(2,9,3,9));
  const [left, right] = grid.correspond([first, second]);
  const ui = await api.createColors({
    surfaces: {paper:"#ffffff", other:"#000000"},
    palette: {black:{color:"#000000", fixed:true}},
    tokens: {
      label:{color:"black", on:"paper", as:"text"},
      sheet:{color:"black", on:"paper", as:"decorative", opacity:0},
      mark:{color:"black", on:"other", as:"decorative", opacity:0},
    },
    distinct: [["sheet", "mark"]],
  });
  const element = document.createElement("section");
  element.style.setProperty("--paper", "url(texture.png)");
  element.append(canvas);
  host.append(element);
  try {
    const initial = {surfaces:{paper:captured, other:captured}, placements:{label:glyph, sheet:left, mark:right}};
    const measured = ui.resolve(initial);
    if (!measured.ok) throw new Error("The captured scene must be admissible before attachment");
    const scope = await ui.attach(element, initial);
    const accepted = await scope.settled;
    if (accepted.frame.scope !== "observed-pixel-areas" || accepted.frame.context.paper !== captured || accepted.frame.rendering !== "unknown" ||
        Object.hasOwn(accepted.css, "--paper") || getComputedStyle(element).getPropertyValue("--paper").trim() !== "url(texture.png)") {
      throw new Error("The measured texture or its CSS was replaced");
    }
    const useFor = area => accepted.frame.placements.find(p => p.area === area)?.use;
    const sheet = useFor(left), mark = useFor(right);
    const withoutMark = await scope.update({placements:{label:glyph, sheet:left}});
    const restored = await scope.update({placements:{label:glyph, sheet:left, mark:right}});
    if (withoutMark.ok || !restored.ok || !restored.frame.placements.some(p => p.use === mark && p.area === right)) {
      throw new Error("Removing and restoring one member broke its correspondence to the retained member");
    }
    const selected = await scope.settled;
    const whole = await scope.update({placements:{}});
    const unplaced = whole.frame.diagnostics?.find(d => d.requirement === "contrast")?.pixelWitness;
    if (whole.ok || whole.frame.scope !== "observed-pixels" || ![0,3].includes(unplaced?.x) || unplaced.y !== 9) {
      throw new Error("Clearing the label mask did not check the whole captured surface");
    }
    const independent = await scope.update({placements:{label:glyph, sheet:first, mark:second}});
    const pair = independent.frame.diagnostics?.find(d => d.requirement === "visible-pair-separation")?.pixelWitnesses;
    if (independent.ok || pair?.length !== 2 || pair[0].use !== sheet || pair[1].use !== mark ||
        ![0,1].includes(pair[0].x) || ![2,3].includes(pair[1].x) || pair.some(w => w.y !== 9)) {
      throw new Error("Independent paint areas lost their two distinct device positions");
    }
    const patch = captured.patch({x:-1, y:9, width:1, height:1}, Uint8Array.of(0,0,0,255));
    const refused = await scope.update({surfaces:{paper:patch}});
    const witness = refused.frame.diagnostics?.find(d => d.requirement === "contrast")?.pixelWitness;
    if (refused.ok || witness?.x !== -1 || witness.y !== 9 || scope.current !== selected ||
        await scope.settled !== selected || getComputedStyle(element).getPropertyValue("--label").trim() !== selected.css["--label"]) {
      throw new Error("A declined texture update changed the accepted label or lost its device position");
    }
    const obsolete = scope.update({surfaces:{paper:patch}}).then(() => false, e => e.name === "AbortError");
    const replay = await scope.update({});
    if (!await obsolete || !replay.ok || replay.frame.context.paper !== captured || !replay.frame.placements.some(p => p.area === glyph)) {
      throw new Error("A superseded texture or glyph placement changed the accepted scene");
    }
    const shifted = grid.mask(Uint8Array.of(0,0,255,0,0));
    const moved = await scope.update({surfaces:{paper:patch}, placements:{label:shifted, sheet:left, mark:right}});
    if (!moved.ok || moved.frame.context.paper !== patch || !moved.frame.placements.some(p => p.area === shifted)) {
      throw new Error("The updated texture and glyph were not accepted together");
    }
    return true;
  } finally { ui.dispose(); element.remove(); }
}
