
export function programError(message, code, operation) {
  try {
    const error = new Error(message);
    error.code = code;
    error.operation = operation;
    return error;
  } catch {
    return new Error("Program error projection failed");
  }
}

const programFailureCodes = [
  "program_wire",
  "program_compile",
  "program_family_artifacts_required",
  "program_instantiate",
  "program_update",
  "program_resource_exhausted",
  "program_internal_invariant",
  "program_runtime",
  "program_attachment_binding",
  "program_attachment_instantiate",
  "program_attachment_sink_admission",
  "program_attachment_resource_exhausted",
  "program_attachment_internal_invariant",
  "program_attachment_non_terminal_target",
  "program_attachment",
];

export function programFailure(kind, operation) {
  return programError(
    kind < 8 ? "Program runtime operation failed" : "Program attachment admission failed",
    programFailureCodes[kind],
    operation,
  );
}

const bindingFailures = [
  ["invalid_color", "evaluateWcag22"],
  ["unknown_wcag22_criterion", "evaluateWcag22"],
  ["internal_error", "evaluateWcag22"],
  ["internal_error", "numericalCapabilityManifest"],
  ["invalid_output_index", "readProgramOutput"],
];

export function bindingFailure(kind, reason) {
  const [code, operation] = bindingFailures[kind];
  return programError(code + ": " + reason, code, operation);
}

const OutputRgbArray = Uint8Array;
const OutputTableArray = Float64Array;

const ClampedPixels = Uint8ClampedArray;
const typedArray = Object.getPrototypeOf(ClampedPixels.prototype);
const pixelGetter = key => Object.getOwnPropertyDescriptor(typedArray, key).get;
const pixelType = pixelGetter(Symbol.toStringTag);
const pixelBuffer = pixelGetter("buffer");
const pixelOffset = pixelGetter("byteOffset");
const pixelLength = pixelGetter("length");

export function rendererPixels(value, allowBytes) {
  // Validate the storage brand across realms. The local view also ignores
  // subclass overrides and own properties on the host's array.
  const tag = pixelType.call(value);
  if (tag !== "Uint8ClampedArray" && !(allowBytes && tag === "Uint8Array")) throw new TypeError("expected RGBA8 pixels");
  return new ClampedPixels(pixelBuffer.call(value), pixelOffset.call(value), pixelLength.call(value));
}

export function captureMaterialPorts(value, memory) {
  if (pixelType.call(value) !== "Float64Array") throw new TypeError("expected material ports");
  const buffer = pixelBuffer.call(value);
  const ports = new OutputTableArray(buffer, pixelOffset.call(value), pixelLength.call(value));
  return buffer === memory ? new OutputTableArray(ports) : ports;
}

export function snapshotRendererPixels(pixels) {
  return new ClampedPixels(pixels);
}

export function copyOutputRgb(red, green, blue) {
  const bytes = new OutputRgbArray(3);
  bytes[0] = red;
  bytes[1] = green;
  bytes[2] = blue;
  return bytes;
}

export function copyOutputTable(values) {
  return new OutputTableArray(values);
}

export function certificateError(code, operation) {
  return programError(
    "Certificate envelope operation failed",
    `certificate_${code}`,
    operation,
  );
}

export function unsupportedPhysicalIdentityError() {
  return programError(
    "Unsupported program physical identity",
    "program_physical_identity",
    "physicalIdentity",
  );
}

export function certificateProjection(
  schemaVersion,
  operation,
  authorityKind,
  authorityVersion,
  runtimeArtifactId,
  producerRevision,
  producerContentIdentity,
  contextId,
  payloadType,
  payloadVersion,
  payloadLength,
  payloadSha256,
  bindingSha256,
) {
  return Object.freeze({
    schemaVersion,
    operation,
    authorityKind,
    authorityVersion,
    runtimeArtifactId,
    producerRevision,
    producerContentIdentity: Uint8Array.from(producerContentIdentity),
    contextId,
    payloadType,
    payloadVersion,
    payloadLength,
    payloadSha256: Uint8Array.from(payloadSha256),
    bindingSha256: Uint8Array.from(bindingSha256),
  });
}
const reportFreeze = Object.freeze;
const ReportBytes = Uint8Array;
const reportPush = Array.prototype.push;
export function reportArray() { return []; }
export function reportArrayFreeze(array) { return reportFreeze(array); }
export function reportArrayPush(array, value) { reportPush.call(array, value); }
export function reportScenario(caseIndex, scenarioId) {
  return reportFreeze({ caseIndex, scenarioId });
}
export function reportSummary(kind, verdict) { return reportFreeze({ kind, verdict }); }
export function diagnosticSubject(kind, first, second, third) {
  if (kind === "target") return reportFreeze({kind, targetId: first});
  if (kind === "occurrence") return reportFreeze({kind, occurrenceId: first});
  if (kind === "intrinsic-relation") return reportFreeze({kind, referenceTargetId: first});
  if (kind === "visible-relation") return reportFreeze({kind, referenceOccurrenceId: first});
  if (kind === "computed-visible-relation") return reportFreeze({kind});
  return reportFreeze({kind, rootId: first, occurrenceId: second, terminalId: third});
}
function freezeDiagnostic(value, materialByte) {
  if (materialByte !== undefined) value.materialByte = materialByte;
  return reportFreeze(value);
}
export function diagnosticFieldCase(inputIndex, caseIndex) {
  return reportFreeze({inputIndex, caseIndex});
}
export function diagnosticConstraint(constraintId, caseIndex, fieldCase, materialByte, subject, minimum, maximum) {
  const detail = {kind: "hard-constraint", constraintId, caseIndex, fieldCase, subject};
  if (minimum !== undefined) detail.separationRange = reportFreeze([minimum, maximum]);
  return freezeDiagnostic(detail, materialByte);
}
export function diagnosticTonalHierarchy(constraintId, caseIndex, fieldCase, materialByte, strongerOccurrenceId, weakerOccurrenceId,
    requiredRatio, actualRatio, requiredGap, actualGap, strongerPolarity, weakerPolarity) {
  return freezeDiagnostic({kind: "tonal-hierarchy", constraintId, caseIndex, fieldCase, strongerOccurrenceId, weakerOccurrenceId,
    requiredRatio, actualRatio, requiredGap, actualGap, strongerPolarity, weakerPolarity}, materialByte);
}
export function diagnosticDomain(targetId, red, green, blue) {
  return reportFreeze({kind: "target-domain", targetId, source: reportFreeze([red, green, blue])});
}
export function diagnosticColor(kind, targetId, caseIndex, fieldCase, materialByte, occurrenceId, red, green, blue, distanceSquared, maximumDistance) {
  const base = {kind, targetId, caseIndex, fieldCase, occurrenceId: occurrenceId ?? null, actual: reportFreeze([red, green, blue])};
  if (kind === "max-change") { base.distanceSquared = distanceSquared; base.maximumDistance = maximumDistance; }
  return freezeDiagnostic(base, materialByte);
}
export function diagnosticTarget(targetId, red, green, blue) {
  return reportFreeze({targetId, source: reportFreeze([red, green, blue])});
}
export function emptyDiagnosticCases(count) {
  const cases = [], empty = reportFreeze([]);
  for (let i = 0; i < count; i++) cases[i] = empty;
  return cases;
}
export function diagnosticWitness(caseScenarioIds, targets, violations) {
  for (let index = 0; index < caseScenarioIds.length; index += 1) reportFreeze(caseScenarioIds[index]);
  return reportFreeze({kind: "authored-tuple", caseScenarioIds: reportFreeze(caseScenarioIds),
    targets: reportFreeze(targets), violations: reportFreeze(violations)});
}
export function diagnosticsProjection(searchVisited, searchBudget, witness, initialProposalsOnly) {
  return reportFreeze(initialProposalsOnly ? {searchVisited, searchBudget, witness, stoppedAfter: "initial-proposals"} : {searchVisited, searchBudget, witness});
}
export function reportSeparation(pair, verdict, vr, vg, vb, br, bg, bb, distance, distanceLower, distanceUpper, minimum, maximum) {
  const left = reportFreeze([vr, vg, vb]), right = reportFreeze([br, bg, bb]);
  return reportFreeze({
    ...(pair ? {kind: "visible-pair-separation", left, right} : {kind: "visible-separation", visible: left, backdrop: right}), verdict,
    distance, distanceBounds: reportFreeze([distanceLower, distanceUpper]), minimum, maximum,
  });
}
export function reportContrastOrder(verdict, strongerContrast, weakerContrast, strongMin, strongMax, weakMin, weakMax, allowTies) {
  return reportFreeze({kind: "visible-contrast-order", verdict, strongerContrast, weakerContrast,
    strongerBounds: reportFreeze([strongMin, strongMax]), weakerBounds: reportFreeze([weakMin, weakMax]), ties: allowTies ? "allow" : "forbid"});
}
export function reportLightnessOrder(verdict, dr, dg, db, lr, lg, lb, delta, lower, upper, allowTies) {
  return reportFreeze({kind: "visible-lightness-order", verdict, darker: reportFreeze([dr, dg, db]),
    lighter: reportFreeze([lr, lg, lb]), delta, deltaBounds: reportFreeze([lower, upper]), ties: allowTies ? "allow" : "forbid"});
}
export function reportAccepted(kind, red, green, blue) {
  return reportFreeze({
    kind, verdict: "pass",
    visible: reportFreeze([red, green, blue]),
  });
}
export function reportRejected(kind, red, green, blue, lower, upper) {
  return reportFreeze({
    kind, verdict: "violation", reason: "rejected",
    visible: reportFreeze([red, green, blue]),
    rejectedBlueInterval: reportFreeze([lower, upper]),
  });
}
export function reportDomainAbsent() {
  return reportFreeze({
    kind: "declared-srgb8-clean-set", verdict: "violation",
    reason: "final-owned-domain-absent",
  });
}
export function reportCell(constraintId, caseIndex, hard, assessment) {
  return reportFreeze({ constraintId, caseIndex, hard, assessment });
}
export function reportCleanliness(status, profile, basis, scope, accepted, rejected, unavailable) {
  if (status === "not-assessed") return reportFreeze({status, reason: "no-declared-profile"});
  return reportFreeze({status, profile, basis, scope, accepted, rejected, unavailable});
}
export function reportTonalHierarchy(constraintId, caseIndex, strongerOccurrenceId, weakerOccurrenceId,
    requiredRatio, actualRatio, requiredGap, actualGap, strongerPolarity, weakerPolarity, satisfied) {
  return reportFreeze({constraintId, caseIndex, strongerOccurrenceId, weakerOccurrenceId,
    requiredRatio, actualRatio, requiredGap, actualGap, strongerPolarity, weakerPolarity, satisfied});
}
export function reportReferenceCapacity(ratioLower, ratioUpper, complete) {
  return reportFreeze({ratioLower, ratioUpper, complete});
}
export function reportGradientStop(at, red, green, blue) {
  return reportFreeze({at, color: reportFreeze([red, green, blue])});
}
export function reportFieldWitness(segmentIndex, numerator, denominator, red, green, blue) {
  return reportFreeze({...(segmentIndex === undefined ? {} : {segmentIndex}), coordinate: reportFreeze([numerator, denominator]),
    nominal: reportFreeze([red, green, blue])});
}
export function reportGradientEvent(inputIndex, segmentIndex, numerator, denominator) {
  return reportFreeze({inputIndex, segmentIndex, coordinate: reportFreeze([numerator, denominator])});
}
export function reportGradientRegion(lower, upper) {
  return reportFreeze(upper === undefined ? {kind: "at", at: lower} : {kind: "between", lower, upper});
}
export function reportPixelRegion(x, y, width, height) {
  return reportFreeze({x, y, width, height});
}
export function reportPixel(x, y) {
  return reportFreeze({x, y});
}
export function reportField(inputIndex, coordinateInputIndex, caseOffset, colors, sourceModel, domain, rendering, regionCount, witnesses, stops, sharedRegions) {
  return reportFreeze({inputIndex, coordinateInputIndex,
    caseOffset,
    from: reportFreeze([colors[0], colors[1], colors[2]]),
    to: reportFreeze([colors[3], colors[4], colors[5]]),
    sourceModel, domain, rendering, regionCount, witnesses: reportFreeze(witnesses),
    ...(stops === undefined ? {} : {stops: reportFreeze(stops)}),
    ...(sharedRegions === undefined ? {} : {sharedRegions: reportFreeze(sharedRegions)})});
}
export function reportReferenceCase(caseIndex, colors, referenceContrast, actualContrast,
    polarity, strengthLoss, virtualDistanceSquared) {
  return reportFreeze({caseIndex,
    referenceVisible: reportFreeze([colors[0], colors[1], colors[2]]),
    referenceBackdrop: reportFreeze([colors[3], colors[4], colors[5]]),
    actualVisible: reportFreeze([colors[6], colors[7], colors[8]]),
    actualBackdrop: reportFreeze([colors[9], colors[10], colors[11]]),
    referenceContrast, actualContrast, polarity, strengthLoss, virtualDistanceSquared});
}
export function reportReferenceSelection(targetId, occurrenceId, preference, preferHueChroma, capacity, cases) {
  return reportFreeze({targetId, occurrenceId, preference, ...(preferHueChroma && {prefer: "hue-and-chroma"}), capacity, cases: reportFreeze(cases)});
}
export function reportSelectionComponent(mode, targets) {
  const copy = [];
  for (let i = 0; i < targets.length; i++) reportPush.call(copy, targets[i]);
  return reportFreeze({mode, targets: reportFreeze(copy)});
}
export function reportProjection(contentIdentity, streamId, revision, scenarioProvenance, cells, cleanliness, tonalHierarchy, referenceSelections, selectionComponents) {
  return reportFreeze({
    contentIdentity: new ReportBytes(contentIdentity),
    streamId, revision,
    scenarioProvenance: reportFreeze(scenarioProvenance),
    cells: reportFreeze(cells),
    cleanliness,
    tonalHierarchy: reportFreeze(tonalHierarchy),
    referenceSelections: reportFreeze(referenceSelections),
    selectionComponents: reportFreeze(selectionComponents),
  });
}
