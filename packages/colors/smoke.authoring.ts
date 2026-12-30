import { colors, pixelGrid, type ColorProgram, type ColorView, type ColorUse, type ColorRole, type ColorAdaptiveRole, type ColorFixedRole, type ColorFixedUsePolicy, type ColorAttachOptions, type ColorCleanlinessAssessment } from "@labpics/colors";

async function contextualProgram(element: HTMLElement): Promise<void> {
  const c = colors(), canvas = c.surface("canvas");
  const accent: ColorAdaptiveRole = c.role("accent", "#0067F4", {identity: {chroma: {relative: [2/3, 1]}}});
  const neutral = c.role("label", "#242424", { domain: "neutral", identity: { lightness: [0, 1] } });
  const fill = accent.on(canvas, { separation: [0.04, 0.4] });
  const label = neutral.on(fill, { contrast: "wcag22-text" });
  const [body, quote] = neutral.on([canvas, fill], {contrast: "wcag22-text"});
  c.separate(body, quote, [0, 2]);
  const pane = accent.on(canvas, { match: "visible", opacity: 0.8, tone: { from: canvas,
    curve: [[0, 0.2], [[255, 0, 0], "#222222"], ["#ffffff", 0.95]] } });
  const fixed: ColorFixedRole = c.fixed("paper", "#f4eadb");
  const selected = c.opacity({ fromByte: 38, throughByte: 255 });
  accent.on(canvas, { opacity: selected });
  accent.on(canvas, { opacity: c.opacity({ preferred: 0.2, alternatives: [0.3, 0.7] }) });
  // @ts-expect-error byte and fraction domains are mutually exclusive.
  c.opacity({ fromByte: 38, throughByte: 255, preferred: 0.2 });
  const fixedPolicy: ColorFixedUsePolicy = { opacity: 0.8, contrast: "wcag22-ui", separation: [0.02, 2] };
  const fixedUse = fixed.on(canvas, fixedPolicy);
  const secondFixed: ColorUse<ColorFixedRole> = c.reapply(fixedUse, fill, { opacity: 0.2 });
  c.reapply(label, secondFixed, { contrast: "wcag22-text" });
  // @ts-expect-error the original application chooses the shared paint's preferred tone.
  c.reapply(label, canvas, { tone: { curve: [[0, 0.2], [1, 0.8]] } });
  c.separate(fixedUse, pane, [0.08, 0.65]);
  // @ts-expect-error without a reference composition the distance needs explicit bounds.
  c.separate(fixedUse, pane);
  // @ts-expect-error relations compare applied colors.
  c.separate(accent, fixedUse, [0, 1]);
  fixedUse.role.on(canvas, { opacity: 0 });
  // @ts-expect-error a fixed source cannot use a tone adaptation curve.
  fixed.on(canvas, { tone: { from: canvas, curve: [[0, 0.2], [1, 0.95]] } });
  // @ts-expect-error a fixed use retains its fixed role's policy contract.
  fixedUse.role.on(canvas, { tone: { curve: [[0, 0.2], [1, 0.95]] } });
  const generalRole: ColorRole = fixed;
  const generalUse: ColorUse = generalRole.on(canvas, fixedPolicy);
  // @ts-expect-error annotating a fixed role as a general role does not enable adaptation.
  generalRole.on(canvas, { tone: { from: canvas, curve: [[0, 0.2], [1, 0.95]] } });
  // @ts-expect-error a general use may belong to a fixed role and cannot promise tone adaptation.
  generalUse.role.on(canvas, { tone: { from: canvas, curve: [[0, 0.2], [1, 0.95]] } });
  const placeRole = (role: ColorRole) => role.on(canvas, { contrast: "wcag22-ui", opacity: 0.8 });
  placeRole(accent); placeRole(fixed);
  pane.role.on(fill, { tone: { curve: [[0, 0.2], [1, 0.95]] } });
  const program: ColorProgram<"fill" | "label" | "pane"> = await c.compile({ fill, label, pane });
  const composition = program.matchComposition({ canvas: "#ffffff" }, { canvas: "#e6ddd0" });
  if (composition.state === "ready" && composition.relation === "restored") {
    const basis: "identical-composition-inputs" = composition.basis;
    const unobserved: "unavailable" = composition.fieldRelation;
    const layers = composition.composition.fill.coats;
    void basis; void unobserved; void layers;
    // @ts-expect-error the draw instructions use only the program's declared output names.
    composition.composition.canvas;
  }
  const encoded = c.encode({ fill, label, pane });
  c.encode({fill}, {anchors: {[fill.role.id]: "#106060"}});
  const placement: number = encoded.outputs[0].occurrence;
  void placement;
  const wash = fixed.on(canvas, {opacity: c.opacity("fade", 0)});
  const edge = fixed.on(wash, {separation: [0, 2]});
  const materialField = {kind: "unorm8", coordinate: "load", opacities: {fade: "direct"}} as const;
  c.encode({ edge }, {encoding: "compact", materialField});
  // @ts-expect-error a compact document includes its observed material coordinate.
  c.encode({ fill }, {encoding: "compact"});
  // @ts-expect-error encoding is a transport option.
  c.compile({ fill }, {encoding: "compact", materialField});
  const outputName: "fill" | "label" | "pane" = encoded.outputs[0].name;
  void outputName;
  program.resolve({ canvas: "#e6ddd0" }, { priority: "first-frame" });
  program.resolve({ canvas: { kind: "affine-srgb8", from: "#000000", to: "#ffffff" } }, { priority: "first-frame" });
  program.resolve({canvas: pixelGrid({x: 0, width: 1, height: 1}).surface(new Uint8Array(4))}, {priority: "first-frame"});
  const frame = program.resolve({ canvas: "#e6ddd0" });
  if (frame.state === "ready") {
    const solid: number = frame.context.canvas[0];
    void solid;
  }
  const observed = program.resolve({canvas: pixelGrid({x: -2, width: 1, height: 1}).surface(new Uint8Array(4))});
  if (observed.state === "ready" && observed.scope === "observed-pixels") {
    const x: number = observed.region.x;
    const rendering: "unknown" = observed.rendering;
    void x; void rendering;
  } else if (observed.state === "conflict" && observed.scope === "observed-pixels") {
    for (const item of observed.diagnostics) {
      if (item.kind === "relation" && item.pixelWitness) {
        const y: number = item.pixelWitness.y;
        void y;
      }
    }
  }
  if (frame.state === "ready" || frame.state === "modeled") {
    const rgb: readonly [number, number, number] = frame.values.fill.rgb;
    const completed: "exact" | "unfinished" = frame.optimality;
    const quality: ColorCleanlinessAssessment = frame.cleanliness;
    for (const selection of frame.reference) {
      const use: ColorUse = selection.use;
      const complete: boolean | undefined = selection.capacity?.complete;
      const contrast: number | undefined = selection.cases[0]?.actualContrast;
      void use; void complete; void contrast;
      // @ts-expect-error public evidence uses authored handles, not physical wire IDs.
      selection.targetId;
    }
    void quality;
    void rgb; void completed;
    // @ts-expect-error only declared aliases exist on a ready headless result.
    frame.values.missing;
  } else {
    for (const item of frame.diagnostics) {
      if (item.kind === "relation" && item.requirement === "visible-pair-separation") {
        const left: ColorUse = item.left.use;
        const right: readonly string[] = item.right.outputs;
        const range: readonly [number, number] = item.range;
        void left; void right; void range;
      }
    }
    // @ts-expect-error unavailable results have no current values.
    frame.values;
  }
  const attachmentOptions: ColorAttachOptions = { nonce: "application-supplied-nonce" };
  const modeled = program.resolve({ canvas: { kind: "affine-srgb8", from: "#ffffff", to: [221, 221, 221] } });
  if (modeled.state === "modeled") {
    const complete: "complete" = modeled.coverage.model;
    const rendering: "unknown" = modeled.coverage.rendering;
    const background: string = modeled.contextCss.canvas;
    const descriptor = modeled.context.canvas;
    const witness: readonly [number, number] | undefined = modeled.field?.witnesses[0]?.coordinate;
    const region = modeled.sharedRegions?.axis?.[0];
    if (modeled.sharedRegions) {
      // @ts-expect-error a shared axis may be absent even when other axes have regions.
      modeled.sharedRegions["missing"].length;
    }
    if (region) {
      const event = region.kind === "at" ? region.at : region.lower;
      const address: readonly [string, number, readonly [number, number]] = [event.input, event.segmentIndex, event.coordinate];
      void address;
    }
    void complete; void rendering; void background; void descriptor; void witness;
    // @ts-expect-error a modeled frame is not an attach-ready frame.
    const ready: Extract<typeof frame, { state: "ready" }> = modeled;
    void ready;
  }
  // @ts-expect-error interpolation spaces beyond opaque encoded-sRGB are not implemented.
  program.resolve({ canvas: { kind: "affine-oklab", from: "#ffffff", to: "#000000" } });
  const view: ColorView<"fill" | "label" | "pane"> = program.attach(element, { canvas: "#283548" }, attachmentOptions);
  const preview = program.preview(element, undefined, attachmentOptions);
  const previewUpdate = preview.set({ canvas: { kind: "linear-srgb8", stops: [
    { at: 0, color: "#ffffff" }, { at: 0.35, color: [222, 223, 224] }, { at: 1, color: "#dddddd" },
  ] } });
  if (previewUpdate.state === "committed" && previewUpdate.frame.state === "modeled") {
    const coverage: "unknown" = previewUpdate.frame.coverage.rendering;
    void coverage;
  }
  const readyOnly: "ready" | undefined = view.current?.state;
  void readyOnly;
  if (view.current && view.current.scope === undefined) {
    const red: number = view.current.context.canvas[0];
    void red;
  }
  // @ts-expect-error a CSP nonce is an explicit string, not a coerced value.
  program.attach(element, { canvas: "#283548" }, { nonce: 123 });
  view.set({ canvas: "#61766a" });
  view.set({ canvas: "#707070" }, { priority: "first-frame" });
  view.replace(program, { canvas: "#707070" }, { priority: "first-frame" });
  view.refine();
  view.set({ canvas: { kind: "affine-srgb8", from: "#000000", to: "#ffffff" } }, { priority: "first-frame" });
  const next = await c.compile({ primary: fill });
  const previewReplacement = preview.replace(next, { canvas: "#ffffff" });
  if (previewReplacement.state === "committed" && previewReplacement.view.current?.state === "modeled") {
    previewReplacement.view.current.values.primary;
    // @ts-expect-error a replaced preview uses the new program's aliases.
    previewReplacement.view.current.values.fill;
  }
  const fieldReplacement = view.replace(next, { canvas: { kind: "affine-srgb8", from: "#ffffff", to: "#dddddd" } });
  if (fieldReplacement.state === "rejected" && fieldReplacement.proposed.state === "modeled") {
    fieldReplacement.proposed.values.primary;
    // @ts-expect-error rejected replacement values use the proposed program's names.
    fieldReplacement.proposed.values.fill;
  }
  const replacement = view.replace(next, { canvas: "#e6ddd0" });
  if (replacement.state === "committed") {
    const current: ColorView<"primary"> = replacement.view;
    current.dispose();
  }
  view.dispose();
  next.dispose();
  program.dispose();

  // @ts-expect-error a role is not a physical local use.
  c.compile({ accent });
  // @ts-expect-error a role is not a background occurrence.
  accent.on(neutral);
  // @ts-expect-error an explicit from must name an external input.
  accent.on(canvas, { tone: { from: fill, curve: [[0, 0.2], [1, 0.95]] } });
  // @ts-expect-error custom scalars are not a universal quality score.
  accent.on(canvas, { cleanliness: 0.8 });
  colors({ cleanliness: "nominal-srgb8-v2" });
  // @ts-expect-error an unimplemented universal profile cannot silently compile.
  colors({ cleanliness: "universal-cleanliness" });
  // @ts-expect-error role handles cannot be fabricated.
  const fakeRole: ColorRole = { id: "fake", anchor: [0, 0, 0], on: () => fill };
  // @ts-expect-error use handles cannot be fabricated.
  const fakeUse: ColorUse = { role: accent, against: canvas };
  void fakeRole; void fakeUse;
}
void contextualProgram;

async function authoredHierarchy(): Promise<void> {
  const c = colors({ reference: { canvas: "#ffffff" } });
  const canvas = c.surface("canvas");
  const heading = c.role("heading", "#444444").on(canvas, { contrast: "wcag22-text" });
  const opacity = c.opacity("secondary", 0.9);
  const description = c.role("description", "#666666").on(canvas, { contrast: "wcag22-text", opacity, tone: "reference" });
  c.preserveTonalHierarchy([heading, description]);
  c.orderByContrast([heading, description], {ties: "allow"});
  // @ts-expect-error ties have an explicit ordinal policy.
  c.orderByContrast([heading, description], {ties: true});
  c.separate(heading, description);
  c.separate(heading, description, [0.1, 0.5]);
  // @ts-expect-error relations connect physical applications, not source roles.
  c.preserveTonalHierarchy([heading.role, description.role]);
  const program = await c.compile({ heading, description });
  const frame = program.resolve({ canvas: "#000000", secondary: 1 });
  if (frame.state === "ready") {
    const red: number = frame.context.canvas[0];
    const alpha: number | undefined = frame.opacities?.secondary;
    void red; void alpha;
    program.resolve(frame.context);
  }
  program.dispose();
}
void authoredHierarchy;

async function empiricallyRatedField() {
  const c = colors(), page = c.surface("page");
  const paint = c.fixed("wash", "#ffffff").on(page, {opacity: c.opacity({fromByte: 0, throughByte: 255})});
  const program = await c.compile({paint});
  const result = program.preferCleaner({page: "#b97a57"}, {
    presentation: "isolated-swatch",
    draw(input) {
      const opacity: number = input.paint(paint).opacity;
      const source = input.values.paint.rgb;
      void opacity; void source;
      return new ImageData(1, 1);
    },
  });
  if (result.state === "ready") {
    const image: ImageData = result.image;
    void image;
  }
  program.dispose();
}
void empiricallyRatedField;

import { createColors, colorFamily, type PaletteColor } from "@labpics/colors";

async function simpleColors(element: HTMLElement) {
  const ui = await createColors({
    surfaces: { canvas: "#ffffff", card: "#eeeeee" },
    palette: { brand: {color:"#007aff",input:true}, ink: { color: "#111111", fixed: true } },
    materials: { tint: 0.2, coating: {preferred: 0.6, alternatives: [0.8]} },
    tokens: {
      text: { color: "ink", on: ["button", "badge"], as: "text" },
      line: { color: "brand", on: ["canvas", "card"], as: "decorative", separation: { jnd: [1, 3] }, clean: "require" },
      button: { color: "brand", on: "canvas", as:"surface", match: "pigment" },
      badge: { paint: "button", on: "card", opacity: "tint" },
      glaze: { paint: "button", on: "canvas", opacity: "coating" },
      alias: "button",
    },
    distinct: [["button", "badge"]],
  });
  const result = ui.resolve({ surfaces: { canvas: "#eeeeee" } });
  const glyphs = pixelGrid({width:2,height:1}).mask(Uint8Array.of(255,0));
  ui.resolve({placements:{text:glyphs}});
  // @ts-expect-error the registered area refers to a declared token
  ui.resolve({placements:{unknown:glyphs}});
  type Update = NonNullable<Parameters<typeof ui.resolve>[0]>;
  const allowedMaterial: keyof NonNullable<Update["materials"]> = "tint";
  const onlyObserved: Exclude<keyof NonNullable<Update["materials"]>, "tint"> extends never ? true : false = true;
  void allowedMaterial; void onlyObserved;
  const field = ui.preferCleaner({surfaces:{canvas:"#dddddd"}}, {reference:"authored", draw(input) {
    const paint: string = input.values.badge.css;
    void paint;
    return new ImageData(2,1);
  }});
  if (field.decision === "toward-reference") {
    const image: ImageData = field.image;
    void image;
  }
  if (result.ok) {
    const css: string = result.css["--button"];
    const rgb: readonly [number, number, number] = result.values.text.rgb;
    void css; void rgb;
    // @ts-expect-error unknown output
    result.values.missing;
  }
  // @ts-expect-error misspelled surface
  ui.resolve({surfaces: {canavs: "#eeeeee"}});
  // @ts-expect-error misspelled paint
  ui.resolve({palette: {brnad: "#eeeeee"}});
  const scope = await ui.attach(element, undefined, {signal: new AbortController().signal});
  const observedScope = await ui.attach(element, undefined, {preferCleaner:{reference:"authored", async draw(frame, signal) {
    const value: string = frame.values.text.css;
    if (signal.aborted) throw signal.reason;
    void value;
    return new ImageData(2, 2);
  }}});
  (await observedScope.settled).observation?.decision;
  await observedScope.update({}, {sameViewingContext: false});
  observedScope.dispose();
  await scope.update({placements:{text:glyphs}});
  // @ts-expect-error placement must name a declared token
  await scope.update({placements:{unknown:glyphs}});
  const preview = await ui.preview(element, {surfaces:{canvas:{kind:"affine-srgb8",from:"#eeeeee",to:"#ffffff"}}});
  if (preview.current.frame.state === "modeled") {
    const rendering: "unknown" = preview.current.frame.coverage.rendering;
    void rendering;
  }
  preview.dispose();
  const pending = scope.update({materials: {tint: 0.4}});
  const updated: typeof result = await pending;
  const settled: typeof scope.current = await scope.settled;
  void updated; void settled;
  scope.dispose();
  ui.dispose();
  // @ts-expect-error typo in a referenced palette key
  await createColors({surfaces:{canvas:"#ffffff"},palette:{ink:"#000000"},tokens:{label:{color:"nik",on:"canvas", as:"surface"}}});
  // @ts-expect-error typo in a referenced token or surface key
  await createColors({surfaces:{canvas:"#ffffff"},palette:{ink:"#000000"},tokens:{label:{color:"ink",on:"canavs", as:"surface"}}});
  // @ts-expect-error typo in a shared paint key
  await createColors({surfaces:{canvas:"#ffffff"},palette:{ink:"#000000"},tokens:{label:{color:"ink",on:"canvas", as:"surface"},copy:{paint:"lable",on:"canvas"}}});
}
void simpleColors;

async function selectedMaterialOutput(element: HTMLElement) {
  const definition = {surfaces:{page:"#000000"},palette:{white:{color:"#ffffff",fixed:true}},
    materials:{shape:1, strength:{preferred:1,alternatives:[.5,0]}},tokens:{
      coat:{color:"white",on:"page",as:"surface",opacity:["shape","strength"]},
      label:{color:"white",on:"coat",as:"text"}}} as const;
  const ui = await createColors({...definition,outputs:["label","strength"]});
  const scope = await ui.attach(element);
  const strength: number = scope.current.materials.strength;
  const outputName: "strength" = ui.encode().materialOutputs[0].name;
  const paintName: "label" = ui.encode().outputs[0].name;
  const coatOccurrence: number | undefined = ui.encode().placements.coat;
  // @ts-expect-error a selected material is not a paint application
  ui.encode().placements.strength;
  const css: string = scope.current.css["--strength"];
  ui.preferCleaner({}, {draw(input) {
    const prospective: number = input.materials.strength;
    void prospective;
    return new ImageData(1,1);
  }});
  // @ts-expect-error strengths are numbers, separate from paint values
  scope.current.values.strength;
  // @ts-expect-error observed coverage is an input, not a selected scalar output
  await createColors({...definition,outputs:["shape"]});
  void strength; void outputName; void paintName; void coatOccurrence; void css;
  scope.dispose();
  ui.dispose();
}
void selectedMaterialOutput;

async function annotatedPalette(input: Record<"accent", PaletteColor>) {
  const brand: PaletteColor = {color:"#007aff", input:true};
  const ui = await createColors({
    surfaces: {canvas:"#ffffff"},
    palette: {...input, brand, ink:{color:"#000000"}, muted:{color:"#555555", input:false}},
    tokens: {button:{color:"brand",on:"canvas",as:"surface"}, dot:{color:"accent",on:"canvas",as:"graphic"}},
  });
  ui.resolve({palette:{brand:"#8855dd", accent:"#8855dd"}});
  // @ts-expect-error the literal has no input flag
  ui.resolve({palette:{ink:"#333333"}});
  // @ts-expect-error input was explicitly disabled
  ui.resolve({palette:{muted:"#333333"}});
  ui.dispose();
}
void annotatedPalette;

async function familyColors() {
  const ui = await createColors({
    surfaces: { canvas: "#ffffff" },
    families: [colorFamily({ brand: {color:"#007aff", input:true}, warning:"#ffa100" }, {
      "fill-*": {on:"canvas", as:"surface"},
      "label-*": {on:"fill-*",as:"text",character:{strength:.12,at:"#101012"}},
      "icon-*": {on:"fill-*",as:"graphic",character:{strength:.32,at:"#303030"}},
      "wash-*": {on:"canvas",as:"surface",character:{sample:"#e1f0ff",from:"#007aff"}},
    }, {distinct:["fill-*"],hierarchy:[["label-*","icon-*"]],contrastOrder:[{members:["label-*","icon-*"],ties:"allow"}]})],
    contrastOrder: [["label-brand","icon-brand"]],
  });
  const result = ui.resolve({palette:{brand:"#8855dd"}});
  if (result.ok) {
    const css: string = result.css["--label-warning"];
    void css;
    // @ts-expect-error unknown family member
    result.values["label-other"];
  }
  // @ts-expect-error authored semantic color is not a runtime input
  ui.resolve({palette:{warning:"#ff3b30"}});
  ui.dispose();
}
void familyColors;

async function actualSurfaceInputs(element: HTMLElement) {
  const ui = await createColors({surfaces:["canvas","card"], palette:{ink:"#223344"},
    tokens:{label:{on:"card",color:"ink",as:"text"},link:{on:"canvas",color:"ink",as:"text"}}});
  const input = {surfaces:{canvas:"#ffffff",card:"#171717"}};
  ui.resolve(input);
  // Subsets are valid for programs that expose only a subset of the declared applications.
  ui.resolve({surfaces:{card:"#ffffff"}});
  // @ts-expect-error An empty input contains no actual surface.
  ui.resolve({surfaces:{}});
  // @ts-expect-error An unreferenced scene has no default backdrop.
  await ui.attach(element);
  // @ts-expect-error A preview needs its actual surfaces too.
  await ui.preview(element, {});
  const view = await ui.attach(element, input);
  await view.update({surfaces:{card:"#ffffff"}});
}
