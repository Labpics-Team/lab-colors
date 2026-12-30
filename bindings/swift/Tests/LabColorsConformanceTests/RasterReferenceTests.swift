import Foundation
import XCTest
import LabColors

final class RasterReferenceTests: XCTestCase {
    func testSelectsTheSameWhiteFieldAtOppositeMaterialCoverages() throws {
        let white = ProgramRgb8(red: 255, green: 255, blue: 255)
        let brown = ProgramRgb8(red: 185, green: 122, blue: 87)
        for (pigment, backdrop, preferred) in [(white, brown, 0.0), (brown, white, 1.0)] {
            let system = colors()
            let ink = try system.fixed(name: "pigment", anchor: backdrop)
                .on(surface: system.surface(name: "paper"),
                    opacity: system.opacity(preferred: preferred, alternatives: [1 - preferred]))
            let live = try system.compile(outputs: [ink])
            let program = try live.preview(anchors: ["pigment": pigment])
            let context = ColorCompositionContext(surfaces: ["paper": backdrop], gradients: [:], opacities: [:])
            let draw: @Sendable (ColorMaterialRenderInput) throws -> MaterialRasterImage = { input in
                let paint = try input.paint(application: ink)
                let surface = try XCTUnwrap(input.surface(name: "paper"))
                let rgb = paint.opacity == 0 ? surface : paint.rgb
                return MaterialRasterImage(width: 1, height: 1, rgba: Data([rgb.red, rgb.green, rgb.blue, 255]))
            }
            let scene = try program.preferCleaner(current: context, draw: draw)
            XCTAssertEqual(scene.decision, "outside-model")
            XCTAssertNil(scene.model)
            XCTAssertEqual(try scene.frame.paint(application: ink)?.opacity, preferred)
            let result = try program.preferCleaner(current: context, presentation: .isolatedSwatch, draw: draw)
            XCTAssertEqual(result.decision, "improved")
            XCTAssertEqual(result.model, "skilters-2023-ordinal-srgb8-v1")
            XCTAssertEqual(result.ordinaryRgb, brown)
            XCTAssertEqual(result.selectedRgb, white)
            XCTAssertEqual(result.image?.rgba, Data(repeating: 255, count: 4))
            XCTAssertEqual(try draw(XCTUnwrap(result.rendering)).rgba, result.image?.rgba)
            XCTAssertEqual(try result.frame.paint(application: ink)?.opacity, 1 - preferred)
            let original = try live.resolve(surfaces: ["paper": backdrop])
            XCTAssertEqual(try original.paint(application: ink)?.rgb, backdrop)
        }
    }

    func testReplayableMaterialOnAContinuousGradient() throws {
        let c = colors(), alpha = 1.0 / 1024
        let black = ProgramRgb8(red: 0, green: 0, blue: 0)
        let white = ProgramRgb8(red: 255, green: 255, blue: 255)
        let lower = try c.fixed(name: "white", anchor: white)
            .on(surface: c.surface(name: "ramp"), opacity: c.opacity(name: "exposure", reference: 0))
        let top = try c.reapply(application: lower, surface: lower.surface(),
                                opacity: c.opacity(preferred: alpha, alternatives: [0]))
        let program = try c.compile(outputs: [top])
        let gradient = ColorGradient(stops: [.init(at: 0, color: black), .init(at: 1, color: white)], coordinate: "clock")
        func context(_ exposure: Double) -> ColorCompositionContext {
            .init(surfaces: [:], gradients: ["ramp": gradient], opacities: ["exposure": exposure])
        }
        let result = try program.matchComposition(reference: context(0), current: context(alpha))
        XCTAssertEqual(result.action, "restored")
        XCTAssertEqual(result.fieldRelation, "unavailable")
        XCTAssertEqual(try result.frame.paint(application: top)?.opacity, 0)
        let pass = try XCTUnwrap(result.composition?.first)
        XCTAssertEqual(pass.coats, [.init(rgb: white, opacity: alpha)])
    }

    func testAuthoredMaterialNeedsOnlyTheRenderer() throws {
        let white = ProgramRgb8(red: 255, green: 255, blue: 255)
        let black = ProgramRgb8(red: 0, green: 0, blue: 0)
        let system = colors(reference: ["paper": white])
        let phase = try system.opacity(name: "fade", reference: 0)
        let base = try system.fixed(name: "film", anchor: white)
            .on(surface: system.surface(name: "paper"), opacity: phase)
        let ink = try system.fixed(name: "ink", anchor: black)
            .on(surface: base.surface(), opacity: system.opacity(preferred: 0.5, alternatives: [1]))
        let program = try system.compile(outputs: [ink], materialField: ColorMaterialField(coordinate: "transition", direct: [phase]))
        let draft = try program.preview(anchors: [:])
        let result = try draft.compareMaterialRaster(surfaces: ["paper": white], sameViewingContext: true) { sample, reference, byte in
            let paint = try sample.paint(application: ink)
            XCTAssertEqual(try sample.opacity(handle: phase), Double(byte) / 255)
            let actualFilm = try sample.paint(application: base)
            XCTAssertEqual(actualFilm.rgb, white)
            XCTAssertEqual(actualFilm.opacity, Double(byte) / 255)
            let alpha = paint.opacity * (reference ? 1 : 0.5)
            let level = UInt8((255 * (1 - alpha)).rounded())
            return MaterialRasterImage(width: 1, height: 1, rgba: Data([level, byte, 0, 255]))
        }
        XCTAssertEqual(result.action, "restored")
        XCTAssertEqual(result.fieldRelation, "not-dirtier")
        XCTAssertEqual(try result.frame.paint(application: ink)?.opacity, 1)
        let sampled = try XCTUnwrap(result.rendering).sample(byte: 37)
        XCTAssertEqual(try sampled.paint(application: base).opacity, 37.0 / 255)
    }

    private final class FieldRenderer: MaterialRasterRenderer, MaterialRasterProposals, @unchecked Sendable {
        let trial: ProgramRuntime
        var opacities: [UInt32: Double]
        var referenceReads = [UInt8]()

        init(trial: ProgramRuntime, ordinary: Double) {
            self.trial = trial
            opacities = [0: ordinary]
        }

        func prepare(action: String, opacities ports: [UInt32: Double], slot: UInt32) throws -> MaterialRasterPreparation {
            XCTAssertEqual(action, "try-opacity")
            let frame = try trial.updateObservedWithOpacities(revision: UInt64(slot), scenarioIds: [1],
                surfaces: Data(repeating: 255, count: 3), surfaceCount: 1, opacities: ports)
            XCTAssertEqual(frame.state(), "ready")
            opacities[slot] = try frame.outputOpacity(index: 0)
            return .ready(input: slot)
        }

        func draw(input: UInt32?, byte: UInt8) throws -> MaterialRasterImage {
            if input == nil { referenceReads.append(byte) }
            let alpha = try input.map { try XCTUnwrap(opacities[$0]) }
            let channel = byte == 37 ? UInt8(255 * (1 - (alpha ?? 1))) : 0
            return MaterialRasterImage(width: 1, height: 1, rgba: Data([channel, byte, 0, 255]))
        }
    }

    func testMaterialCoordinateUsesOneRealReferencePerByte() throws {
        func runtime(observed: Bool) throws -> ProgramRuntime {
            let builder = try ProgramWireBuilderV3().source(1, rgb: [0, 0, 0]).fixedTarget(2, source: 1)
                .opacityInput(3, value: 0.5).solidPaint(4, target: 2).opacityPaint(5, source: 4, opacity: 3)
                .surfaceInputPort(6).inputSurface(8, input: 6).pointOccurrence(10, paint: 5, surface: 8).output(13, paint: 5)
            if observed { try builder.compose([], opacities: [3]) }
            else { try builder.compose([], selectedOpacities: [3: .values([1])]) }
            return try compileProgramWire(bytes: builder.finish(), streamId: 1)
        }
        let program = try runtime(observed: false)
        let ordinary = try program.updateObserved(revision: 1, scenarioIds: [1], surfaces: Data(repeating: 255, count: 3), surfaceCount: 1)
        let host = try FieldRenderer(trial: runtime(observed: true), ordinary: ordinary.outputOpacity(index: 0))
        let result = try program.compareMaterialRasters(hasPaints: false, sameView: true, observed: [:], prepare: host, draw: host)
        XCTAssertEqual(result.action, "restored")
        XCTAssertEqual(result.fieldRelation, "not-dirtier")
        XCTAssertEqual(host.opacities[result.input], 1)
        XCTAssertEqual(host.referenceReads, Array(UInt8.min...37) + Array(UInt8.min...UInt8.max))
    }
    func testRestorationRequiresBothPixelsFromTheCapturedField() throws {
        let pixels = Data([20, 40, 60, 255, 1, 120, 200, 255])
        var changed = pixels
        changed[6] += 1

        func start(with ordinary: Data) throws -> RasterChoice {
            let reference = try XCTUnwrap(captureRasterReference(width: 2, height: 1, rgba: pixels))
            return reference.start(width: 2, height: 1, rgba: ordinary, hasPaints: true)
        }

        let preserved = try start(with: pixels)
        XCTAssertEqual(preserved.action(), "preserved")
        XCTAssertEqual(preserved.fieldRelation(sameViewingContext: false), "unavailable")
        XCTAssertEqual(preserved.fieldRelation(sameViewingContext: true), "not-dirtier")
        let restored = try start(with: changed)
        XCTAssertEqual(restored.action(), "try-inverse")
        restored.inspect(width: 2, height: 1, rgba: changed)
        XCTAssertEqual(restored.action(), "try-visible")
        restored.inspect(width: 2, height: 1, rgba: pixels)
        XCTAssertEqual(restored.action(), "restored")
        XCTAssertEqual(restored.fieldRelation(sameViewingContext: true), "not-dirtier")

        let different = try start(with: changed)
        different.refused(searchLimit: false)
        different.inspect(width: 2, height: 1, rgba: changed)
        XCTAssertEqual(different.action(), "different-bitmap")

        let limited = try start(with: changed)
        limited.refused(searchLimit: true)
        limited.inspect(width: 2, height: 1, rgba: changed)
        XCTAssertEqual(limited.action(), "search-limit")
        XCTAssertEqual(limited.fieldRelation(sameViewingContext: true), "incomparable")

        let oversized = try start(with: changed)
        oversized.proposalLimit()
        oversized.inspect(width: 2, height: 1, rgba: changed)
        XCTAssertEqual(oversized.action(), "proposal-limit")
    }

    func testPaintProposalReturnsPackedRGBOrNil() {
        let backdrop = Data([0, 159, 255])
        XCTAssertEqual(paintProposal(desired: Data([1, 120, 200]), backdrop: backdrop, alpha: 0.5), 0x02_51_91)
        XCTAssertNil(paintProposal(desired: Data([1, 120, 0]), backdrop: backdrop, alpha: 0.5))
    }
}
