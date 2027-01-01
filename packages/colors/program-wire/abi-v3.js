import { ProgramWireBuilderV1 } from "./abi-v1.js";
import { ByteSink, byteValue, candidateList, f64Value, inputProperty, invalid,
  rgb24, u32Value, inputArrayLength, isInputArray, indexedValues, MAX_SECTION_ENTRIES_V1 } from "./encoding.js";

export { ProgramWireError, PROGRAM_WIRE_INVALID_DECLARATION, PROGRAM_WIRE_TOO_MANY_ENTRIES,
  SURROUND_AVERAGE_V1, SURROUND_DIM_V1, SURROUND_DARK_V1,
  WCAG22_SC143_TEXT_DEFAULT_V1, WCAG22_SC143_TEXT_LARGE_SCALE_V1,
  WCAG22_SC1411_UI_COMPONENT_OR_STATE_V1, WCAG22_SC1411_GRAPHICAL_OBJECT_V1,
  WCAG22_SC146_TEXT_DEFAULT_V1, WCAG22_SC146_TEXT_LARGE_SCALE_V1 } from "./abi-v1.js";

function checkedPalette(colors, minimum = 1) {
  const length = inputArrayLength(colors, "color palette");
  if (length < minimum || length > MAX_SECTION_ENTRIES_V1) invalid("color palette requires a bounded nonempty set");
  const members = indexedValues(colors, length, "color palette").map((color) => rgb24(color, "palette member"));
  if (new Set(members).size !== members.length) invalid("palette members must be distinct");
  // rgb24 is packed little-endian; the portable set is ordered by [r,g,b].
  return members.sort((a, b) => (a & 255) - (b & 255)
    || ((a >>> 8) & 255) - ((b >>> 8) & 255) || (a >>> 16) - (b >>> 16));
}

function writePalette(payload, members) {
  payload.u32(members.length);
  for (const member of members) payload.rgb24(member);
}

/** V3 передаёт области, опоры и предпочтения; назначение цветов принадлежит Core. */
export class ProgramWireBuilderV3 extends ProgramWireBuilderV1 {
  colorTarget(id, anchor, options = {}) {
    const checkedId = u32Value(id, "target id");
    const checkedAnchor = rgb24(anchor, "color anchor");
    const domain = inputProperty(options, "domain", "color options");
    const listed = domain !== undefined && domain !== "srgb" && domain !== "neutral";
    // Core derives a path from the anchor, so a new brand color gets its own.
    const samples = listed ? inputProperty(domain, "path", "color domain") : undefined;
    const palette = !listed ? undefined : samples !== undefined ? checkedPalette(samples, 0)
      : checkedPalette(inputProperty(domain, "palette", "color domain"));
    const rawIdentity = inputProperty(options, "identity", "color options");
    const identity = rawIdentity === undefined ? {} : rawIdentity;
    const hue = inputProperty(identity, "maxHueDeviation", "color identity");
    const chroma = inputProperty(identity, "chroma", "color identity");
    const relativeChroma = chroma !== undefined && !isInputArray(chroma);
    const chromaBounds = relativeChroma ? inputProperty(chroma, "relative", "identity chroma") : chroma;
    if (relativeChroma && chromaBounds === undefined) invalid("identity chroma requires relative bounds");
    const lightness = inputProperty(identity, "lightness", "color identity");
    const rawDelta = inputProperty(options, "maxChange", "color options");
    const delta = bounded(rawDelta === undefined ? 2 : rawDelta, 2, "color maxChange");
    const appearance = inputProperty(options, "appearance", "color options");
    const referenceAppearance = inputProperty(options, "referenceAppearance", "color options");
    if (appearance !== undefined && referenceAppearance !== undefined) {
      invalid("appearance and referenceAppearance are mutually exclusive");
    }
    const visible = referenceAppearance !== undefined ? referenceAppearance : appearance;
    const prefer = inputProperty(options, "prefer", "color options");
    if (prefer === "pigment") {
      if (appearance === undefined) invalid("pigment requires an actual appearance occurrence");
    } else if (prefer !== undefined && (prefer !== "hue-and-chroma" || visible === undefined)) {
      invalid("hue-and-chroma preference requires a visible occurrence");
    }
    const tone = inputProperty(options, "tone", "color options");
    const character = inputProperty(options, "character", "color options");
    const sample = character === undefined ? undefined : inputProperty(character, "sample", "character");
    const payload = new ByteSink();
    payload.u32(checkedId);
    payload.u8(character === undefined ? 4 : sample === undefined ? 5 : 6);
    payload.rgb24(checkedAnchor);
    if (character !== undefined) {
      if (visible === undefined) invalid("derived character requires an appearance occurrence");
      const strength = inputProperty(character, "strength", "character");
      const at = inputProperty(character, "at", "character");
      const from = inputProperty(character, "from", "character");
      if (sample === undefined) {
        if (from !== undefined) invalid("an original pigment requires a character sample");
        payload.f64Bits(bounded(strength, 1, "character strength"));
        payload.u8(at === undefined ? 0 : 1);
        if (at !== undefined) payload.rgb24(rgb24(at, "character tone"));
      } else {
        if (strength !== undefined || at !== undefined) invalid("a character sample supplies its own chroma and tone");
        payload.rgb24(from === undefined ? checkedAnchor : rgb24(from, "original pigment"));
        payload.rgb24(rgb24(sample, "character sample"));
      }
    }
    payload.u8(samples !== undefined ? 3 : palette !== undefined ? 2 : domain === "neutral" ? 1 : 0);
    if (palette !== undefined) writePalette(payload, palette);
    const chromaMask = relativeChroma ? 8 : chroma === undefined ? 0 : 2;
    const clean = inputProperty(options, "cleanRadius", "color options");
    if (clean !== undefined && (clean === 0 || visible === undefined)) invalid("clean preference requires a positive radius and an appearance occurrence");
    const preferred = inputProperty(options, "preferred", "color options");
    const preferredTarget = inputProperty(options, "preferredTarget", "color options");
    if (preferred !== undefined && preferredTarget !== undefined) {
      invalid("a preferred paint cannot be both a color and a target");
    }
    if ((preferred !== undefined || preferredTarget !== undefined) && !listed) {
      invalid("a preferred paint needs a path or a palette to return to");
    }
    payload.u8((hue === undefined ? 0 : 1) | chromaMask | (lightness === undefined ? 0 : 4) | (clean === undefined ? 0 : 16)
      | (preferred === undefined ? 0 : 32) | (rawDelta === 2 ? 64 : 0) | (preferredTarget === undefined ? 0 : 128));
    if (hue !== undefined) payload.f64Bits(bounded(hue, 180, "identity maxHueDeviation"));
    for (const [name, range] of [["chroma", chromaBounds], ["lightness", lightness]]) {
      if (range === undefined) continue;
      const values = checkedPair(range, "identity " + name);
      for (const value of values) payload.f64Bits(value);
    }
    if (clean !== undefined) payload.f64Bits(bounded(clean, 2, "clean radius"));
    if (preferred !== undefined) payload.rgb24(rgb24(preferred, "preferred paint"));
    else if (preferredTarget !== undefined) payload.u32(u32Value(preferredTarget, "preferred target"));
    payload.f64Bits(delta);
    const appearanceTag = referenceAppearance !== undefined ? 2 : appearance === undefined ? 0 : 1;
    payload.u8(prefer === "pigment" ? 5 : appearanceTag + (prefer === undefined ? 0 : 2));
    if (visible !== undefined) payload.u32(u32Value(visible, "color appearance"));
    if (tone === undefined) {
      payload.u8(0);
    } else if (tone === "reference") {
      if (referenceAppearance === undefined) invalid("reference tone requires a reference appearance occurrence");
      payload.u8(5);
    } else {
      const from = inputProperty(tone, "from", "tone");
      if (from === undefined && visible === undefined) invalid("backdrop tone requires an appearance occurrence");
      const port = from === undefined ? undefined : u32Value(from, "tone input");
      const curve = candidateList(inputProperty(tone, "curve", "tone"), "tone curve")
        .map((point) => {
          if (inputArrayLength(point, "tone point") !== 2) invalid("tone point must contain two coordinates");
          return indexedValues(point, 2, "tone point").map((value) => typeof value === "number"
            ? bounded(value, 1, "tone point") : { rgb: rgb24(value, "tone swatch") });
        });
      if (curve.length < 2) invalid("tone curve requires at least two points");
      if (curve.every(([x]) => typeof x === "number") && (curve[0][0] !== 0 || curve.at(-1)[0] !== 1
        || curve.some((point, index) => index > 0 && point[0] <= curve[index - 1][0]))) {
        invalid("tone curve must span 0..1 with increasing input coordinates");
      }
      const sampled = curve.some(([x, y]) => typeof x !== "number" || typeof y !== "number");
      payload.u8((port === undefined ? 2 : 1) + (sampled ? 2 : 0));
      if (port !== undefined) payload.u32(port);
      payload.u32(curve.length);
      for (const point of curve) {
        if (sampled) payload.u8((typeof point[0] === "number" ? 0 : 1) | (typeof point[1] === "number" ? 0 : 2));
        for (const value of point) {
          if (typeof value === "number") payload.f64Bits(value);
          else payload.rgb24(value.rgb);
        }
      }
    }
    const output = this.entry("targets");
    for (const byte of payload.bytes) output.u8(byte);
    return this;
  }

  pointOccurrence(id, paint, surface) {
    const payload = new ByteSink();
    payload.u32(u32Value(id, "occurrence id"));
    payload.u32(u32Value(paint, "occurrence paint"));
    payload.u32(u32Value(surface, "occurrence surface"));
    payload.f64Bits(0);
    payload.f64Bits(0);
    payload.u8(0);
    const output = this.entry("occurrences");
    for (const byte of payload.bytes) output.u8(byte);
    return this;
  }

  /** Inclusive client-owned Oklab distance from the final visible colour to its actual backdrop. */
  visibleSeparationHard(id, occurrence, minimum, maximum) {
    const [lower, upper] = separationBounds(minimum, maximum);
    return this.#visibleSeparation(id, occurrence, 11, lower, upper);
  }

  /** Inclusive range of |LPC| between the visible paint and its actual backdrop. */
  visibleLpcHard(id, occurrence, minimum, maximum) {
    const lower = bounded(minimum, 108, "LPC minimum");
    const upper = bounded(maximum, 108, "LPC maximum");
    if (lower > upper) invalid("LPC minimum must not exceed maximum");
    return this.#visibleSeparation(id, occurrence, 19, lower, upper);
  }

  /** Factors widening the distance range in the authored composition. */
  referenceBackdropSeparationHard(id, occurrence, minimumFactor, maximumFactor) {
    const minimum = bounded(minimumFactor, 1, "reference separation minimum factor");
    const maximum = f64Value(maximumFactor, "reference separation maximum factor");
    if (maximum < 1) invalid("reference separation maximum factor must be at least 1");
    return this.#visibleSeparation(id, occurrence, 17, minimum, maximum);
  }

  #visibleSeparation(id, occurrence, tag, lower, upper) {
    const checkedId = u32Value(id, "constraint id");
    const checkedOccurrence = u32Value(occurrence, "constraint occurrence");
    const sink = this.constraintEntry(true);
    sink.u32(checkedId);
    sink.u8(tag);
    sink.u32(checkedOccurrence);
    sink.f64Bits(lower);
    sink.f64Bits(upper);
    return this;
  }

  /** Inclusive Oklab distance between two final visible occurrences, each on its own backdrop. */
  visiblePairSeparationHard(id, left, right, minimum, maximum) {
    const checkedId = u32Value(id, "constraint id");
    const first = u32Value(left, "left occurrence");
    const second = u32Value(right, "right occurrence");
    if (first === second) invalid("visible separation occurrences must be distinct");
    const bounds = arguments.length === 3 ? undefined : separationBounds(minimum, maximum);
    const sink = this.constraintEntry(true);
    sink.u32(checkedId);
    sink.u8(bounds === undefined ? 15 : 14);
    sink.u32(first);
    sink.u32(second);
    if (bounds !== undefined) {
      sink.f64Bits(bounds[0]);
      sink.f64Bits(bounds[1]);
    }
    return this;
  }

  visibleLightnessOrderHard(id, darker, lighter, ties = "forbid") {
    return this.#orderedPair(16, id, darker, lighter, ties);
  }

  visibleContrastOrderHard(id, stronger, weaker, ties = "forbid") {
    return this.#orderedPair(18, id, stronger, weaker, ties);
  }

  #orderedPair(kind, id, firstOccurrence, secondOccurrence, ties) {
    const checkedId = u32Value(id, "constraint id");
    const first = u32Value(firstOccurrence, "first ordered occurrence");
    const second = u32Value(secondOccurrence, "second ordered occurrence");
    if (first === second) invalid("ordered occurrences must be distinct");
    if (ties !== "forbid" && ties !== "allow") invalid("order ties must be allow or forbid");
    const sink = this.constraintEntry(true);
    sink.u32(checkedId);
    sink.u8(kind);
    sink.u32(first);
    sink.u32(second);
    sink.u8(ties === "allow" ? 1 : 0);
    return this;
  }

  /** Core derives and preserves the authored visible tonal gaps; no numerical margin crosses the wire. */
  preserveTonalHierarchy(id, occurrences) {
    const checkedId = u32Value(id, "constraint id");
    const length = inputArrayLength(occurrences, "tonal hierarchy occurrences");
    if (length < 2 || length > MAX_SECTION_ENTRIES_V1) invalid("tonal hierarchy requires a bounded group of at least two occurrences");
    const members = indexedValues(occurrences, length, "tonal hierarchy occurrences")
      .map((value) => u32Value(value, "tonal hierarchy occurrence"));
    if (new Set(members).size !== members.length) invalid("tonal hierarchy occurrences must be distinct");
    const sink = this.constraintEntry(true);
    sink.u32(checkedId);
    sink.u8(13);
    sink.u32(members.length);
    for (const member of members) sink.u32(member);
    return this;
  }

  computedTarget(id, domain, anchor, maxDelta) {
    const checkedId = u32Value(id, "target id");
    const kind = inputProperty(domain, "kind", "computed domain");
    const payload = new ByteSink();
    payload.u32(checkedId);
    payload.u8(3);
    if (kind === "box") {
      const lower = rgb24(inputProperty(domain, "lower", "computed domain lower"), "computed domain lower");
      const upper = rgb24(inputProperty(domain, "upper", "computed domain upper"), "computed domain upper");
      for (let shift = 0; shift < 24; shift += 8) {
        if (((lower >>> shift) & 255) > ((upper >>> shift) & 255)) {
          invalid("computed box lower bounds must not exceed upper bounds");
        }
      }
      payload.u8(1);
      payload.rgb24(lower);
      payload.rgb24(upper);
    } else if (kind === "gray") {
      const lower = byteValue(inputProperty(domain, "lower", "computed domain lower"), "computed domain lower");
      const upper = byteValue(inputProperty(domain, "upper", "computed domain upper"), "computed domain upper");
      if (lower > upper) invalid("computed gray lower bound must not exceed upper bound");
      payload.u8(2);
      payload.u8(lower);
      payload.u8(upper);
    } else {
      if (kind !== "palette") invalid("computed domain kind must be box, gray, or palette");
      const colors = inputProperty(domain, "colors", "computed palette");
      payload.u8(3);
      writePalette(payload, checkedPalette(colors));
    }
    const checkedAnchor = rgb24(anchor, "computed anchor");
    const delta = f64Value(maxDelta, "computed maxDelta");
    if (delta < 0 || !Number.isFinite(delta * delta)) {
      invalid("computed maxDelta must be nonnegative with a finite square");
    }
    payload.rgb24(checkedAnchor);
    payload.f64Bits(delta === 0 ? 0 : delta);
    // Ввод уже скопирован: дальнейшая запись не вызывает getters клиента.
    const output = this.entry("targets");
    for (const byte of payload.bytes) output.u8(byte);
    return this;
  }

  /** Every adjustable target appears once; their order carries no meaning. */
  compose(targets, options = {}) {
    return selection(this, targets, options, 5, "compose");
  }

  composeReference(targets, reference, opacities, selectedOpacities, relationReference) {
    if (reference === undefined) invalid("composeReference requires a reference environment");
    return selection(this, targets, { reference, opacities, selectedOpacities, relationReference }, 6, "composeReference");
  }

  finish() {
    const bytes = super.finish();
    new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength).setUint16(4, 3, true);
    return bytes;
  }
}

function selection(builder, declaredTargets, options, tag, operation) {
  if (builder.section("jointSelection").count !== 0) invalid(`${operation} is already declared`);
  const length = inputArrayLength(declaredTargets, `${operation} targets`);
  if (length > MAX_SECTION_ENTRIES_V1) invalid(`too many ${operation} targets`);
  const targets = indexedValues(declaredTargets, length, `${operation} targets`)
    .map((target) => u32Value(target, `${operation} target`));
  const rawReference = inputProperty(options, "reference", `${operation} options`);
  let reference;
  if (rawReference !== undefined) {
    const referenceLength = inputArrayLength(rawReference, `${operation} reference`);
    if (referenceLength > MAX_SECTION_ENTRIES_V1) invalid("too many reference inputs");
    reference = indexedValues(rawReference, referenceLength, `${operation} reference`).map((entry) => {
      if (inputArrayLength(entry, "reference input") !== 2) invalid("reference input must contain a port and RGB");
      const [port, rgb] = indexedValues(entry, 2, "reference input");
      return [u32Value(port, "reference input port"), rgb24(rgb, "reference input RGB")];
    });
    if (new Set(reference.map(([port]) => port)).size !== reference.length) invalid("reference input ports must be distinct");
  }
  const rawRelationReference = inputProperty(options, "relationReference", operation + " options");
  let relationReference;
  if (rawRelationReference !== undefined) {
    if (tag !== 6 || reference === undefined) invalid("stable relations require composeReference");
    const count = inputArrayLength(rawRelationReference, "relation reference");
    if (count > MAX_SECTION_ENTRIES_V1) invalid("too many reference paints");
    relationReference = indexedValues(rawRelationReference, count, "relation reference").map(entry => {
      if (inputArrayLength(entry, "reference paint") !== 2) invalid("expected a target and RGB");
      const [target, rgb] = indexedValues(entry, 2, "reference paint");
      return [u32Value(target, "reference target"), rgb24(rgb, "reference paint RGB")];
    });
    if (new Set(relationReference.map(([id]) => id)).size !== count) invalid("duplicate reference target");
  }
  const ports = inputProperty(options, "opacities", operation + " options");
  let materials = [];
  if (ports !== undefined) {
    const length = inputArrayLength(ports, operation + " opacities");
    if (length > MAX_SECTION_ENTRIES_V1) invalid("too many material inputs");
    materials = indexedValues(ports, length, operation + " opacities").map(id => u32Value(id, "material port")).sort((a,b) => a-b);
    if (materials.some((id, i) => i > 0 && id === materials[i - 1])) invalid("duplicate material port");
  }
  const selected = inputProperty(options, "selectedOpacities", operation + " options");
  const choices = selectedOpacityRecords(selected, materials);
  const payload = new ByteSink();
  payload.u8((reference === undefined ? tag : tag + 1) | (materials.length ? 0x10 : 0) | (choices.length ? 0x20 : 0) | (relationReference === undefined ? 0 : 0x40));
  payload.u8(0);
  payload.u32(targets.length);
  for (const target of targets) payload.u32(target);
  if (reference !== undefined) {
    payload.u32(reference.length);
    for (const [port, rgb] of reference) {
      payload.u32(port);
      payload.rgb24(rgb);
    }
  }
  if (relationReference !== undefined) {
    payload.u32(relationReference.length);
    for (const [target, rgb] of relationReference) { payload.u32(target); payload.rgb24(rgb); }
  }
  if (materials.length) {
    payload.u32(materials.length);
    for (const id of materials) payload.u32(id);
  }
  if (choices.length) {
    payload.u32(choices.length);
    for (const [port, domain] of choices) {
      payload.u32(port);
      if (domain.throughByte !== undefined) {
        payload.u8(2);
        payload.u8(domain.throughByte);
      } else {
        payload.u8(1);
        payload.u32(domain.alternatives.length);
        for (const value of domain.alternatives) payload.f64Bits(value);
      }
    }
  }
  // Getter мог принять вложенную selection; внешняя не заменяет её.
  if (builder.section("jointSelection").count !== 0) invalid(`${operation} is already declared`);
  const output = builder.entry("jointSelection");
  for (const byte of payload.bytes) output.u8(byte);
  return builder;
}

function selectedOpacityRecords(selected, observed) {
  if (selected === undefined) return [];
  const what = "selected opacities", count = inputArrayLength(selected, what);
  if (count > MAX_SECTION_ENTRIES_V1) invalid("too many selected materials");
  const ports = new Set(observed);
  let remaining = MAX_SECTION_ENTRIES_V1;
  return indexedValues(selected, count, what).map(entry => {
    if (inputArrayLength(entry, what) !== 2) invalid("expected a port and opacity domain");
    const [id, domain] = indexedValues(entry, 2, what), port = u32Value(id, what);
    if (ports.has(port)) invalid("duplicate material port");
    ports.add(port);
    const through = inputProperty(domain, "throughByte", what);
    const values = inputProperty(domain, "alternatives", what);
    if (through !== undefined && values === undefined) return [port, { throughByte: byteValue(through, what) }];
    if (through !== undefined || values === undefined) invalid("expected one opacity domain");
    const n = inputArrayLength(values, what);
    if (!n || n > remaining) invalid("invalid number of opacity alternatives");
    remaining -= n;
    const alternatives = indexedValues(values, n, what).map(value => bounded(value, 1, what));
    if (new Set(alternatives).size !== n) invalid("opacity alternatives must be distinct");
    return [port, { alternatives }];
  }).sort(([left], [right]) => left - right);
}

function bounded(value, maximum, what) {
  const checked = f64Value(value, what);
  if (checked < 0 || checked > maximum) invalid(`${what} must be in [0, ${maximum}]`);
  return checked === 0 ? 0 : checked;
}

function separationBounds(minimum, maximum) {
  const lower = bounded(minimum, 2, "visible separation minimum");
  const upper = bounded(maximum, 2, "visible separation maximum");
  if (lower > upper) invalid("visible separation minimum must not exceed maximum");
  return [lower, upper];
}

function checkedPair(range, what) {
  if (inputArrayLength(range, what) !== 2) invalid(what + " must contain two bounds");
  const pair = indexedValues(range, 2, what).map((v) => bounded(v, 1, what));
  if (pair[0] > pair[1]) invalid(what + " bounds must be increasing");
  return pair;
}
