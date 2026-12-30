public extension ColorPixelGrid {
    /// Material coverages and surface colors share this grid's device coordinates.
    func scene(planes: [String: ColorPixelPlane], placements: [ColorPixelPlacement],
               opacities: [String: ColorPixelCoverage], surfaces: [String: ProgramRgb8]? = nil) throws -> ColorPixelScene {
        try sceneWithOpacities(planes: planes, placements: placements, opacities: opacities, surfaces: surfaces)
    }
}
