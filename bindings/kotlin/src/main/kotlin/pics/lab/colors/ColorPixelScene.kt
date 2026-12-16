package pics.lab.colors

/** Material coverages and surface colors share this grid's device coordinates. */
fun ColorPixelGrid.scene(
    planes: Map<String, ColorPixelPlane>,
    placements: List<ColorPixelPlacement>,
    opacities: Map<String, ColorPixelCoverage>,
    surfaces: Map<String, ProgramRgb8>? = null,
): ColorPixelScene = sceneWithOpacities(planes, placements, opacities, surfaces)
