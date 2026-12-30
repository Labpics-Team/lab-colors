import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { colors } from "../authoring.js";
import { ProgramWireBuilderV3, WCAG22_SC143_TEXT_DEFAULT_V1 } from "../program-wire/abi-v3.js";

const fixture = JSON.parse(readFileSync(new URL("../../../conformance/program-authoring-v3.json", import.meta.url), "utf8"));
const hex = (builder) => Buffer.from(builder.finish()).toString("hex");
function graph(builder, contrast = true) {
  builder.surfaceInputPort(31).solidPaint(41, 21).inputSurface(51, 31).pointOccurrence(61, 41, 51);
  if (contrast) builder.wcag22VisibleUnary(true, 81, 61, WCAG22_SC143_TEXT_DEFAULT_V1);
  return builder.output(91, 41);
}
test("reference and numeric pairs retain declaration order across SDKs", () => {
  const c = colors({reference: {page: "#ffffff", rail: "#000000"}});
  const clear = c.fixed("clear", "#000000");
  const left = clear.on(c.surface("page"), {opacity: 0});
  const right = clear.on(c.surface("rail"), {opacity: 0});
  c.separate(left, right);
  c.separate(left, right, [0.25, 2]);
  c.separate(right, left);
  assert.equal(Buffer.from(c.encode({left}).bytes).toString("hex"), fixture.mixedPairSeparations);
});
const contextual = {
  identity: { maxHueDeviation: 12, chroma: [.02, .35], lightness: [.2, .9] },
  maxChange: 1.5, appearance: 61,
  tone: { from: 31, curve: [[0, .25], [.5, .55], [1, .9]] },
};

test("V3 independent wire vectors cover native and JavaScript authoring", () => {
  assert.equal(fixture.schemaVersion, 1);
  assert.equal(hex(new ProgramWireBuilderV3()
    .referenceBackdropSeparationHard(0x01020304, 0x10203040, 0.375, 3.25)
    .referenceBackdropSeparationHard(0xffffffff, 0x80706050, -0, 1)
    .referenceBackdropSeparationHard(0, 0xffffffff, 1, Number.MAX_VALUE)), fixture.referenceBackdropSeparation);
  assert.equal(hex(new ProgramWireBuilderV3().visiblePairSeparationHard(0x01020304, 0x10203040, 0xffffffff, -0, 0.75)),
    fixture.visiblePairSeparation);
  assert.equal(hex(new ProgramWireBuilderV3().visiblePairSeparationHard(0x01020304, 0x10203040, 0xffffffff)),
    fixture.referencePairSeparation);
  assert.equal(hex(new ProgramWireBuilderV3()
    .visibleLightnessOrderHard(0x01020304, 0x10203040, 0xffffffff)
    .visibleLightnessOrderHard(0x01020305, 0xffffffff, 0x80706050)
    .visibleLightnessOrderHard(0x01020306, 0x10203040, 0x80706050, "allow")), fixture.visibleLightnessOrder);
  assert.equal(hex(new ProgramWireBuilderV3()
    .visibleContrastOrderHard(0x01020304, 0x10203040, 0xffffffff)
    .visibleContrastOrderHard(0x01020305, 0xffffffff, 0x80706050)
    .visibleContrastOrderHard(0x01020306, 0x10203040, 0x80706050, "allow")), fixture.visibleContrastOrder);
  assert.equal(hex(graph(new ProgramWireBuilderV3().computedTarget(21,
    { kind: "box", lower: [0, 0, 0], upper: [15, 15, 15] }, [8, 9, 10], 2)).assignment([21])), fixture.computedBox);
  assert.equal(hex(graph(new ProgramWireBuilderV3().computedTarget(21,
    { kind: "gray", lower: 0, upper: 255 }, [128, 128, 128], 2)).assignment([21])), fixture.computedGray);
  const pigments = [[128, 255, 1], [1, 128, 255], [128, 1, 255]];
  assert.equal(hex(new ProgramWireBuilderV3().computedTarget(21, {kind:"palette", colors:pigments}, [30, 31, 32], 1.5)
    .colorTarget(22, [17, 18, 19], {domain:{palette:pigments}})), fixture.pigmentSets);
  for (const [chroma, expected] of [[contextual.identity.chroma, fixture.contextual], [{relative: [2 / 3, 1]}, fixture.relativeChroma]]) {
    const role = {...contextual, identity: {...contextual.identity, chroma}};
    assert.equal(hex(graph(new ProgramWireBuilderV3().colorTarget(21, [0, 103, 244], role), false)
      .visibleSeparationHard(81, 61, .05, .8).assignment([21])), expected);
  }
  assert.equal(hex(graph(new ProgramWireBuilderV3().source(11, [0, 0, 0]).fixedTarget(21, 11))
    .assignment([])), fixture.fixedOnly);
  assert.equal(hex(new ProgramWireBuilderV3()
    .colorTarget(21, [5, 7, 9]).colorTarget(22, [80, 80, 80], { domain: "neutral" })
    .colorTarget(23, [90, 90, 90], { ...contextual, domain: "neutral" })
    .computedTarget(24, { kind: "box", lower: [1, 2, 3], upper: [4, 5, 6] }, [7, 8, 9], 0)
    .computedTarget(25, { kind: "gray", lower: 11, upper: 12 }, [13, 14, 15], 3)
    .pointOccurrence(26, 27, 28).visibleSeparationHard(29, 26, 0, 2).assignment([])), fixture.encodingOnly);
});

test("a clean preference shares one native wire vector", () => {
  const c = colors();
  const mark = c.role("ink", [0, 199, 64]).on(c.surface("page"), {clean: {within: 0.01}});
  assert.equal(Buffer.from(c.encode({mark}).bytes).toString("hex"), fixture.cleanPreference);
});

test("contrast ranges share one native wire vector", () => {
  assert.equal(hex(new ProgramWireBuilderV3().visibleLpcHard(0x01020304, 0x10203040, 60, 75.5)
    .visibleLpcHard(0xffffffff, 0x80706050, -0, 108)), fixture.visibleLpc);
  for (const range of [[75, 60], [-1, 60], [0, 108.1], [0, NaN]]) {
    assert.throws(() => new ProgramWireBuilderV3().visibleLpcHard(1, 2, ...range));
  }
});

test("reference declarations match independent native wire vectors", () => {
  for (const hierarchy of [false, true]) {
    const wire = new ProgramWireBuilderV3().colorTarget(10, [68, 68, 68], { referenceAppearance: 5 });
    if (hierarchy) wire.colorTarget(20, [102, 102, 102], { referenceAppearance: 15 });
    wire.assignment(hierarchy ? [10, 20] : [10], { reference: [[2, [255, 255, 255]]] })
      .surfaceInputPort(2).solidPaint(3, 10).inputSurface(4, 2).pointOccurrence(5, 3, 4);
    if (hierarchy) wire.solidPaint(13, 20).pointOccurrence(15, 13, 4).preserveTonalHierarchy(30, [5, 15]);
    wire.wcag22VisibleUnary(true, 6, 5, WCAG22_SC143_TEXT_DEFAULT_V1).output(7, 3);
    if (hierarchy) wire.wcag22VisibleUnary(true, 16, 15, WCAG22_SC143_TEXT_DEFAULT_V1).output(17, 13);
    assert.equal(hex(wire), hierarchy ? fixture.referenceHierarchy : fixture.referenceSingleton);
  }
  assert.equal(hex(new ProgramWireBuilderV3().assignment([], { reference: [] })), fixture.referenceEmpty);
});

test("backdrop tone uses tag 2 and carries only the curve after the occurrence", () => {
  const curve = [[0, 1], [1, 0]];
  const wire = graph(new ProgramWireBuilderV3().colorTarget(21, [68, 68, 68],
    { appearance: 61, tone: { curve } }), false).compose([21]);
  assert.equal(hex(wire), fixture.backdropTone);
  const empty = new ProgramWireBuilderV3();
  const before = empty.finish();
  assert.throws(() => empty.colorTarget(21, [0, 103, 244], { tone: { curve } }), /requires an appearance occurrence/);
  assert.deepEqual(empty.finish(), before);
});

test("mixed tone coordinates match both independent source encodings", () => {
  const points = [[0, [255, 255, 255]], [[255, 0, 0], [34, 34, 34]], [[255, 255, 255], 0]];
  for (const [from, expected] of [[undefined, fixture.sampledBackdropTone], [31, fixture.sampledInputTone]]) {
    const wire = graph(new ProgramWireBuilderV3().colorTarget(21, [68, 68, 68],
      { appearance: 61, tone: { from, curve: points } }), false).compose([21]);
    assert.equal(hex(wire), expected);
  }
});

test("reference tone requires a reference appearance and uses the native wire on both character policies", () => {
  for (const [prefer, expected] of [[undefined, fixture.referenceVisibleTone], ["hue-and-chroma", fixture.referenceVisibleToneHueChroma]]) {
    const wire = graph(new ProgramWireBuilderV3().colorTarget(21, [68, 68, 68],
      { referenceAppearance: 61, tone: "reference", prefer }), false).composeReference([21], [[31, [255, 255, 255]]]);
    assert.equal(hex(wire), expected);
  }
  const empty = new ProgramWireBuilderV3();
  const before = empty.finish();
  for (const appearance of [undefined, 61]) {
    assert.throws(() => empty.colorTarget(21, [68, 68, 68], { appearance, tone: "reference" }), /requires a reference appearance/);
  }
  assert.deepEqual(empty.finish(), before);
});

test("derived character preserves the native encoding with and without a tone swatch", () => {
  const pigment = [255, 59, 48], prefer = "hue-and-chroma";
  assert.equal(hex(graph(new ProgramWireBuilderV3().colorTarget(21, pigment,
    {appearance: 61, prefer, character: {strength: 0.12, at: [16, 16, 18]}}), false).compose([21])), fixture.derivedCharacter);
  assert.equal(hex(graph(new ProgramWireBuilderV3().colorTarget(21, [36, 101, 169],
    {appearance: 61, prefer, character: {from: pigment, sample: [247, 204, 200]}}), false).compose([21])), fixture.sampledCharacter);
  assert.equal(hex(graph(new ProgramWireBuilderV3().colorTarget(21, pigment,
    {referenceAppearance: 61, prefer, character: {strength: 0.7}, tone: "reference"}), false)
    .composeReference([21], [[31, [255, 255, 255]]])), fixture.derivedCharacterReferenceTone);
});

test("composition uses distinct tags with the unchanged assignment field grammar", () => {
  const targets = [0x01020304, 0xffffffff, 0];
  const reference = [[0x10203040, [1, 128, 255]], [0xffffffff, [254, 129, 0]]];
  const materials = [0xffffffff, 3];
  const builder = new ProgramWireBuilderV3();
  assert.throws(() => builder.composeReference(targets, reference, [3, 3]), /duplicate material port/);
  const selectedOpacities = [[9, {throughByte: 42}], [4, {alternatives: [0.90123, 0.5]}]];
  assert.equal(hex(new ProgramWireBuilderV3().compose(targets, {reference, opacities: materials, selectedOpacities})),
    fixture.composeOpacityChoices);
  const pigments = [[0xffffffff, [200, 70, 0]], [0x01020304, [10, 170, 140]], [0, [53, 78, 210]]];
  assert.equal(hex(new ProgramWireBuilderV3().composeReference(targets, reference, materials, selectedOpacities, pigments)),
    fixture.composeStableRelations);
  const withMaterials = builder.composeReference(targets, reference, materials).finish();
  assert.equal(withMaterials[26], 23);
  withMaterials[26] = 22;
  assert.equal(Buffer.from(withMaterials).toString("hex"), fixture.composeMaterialsReference);
  assert.equal(hex(new ProgramWireBuilderV3().compose(targets, { reference, opacities: materials })), fixture.composeMaterialsReference);
  assert.equal(hex(new ProgramWireBuilderV3().compose(targets, { opacities: materials })), fixture.composeMaterials);
  assert.equal(hex(new ProgramWireBuilderV3().compose(targets, { opacities: [] })), fixture.compose);
  const peers = new ProgramWireBuilderV3().composeReference(targets, reference).finish();
  assert.equal(peers[26], 7);
  peers[26] = 6;
  assert.equal(Buffer.from(peers).toString("hex"), fixture.composeReference);
  assert.throws(() => new ProgramWireBuilderV3().composeReference(targets), /requires a reference/);
  for (const [members, options, name, tag] of [
    [targets, {}, "compose", 5],
    [targets, { reference }, "composeReference", 6],
    [[], {}, "composeEmpty", 5],
    [[], { reference: [] }, "composeReferenceEmpty", 6],
  ]) {
    const composition = new ProgramWireBuilderV3().compose(members, options).finish();
    assert.equal(Buffer.from(composition).toString("hex"), fixture[name]);
    // With no preceding sections, byte 26 is the selection tag. Everything
    // else, including declaration order and an explicitly empty reference, agrees.
    assert.equal(composition[26], tag);
    composition[26] -= 2;
    assert.deepEqual(composition, new ProgramWireBuilderV3().assignment(members, options).finish());
  }
});
