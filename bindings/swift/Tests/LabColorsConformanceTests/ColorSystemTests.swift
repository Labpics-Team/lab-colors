import LabColors
import XCTest

final class ColorSystemTests: XCTestCase {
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
        let program = try c.compile(outputs: [panel, body, label, label])
        let light = try program.resolve(surfaces: day)
        let dark = try program.resolve(surfaces: night)
        XCTAssertEqual(light.state(), "ready")
        XCTAssertEqual(dark.state(), "ready")
        XCTAssertEqual(try light.paint(application: panel)?.opacity, 0.5)
        XCTAssertEqual(light.snapshot().outputCount(), 3)
        let firstBody = try XCTUnwrap(light.paint(application: body))
        let firstLabel = try XCTUnwrap(light.paint(application: label))
        let nextBody = try XCTUnwrap(dark.paint(application: body))
        XCTAssertNotEqual(firstBody.rgb, firstLabel.rgb)
        XCTAssertNotEqual(firstBody.rgb, nextBody.rgb)
        XCTAssertEqual(try light.paint(application: body), firstBody)
    }
}
