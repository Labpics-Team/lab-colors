import Foundation
import XCTest
import LabColors

struct AuthoringV3Fixture: Decodable {
    let schemaVersion: Int
    let computedBox: String
    let computedGray: String
    let pigmentSets: String
    let contextual: String
    let relativeChroma: String
    let sampledBackdropTone: String
    let sampledInputTone: String
    let backdropTone: String
    let referenceVisibleTone: String
    let referenceVisibleToneHueChroma: String
    let sampledCharacter: String
    let derivedCharacter: String
    let derivedCharacterReferenceTone: String
    let encodingOnly: String
    let cleanPreference: String
    let visibleLpc: String
    let fixedOnly: String
    let referenceSingleton: String
    let referenceHierarchy: String
    let referenceEmpty: String
    let compose: String
    let composeReference: String
    let composeOpacityChoices: String
    let composeStableRelations: String
    let composeMaterials: String
    let composeMaterialsReference: String
    let composeEmpty: String
    let composeReferenceEmpty: String
    let visiblePairSeparation: String
    let referencePairSeparation: String
    let referenceBackdropSeparation: String
    let mixedPairSeparations: String
    let visibleLightnessOrder: String
    let visibleContrastOrder: String
}

private final class RejectingFieldHost: ProgramUpdateHost, @unchecked Sendable {
    private let lock = NSLock()
    private var retained: ProgramSnapshot?

    func accept(snapshot: ProgramSnapshot) throws -> Bool {
        lock.lock()
        defer { lock.unlock() }
        retained = snapshot
        return false
    }

    func takeSnapshot() -> ProgramSnapshot? {
        lock.lock()
        defer { retained = nil; lock.unlock() }
        return retained
    }
}

func fixtureV3() throws -> AuthoringV3Fixture {
    let url = try XCTUnwrap(Bundle.module.url(forResource: "program-authoring-v3", withExtension: "json", subdirectory: "Fixtures"))
    let result = try JSONDecoder().decode(AuthoringV3Fixture.self, from: Data(contentsOf: url))
    XCTAssertEqual(result.schemaVersion, 1)
    return result
}

final class ProgramWireBuilderV3Tests: XCTestCase {
    private func graph(_ builder: ProgramWireBuilderV3, contrast: Bool = true) throws -> ProgramWireBuilderV3 {
        try builder.surfaceInputPort(31).solidPaint(41, target: 21).inputSurface(51, input: 31)
            .pointOccurrence(61, paint: 41, surface: 51)
        if contrast { try builder.wcag22VisibleUnary(true, id: 81, occurrence: 61, criterion: .sc143TextDefault) }
        return try builder.output(91, paint: 41)
    }

    func testCleanPreferenceIsLocalToOneApplication() throws {
        let wire = try ProgramWireBuilderV3().colorTarget(3, anchor: [0, 199, 64],
            options: .init(appearance: 5, cleanRadius: 0.01)).surfaceInputPort(1)
            .solidPaint(4, target: 3).inputSurface(2, input: 1).pointOccurrence(5, paint: 4, surface: 2)
            .output(6, paint: 4).compose([3]).finish()
        XCTAssertEqual(wire, try bytes(fixtureV3().cleanPreference))
        let c = colors()
        let page = try c.surface(name: "page")
        let anchor = ProgramRgb8(red: 0, green: 199, blue: 64)
        let ink = try c.role(name: "ink", anchor: anchor)
        let accent = try ink.preferClean(within: 0.01).on(surface: page)
        let original = try ink.on(surface: page)
        let program = try c.compile(outputs: [accent, original])
        let frame = try program.resolve(surfaces: ["page": ProgramRgb8(red: 255, green: 255, blue: 255)])
        XCTAssertEqual(try frame.paint(application: original)?.rgb, anchor)
        XCTAssertEqual(try frame.paint(application: accent)?.rgb, ProgramRgb8(red: 0, green: 200, blue: 66))
        for radius in [0, -1, 2.01, Double.nan, .infinity] {
            XCTAssertThrowsError(try ProgramWireBuilderV3().colorTarget(21, anchor: [0, 199, 64],
                options: .init(appearance: 61, cleanRadius: radius)))
        }
        XCTAssertThrowsError(try ProgramWireBuilderV3().colorTarget(21, anchor: [0, 199, 64], options: .init(cleanRadius: 0.01)))
    }

    private func contextual(_ domain: ProgramWireColorDomainV3 = .srgb,
                            identity: ProgramWireColorIdentityV3 = .init(maxHueDeviation: 12, chroma: [0.02, 0.35], lightness: [0.2, 0.9])) -> ProgramWireColorOptionsV3 {
        ProgramWireColorOptionsV3(domain: domain,
            identity: identity,
            maxChange: 1.5, appearance: 61,
            tone: ProgramWireToneV3(from: 31, curve: [[0, 0.25], [0.5, 0.55], [1, 0.9]]))
    }

    private func referenceProgram(hierarchy: Bool) throws -> Data {
        let builder = try ProgramWireBuilderV3()
            .colorTarget(10, anchor: [68, 68, 68], options: ProgramWireColorOptionsV3(referenceAppearance: 5))
        if hierarchy {
            try builder.colorTarget(20, anchor: [102, 102, 102], options: ProgramWireColorOptionsV3(referenceAppearance: 15))
        }
        try builder.compose(hierarchy ? [10, 20] : [10],
            options: ProgramWireComposeOptionsV3(reference: [ProgramWireReferenceInputV3(port: 2, rgb: [255, 255, 255])]))
            .surfaceInputPort(2).solidPaint(3, target: 10).inputSurface(4, input: 2)
            .pointOccurrence(5, paint: 3, surface: 4)
        if hierarchy {
            try builder.solidPaint(13, target: 20).pointOccurrence(15, paint: 13, surface: 4)
                .preserveTonalHierarchy(30, occurrences: [5, 15])
        }
        try builder.wcag22VisibleUnary(true, id: 6, occurrence: 5, criterion: .sc143TextDefault).output(7, paint: 3)
        if hierarchy {
            try builder.wcag22VisibleUnary(true, id: 16, occurrence: 15, criterion: .sc143TextDefault).output(17, paint: 13)
        }
        return try builder.finish()
    }

    func testReferenceBackdropSeparationWire() throws {
        let builder = try ProgramWireBuilderV3()
            .referenceBackdropSeparationHard(0x01020304, occurrence: 0x10203040, minimumFactor: 0.375, maximumFactor: 3.25)
            .referenceBackdropSeparationHard(.max, occurrence: 0x80706050, minimumFactor: -0.0, maximumFactor: 1)
            .referenceBackdropSeparationHard(0, occurrence: .max, minimumFactor: 1, maximumFactor: .greatestFiniteMagnitude)
        let before = try bytes(fixtureV3().referenceBackdropSeparation)
        XCTAssertEqual(try builder.finish(), before)
        let invalid: [(Double, Double)] = [(-0.01, 1), (1.01, 2), (0, 0.99), (.nan, 1), (0, .nan), (0, .infinity)]
        for (lower, upper) in invalid {
            XCTAssertThrowsError(try builder.referenceBackdropSeparationHard(3, occurrence: 61, minimumFactor: lower, maximumFactor: upper))
            XCTAssertEqual(try builder.finish(), before)
        }
    }

    func testIndependentV3VectorsCoverEveryFieldAndEmptyAssignment() throws {
        let expected = try fixtureV3()
        let pigments: [[UInt8]] = [[128, 255, 1], [1, 128, 255], [128, 1, 255]]
        let exact = try ProgramWireBuilderV3().computedTarget(21, domain: .palette(pigments), anchor: [30, 31, 32], maxDelta: 1.5)
            .colorTarget(22, anchor: [17, 18, 19], options: ProgramWireColorOptionsV3(domain: .palette(pigments)))
        let encoded = try bytes(expected.pigmentSets)
        XCTAssertEqual(try exact.finish(), encoded)
        for bad in [[], [[1, 2]], [pigments[0], pigments[0]]] {
            XCTAssertThrowsError(try exact.computedTarget(23, domain: .palette(bad), anchor: [0, 0, 0], maxDelta: 2))
            XCTAssertEqual(try exact.finish(), encoded)
        }
        XCTAssertEqual(try graph(ProgramWireBuilderV3().computedTarget(21,
            domain: .box(lower: [0, 0, 0], upper: [15, 15, 15]), anchor: [8, 9, 10], maxDelta: 2))
            .compose([21]).finish(), try bytes(expected.computedBox))
        XCTAssertEqual(try graph(ProgramWireBuilderV3().computedTarget(21,
            domain: .gray(lower: 0, upper: 255), anchor: [128, 128, 128], maxDelta: 2))
            .compose([21]).finish(), try bytes(expected.computedGray))
        let relative = ProgramWireColorIdentityV3(maxHueDeviation: 12, chromaRelative: [2.0 / 3.0, 1], lightness: [0.2, 0.9])
        for (options, hex) in [(contextual(), expected.contextual), (contextual(identity: relative), expected.relativeChroma)] {
            XCTAssertEqual(try graph(ProgramWireBuilderV3().colorTarget(21, anchor: [0, 103, 244], options: options), contrast: false)
                .visibleSeparationHard(81, occurrence: 61, minimum: 0.05, maximum: 0.8)
                .compose([21]).finish(), try bytes(hex))
        }
        XCTAssertEqual(try graph(ProgramWireBuilderV3().source(11, rgb: [0, 0, 0]).fixedTarget(21, source: 11))
            .compose([]).finish(), try bytes(expected.fixedOnly))
        let all = try ProgramWireBuilderV3()
            .colorTarget(21, anchor: [5, 7, 9])
            .colorTarget(22, anchor: [80, 80, 80], options: ProgramWireColorOptionsV3(domain: .neutral))
            .colorTarget(23, anchor: [90, 90, 90], options: contextual(.neutral))
            .computedTarget(24, domain: .box(lower: [1, 2, 3], upper: [4, 5, 6]), anchor: [7, 8, 9], maxDelta: 0)
            .computedTarget(25, domain: .gray(lower: 11, upper: 12), anchor: [13, 14, 15], maxDelta: 3)
            .pointOccurrence(26, paint: 27, surface: 28)
            .visibleSeparationHard(29, occurrence: 26, minimum: 0, maximum: 2).compose([])
        XCTAssertEqual(try all.finish(), try bytes(expected.encodingOnly))
        XCTAssertEqual(try ProgramWireBuilderV3()
            .visibleLpcHard(0x01020304, occurrence: 0x10203040, minimum: 60, maximum: 75.5)
            .visibleLpcHard(.max, occurrence: 0x80706050, minimum: -0.0, maximum: 108).finish(), try bytes(expected.visibleLpc))
        XCTAssertThrowsError(try ProgramWireBuilderV3().visibleLpcHard(1, occurrence: 2, minimum: 75, maximum: 60))
        XCTAssertEqual(try referenceProgram(hierarchy: false), try bytes(expected.referenceSingleton))
        XCTAssertEqual(try referenceProgram(hierarchy: true), try bytes(expected.referenceHierarchy))
        XCTAssertEqual(try ProgramWireBuilderV3().compose([], options: ProgramWireComposeOptionsV3(reference: [])).finish(),
            try bytes(expected.referenceEmpty))
        XCTAssertEqual(try ProgramWireBuilderV3().visiblePairSeparationHard(0x01020304,
            left: 0x10203040, right: .max, minimum: -0.0, maximum: 0.75).finish(), try bytes(expected.visiblePairSeparation))
        XCTAssertEqual(try ProgramWireBuilderV3().visiblePairSeparationHard(0x01020304,
            left: 0x10203040, right: .max).finish(), try bytes(expected.referencePairSeparation))
        XCTAssertEqual(try ProgramWireBuilderV3()
            .visibleLightnessOrderHard(0x01020304, darker: 0x10203040, lighter: .max)
            .visibleLightnessOrderHard(0x01020305, darker: .max, lighter: 0x80706050)
            .visibleLightnessOrderHard(0x01020306, darker: 0x10203040, lighter: 0x80706050, allowTies: true)
            .finish(), try bytes(expected.visibleLightnessOrder))
        XCTAssertEqual(try ProgramWireBuilderV3()
            .visibleContrastOrderHard(0x01020304, stronger: 0x10203040, weaker: .max)
            .visibleContrastOrderHard(0x01020305, stronger: .max, weaker: 0x80706050)
            .visibleContrastOrderHard(0x01020306, stronger: 0x10203040, weaker: 0x80706050, allowTies: true)
            .finish(), try bytes(expected.visibleContrastOrder))
    }

    func testPreferredSourceCharacterOnObservedSurface() throws {
        let builder = try graph(ProgramWireBuilderV3().colorTarget(21, anchor: [13, 61, 56],
            options: .init(referenceAppearance: 61), prefer: .hueAndChroma))
        let wire = try builder.composeReference([21], reference: [.init(port: 31, rgb: [255, 255, 255])]).finish()
        let runtime = try compileProgramWire(bytes: wire, streamId: 1)
        let frame = try runtime.updateObserved(revision: 1, scenarioIds: [1], surfaces: Data([115, 127, 118]), surfaceCount: 1)
        XCTAssertEqual(try frame.outputRgb(index: 0), Data([0, 21, 16]))
        XCTAssertEqual(frame.referencePrefersHueChroma(targetId: 21), true)
        XCTAssertNil(frame.referencePrefersHueChroma(targetId: 22))
    }

    func testReferenceToneUsesTheDeclaredReferenceAppearanceWithoutACurve() throws {
        let fixture = try fixtureV3()
        let cases: [(ProgramWireColorPreferenceV3?, String)] = [
            (nil, fixture.referenceVisibleTone), (.hueAndChroma, fixture.referenceVisibleToneHueChroma),
        ]
        for (prefer, expected) in cases {
            let builder = try graph(ProgramWireBuilderV3().colorTarget(21, anchor: [68, 68, 68],
                options: .init(referenceAppearance: 61), tone: .reference, prefer: prefer), contrast: false)
            let wire = try builder.composeReference([21], reference: [.init(port: 31, rgb: [255, 255, 255])]).finish()
            XCTAssertEqual(wire, try bytes(expected))
            _ = try compileProgramWire(bytes: wire, streamId: 1)
        }
        let builder = ProgramWireBuilderV3()
        XCTAssertThrowsError(try builder.colorTarget(21, anchor: [68, 68, 68], options: .init(appearance: 61), tone: .reference))
    }

    func testDerivedCharacterUsesTheIndependentTargetTagAndRejectsBadRecipes() throws {
        let fixture = try fixtureV3(), pigment: [UInt8] = [255, 59, 48]
        let reference: [ProgramWireReferenceInputV3] = [.init(port: 31, rgb: [255, 255, 255])]
        let ordinary = try graph(ProgramWireBuilderV3().colorTarget(21, anchor: pigment,
            options: .init(appearance: 61, character: .init(strength: 0.12, at: [16, 16, 18])),
            prefer: .hueAndChroma), contrast: false).compose([21]).finish()
        let referenceTone = try graph(ProgramWireBuilderV3().colorTarget(21, anchor: pigment,
            options: .init(referenceAppearance: 61, character: .init(strength: 0.7)),
            tone: .reference, prefer: .hueAndChroma), contrast: false).composeReference([21], reference: reference).finish()
        let sampled = try graph(ProgramWireBuilderV3().colorTarget(21, anchor: [36, 101, 169],
            options: .init(appearance: 61), character: .init(sample: [247, 204, 200], from: pigment)),
            contrast: false).compose([21]).finish()
        for (wire, expected) in [(ordinary, fixture.derivedCharacter), (referenceTone, fixture.derivedCharacterReferenceTone),
                                 (sampled, fixture.sampledCharacter)] {
            XCTAssertEqual(wire, try bytes(expected))
            let frame = try compileProgramWire(bytes: wire, streamId: 1).updateObserved(
                revision: 1, scenarioIds: [1], surfaces: Data([255, 255, 255]), surfaceCount: 1)
            XCTAssertEqual(frame.state(), "ready")
        }
        let builder = ProgramWireBuilderV3(), before = try builder.finish()
        for character in [ProgramWireColorCharacterV3(strength: .nan), .init(strength: 1.1),
                          .init(strength: 0.12, at: [16, 16])] {
            XCTAssertThrowsError(try builder.colorTarget(21, anchor: pigment,
                options: .init(appearance: 61, character: character), prefer: .hueAndChroma))
        }
        XCTAssertThrowsError(try builder.colorTarget(21, anchor: pigment,
            options: .init(character: .init(strength: 0.12))))
        XCTAssertEqual(try builder.finish(), before)
    }

    func testSampledFilmMatchesItsCompositeInTheAuthoredScene() throws {
        let sample: [UInt8] = [100, 150, 160], compensation: [UInt8] = [160, 250, 220]
        let wire = try ProgramWireBuilderV3().colorTarget(21, anchor: [170, 120, 170],
            options: .init(domain: .palette([sample, compensation]), maxChange: 0, referenceAppearance: 61),
            character: .init(sample: sample), tone: .reference, prefer: nil)
            .composeReference([21], reference: [.init(port: 31, rgb: [180, 180, 180])])
            .surfaceInputPort(31).inputSurface(51, input: 31)
            .solidPaint(41, target: 21).opacityInput(42, value: 0.5).opacityPaint(43, source: 41, opacity: 42)
            .pointOccurrence(61, paint: 43, surface: 51).output(91, paint: 43).finish()
        let runtime = try compileProgramWire(bytes: wire, streamId: 1)
        for (index, paper) in [[180, 180, 180] as [UInt8], [120, 80, 120]].enumerated() {
            let frame = try runtime.updateObserved(revision: UInt64(index + 1), scenarioIds: [1], surfaces: Data(paper), surfaceCount: 1)
            XCTAssertEqual(frame.state(), "ready")
            XCTAssertEqual(try frame.outputRgb(index: 0), Data(index == 0 ? sample : compensation))
            XCTAssertEqual(try frame.outputOpacity(index: 0), 0.5)
            let observed = try XCTUnwrap(frame.referenceSelections()?.first?.cases.first)
            XCTAssertEqual(observed.referenceVisible, ProgramRgb8(red: 140, green: 165, blue: 170))
            XCTAssertEqual(observed.actualVisible, observed.referenceVisible)
        }
    }

    func testBackdropToneMatchesSharedWireAndFollowsTheObservedSurface() throws {
        let curve: [[Double]] = [[0, 1], [1, 0]]
        let builder = try graph(ProgramWireBuilderV3().colorTarget(21, anchor: [68, 68, 68],
            options: ProgramWireColorOptionsV3(appearance: 61), backdropTone: curve), contrast: false)
        let wire = try builder.compose([21]).finish()
        XCTAssertEqual(wire, try bytes(fixtureV3().backdropTone))
        let before = try builder.finish()
        XCTAssertThrowsError(try builder.colorTarget(22, anchor: [1, 2, 3], options: .init(), backdropTone: curve))
        XCTAssertThrowsError(try builder.colorTarget(22, anchor: [1, 2, 3], options: contextual(), backdropTone: curve))
        XCTAssertEqual(try builder.finish(), before)
        let runtime = try compileProgramWire(bytes: wire, streamId: 1)
        for (index, gray) in [UInt8(0), 255, 0].enumerated() {
            let frame = try runtime.updateObserved(revision: UInt64(index + 1), scenarioIds: [1],
                surfaces: Data(repeating: gray, count: 3), surfaceCount: 1)
            XCTAssertEqual(frame.state(), "ready")
            XCTAssertEqual(try frame.outputRgb(index: 0), Data(repeating: 255 - gray, count: 3))
        }
    }

    func testSwatchToneProjectsBothAxesInCore() throws {
        let curve: [(ProgramWireToneCoordinateV3, ProgramWireToneCoordinateV3)] = [
            (.lightness(0), .swatch([255, 255, 255])), (.swatch([255, 0, 0]), .swatch([34, 34, 34])),
            (.swatch([255, 255, 255]), .lightness(0)),
        ]
        let expected = try fixtureV3()
        let cases: [(UInt32?, String)] = [(nil, expected.sampledBackdropTone), (31, expected.sampledInputTone)]
        for (from, fixture) in cases {
            let wire = try graph(ProgramWireBuilderV3().colorTarget(21, anchor: [68, 68, 68],
                options: .init(appearance: 61), tone: curve, from: from), contrast: false).compose([21]).finish()
            XCTAssertEqual(wire, try bytes(fixture))
            let runtime = try compileProgramWire(bytes: wire, streamId: 1)
            let samples: [([UInt8], UInt8)] = [([0, 0, 0], 255), ([255, 0, 0], 34), ([255, 255, 255], 0), ([255, 0, 0], 34)]
            for (index, sample) in samples.enumerated() {
                let frame = try runtime.updateObserved(revision: UInt64(index + 1), scenarioIds: [1],
                    surfaces: Data(sample.0), surfaceCount: 1)
                XCTAssertEqual(frame.state(), "ready")
                XCTAssertEqual(try frame.outputRgb(index: 0), Data(repeating: sample.1, count: 3))
            }
        }
    }

    func testCompositionUsesIndependentVectorsAndUnchangedAssignmentFieldGrammar() throws {
        let expected = try fixtureV3()
        let targets: [UInt32] = [0x01020304, 0xffffffff, 0]
        let reference = [ProgramWireReferenceInputV3(port: 0x10203040, rgb: [1, 128, 255]),
            ProgramWireReferenceInputV3(port: 0xffffffff, rgb: [254, 129, 0])]
        let materials: [UInt32] = [.max, 3]
        let builder = ProgramWireBuilderV3()
        XCTAssertThrowsError(try builder.composeReference(targets, reference: reference, opacities: [3, 3]))
        let selected: [UInt32: ProgramWireOpacityAlternativesV3] = [9: .throughByte(42), 4: .values([0.90123, 0.5])]
        XCTAssertEqual(try ProgramWireBuilderV3().compose(targets, options: .init(reference: reference),
            opacities: materials, selectedOpacities: selected).finish(), try bytes(expected.composeOpacityChoices))
        let pigments = [ProgramWireReferencePaintV3(target: .max, rgb: [200, 70, 0]),
                        .init(target: 0x01020304, rgb: [10, 170, 140]), .init(target: 0, rgb: [53, 78, 210])]
        let stable = try ProgramWireBuilderV3().composeReference(targets, reference: reference, opacities: materials,
            selectedOpacities: selected, relationReference: pigments).finish()
        XCTAssertEqual(stable, try bytes(expected.composeStableRelations))
        var materialPeers = try builder.composeReference(targets, reference: reference, opacities: materials).finish()
        XCTAssertEqual(materialPeers[26], 23)
        materialPeers[26] = 22
        XCTAssertEqual(materialPeers, try bytes(expected.composeMaterialsReference))
        XCTAssertEqual(try ProgramWireBuilderV3().compose(targets, options: .init(reference: reference), opacities: materials).finish(),
            try bytes(expected.composeMaterialsReference))
        XCTAssertEqual(try ProgramWireBuilderV3().compose(targets, opacities: materials).finish(), try bytes(expected.composeMaterials))
        XCTAssertEqual(try ProgramWireBuilderV3().compose(targets, opacities: []).finish(), try bytes(expected.compose))
        var peers = try ProgramWireBuilderV3().composeReference(targets, reference: reference).finish()
        XCTAssertEqual(peers[26], 7)
        peers[26] = 6
        XCTAssertEqual(peers, try bytes(expected.composeReference))
        let cases: [([UInt32], [ProgramWireReferenceInputV3]?, String, UInt8)] = [
            (targets, nil, expected.compose, 5), (targets, reference, expected.composeReference, 6),
            ([], nil, expected.composeEmpty, 5), ([], [], expected.composeReferenceEmpty, 6),
        ]
        for (members, inputs, fixture, tag) in cases {
            var composition = try ProgramWireBuilderV3().compose(members,
                options: ProgramWireComposeOptionsV3(reference: inputs)).finish()
            XCTAssertEqual(composition, try bytes(fixture))
            XCTAssertEqual(composition[26], tag)
            composition[26] -= 2
            XCTAssertEqual(composition, try ProgramWireBuilderV3().compose(members,
                options: ProgramWireComposeOptionsV3(reference: inputs)).finish())
        }
    }

    func testCompositionFailureRollsBackAndSelectionsCannotReplaceEachOther() throws {
        let builder = try ProgramWireBuilderV3().source(1, rgb: [1, 2, 3])
        let before = try builder.finish()
        XCTAssertThrowsError(try builder.compose(Array(repeating: 1, count: 4097)))
        for inputs in [
            [ProgramWireReferenceInputV3(port: 0, rgb: [1, 2])],
            Array(repeating: ProgramWireReferenceInputV3(port: 0, rgb: [1, 2, 3]), count: 2),
            (0...4096).map { ProgramWireReferenceInputV3(port: UInt32($0), rgb: [1, 2, 3]) },
        ] {
            XCTAssertThrowsError(try builder.compose([], options: ProgramWireComposeOptionsV3(reference: inputs)))
            XCTAssertEqual(try builder.finish(), before)
        }
        for pigments in [
            [ProgramWireReferencePaintV3(target: 0, rgb: [1, 2])],
            Array(repeating: ProgramWireReferencePaintV3(target: 0, rgb: [1, 2, 3]), count: 2),
            (0...4096).map { ProgramWireReferencePaintV3(target: UInt32($0), rgb: [1, 2, 3]) },
        ] {
            XCTAssertThrowsError(try builder.composeReference([], reference: [], relationReference: pigments))
            XCTAssertEqual(try builder.finish(), before)
        }
        var targets: [UInt32] = [1], rgb: [UInt8] = [255, 255, 255]
        var inputs = [ProgramWireReferenceInputV3(port: 0, rgb: rgb)]
        try builder.compose(targets, options: ProgramWireComposeOptionsV3(reference: inputs))
        let composed = try builder.finish()
        targets[0] = 2; rgb[0] = 0; inputs.removeAll()
        XCTAssertThrowsError(try builder.compose([]))
        XCTAssertThrowsError(try builder.composeReference([], reference: []))
        XCTAssertEqual(try builder.finish(), composed)
        let composedOnce = try ProgramWireBuilderV3().compose([1])
        let accepted = try composedOnce.finish()
        XCTAssertThrowsError(try composedOnce.compose([]))
        XCTAssertThrowsError(try composedOnce.composeReference([], reference: []))
        XCTAssertEqual(try composedOnce.finish(), accepted)
    }

    func testAuthoredReferenceAndHierarchySurviveContextChangesAndRuntimeRelease() throws {
        for hierarchy in [false, true] {
            var runtime: ProgramRuntime? = try compileProgramWire(bytes: referenceProgram(hierarchy: hierarchy), streamId: 1)
            let original = try XCTUnwrap(runtime).updateObserved(revision: 1, scenarioIds: [1], surfaces: Data([255, 255, 255]), surfaceCount: 1)
            XCTAssertEqual(original.state(), "ready")
            XCTAssertEqual(try original.outputRgb(index: 0), Data([68, 68, 68]))
            let selections = try XCTUnwrap(try original.referenceSelections())
            XCTAssertEqual(selections, try original.assessmentReport()?.referenceSelections)
            XCTAssertEqual(selections.count, hierarchy ? 2 : 1)
            let strong = try XCTUnwrap(selections.first)
            XCTAssertEqual(strong.targetId, 10)
            XCTAssertEqual(strong.occurrenceId, 5)
            XCTAssertEqual(strong.preference, .referenceStrength)
            let referenceCase = try XCTUnwrap(strong.cases.first)
            XCTAssertEqual(referenceCase.referenceVisible, ProgramRgb8(red: 68, green: 68, blue: 68))
            XCTAssertEqual(referenceCase.referenceBackdrop, ProgramRgb8(red: 255, green: 255, blue: 255))
            XCTAssertEqual(referenceCase.actualContrast, referenceCase.referenceContrast)
            XCTAssertGreaterThan(referenceCase.referenceContrast, 9)
            XCTAssertEqual(referenceCase.polarity, .darker)
            XCTAssertEqual(referenceCase.strengthLoss, 0)
            XCTAssertEqual(referenceCase.virtualDistanceSquared, 0)
            let capacity = try XCTUnwrap(strong.capacity)
            XCTAssertLessThanOrEqual(capacity.ratioLower, capacity.ratioUpper)
            XCTAssertGreaterThanOrEqual(capacity.ratioLower, 1)

            let dark = try XCTUnwrap(runtime).updateObserved(revision: 2, scenarioIds: [1], surfaces: Data([0, 0, 0]), surfaceCount: 1)
            XCTAssertEqual(dark.state(), "ready")
            XCTAssertNotEqual(try dark.outputRgb(index: 0), try original.outputRgb(index: 0))
            let darkSelections = try XCTUnwrap(try dark.referenceSelections())
            XCTAssertEqual(darkSelections, try dark.assessmentReport()?.referenceSelections)
            XCTAssertEqual(darkSelections.first?.cases.first?.polarity, .lighter)
            if hierarchy {
                XCTAssertEqual(try original.outputRgb(index: 1), Data([102, 102, 102]))
                let authoredPair = try XCTUnwrap(try original.assessmentReport()?.tonalHierarchy.first)
                let adaptedPair = try XCTUnwrap(try dark.assessmentReport()?.tonalHierarchy.first)
                XCTAssertEqual(authoredPair.constraintId, 30)
                XCTAssertEqual(authoredPair.strongerOccurrenceId, 5)
                XCTAssertEqual(authoredPair.weakerOccurrenceId, 15)
                XCTAssertEqual(authoredPair.requiredRatio, authoredPair.actualRatio)
                XCTAssertGreaterThan(authoredPair.requiredRatio, 1)
                XCTAssertEqual(authoredPair.requiredGap, log(authoredPair.requiredRatio), accuracy: 1e-12)
                XCTAssertEqual(adaptedPair.requiredRatio, authoredPair.requiredRatio)
                XCTAssertTrue(adaptedPair.satisfied)
                XCTAssertGreaterThanOrEqual(adaptedPair.actualRatio, adaptedPair.requiredRatio)
            }
            let restored = try XCTUnwrap(runtime).updateObserved(revision: 3, scenarioIds: [1], surfaces: Data([255, 255, 255]), surfaceCount: 1)
            XCTAssertEqual(try restored.outputRgb(index: 0), try original.outputRgb(index: 0))
            if hierarchy { XCTAssertEqual(try restored.outputRgb(index: 1), try original.outputRgb(index: 1)) }
            let unknown = try XCTUnwrap(runtime).updateUnknown(revision: 4, reasonId: 7)
            XCTAssertNil(try unknown.referenceSelections())
            runtime = nil
            XCTAssertEqual(try original.referenceSelections(), selections)
            XCTAssertEqual(selections.first?.cases.first?.referenceVisible, ProgramRgb8(red: 68, green: 68, blue: 68))
        }
    }

    func testComputedAndContextualProgramsReachCoreAndExposeAssessments() throws {
        let expected = try fixtureV3()
        let box = try compileProgramWire(bytes: bytes(expected.computedBox), streamId: 1)
        let exact = try box.updateObserved(revision: 1, scenarioIds: [1], surfaces: Data([255, 255, 255]), surfaceCount: 1)
        XCTAssertEqual(exact.state(), "ready")
        XCTAssertEqual(exact.optimality(), "exact")
        XCTAssertEqual(try exact.outputRgb(index: 0), Data([8, 9, 10]))

        let gray = try compileProgramWire(bytes: bytes(expected.computedGray), streamId: 2)
        let onWhite = try gray.updateObserved(revision: 1, scenarioIds: [1], surfaces: Data([255, 255, 255]), surfaceCount: 1)
        let onBlack = try gray.updateObserved(revision: 2, scenarioIds: [1], surfaces: Data([0, 0, 0]), surfaceCount: 1)
        for snapshot in [onWhite, onBlack] {
            XCTAssertEqual(snapshot.state(), "ready")
            let rgb = try snapshot.outputRgb(index: 0)
            XCTAssertEqual(rgb.count, 3)
            XCTAssertEqual(Set(rgb).count, 1)
            let report = try XCTUnwrap(try snapshot.assessmentReport())
            XCTAssertEqual(report.cells.count, 1)
            XCTAssertEqual(report.cleanliness.status, .notAssessed)
            XCTAssertNil(report.cleanliness.profile)
            XCTAssertEqual(try snapshot.cleanlinessAssessment(), report.cleanliness)
            let cell = try XCTUnwrap(report.cells.first)
            XCTAssertTrue(cell.hard)
            guard case let .wcag22Srgb8(verdict) = cell.assessment else { return XCTFail("expected the declared WCAG assessment") }
            XCTAssertEqual(verdict, .pass)
        }
        XCTAssertNotEqual(try onWhite.outputRgb(index: 0), try onBlack.outputRgb(index: 0))

        let contextual = try compileProgramWire(bytes: bytes(expected.contextual), streamId: 3)
        let light = try contextual.updateObserved(revision: 1, scenarioIds: [1], surfaces: Data([255, 255, 255]), surfaceCount: 1)
        let dark = try contextual.updateObserved(revision: 2, scenarioIds: [1], surfaces: Data([0, 0, 0]), surfaceCount: 1)
        for snapshot in [light, dark] {
            XCTAssertEqual(snapshot.state(), "ready")
            let report = try XCTUnwrap(try snapshot.assessmentReport())
            XCTAssertEqual(report.cells.count, 1)
            let cell = try XCTUnwrap(report.cells.first)
            guard case let .visibleSeparation(verdict, _, _, distance, lower, upper, minimum, maximum) = cell.assessment else {
                return XCTFail("expected the declared visible separation")
            }
            XCTAssertEqual(verdict, .pass)
            XCTAssertGreaterThanOrEqual(lower, minimum)
            XCTAssertLessThanOrEqual(upper, maximum)
            XCTAssertGreaterThanOrEqual(distance, lower)
            XCTAssertLessThanOrEqual(distance, upper)
        }
        XCTAssertNotEqual(try light.outputRgb(index: 0), try dark.outputRgb(index: 0))
    }

    func testVisiblePairComparesFinalColorsOnTheirOwnSurfaces() throws {
        let wire = try ProgramWireBuilderV3().source(1, rgb: [0, 0, 0]).fixedTarget(2, source: 1)
            .opacityInput(3, value: 0.5).solidPaint(4, target: 2).opacityPaint(5, source: 4, opacity: 3)
            .surfaceInputPort(6).surfaceInputPort(7).inputSurface(8, input: 6).inputSurface(9, input: 7)
            .pointOccurrence(10, paint: 5, surface: 8).pointOccurrence(11, paint: 5, surface: 9)
            .visiblePairSeparationHard(12, left: 10, right: 11, minimum: 0.25, maximum: 2)
            .output(13, paint: 5).compose([]).finish()
        let runtime = try compileProgramWire(bytes: wire, streamId: 1)
        let distinct = try runtime.updateObserved(revision: 1, scenarioIds: [1], surfaces: Data([0, 0, 0, 200, 200, 200]), surfaceCount: 2)
        XCTAssertEqual(distinct.state(), "ready")
        let cell = try XCTUnwrap(try distinct.assessmentReport()?.cells.first)
        guard case let .visiblePairSeparation(verdict, left, right, _, lower, upper, minimum, maximum) = cell.assessment else {
            return XCTFail("expected the declared pair separation")
        }
        XCTAssertEqual(cell.constraintId, 12)
        XCTAssertEqual(verdict, .pass)
        XCTAssertEqual(left, ProgramRgb8(red: 0, green: 0, blue: 0))
        XCTAssertEqual(right, ProgramRgb8(red: 100, green: 100, blue: 100))
        XCTAssertGreaterThanOrEqual(lower, minimum)
        XCTAssertLessThanOrEqual(upper, maximum)
        let same = try runtime.updateObserved(revision: 2, scenarioIds: [1], surfaces: Data(repeating: 0, count: 6), surfaceCount: 2)
        XCTAssertEqual(same.state(), "unsatisfied")
        func failure(_ snapshot: ProgramSnapshot) throws -> ProgramFieldCase? {
            let witness = try XCTUnwrap(try snapshot.diagnostics()?.witness)
            for violation in witness.violations {
                if case let .hardConstraint(_, _, fieldCase, _) = violation { return fieldCase }
            }
            XCTFail("expected a hard constraint violation")
            return nil
        }
        XCTAssertNil(try failure(same))

        func field(_ input: UInt32, _ from: UInt8, _ to: UInt8) -> ProgramGradientField {
            ProgramGradientField(inputIndex: input, stops: [
                ProgramGradientStop(at: 0, color: ProgramRgb8(red: from, green: from, blue: from)),
                ProgramGradientStop(at: 1, color: ProgramRgb8(red: to, green: to, blue: to))
            ], coordinate: "time")
        }
        let modeled = try runtime.updateGradientFields(revision: 3, surfaces: Data(repeating: 0, count: 6),
            fields: [field(1, 240, 239), field(0, 0, 1)])
        XCTAssertEqual(modeled.state(), "ready")
        let reports = try modeled.coordinateFieldAssessments()
        XCTAssertEqual(reports.map { $0.field.inputIndex }, [0, 1])
        XCTAssertEqual(reports.map { $0.coordinateInputIndex }, [0, 0])
        XCTAssertEqual(reports.map { $0.caseOffset }, [0, 0])
        XCTAssertEqual(reports[0].field.witnesses.map { $0.local.nominal.red }, [0, 1, 1])
        XCTAssertEqual(reports[1].field.witnesses.map { $0.local.nominal.red }, [240, 240, 239])
        let conflict = try runtime.updateGradientFields(revision: 4, surfaces: Data(repeating: 0, count: 6),
            fields: [field(0, 64, 65), field(1, 65, 64)])
        XCTAssertEqual(conflict.state(), "unsatisfied")
        let origin = try XCTUnwrap(try failure(conflict))
        let group = try conflict.coordinateFieldAssessments().filter { UInt64($0.coordinateInputIndex) == origin.inputIndex }
        XCTAssertEqual(group.count, 2)
        let witnesses = group.map { $0.field.witnesses[Int(origin.caseIndex)].local }
        XCTAssertEqual(witnesses.first?.numerator, witnesses.last?.numerator)
        XCTAssertEqual(witnesses.first?.denominator, witnesses.last?.denominator)
        XCTAssertNil(try conflict.sharedGradientRegions(coordinateInputIndex: 0))

        let descending = ProgramGradientField(inputIndex: 1, stops: [
            ProgramGradientStop(at: 0, color: ProgramRgb8(red: 64, green: 64, blue: 64)),
            ProgramGradientStop(at: 0.5, color: ProgramRgb8(red: 63, green: 63, blue: 63)),
            ProgramGradientStop(at: 1, color: ProgramRgb8(red: 63, green: 63, blue: 63))
        ], coordinate: "time")
        let unequal = try runtime.updateGradientFields(revision: 5, surfaces: Data(repeating: 0, count: 6),
            fields: [descending, field(0, 63, 65)])
        let regions = try XCTUnwrap(try unequal.sharedGradientRegions(coordinateInputIndex: 0))
        guard case let .at(event) = regions[1] else { return XCTFail("isolated rounding event") }
        XCTAssertEqual(event.inputIndex, 0)
        XCTAssertEqual(event.segmentIndex, 0)
        XCTAssertEqual(event.numerator, 1)
        XCTAssertEqual(event.denominator, 4)
        XCTAssertNil(try unequal.sharedGradientRegions(coordinateInputIndex: 1))
    }

    func testFixedOnlyV3ChecksTheAuthoredTupleAndReportsARealConflict() throws {
        let runtime = try compileProgramWire(bytes: bytes(fixtureV3().fixedOnly), streamId: 1)
        let valid = try runtime.updateObserved(revision: 1, scenarioIds: [1], surfaces: Data([255, 255, 255]), surfaceCount: 1)
        XCTAssertEqual(valid.state(), "ready")
        XCTAssertEqual(try valid.outputRgb(index: 0), Data([0, 0, 0]))
        let rejected = try runtime.updateObserved(revision: 2, scenarioIds: [1], surfaces: Data([0, 0, 0]), surfaceCount: 1)
        XCTAssertEqual(rejected.state(), "unsatisfied")
        XCTAssertNotNil(try rejected.diagnostics())
        XCTAssertNil(try rejected.cleanlinessAssessment())
        XCTAssertEqual(try valid.outputRgb(index: 0), Data([0, 0, 0]))
    }

    private func nominalProgram() throws -> Data {
        try ProgramWireBuilderV3().source(1, rgb: [255, 255, 255]).fixedTarget(2, source: 1)
            .surfaceInputPort(6).opacityInput(5, value: 0.5)
            .solidPaint(3, target: 2).opacityPaint(4, source: 3, opacity: 5).inputSurface(7, input: 6)
            .pointOccurrence(8, paint: 4, surface: 7).nominalSrgb8Visible(false, id: 10, occurrence: 8)
            .output(17, paint: 4).compose([]).finish()
    }

    func testGradientReportsTheAuthoredStopsAndExactSegmentLocalCoordinates() throws {
        let stops = [ProgramGradientStop(at: 0, color: ProgramRgb8(red: 0, green: 0, blue: 0)),
                     ProgramGradientStop(at: 0.125, color: ProgramRgb8(red: 1, green: 1, blue: 1)),
                     ProgramGradientStop(at: 1, color: ProgramRgb8(red: 3, green: 3, blue: 3))]
        let runtime = try compileProgramWire(bytes: nominalProgram(), streamId: 1)
        let snapshot = try runtime.updateGradient(revision: 1, surfaces: Data([0, 0, 0]), varyingInput: 0, stops: stops)
        let field = try XCTUnwrap(snapshot.gradientAssessment())
        XCTAssertEqual(field.stops, stops)
        XCTAssertEqual(field.regionCount, 11)
        XCTAssertEqual(field.rendering, "unknown")
        let witness = try XCTUnwrap(field.witnesses.last)
        XCTAssertEqual(witness.segmentIndex, 1)
        XCTAssertEqual(witness.local, ProgramFieldWitness(numerator: 3, denominator: 4, nominal: stops[2].color))
    }

    func testDeclaredFieldReportsSurviveRejectionDirectionChangesAndRuntimeRelease() throws {
        let start = ProgramRgb8(red: 0, green: 0, blue: 0)
        let end = ProgramRgb8(red: 2, green: 2, blue: 2)
        let expected = ProgramFieldAssessment(inputIndex: 0, from: start, to: end,
            sourceModel: "opaque-affine-encoded-srgb8-half-up-v1", domain: "whole-field", rendering: "unknown",
            regionCount: 7, witnesses: [
                ProgramFieldWitness(numerator: 0, denominator: 1, nominal: start),
                ProgramFieldWitness(numerator: 1, denominator: 4, nominal: ProgramRgb8(red: 1, green: 1, blue: 1)),
                ProgramFieldWitness(numerator: 3, denominator: 4, nominal: end),
            ])
        var runtime: ProgramRuntime? = try compileProgramWire(bytes: nominalProgram(), streamId: 1)
        let previous = try XCTUnwrap(runtime).updateObserved(revision: 1, scenarioIds: [9],
            surfaces: Data([255, 255, 255]), surfaceCount: 1)
        let table = try previous.copyOutputTable()
        XCTAssertEqual(previous.state(), "ready")
        XCTAssertNil(try previous.fieldAssessment())

        let host = RejectingFieldHost()
        XCTAssertFalse(try XCTUnwrap(runtime).updateDeclaredFieldWith(revision: 2, surfaces: Data([17, 17, 17]),
            varyingInput: 0, from: start, to: end, accept: host))
        let rejected = try XCTUnwrap(host.takeSnapshot())
        XCTAssertEqual(rejected.state(), "ready")
        XCTAssertEqual(rejected.revision(), 2)
        XCTAssertEqual(try rejected.fieldAssessment(), expected)
        let replay = try XCTUnwrap(runtime).updateObserved(revision: 1, scenarioIds: [9],
            surfaces: Data([255, 255, 255]), surfaceCount: 1)
        XCTAssertEqual(replay.revision(), 1)
        XCTAssertEqual(try replay.copyOutputTable(), table)
        XCTAssertNil(try replay.fieldAssessment())

        let accepted = try XCTUnwrap(runtime).updateDeclaredField(revision: 2, surfaces: Data([199, 199, 199]),
            varyingInput: 0, from: start, to: end)
        XCTAssertEqual(accepted.state(), "ready")
        let ownedReport = try XCTUnwrap(try accepted.fieldAssessment())
        XCTAssertEqual(ownedReport, expected)
        XCTAssertThrowsError(try XCTUnwrap(runtime).updateDeclaredField(revision: 2, surfaces: Data([0, 0, 0]),
            varyingInput: 0, from: end, to: start)) { error in
            guard case let LabColorsError.Refused(code, operation) = error else {
                return XCTFail("unexpected field update error: \(error)")
            }
            XCTAssertEqual(code, "program_update")
            XCTAssertEqual(operation, "updateDeclaredField")
        }
        let fieldReplay = try XCTUnwrap(runtime).updateDeclaredField(revision: 2, surfaces: Data([199, 199, 199]),
            varyingInput: 0, from: start, to: end)
        XCTAssertEqual(fieldReplay.state(), "ready")
        XCTAssertEqual(fieldReplay.revision(), 2)
        XCTAssertEqual(try fieldReplay.fieldAssessment(), ownedReport)
        let reversed = try XCTUnwrap(runtime).updateDeclaredField(revision: 3, surfaces: Data([0, 0, 0]),
            varyingInput: 0, from: end, to: start)
        let reverseReport = try XCTUnwrap(try reversed.fieldAssessment())
        XCTAssertEqual(reverseReport.from, end)
        XCTAssertEqual(reverseReport.to, start)
        XCTAssertEqual(reverseReport.regionCount, expected.regionCount)
        let restored = try XCTUnwrap(runtime).updateObserved(revision: 4, scenarioIds: [9],
            surfaces: Data([255, 255, 255]), surfaceCount: 1)
        XCTAssertNil(try restored.fieldAssessment())
        XCTAssertEqual(try restored.copyOutputTable(), table)

        runtime = nil
        XCTAssertEqual(try rejected.fieldAssessment(), expected)
        XCTAssertEqual(try accepted.fieldAssessment(), ownedReport)
        XCTAssertEqual(try previous.copyOutputTable(), table)
    }

    func testNominalVisibleReportsAndSummaryCrossTheNativeBoundary() throws {
        let runtime = try compileProgramWire(bytes: nominalProgram(), streamId: 1)
        let first = try runtime.updateObserved(revision: 1, scenarioIds: [9], surfaces: Data([255, 255, 255]), surfaceCount: 1)
        let summary = try XCTUnwrap(try first.cleanlinessAssessment())
        XCTAssertEqual(summary.status, .conforms)
        XCTAssertEqual(summary.profile, "nominal-srgb8-v2")
        XCTAssertEqual(summary.basis, "declared-convention")
        XCTAssertEqual(summary.scope, "declared-final-points")
        XCTAssertEqual(summary.accepted, 1)
        XCTAssertEqual(summary.rejected, 0)
        XCTAssertEqual(summary.unavailable, 0)
        XCTAssertEqual(try first.assessmentReport()?.cleanliness, summary)
        let changed = try runtime.updateObserved(revision: 2, scenarioIds: [9], surfaces: Data([1, 1, 3]), surfaceCount: 1)
        XCTAssertEqual(changed.state(), "ready")
        let report = try XCTUnwrap(try changed.assessmentReport())
        XCTAssertEqual(try changed.cleanlinessAssessment(), report.cleanliness)
        XCTAssertEqual(report.cleanliness.status, .violates)
        XCTAssertEqual(report.cleanliness.rejected, 1)
        guard case let .nominalSrgb8VisibleRejected(visible, lower, upper) = try XCTUnwrap(report.cells.first).assessment else {
            return XCTFail("expected the final visible rejection")
        }
        XCTAssertEqual([visible.red, visible.green, visible.blue], [128, 128, 129])
        XCTAssertTrue((lower...upper).contains(129))
        XCTAssertEqual(try first.cleanlinessAssessment(), summary)
    }

    func testV3FailuresRollBackCompleteEntriesAndAllowContinuation() throws {
        let builder = try ProgramWireBuilderV3().source(11, rgb: [1, 2, 3])
        let before = try builder.finish()
        for options in [
            ProgramWireColorOptionsV3(identity: ProgramWireColorIdentityV3(maxHueDeviation: .nan)),
            ProgramWireColorOptionsV3(identity: ProgramWireColorIdentityV3(maxHueDeviation: 181)),
            ProgramWireColorOptionsV3(identity: ProgramWireColorIdentityV3(chroma: [0.4, 0.2])),
            ProgramWireColorOptionsV3(identity: ProgramWireColorIdentityV3(lightness: [0.4])),
            ProgramWireColorOptionsV3(maxChange: .infinity),
            ProgramWireColorOptionsV3(maxChange: 2.1),
            ProgramWireColorOptionsV3(appearance: 0, referenceAppearance: 0),
            ProgramWireColorOptionsV3(tone: ProgramWireToneV3(from: 31, curve: [[0, 0.2], [0.5, 0.5], [0.5, 0.8], [1, 1]])),
            ProgramWireColorOptionsV3(tone: ProgramWireToneV3(from: 31, curve: [[0, 0.2], [1, .nan]])),
            ProgramWireColorOptionsV3(tone: ProgramWireToneV3(from: 31, curve: [[0, 0.2], [0.8, 1]])),
        ] {
            XCTAssertThrowsError(try builder.colorTarget(21, anchor: [1, 2, 3], options: options))
            XCTAssertEqual(try builder.finish(), before)
        }
        XCTAssertThrowsError(try builder.colorTarget(21, anchor: [1, 2]))
        XCTAssertThrowsError(try builder.computedTarget(21, domain: .box(lower: [2, 0, 0], upper: [1, 2, 3]), anchor: [1, 2, 3], maxDelta: 2))
        XCTAssertThrowsError(try builder.computedTarget(21, domain: .gray(lower: 2, upper: 1), anchor: [1, 2, 3], maxDelta: 2))
        XCTAssertThrowsError(try builder.computedTarget(21, domain: .gray(lower: 0, upper: 255), anchor: [1, 2, 3], maxDelta: Double.greatestFiniteMagnitude))
        XCTAssertThrowsError(try builder.visibleSeparationHard(81, occurrence: 61, minimum: 1, maximum: 0.5))
        XCTAssertThrowsError(try builder.visibleSeparationHard(81, occurrence: 61, minimum: 0, maximum: .nan))
        XCTAssertThrowsError(try builder.visiblePairSeparationHard(81, left: 61, right: 61, minimum: 0, maximum: 2))
        XCTAssertThrowsError(try builder.visiblePairSeparationHard(81, left: 61, right: 61))
        XCTAssertThrowsError(try builder.visibleLightnessOrderHard(81, darker: 61, lighter: 61))
        let invalidBounds: [(Double, Double)] = [(-0.01, 2), (0, 2.01), (1, 0.5), (.nan, 2), (0, .infinity)]
        for (minimum, maximum) in invalidBounds {
            XCTAssertThrowsError(try builder.visiblePairSeparationHard(81, left: 61, right: 62, minimum: minimum, maximum: maximum))
            XCTAssertEqual(try builder.finish(), before)
        }
        XCTAssertThrowsError(try builder.compose(Array(repeating: 21, count: 4097)))
        let invalidHierarchies: [[UInt32]] = [[], [3], [3, 3], Array(0...4096)]
        for occurrences in invalidHierarchies {
            XCTAssertThrowsError(try builder.preserveTonalHierarchy(7, occurrences: occurrences))
            XCTAssertEqual(try builder.finish(), before)
        }
        for inputs in [
            [ProgramWireReferenceInputV3(port: 0, rgb: [1, 2])],
            Array(repeating: ProgramWireReferenceInputV3(port: 0, rgb: [1, 2, 3]), count: 2),
            (0...4096).map { ProgramWireReferenceInputV3(port: UInt32($0), rgb: [1, 2, 3]) },
        ] {
            XCTAssertThrowsError(try builder.compose([], options: ProgramWireComposeOptionsV3(reference: inputs)))
            XCTAssertEqual(try builder.finish(), before)
        }
        XCTAssertEqual(try builder.finish(), before)
        try builder.colorTarget(21, anchor: [1, 2, 3]).compose([21])
        let accepted = try builder.finish()
        XCTAssertThrowsError(try builder.compose([]))
        XCTAssertEqual(try builder.finish(), accepted)
    }

    func testReferenceAuthoringOwnsValuesAndDistinguishesMissingReference() throws {
        var referenceRgb: [UInt8] = [255, 255, 255]
        var referenceInputs = [ProgramWireReferenceInputV3(port: 0, rgb: referenceRgb)]
        var hierarchyMembers: [UInt32] = [0, 1]
        let referenceBuilder = try ProgramWireBuilderV3().preserveTonalHierarchy(7, occurrences: hierarchyMembers)
            .compose([], options: ProgramWireComposeOptionsV3(reference: referenceInputs))
        let referenceAccepted = try referenceBuilder.finish()
        referenceRgb[0] = 0; referenceInputs.removeAll(); hierarchyMembers[1] = 0
        XCTAssertEqual(try referenceBuilder.finish(), referenceAccepted)
        XCTAssertNotEqual(try ProgramWireBuilderV3().compose([]).finish(),
            try ProgramWireBuilderV3().compose([], options: ProgramWireComposeOptionsV3(reference: [])).finish())
        XCTAssertNotEqual(try ProgramWireBuilderV3().colorTarget(2, anchor: [1, 2, 3], options: ProgramWireColorOptionsV3(referenceAppearance: 0)).finish(),
            try ProgramWireBuilderV3().colorTarget(2, anchor: [1, 2, 3]).finish())
    }

    func testV3OwnsAcceptedArraysAndCanonicalizesAllNegativeZeros() throws {
        var rgb: [UInt8] = [1, 2, 3], curve = [[0.0, 0.0], [1.0, 1.0]]
        let builder = try ProgramWireBuilderV3().colorTarget(21, anchor: rgb,
            options: ProgramWireColorOptionsV3(tone: ProgramWireToneV3(from: 31, curve: curve)))
        let accepted = try builder.finish()
        rgb[0] = 99; curve[1][1] = 0.5
        XCTAssertEqual(try builder.finish(), accepted)
        func zero(_ value: Double) throws -> Data {
            try ProgramWireBuilderV3().colorTarget(21, anchor: [1, 2, 3],
                options: ProgramWireColorOptionsV3(identity: ProgramWireColorIdentityV3(maxHueDeviation: value,
                    chroma: [value, 1], lightness: [value, 1]), maxChange: value,
                    tone: ProgramWireToneV3(from: 31, curve: [[value, value], [1, 1]])))
                .computedTarget(22, domain: .gray(lower: 0, upper: 255), anchor: [1, 2, 3], maxDelta: value)
                .visibleSeparationHard(81, occurrence: 61, minimum: value, maximum: value)
                .visiblePairSeparationHard(82, left: 61, right: 62, minimum: value, maximum: value).finish()
        }
        XCTAssertEqual(try zero(-0.0), try zero(0.0))
    }
}
