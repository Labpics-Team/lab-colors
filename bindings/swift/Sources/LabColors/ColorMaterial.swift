private final class MaterialDraw: ColorMaterialRenderer {
    let render: @Sendable (ColorMaterialRenderInput, Bool, UInt8) throws -> MaterialRasterImage

    init(_ render: @escaping @Sendable (ColorMaterialRenderInput, Bool, UInt8) throws -> MaterialRasterImage) {
        self.render = render
    }

    func draw(input: ColorMaterialRenderInput, reference: Bool, byte: UInt8) throws -> MaterialRasterImage {
        try render(input, reference, byte)
    }
}

private final class FieldDraw: ColorFieldRenderer {
    let render: @Sendable (ColorMaterialRenderInput) throws -> MaterialRasterImage

    init(_ render: @escaping @Sendable (ColorMaterialRenderInput) throws -> MaterialRasterImage) {
        self.render = render
    }

    func draw(input: ColorMaterialRenderInput) throws -> MaterialRasterImage {
        try render(input)
    }
}

public extension ColorProgram {
    func preferCleaner(current: ColorCompositionContext, presentation: ColorFieldPresentation = .scene,
                             draw: @escaping @Sendable (ColorMaterialRenderInput) throws -> MaterialRasterImage) throws -> ColorCleanlinessChoice {
        try preferCleaner(current: current, presentation: presentation, renderer: FieldDraw(draw))
    }

    func preferAuthoredField(current: ColorCompositionContext,
                             draw: @escaping @Sendable (ColorMaterialRenderInput) throws -> MaterialRasterImage) throws -> ColorCleanlinessChoice {
        try preferAuthoredField(current: current, renderer: FieldDraw(draw))
    }

    func compareMaterialRaster(surfaces: [String: ProgramRgb8], gradients: [String: ColorGradient]? = nil,
                               opacities: [String: Double]? = nil, sameViewingContext: Bool = false,
                               draw: @escaping @Sendable (ColorMaterialRenderInput, Bool, UInt8) throws -> MaterialRasterImage) throws -> ColorMaterialRasterResult {
        try compareMaterialRaster(surfaces: surfaces, renderer: MaterialDraw(draw), gradients: gradients,
                                  opacities: opacities, sameViewingContext: sameViewingContext)
    }
}

public extension ColorSystem {
    /// Подбирает одну физическую краску на все 256 состояний объявленной координаты.
    func compile(outputs: [ColorUse], materialField: ColorMaterialField) throws -> ColorProgram {
        try compileMaterialColors(system: self, outputs: outputs, materialField: materialField)
    }

    func compile(outputs: [ColorUse], coordinate: String, opacities: [ColorOpacityRange]) throws -> ColorProgram {
        try compileColorOpacityRanges(system: self, outputs: outputs, coordinate: coordinate, ranges: opacities)
    }

    /// Наносит выбранные RGB на локальную подложку. Явная opacity заменяет прежнюю.
    func reapply(application: ColorUse, surface: ColorSurface, opacity: Double? = nil,
                 contrast: Wcag22Criterion? = nil) throws -> ColorUse {
        try reapplyColor(system: self, application: application, surface: surface, opacity: opacity, contrast: contrast)
    }
}

public extension ColorSystem {
    /// Исходная доля принадлежит материалу, текущая передаётся вместе с поверхностями.
    func opacity(name: String, reference: Double) throws -> ColorOpacity {
        try declareColorOpacity(system: self, name: name, reference: reference)
    }

    /// Core выбирает общую долю этой краски вместе с её RGB.
    func opacity(preferred: Double, alternatives: [Double]) throws -> ColorOpacity {
        try selectColorOpacity(system: self, domain: .values(preferred: preferred, alternatives: alternatives))
    }

    func opacity(fromByte: UInt8, throughByte: UInt8) throws -> ColorOpacity {
        try selectColorOpacity(system: self, domain: .unorm8(fromByte: fromByte, throughByte: throughByte))
    }

    /// Each factor multiplies the preceding material. Without an override, reapply keeps them all.
    func reapply(application: ColorUse, surface: ColorSurface, opacity: [ColorOpacity],
                 contrast: Wcag22Criterion? = nil) throws -> ColorUse {
        try reapplyColorWithOpacityFactors(system: self, application: application, surface: surface,
                                           factors: opacity, contrast: contrast)
    }

    func reapply(application: ColorUse, surface: ColorSurface, opacity: ColorOpacity,
                 contrast: Wcag22Criterion? = nil) throws -> ColorUse {
        try reapplyColorWithOpacity(system: self, application: application, surface: surface,
                                    opacity: opacity, contrast: contrast)
    }
}

public extension ColorRole {
    func on(surface: ColorSurface, opacity: [ColorOpacity], contrast: Wcag22Criterion? = nil,
            tone: ColorToneCurve? = nil) throws -> ColorUse {
        try applyColorWithOpacityFactors(role: self, surface: surface, factors: opacity, contrast: contrast, tone: tone)
    }

    func on(surface: ColorSurface, opacity: [ColorOpacity], contrast: Wcag22Criterion? = nil,
            tone: ColorTone) throws -> ColorUse {
        switch tone {
        case .reference:
            return try applyReferenceToneWithOpacityFactors(role: self, surface: surface, factors: opacity, contrast: contrast)
        }
    }

    func on(surface: ColorSurface, opacity: Double = 1, contrast: Wcag22Criterion? = nil,
            tone: ColorTone) throws -> ColorUse {
        switch tone { case .reference: return try onReferenceTone(surface: surface, opacity: opacity, contrast: contrast) }
    }

    func on(surface: ColorSurface, opacity: ColorOpacity, contrast: Wcag22Criterion? = nil,
            tone: ColorTone) throws -> ColorUse {
        switch tone {
        case .reference: return try applyReferenceToneWithOpacity(role: self, surface: surface, opacity: opacity, contrast: contrast)
        }
    }

    func on(surface: ColorSurface, opacity: ColorOpacity, contrast: Wcag22Criterion? = nil,
            tone: ColorToneCurve? = nil) throws -> ColorUse {
        try applyColorWithOpacity(role: self, surface: surface, opacity: opacity, contrast: contrast, tone: tone)
    }
}

public extension ColorProgram {
    func resolve(surfaces: [String: ProgramRgb8], anchors: [String: ProgramRgb8],
                 opacities: [String: Double]? = nil, priority: ColorResolutionPriority = .quality) throws -> ColorFrame {
        try resolveAnchors(surfaces: surfaces, anchors: anchors, priority: priority, opacities: opacities)
    }

    func resolveWith(surfaces: [String: ProgramRgb8], anchors: [String: ProgramRgb8],
                     opacities: [String: Double]? = nil, priority: ColorResolutionPriority = .quality,
                     host: ColorUpdateHost) throws -> ColorUpdate {
        try resolveAnchorsWith(surfaces: surfaces, anchors: anchors, host: host, priority: priority, opacities: opacities)
    }

    func resolve(surfaces: [String: ProgramRgb8], opacities: [String: Double]? = nil,
                 priority: ColorResolutionPriority) throws -> ColorFrame {
        try resolvePointColors(program: self, surfaces: surfaces, priority: priority, opacities: opacities)
    }

    func resolveWith(surfaces: [String: ProgramRgb8], opacities: [String: Double]? = nil,
                     priority: ColorResolutionPriority, host: ColorUpdateHost) throws -> ColorUpdate {
        try resolvePointColorsWith(program: self, surfaces: surfaces, priority: priority, host: host, opacities: opacities)
    }

    func resolve(surfaces: [String: ProgramRgb8], opacities: [String: Double]) throws -> ColorFrame {
        try resolveColorOpacities(program: self, surfaces: surfaces, opacities: opacities)
    }

    func resolveWith(surfaces: [String: ProgramRgb8], opacities: [String: Double],
                     host: ColorUpdateHost) throws -> ColorUpdate {
        try resolveColorOpacitiesWith(program: self, surfaces: surfaces, opacities: opacities, host: host)
    }

    func resolvePixels(planes: [String: ColorPixelPlane], opacities: [String: Double],
                       surfaces: [String: ProgramRgb8]? = nil) throws -> ColorFrame {
        try resolvePixelOpacities(program: self, planes: planes, opacities: opacities, surfaces: surfaces)
    }

    func resolvePixelsWith(planes: [String: ColorPixelPlane], opacities: [String: Double],
                           host: ColorUpdateHost, surfaces: [String: ProgramRgb8]? = nil) throws -> ColorUpdate {
        try resolvePixelOpacitiesWith(program: self, planes: planes, opacities: opacities, host: host, surfaces: surfaces)
    }

    func resolveScene(scene: ColorPixelScene, opacities: [String: Double]) throws -> ColorFrame {
        try resolveSceneOpacities(program: self, scene: scene, opacities: opacities)
    }

    func resolveSceneWith(scene: ColorPixelScene, opacities: [String: Double],
                          host: ColorUpdateHost) throws -> ColorUpdate {
        try resolveSceneOpacitiesWith(program: self, scene: scene, opacities: opacities, host: host)
    }

    func resolveScene(scene: ColorPixelScene, anchors: [String: ProgramRgb8] = [:],
                      opacities: [String: Double]? = nil, priority: ColorResolutionPriority) throws -> ColorFrame {
        try resolvePixelSceneWithPriority(program: self, scene: scene, anchors: anchors, opacities: opacities, priority: priority)
    }

    func resolveSceneWith(scene: ColorPixelScene, anchors: [String: ProgramRgb8] = [:], opacities: [String: Double]? = nil,
                          priority: ColorResolutionPriority, host: ColorUpdateHost) throws -> ColorUpdate {
        try resolvePixelSceneWithHostAndPriority(program: self, scene: scene, anchors: anchors, opacities: opacities, priority: priority, host: host)
    }
}
