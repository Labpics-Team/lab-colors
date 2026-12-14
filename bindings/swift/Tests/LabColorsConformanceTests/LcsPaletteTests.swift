import LabColors
import XCTest

final class LcsPaletteTests: XCTestCase {
    func testEditedPointCanBeAnOrdinaryPaletteAnchor() throws {
        let pigment = lcsFromSrgb(color: .init(red: 255, green: 59, blue: 48), viewing: .average)
        let tone = lcsFromSrgb(color: .init(red: 16, green: 16, blue: 18), viewing: .average)
        let mid = try lcsInterpolate(start: pigment, end: tone, fraction: 0.5)
        XCTAssertEqual(mid.jp, (pigment.jp + tone.jp) / 2)
        let edited = LcsPoint(jp: tone.jp, u: 0.12 * pigment.u, v: 0.12 * pigment.v, viewing: pigment.viewing)
        let rgb = try lcsProjectSrgb(value: edited)
        XCTAssertEqual(rgb, .init(red: 22, green: 14, blue: 13))

        let system = colors()
        let panel = try system.surface(name: "panel")
        let paint = try system.fixed(name: "mark", anchor: rgb).on(surface: panel)
        let program = try system.compile(outputs: [paint])
        let frame = try program.resolve(surfaces: ["panel": .init(red: 255, green: 255, blue: 255)])
        XCTAssertEqual(try frame.paint(application: paint)?.rgb, rgb)

        let outside = LcsPoint(jp: 50, u: 0, v: 49, viewing: .average)
        XCTAssertLessThan(try XCTUnwrap(lcsToXyz(value: outside)).z, 0)
        XCTAssertEqual(try lcsProjectSrgb(value: outside).blue, 0)
        XCTAssertNil(try lcsToXyz(value: .init(jp: 0, u: 0, v: 49, viewing: .average)))
        XCTAssertThrowsError(try lcsInterpolate(start: pigment,
            end: .init(jp: tone.jp, u: tone.u, v: tone.v, viewing: .dim), fraction: 0.5))
    }
}
