import LabColors
import XCTest
#if canImport(CoreGraphics)
import CoreGraphics
#endif

private final class UnexpectedColorInstall: ColorUpdateHost {
    func accept(frame: ColorFrame) throws -> Bool {
        XCTFail("An unusable frame reached the installer")
        return true
    }
}

final class ColorSystemTests: XCTestCase {
    func testSharedGradientWitnessNamesTheExactRegion() throws {
        func gray(_ value: UInt8) -> ProgramRgb8 { ProgramRgb8(red: value, green: value, blue: value) }
        func gradient(_ stops: [(Double, UInt8)]) -> ColorGradient {
            ColorGradient(stops: stops.map { ProgramGradientStop(at: $0.0, color: gray($0.1)) }, coordinate: "x")
        }
        let c = colors(), ink = try c.fixed(name: "mark", anchor: gray(0))
        let fade = try c.opacity(name: "fade", reference: 0)
        let left = try ink.on(surface: c.surface(name: "left"), opacity: fade)
        let right = try ink.on(surface: c.surface(name: "right"), opacity: 0)
        try c.separate(left: left, right: right, minimum: 0.001, maximum: 2)
        let material = ColorMaterialField(coordinate: "k", direct: [fade])
        let program = try c.compile(outputs: [right], materialField: material)
        let fields = ["left": gradient([(0, 66), (1, 65)]),
                      "right": gradient([(0, 65), (Double.leastNonzeroMagnitude, 65), (1, 66)])]
        let frame = try program.resolve(gradients: fields)
        let violation = try XCTUnwrap(frame.fieldViolations(application: right).first { $0.materialByte == 0 })
        XCTAssertEqual(violation.sharedRegion, .between(
            lower: .init(input: "left", segmentIndex: 0, numerator: 1, denominator: 2),
            upper: .init(input: "right", segmentIndex: 1, numerator: 1, denominator: 2)))
    }

    func testDeclaredTransitionRetainsTheAcceptedOutlineAfterAnInteriorConflict() throws {
        func rgb(_ r: UInt8, _ g: UInt8, _ b: UInt8) -> ProgramRgb8 { ProgramRgb8(red: r, green: g, blue: b) }
        let c = colors(), outgoing = try c.opacity(name: "outgoing", reference: 1)
        let incoming = try c.opacity(name: "incoming", reference: 0)
        let first = try c.fixed(name: "placeholder", anchor: rgb(241, 245, 249))
            .on(surface: c.surface(name: "matte"), opacity: outgoing)
        let photo = try c.fixed(name: "photo", anchor: rgb(255, 247, 237)).on(surface: first.surface(), opacity: incoming)
        let outline = try c.fixed(name: "outline", anchor: rgb(8, 32, 56)).on(surface: photo.surface())
        try c.separate(left: outline, right: photo, minimum: 0.09, maximum: 2)
        let transition = ColorMaterialField(coordinate: "load", direct: [incoming], complement: [outgoing])
        let program = try c.compile(outputs: [outline], materialField: transition)
        let context = ["matte": rgb(18, 18, 18)]
        let original = try program.resolve(surfaces: context)
        XCTAssertEqual(original.materialCoordinate(), "load")
        XCTAssertEqual(try original.paint(application: outline)?.rgb, rgb(8, 32, 56))
        let update = try program.resolveWith(surfaces: context, anchors: ["outline": rgb(141, 187, 206)],
                                             host: UnexpectedColorInstall())
        XCTAssertFalse(update.accepted)
        XCTAssertEqual(update.frame.state(), "unsatisfied")
        let violation = try XCTUnwrap(update.frame.violations(application: outline).first)
        XCTAssertEqual(violation.requirement, .pairSeparation)
        guard case let .hardConstraint(_, byte, _, _) = violation.detail else { return XCTFail("expected a material byte") }
        XCTAssertTrue((56...184).contains(byte))
        XCTAssertEqual(try program.resolve(surfaces: context).paint(application: outline)?.rgb, rgb(8, 32, 56))
        let gradient = ColorGradient(stops: [ProgramGradientStop(at: 0, color: rgb(16, 16, 16)),
                                             ProgramGradientStop(at: 1, color: rgb(20, 20, 20))], coordinate: "position")
        let fields = ["matte": gradient]
        let initial = try program.resolve(gradients: fields)
        XCTAssertEqual(initial.state(), "modeled")
        XCTAssertEqual(try initial.snapshot().gradientAssessment()?.rendering, "unknown")
        let failure = try program.resolveWith(gradients: fields, anchors: ["outline": rgb(141, 187, 206)],
                                              host: UnexpectedColorInstall())
        XCTAssertFalse(failure.accepted)
        let locations = try failure.frame.fieldViolations(application: outline)
        // Nearest emitted RGB to the outline at each gray, including both
        // fading layers. Check the coordinates, not just the number of rows.
        let phases: [UInt8: ClosedRange<UInt8>] = [16: 56...185, 17: 56...185, 18: 56...184,
                                                   19: 56...183, 20: 58...183]
        XCTAssertEqual(locations.count, phases.values.reduce(0) { $0 + $1.count })
        for (gray, expected) in phases {
            let matches = locations.filter { $0.gradients["matte"]?.local.nominal == rgb(gray, gray, gray) }
            XCTAssertEqual(matches.compactMap(\.materialByte).sorted(), Array(expected), "matte \(gray)")
        }
        XCTAssertEqual(try program.resolve(gradients: fields).paint(application: outline)?.rgb, rgb(8, 32, 56))
    }

    func testEarlyGradientRechecksTheAcceptedPigmentBeforeUpdating() throws {
        func rgb(_ r: UInt8, _ g: UInt8, _ b: UInt8) -> ProgramRgb8 { ProgramRgb8(red: r, green: g, blue: b) }
        func band(_ low: UInt8) -> [String: ColorGradient] {
            let high = low + 2
            return ["matte": ColorGradient(stops: [.init(at: 0, color: rgb(low,low,low)),
                                                    .init(at: 1, color: rgb(high,high,high))], coordinate: "x")]
        }
        let c = colors(), out = try c.opacity(name: "out", reference: 1), incoming = try c.opacity(name: "in", reference: 0)
        let bottom = try c.fixed(name: "placeholder", anchor: rgb(241,245,249)).on(surface: c.surface(name: "matte"), opacity: out)
        let top = try c.fixed(name: "photo", anchor: rgb(255,247,237)).on(surface: bottom.surface(), opacity: incoming)
        let paint = try c.role(name: "stroke", anchor: rgb(141,187,206), options: .init(maxHueDeviation: 6,
            chroma: .init(minimum: 0.045, maximum: 0.07), prefer: .hueAndChroma))
        let mark = try paint.on(surface: top.surface())
        try c.separate(left: mark, right: top, minimum: 0.09, maximum: 2)
        let program = try c.compile(outputs: [mark], materialField: .init(coordinate: "load", direct: [incoming], complement: [out]))
        let expected = try fixture().materialOutline
        func outline(_ key: String) throws -> ProgramRgb8 {
            let channels = try XCTUnwrap(expected[key])
            return rgb(channels[0], channels[1], channels[2])
        }
        let original = try program.resolve(gradients: band(18))
        XCTAssertEqual(try original.paint(application: mark)?.rgb, try outline("dark"))
        let early = try program.resolve(gradients: band(60), priority: .firstFrame)
        XCTAssertEqual(early.state(), "modeled")
        XCTAssertEqual(try early.copyPaints(), [try XCTUnwrap(early.paint(application: mark))])
        XCTAssertEqual(try early.paint(application: mark)?.rgb, try outline("lighterBand"))
        XCTAssertEqual(try program.resolve(gradients: band(60)).paint(application: mark)?.rgb, try outline("lighterBand"))
        _ = try program.resolve(gradients: band(18))
        let darker = try program.resolve(gradients: band(15), priority: .firstFrame)
        XCTAssertEqual(darker.state(), "modeled")
        XCTAssertNotEqual(try darker.paint(application: mark), try original.paint(application: mark))
        let blue = try program.resolve(gradients: band(15), anchors: ["stroke": rgb(0,85,255)], priority: .firstFrame)
        XCTAssertEqual(blue.state(), "modeled")
        XCTAssertEqual(try blue.paint(application: mark)?.rgb, try outline("blueOnDark"))
        XCTAssertEqual(try program.resolve(gradients: band(15)).paint(application: mark), try blue.paint(application: mark))
    }

    func testChangedAnchorsAreRetainedOnlyAfterTheWholeFrameIsAccepted() throws {
        func gray(_ value: UInt8) -> ProgramRgb8 { ProgramRgb8(red: value, green: value, blue: value) }
        let c = colors(), page = try c.surface(name: "page"), context = ["page": gray(255)]
        let dark = try c.fixed(name: "dark", anchor: gray(32)).on(surface: page)
        let light = try c.fixed(name: "light", anchor: gray(120)).on(surface: page)
        try c.orderByLightness([dark, light])
        let p = try c.compile(outputs: [dark, light])
        let ready = try p.resolve(surfaces: context, anchors: ["dark": gray(70)])
        XCTAssertEqual(try ready.paint(application: dark)?.rgb, gray(70))
        let refused = try p.resolveWith(surfaces: context, anchors: ["dark": gray(120)], host: UnexpectedColorInstall())
        XCTAssertFalse(refused.accepted)
        XCTAssertEqual(refused.frame.state(), "unsatisfied")
        XCTAssertEqual(try p.resolve(surfaces: context).paint(application: dark)?.rgb, gray(70))
    }

    func testReferenceRelationsKeepTheOriginalRequirementsDuringAnchorEdits() throws {
        func gray(_ value: UInt8) -> ProgramRgb8 { .init(red: value, green: value, blue: value) }
        let reference = ["page": gray(255)]
        for hierarchy in [false, true] {
            for stable in [false, true] {
                let c = stable ? colorsWithStableRelations(reference: reference) : colors(reference: reference)
                let page = try c.surface(name: "page")
                let strong = try c.fixed(name: "strong", anchor: gray(32)).on(surface: page)
                let weak = try c.fixed(name: "weak", anchor: gray(120)).on(surface: page)
                if hierarchy { try c.preserveTonalHierarchy(uses: [strong, weak]) }
                else { try c.separate(left: strong, right: weak) }
                let program = try c.compile(outputs: [strong])
                XCTAssertEqual(try program.resolve(surfaces: reference).state(), "ready")
                let edits = ["strong": gray(hierarchy ? 80 : 120)]
                if stable {
                    let attempt = try program.resolveWith(surfaces: reference, anchors: edits, host: UnexpectedColorInstall())
                    XCTAssertFalse(attempt.accepted)
                    XCTAssertEqual(attempt.frame.state(), "unsatisfied")
                    XCTAssertEqual(try attempt.frame.violations(application: strong).first?.requirement,
                                   hierarchy ? .tonalHierarchy : .pairSeparation)
                    XCTAssertEqual(try program.resolve(surfaces: reference).paint(application: strong)?.rgb, gray(32))
                } else {
                    let frame = try program.resolve(surfaces: reference, anchors: edits)
                    XCTAssertEqual(frame.state(), "ready")
                    XCTAssertEqual(try frame.paint(application: strong)?.rgb, edits["strong"])
                }
            }
        }
    }

    func testDerivedCharacterFollowsTheEditedPigmentAndCanBeReapplied() throws {
        let white = ProgramRgb8(red: 255, green: 255, blue: 255)
        let red = ProgramRgb8(red: 255, green: 59, blue: 48)
        let green = ProgramRgb8(red: 52, green: 199, blue: 89)
        let reference = ["page": white], c = colorsWithStableRelations(reference: reference)
        let page = try c.surface(name: "page"), role = try c.fixed(name: "brand", anchor: red)
        XCTAssertThrowsError(try role.withCharacter(strength: .nan))
        let fill = try role.on(surface: page)
        let alpha = try c.opacity(name: "label-alpha", reference: 1)
        let label = try role.withCharacter(strength: 0.12, at: .init(red: 16, green: 16, blue: 18))
            .on(surface: fill.surface(), opacity: alpha, contrast: .sc143TextDefault)
        let repeated = try c.reapply(application: label, surface: page)
        let program = try c.compile(outputs: [fill, label, repeated])
        let original = try program.resolve(surfaces: reference, opacities: ["label-alpha": 1])
        let revised = try program.resolve(surfaces: reference, anchors: ["brand": green], opacities: ["label-alpha": 1])
        for (frame, pigment) in [(original, red), (revised, green)] {
            XCTAssertEqual(frame.state(), "ready")
            XCTAssertEqual(try frame.paint(application: fill)?.rgb, pigment)
            let ink = try XCTUnwrap(frame.paint(application: label))
            XCTAssertEqual(ink, try frame.paint(application: repeated))
            XCTAssertEqual(ink.opacity, 1)
            if pigment == red { XCTAssertGreaterThan(ink.rgb.red, ink.rgb.green) }
            else { XCTAssertGreaterThan(ink.rgb.green, ink.rgb.red) }
        }
    }

    func testSelectedSeparatorMaterialFollowsBothApplications() throws {
        func gray(_ code: UInt8) -> ProgramRgb8 { ProgramRgb8(red: code, green: code, blue: code) }
        let c = colors(reference: ["page": gray(255), "card": gray(128)])
        let page = try c.surface(name: "page"), card = try c.surface(name: "card")
        let ink = try c.role(name: "ink", anchor: gray(0), options: .init(neutral: true, maxChange: 0))
        let mark = try ink.on(surface: page, opacity: c.opacity(fromByte: 38, throughByte: 255))
        let repeated = try c.reapply(application: mark, surface: card)
        let backing = try c.fixed(name: "clear", anchor: gray(0)).on(surface: card, opacity: 0)
        try c.separate(left: repeated, right: backing)
        let program = try c.compile(outputs: [mark, repeated])
        let cases: [(UInt8, UInt8, UInt8)] = [(128, 0, 38), (0, 22, 42), (17, 87, 57), (128, 0, 38)]
        for (bg, source, alpha) in cases {
            let frame = try program.resolve(surfaces: ["page": gray(255), "card": gray(bg)])
            let paint = try XCTUnwrap(frame.paint(application: mark))
            XCTAssertEqual(try frame.paint(application: repeated), paint)
            XCTAssertEqual(paint.rgb, gray(source))
            XCTAssertEqual(paint.opacity, Double(alpha) / 255)
        }
        let solid = try c.fixed(name: "black", anchor: gray(0))
        let shape = try c.opacity(name: "shape", reference: 0.6)
        let strength = try c.opacity(preferred: 0, alternatives: [1])
        let scaled = try solid.on(surface: page, opacity: [shape, strength], contrast: .sc143TextDefault)
        let inherited = try c.reapply(application: scaled, surface: card)
        let changed = try c.reapply(application: scaled, surface: page, opacity: [shape, shape])
        let scaledFrame = try c.compile(outputs: [scaled, inherited, changed])
            .resolve(surfaces: ["page": gray(255), "card": gray(128)], opacities: ["shape": 0.8])
        XCTAssertEqual(try scaledFrame.paint(application: scaled)?.opacity, 0.8)
        XCTAssertEqual(try scaledFrame.paint(application: inherited), try scaledFrame.paint(application: scaled))
        XCTAssertEqual(try scaledFrame.paint(application: changed)?.opacity, 0.8 * 0.8)
        let label = try solid.on(surface: page, opacity: c.opacity(preferred: 0.1, alternatives: [0.90123, 1]),
                                 contrast: .sc143TextDefault)
        let local = try c.reapply(application: label, surface: page, opacity: 0.25)
        let frame = try c.compile(outputs: [label, local]).resolve(surfaces: ["page": gray(255)])
        XCTAssertEqual(try frame.paint(application: label)?.opacity, 0.90123)
        XCTAssertEqual(try frame.paint(application: local)?.opacity, 0.25)
    }

    func testAmbiguousOpacityIsRefusedButAReadableFirstFrameIsAccepted() throws {
        func gray(_ value: UInt8) -> ProgramRgb8 { ProgramRgb8(red: value, green: value, blue: value) }
        let c = colors(), paper = try c.surface(name: "paper"), white = ["paper": gray(255)]
        let ink = try c.fixed(name: "ink", anchor: gray(0))
        let first = try c.opacity(preferred: 0.5, alternatives: [1])
        let second = try c.opacity(preferred: 0.5, alternatives: [1])
        let bottom = try ink.on(surface: paper, opacity: first)
        let top = try ink.on(surface: bottom.surface(), opacity: second, contrast: .sc143TextDefault)
        let layered = try c.compile(outputs: [bottom, top]).resolve(surfaces: white)
        XCTAssertEqual(layered.state(), "ready")
        XCTAssertNil(layered.reason())
        XCTAssertEqual(try layered.paint(application: bottom)?.opacity, 0.5)
        XCTAssertEqual(try layered.paint(application: top)?.opacity, 1)

        let parallel = try ink.on(surface: paper, opacity: second)
        try c.separate(left: bottom, right: parallel, minimum: 0.05, maximum: 2)
        for outputs in [[bottom, parallel], [bottom], [parallel]] {
            let ambiguous = try c.compile(outputs: outputs).resolve(surfaces: white)
            XCTAssertEqual(ambiguous.state(), "incomplete")
            XCTAssertEqual(ambiguous.reason(), "ambiguous-preference")
            XCTAssertEqual(ambiguous.reason(), ambiguous.snapshot().reason())
            XCTAssertNil(try ambiguous.paint(application: outputs[0]))
            XCTAssertTrue(try ambiguous.violations().isEmpty)
        }

        let text = try c.role(name: "text", anchor: gray(102)).on(surface: paper, opacity: 0.98, contrast: .sc143TextDefault)
        let program = try c.compile(outputs: [text])
        _ = try program.resolve(surfaces: white, priority: .firstFrame)
        let context = ["paper": gray(102)]
        let early = try program.resolve(surfaces: context, priority: .firstFrame)
        XCTAssertEqual(early.state(), "ready")
        XCTAssertEqual(try early.paint(application: text)?.rgb, gray(234))
        XCTAssertEqual(try program.resolve(surfaces: context).paint(application: text), try early.paint(application: text))
    }

    func testDistinctMaterialRolesWithIncomparableRanksHaveNoQualityPaint() throws {
        let c = colors(), base = try c.surface(name: "backdrop")
        let cyan = try c.fixed(name: "cyan", anchor: .init(red: 0, green: 65, blue: 88))
            .on(surface: base, opacity: c.opacity(preferred: 0.12, alternatives: [0.4, 0.85, 1]))
        let rose = try c.fixed(name: "rose", anchor: .init(red: 89, green: 16, blue: 82))
            .on(surface: base, opacity: c.opacity(preferred: 0.15, alternatives: [0.5, 0.91]))
        let yellow = try c.fixed(name: "yellow", anchor: .init(red: 255, green: 217, blue: 64))
            .on(surface: cyan.surface(), opacity: c.opacity(preferred: 0.09, alternatives: [0.6, 0.8, 1]))
        try c.separate(left: cyan, right: rose, minimum: 0.07, maximum: 0.4)
        try c.separate(left: rose, right: yellow, minimum: 0.13, maximum: 0.53)
        let program = try c.compile(outputs: [cyan, rose, yellow])
        let context = ["backdrop": ProgramRgb8(red: 255, green: 255, blue: 255)]
        _ = try program.resolve(surfaces: context, priority: .firstFrame)
        let quality = try program.resolve(surfaces: context)
        XCTAssertEqual(quality.reason(), "ambiguous-preference")
        XCTAssertNil(try quality.paint(application: yellow))
    }

    func testFirstFrameAndRefinementShareTheProgramAndObservedOpacity() throws {
        let anchor = ProgramRgb8(red: 128, green: 0, blue: 38)
        let c = colors(reference: ["map": ProgramRgb8(red: 255, green: 255, blue: 255)])
        let color = try c.role(name: "ink", anchor: anchor)
        let use = try color.on(surface: c.surface(name: "map"), opacity: c.opacity(name: "alpha", reference: 0.7), tone: .reference)
        let program = try c.compile(outputs: [use])
        let context = ["map": ProgramRgb8(red: 112, green: 112, blue: 112)]
        let alpha = ["alpha": 0.7]
        let early = try program.resolve(surfaces: context, opacities: alpha, priority: .firstFrame)
        XCTAssertEqual(early.state(), "ready")
        let refined = try program.resolve(surfaces: context, opacities: alpha)
        let saved = try XCTUnwrap(early.paint(application: use))
        let paint = try XCTUnwrap(refined.paint(application: use))
        XCTAssertEqual(saved, paint)
        XCTAssertEqual(saved.opacity, 0.7)
        XCTAssertEqual(paint.rgb, ProgramRgb8(red: 183, green: 66, blue: 100))
        let redisplayed = try program.resolve(surfaces: context, opacities: alpha, priority: .firstFrame)
        XCTAssertEqual(try redisplayed.paint(application: use), paint)
    }

    func testRoleLightnessBoundsApplyToEverySurface() throws {
        func gray(_ code: UInt8) -> ProgramRgb8 { ProgramRgb8(red: code, green: code, blue: code) }
        let c = colors()
        let ink = try c.role(name: "ink", anchor: gray(250), options: .init(
            neutral: true, lightness: ColorRange(minimum: 0.416, maximum: 0.417)))
        let uses = try ["page", "card"].map { try ink.on(surface: c.surface(name: $0)) }
        let program = try c.compile(outputs: uses)
        let frame = try program.resolve(surfaces: ["page": gray(240), "card": gray(48)])
        for application in uses {
            XCTAssertEqual(try frame.paint(application: application)?.rgb, gray(76))
        }
    }

    func testLightnessOrderUsesVisibleApplicationsOnTheirOwnSurfaces() throws {
        func gray(_ code: UInt8) -> ProgramRgb8 { ProgramRgb8(red: code, green: code, blue: code) }
        for allowTies in [false, true] {
            let c = colors()
            let clear = try c.fixed(name: "clear", anchor: gray(0))
            let uses = try ["low", "middle", "high"].map { name in
                try clear.on(surface: c.surface(name: name), opacity: 0)
            }
            if allowTies {
                try c.orderByLightness(uses, allowTies: true)
            } else {
                try c.orderByLightness(uses)
            }
            let program = try c.compile(outputs: [uses[0]])
            let ordered = try program.resolve(surfaces: ["low": gray(0), "middle": gray(128), "high": gray(255)])
            let cells = try XCTUnwrap(ordered.snapshot().assessmentReport()).cells
            var endpoints = [[UInt8]]()
            for cell in cells {
                if case let .visibleLightnessOrder(verdict, darker, lighter, delta, lower, upper, ties) = cell.assessment {
                    XCTAssertEqual(verdict, .pass)
                    XCTAssertEqual(ties, allowTies)
                    XCTAssertGreaterThan(delta, 0)
                    XCTAssertEqual(lower, delta)
                    XCTAssertEqual(upper, delta)
                    endpoints.append([darker.red, lighter.red])
                }
            }
            XCTAssertEqual(endpoints, [[0, 128], [128, 255]])
            let tied = try program.resolve(surfaces: ["low": gray(0), "middle": gray(128), "high": gray(128)])
            XCTAssertEqual(tied.state(), allowTies ? "ready" : "unsatisfied")
            if !allowTies {
                let issues = try tied.violations(application: uses[1])
                XCTAssertEqual(issues.count, 1)
                let issue = try XCTUnwrap(issues.first)
                XCTAssertEqual(issue.requirement, .lightnessOrder)
                XCTAssertEqual(issue.participants.map { $0.backdrop }, [["middle"], ["high"]])
                XCTAssertTrue(try tied.violations(application: uses[0]).isEmpty)
            }
        }
    }

    func testReferencePairSeparationReportsTheRequiredDistance() throws {
        let white = ProgramRgb8(red: 255, green: 255, blue: 255)
        let black = ProgramRgb8(red: 0, green: 0, blue: 0)
        let reference = ["page": white, "rail": black]
        let c = colors(reference: reference)
        let transparent = try c.fixed(name: "clear", anchor: black)
        let left = try transparent.on(surface: c.surface(name: "page"), opacity: 0)
        let right = try transparent.on(surface: c.surface(name: "rail"), opacity: 0)
        try c.separate(left: left, right: right)
        try c.separate(left: left, right: right, minimum: 0.25, maximum: 2)
        try c.separate(left: right, right: left)
        let program = try c.compile(outputs: [left])
        let runtime = try compileProgramWire(bytes: bytes(fixtureV3().mixedPairSeparations), streamId: 1)
        let baseline = try runtime.updateObserved(revision: 1, scenarioIds: [1], surfaces: Data([255, 255, 255, 0, 0, 0]), surfaceCount: 2)
        let expected = try XCTUnwrap(baseline.assessmentReport()).cells
        let ready = try program.resolve(surfaces: reference)
        XCTAssertEqual(try ready.snapshot().assessmentReport()?.cells, expected)
        let failed = try program.resolve(surfaces: ["page": white, "rail": white])
        let issues = try failed.violations(application: right)
        XCTAssertFalse(issues.isEmpty)
        for issue in issues {
            guard case let .hardConstraint(id, _, _, _) = issue.detail,
                  let cell = expected.first(where: { $0.constraintId == id }),
                  case let .visiblePairSeparation(_, _, _, _, _, _, minimum, maximum) = cell.assessment else {
                return XCTFail("expected the reference pair diagnostic")
            }
            let range = try XCTUnwrap(failed.snapshot().pairSeparationRange(constraintId: id))
            XCTAssertEqual(range.minimum, minimum)
            XCTAssertEqual(range.maximum, maximum)
        }
    }

    #if canImport(CoreGraphics)
    func testSharedInkStaysNeutralAndReadableInTheRenderedLabel() throws {
        let black = ProgramRgb8(red: 0, green: 0, blue: 0)
        let white = ProgramRgb8(red: 255, green: 255, blue: 255)
        let c = colors()
        let ink = try c.role(name: "ink", anchor: black, neutral: true)
        let coverage = try c.opacity(name: "coverage", reference: 0)
        let strength = try c.opacity(name: "strength", reference: 1)
        let film = try ink.on(surface: c.surface(name: "paper"), opacity: coverage)
        let label = try c.reapply(application: film, surface: c.surface(name: "panel"),
                                  opacity: strength, contrast: .sc143TextDefault)
        let program = try c.compile(outputs: [film, label])

        let srgb = try XCTUnwrap(CGColorSpace(name: CGColorSpace.sRGB))
        let format = CGBitmapInfo.byteOrder32Big.rawValue | CGImageAlphaInfo.premultipliedLast.rawValue
        let bitmap = try XCTUnwrap(CGContext(data: nil, width: 1, height: 1, bitsPerComponent: 8,
                                             bytesPerRow: 4, space: srgb, bitmapInfo: format))
        let pixel = CGRect(x: 0, y: 0, width: 1, height: 1)
        let backdrop = try XCTUnwrap(CGColor(colorSpace: srgb, components: [0, 0, 0, 1]))
        for alpha in [1.0, Double(1).nextDown, 0.8, 0.5] {
            let frame = try program.resolve(surfaces: ["paper": white, "panel": black],
                                            opacities: ["coverage": 0.001, "strength": alpha])
            let shared = try XCTUnwrap(frame.paint(application: film))
            let lettering = try XCTUnwrap(frame.paint(application: label))
            XCTAssertEqual(shared.rgb, lettering.rgb)
            XCTAssertEqual(shared.opacity, 0.001)
            XCTAssertEqual(lettering.opacity, alpha)
            let rgb = lettering.rgb
            let components = [rgb.red, rgb.green, rgb.blue].map { CGFloat($0) / 255 }
            let paint = try XCTUnwrap(CGColor(colorSpace: srgb, components: components + [CGFloat(lettering.opacity)]))
            bitmap.setFillColor(backdrop)
            bitmap.fill(pixel)
            bitmap.setFillColor(paint)
            bitmap.fill(pixel)
            let rgba = try XCTUnwrap(bitmap.data).assumingMemoryBound(to: UInt8.self)
            XCTAssertEqual(rgba[3], 255)
            XCTAssertEqual(rgba[0], rgba[1], "Red and green differ at opacity \(alpha)")
            XCTAssertEqual(rgba[1], rgba[2], "Green and blue differ at opacity \(alpha)")
            // 117 is the first neutral sRGB8 code reaching WCAG 4.5:1 on black.
            XCTAssertGreaterThanOrEqual(rgba[0], 117, "Rendered text contrast at opacity \(alpha)")
        }
    }
    #endif

    func testMaterialOpacitiesUpdateAndRejectOneWholeFrame() throws {
        let white = ProgramRgb8(red: 255, green: 255, blue: 255)
        let c = colors(reference: ["paper": white])
        let paper = try c.surface(name: "paper")
        let ink = try c.fixed(name: "ink", anchor: ProgramRgb8(red: 0, green: 0, blue: 0))
        let strength = try c.opacity(name: "secondary", reference: 1)
        let density = try c.opacity(name: "film", reference: 0.6)
        let title = try ink.on(surface: paper, opacity: strength, contrast: .sc143TextDefault)
        let film = try c.reapply(application: title, surface: paper, opacity: density)
        let echo = try c.reapply(application: film, surface: paper)
        let program = try c.compile(outputs: [title, film, echo])
        let surfaces = ["paper": white], current = ["secondary": 0.95, "film": 0.3]
        let old = try program.resolve(surfaces: surfaces, opacities: current)
        XCTAssertEqual(old.state(), "ready")
        XCTAssertEqual(try old.paint(application: title)?.opacity, 0.95)
        XCTAssertEqual(try old.paint(application: film)?.opacity, 0.3)
        XCTAssertEqual(try old.paint(application: echo)?.opacity, 0.3)
        let failed = try program.resolveWith(surfaces: surfaces, opacities: ["secondary": 0, "film": 1],
                                             host: UnexpectedColorInstall())
        XCTAssertFalse(failed.accepted)
        XCTAssertEqual(failed.frame.state(), "unsatisfied")
        XCTAssertEqual(try failed.frame.violations(application: title).first?.requirement, .contrast)
        let restored = try program.resolve(surfaces: surfaces, opacities: current)
        XCTAssertEqual(restored.snapshot().revision(), old.snapshot().revision() + 1)
        XCTAssertEqual(try restored.paint(application: title), try old.paint(application: title))
        XCTAssertEqual(try restored.paint(application: film), try old.paint(application: film))
        let missing = try program.resolve(surfaces: surfaces, opacities: ["secondary": 1])
        XCTAssertEqual(missing.missingInputs(), ["film"])
        XCTAssertEqual(try old.paint(application: echo)?.opacity, 0.3)
    }

    func testReferenceToneFollowsItsOwnTranslucentSample() throws {
        let white = ProgramRgb8(red: 255, green: 255, blue: 255)
        let gray = ProgramRgb8(red: 128, green: 128, blue: 128)
        let c = colors(reference: ["paper": white])
        let paper = try c.surface(name: "paper")
        let ink = try c.role(name: "ink", anchor: .init(red: 100, green: 100, blue: 100), neutral: true)
        let constant = try ink.on(surface: paper, opacity: 0.5, tone: .reference)
        let managed = try ink.on(surface: paper, opacity: c.opacity(name: "alpha", reference: 0.5), tone: .reference)
        let frame = try c.compile(outputs: [constant, managed]).resolve(surfaces: ["paper": gray], opacities: ["alpha": 0.5])
        let first = try XCTUnwrap(frame.paint(application: constant))
        XCTAssertEqual(first, try frame.paint(application: managed))
        XCTAssertLessThanOrEqual(abs((Int(first.rgb.red) + 129) / 2 - 178), 2)
    }

    func testExplicitToneReportsTheRolePreferenceAndObservedColors() throws {
        let white = ProgramRgb8(red: 255, green: 255, blue: 255)
        let dark = ProgramRgb8(red: 36, green: 37, blue: 36)
        let anchor = ProgramRgb8(red: 110, green: 20, blue: 76)
        let c = colors(reference: ["surface": white])
        let ink = try c.role(name: "ink", anchor: anchor, prefer: .hueAndChroma)
        let tone = ColorToneCurve(stops: [0.0, 1.0].map {
            ColorToneStop(input: .lightness(value: $0), desired: .lightness(value: 0.9))
        })
        let use = try ink.on(surface: c.surface(name: "surface"), tone: tone)
        let frame = try c.compile(outputs: [use]).resolve(surfaces: ["surface": dark])
        let snapshot = frame.snapshot()
        let selections = try XCTUnwrap(snapshot.referenceSelections())
        XCTAssertEqual(selections.count, 1)
        let report = try XCTUnwrap(selections.first)
        XCTAssertEqual(snapshot.referencePrefersHueChroma(targetId: report.targetId), true)
        XCTAssertEqual(report.preference, .explicitTone)
        XCTAssertNil(report.capacity)
        let observed = try XCTUnwrap(report.cases.first)
        XCTAssertEqual(observed.referenceVisible, anchor)
        XCTAssertEqual(observed.actualBackdrop, dark)
        XCTAssertEqual(observed.actualVisible, try frame.paint(application: use)?.rgb)
    }

    func testRoleKeepsItsHalfOpaquePaintAcrossLightAndDarkPaper() throws {
        func rgb(_ r: UInt8, _ g: UInt8, _ b: UInt8) -> ProgramRgb8 {
            ProgramRgb8(red: r, green: g, blue: b)
        }
        let white = rgb(255, 255, 255)
        let navy = rgb(31, 45, 92)
        let c = colors(reference: ["paper": white])
        let ink = try c.role(name: "ink", anchor: navy, prefer: .hueAndChroma)
        let film = try ink.on(surface: c.surface(name: "paper"), opacity: 0.5)
        let program = try c.compile(outputs: [film])
        for (paper, expected) in [(rgb(248, 244, 240), rgb(28, 42, 89)),
                                  (rgb(21, 22, 23), rgb(150, 171, 228)), (white, navy)] {
            let frame = try program.resolve(surfaces: ["paper": paper])
            XCTAssertEqual(frame.state(), "ready")
            let paint = try XCTUnwrap(frame.paint(application: film))
            XCTAssertEqual(paint.opacity, 0.5)
            XCTAssertEqual(paint.rgb, expected)
        }
    }

    func testPlacedUsesRetainTheirOwnCoordinatesOnARejectedFrame() throws {
        let c = colors()
        let paper = try c.surface(name: "paper")
        let clear = try c.fixed(name: "clear", anchor: ProgramRgb8(red: 0, green: 0, blue: 0))
        let left = try clear.on(surface: paper, opacity: 0)
        let right = try clear.on(surface: paper, opacity: 0)
        try c.separate(left: left, right: right, minimum: 0.5, maximum: 2)
        let program = try c.compile(outputs: [left, right])
        let grid = try ColorPixelGrid(x: 3, y: -2, width: 4, height: 1)
        let capture = try grid.rgba8(bytes: Data([UInt8(0), 255, 0, 255].flatMap { [$0,$0,$0,255] }))
        let a = try grid.mask(bytes: Data([255, 255, 0, 0]))
        let axis = a.correspondence()
        let first = try left.at(area: a.onAxis(axis: axis))
        let reversed = try grid.points(points: [ColorDevicePixel(x: 6,y: -2), ColorDevicePixel(x: 5,y: -2)])
        let good = try grid.scene(planes: ["paper": capture], placements: [first, right.at(area: reversed.onAxis(axis: axis))])
        let accepted = try program.resolveScene(scene: good, priority: .firstFrame)
        XCTAssertEqual(accepted.state(), "ready")
        let same = try grid.rectangle(x: 5, y: -2, width: 2, height: 1).onAxis(axis: axis)
        let bad = try grid.scene(planes: ["paper": capture], placements: [first, right.at(area: same)])
        let rejected = try program.resolveSceneWith(scene: bad, host: UnexpectedColorInstall())
        XCTAssertFalse(rejected.accepted)
        let violations = try rejected.frame.placedPixelViolations(application: right)
        XCTAssertFalse(violations.isEmpty)
        for violation in violations {
            let p = try XCTUnwrap(violation.pixels.first { $0.application.sameAs(other: left) }).pixel
            let q = try XCTUnwrap(violation.pixels.first { $0.application.sameAs(other: right) }).pixel
            XCTAssertTrue((3...4).contains(p.x))
            XCTAssertEqual(p.y, -2)
            XCTAssertEqual(q, ColorDevicePixel(x: p.x + 2, y: -2))
        }
        XCTAssertEqual(accepted.locatedPixelRegion()?.origin, ColorDevicePixel(x: 3, y: -2))
        XCTAssertNotNil(try accepted.paint(application: left))
        XCTAssertEqual(try program.resolveScene(scene: good).snapshot().revision(), 2)
        let whole = try grid.scene(planes: ["paper": capture], placements: [])
        let result = try program.resolveSceneWith(scene: whole, priority: .quality, host: UnexpectedColorInstall())
        XCTAssertFalse(result.accepted)
        XCTAssertEqual(result.frame.state(), "unsatisfied")
        XCTAssertEqual(result.frame.observedPixelRegion()?.origin, ColorDevicePixel(x: 3, y: -2))
    }

    func testRegisteredPixelsSelectOnTheSameDeviceSample() throws {
        func rgba(_ values: [UInt8]) -> Data { Data(values.flatMap { [$0, $0, $0, 255] }) }
        let c = colors()
        let ink = try c.fixed(name: "clear", anchor: ProgramRgb8(red: 0, green: 0, blue: 0))
        let left = try ink.on(surface: c.surface(name: "left"), opacity: 0)
        let right = try ink.on(surface: c.surface(name: "right"), opacity: 0)
        try c.separate(left: left, right: right, minimum: 0.5, maximum: 2)
        let program = try c.compile(outputs: [left, right])
        let grid = try ColorPixelGrid(x: -4, y: 7, width: 2, height: 2)
        let a = try grid.rgba8(bytes: rgba([0, 255, 255, 0]))
        let b = try grid.rgba8(bytes: rgba([255, 0, 0, 255]))
        let old = try program.resolvePixels(planes: ["left": a, "right": b])
        XCTAssertEqual(old.state(), "ready")
        let changed = try b.patchRgba8(x: -3, y: 8, width: 1, height: 1, bytes: rgba([0]))
        XCTAssertEqual(try changed.copyRgba8(), rgba([255, 0, 0, 0]))
        XCTAssertEqual(try b.copyRgba8(), rgba([255, 0, 0, 255]))
        let issue = try program.resolvePixelsWith(planes: ["left": a, "right": changed], host: UnexpectedColorInstall())
        XCTAssertFalse(issue.accepted)
        let found = try XCTUnwrap(issue.frame.pixelViolations(application: right).first)
        XCTAssertEqual(found.pixel, ColorDevicePixel(x: -3, y: 8))
        XCTAssertEqual(found.violation.requirement, .pairSeparation)
        XCTAssertEqual(old.observedPixelRegion()?.width, 2)
        XCTAssertNotNil(try old.paint(application: left))
        XCTAssertEqual(try program.resolvePixels(planes: ["left": a, "right": b]).snapshot().revision(), 2)
        let unrelated = try ColorPixelGrid(x: -4, y: 7, width: 2, height: 2)
        let foreign = try unrelated.rgba8(bytes: rgba([255, 0, 0, 255]))
        XCTAssertThrowsError(try program.resolvePixels(planes: ["left": a, "right": foreign]))
    }

    func testConflictNamesOneApplicationAndMissingInputRevokesTheExternalFrame() throws {
        let white = ProgramRgb8(red: 255, green: 255, blue: 255)
        let black = ProgramRgb8(red: 0, green: 0, blue: 0)
        let c = colors()
        let page = try c.surface(name: "page")
        let tray = try c.surface(name: "tray")
        let ink = try c.fixed(name: "legend", anchor: black)
        let body = try ink.on(surface: page, contrast: .sc143TextDefault)
        let label = try ink.on(surface: tray, contrast: .sc143TextLargeScale)
        let program = try c.compile(outputs: [body, label])
        let first = try program.resolve(surfaces: ["page": white, "tray": white])
        let attempt = try program.resolveWith(surfaces: ["page": white, "tray": black], host: UnexpectedColorInstall())
        XCTAssertFalse(attempt.accepted)
        let issue = try XCTUnwrap(attempt.frame.violations().first)
        let use = try XCTUnwrap(issue.participants.first)
        XCTAssertEqual(issue.requirement, .contrast)
        XCTAssertEqual(use.role, "legend")
        XCTAssertEqual(use.backdrop, ["tray"])
        XCTAssertTrue(use.application.sameAs(other: label))
        XCTAssertTrue(try attempt.frame.violations(application: body).isEmpty)
        let lost = try program.resolve(surfaces: ["page": white])
        XCTAssertEqual(lost.state(), "stale")
        XCTAssertEqual(lost.missingInputs(), ["tray"])
        XCTAssertEqual(lost.snapshot().revision(), attempt.frame.snapshot().revision())
        XCTAssertNotNil(try first.paint(application: label))
        XCTAssertNil(try lost.paint(application: label))
        XCTAssertNil(try lost.copyPaints())
    }

    func testLocalApplicationsFollowTheirVisibleSurface() throws {
        func gray(_ v: UInt8) -> ProgramRgb8 { ProgramRgb8(red: v, green: v, blue: v) }
        let day = ["page": gray(255), "rail": gray(0)]
        let night = ["page": gray(0), "rail": gray(255)]
        let c = colors(reference: day)
        let page = try c.surface(name: "page")
        let rail = try c.surface(name: "rail")
        let panel = try c.fixed(name: "glass", anchor: gray(32)).on(surface: rail, opacity: 0.5)
        let ink = try c.role(name: "lettering", anchor: gray(102), neutral: true)
        let body = try ink.on(surface: page, contrast: .sc143TextDefault)
        let tone = ColorToneCurve(stops: [
            ColorToneStop(input: .swatch(color: gray(0)), desired: .swatch(color: gray(240))),
            ColorToneStop(input: .swatch(color: gray(255)), desired: .swatch(color: gray(32)))
        ])
        let label = try ink.on(surface: panel.surface(), contrast: .sc143TextDefault, tone: tone)
        try c.separate(left: body, right: label, minimum: 0.05, maximum: 2)
        let tint = try c.reapply(application: body, surface: rail, opacity: 0.03)
        let outputs = [tint, label, panel, label, body]
        let program = try c.compile(outputs: outputs)
        let light = try program.resolve(surfaces: day)
        let dark = try program.resolve(surfaces: night)
        XCTAssertEqual(light.state(), "ready")
        XCTAssertEqual(dark.state(), "ready")
        for frame in [light, dark] {
            XCTAssertEqual(try frame.copyPaints(), try outputs.map { try XCTUnwrap(frame.paint(application: $0)) })
        }
        XCTAssertEqual(try light.paint(application: panel)?.opacity, 0.5)
        XCTAssertEqual(light.snapshot().outputCount(), 4)
        let firstBody = try XCTUnwrap(light.paint(application: body))
        let firstLabel = try XCTUnwrap(light.paint(application: label))
        let nextBody = try XCTUnwrap(dark.paint(application: body))
        XCTAssertEqual(try dark.paint(application: tint)?.rgb, nextBody.rgb)
        XCTAssertEqual(try dark.paint(application: tint)?.opacity, 0.03)
        XCTAssertNotEqual(firstBody.rgb, firstLabel.rgb)
        XCTAssertNotEqual(firstBody.rgb, nextBody.rgb)
        XCTAssertEqual(try light.paint(application: body), firstBody)
    }
}
