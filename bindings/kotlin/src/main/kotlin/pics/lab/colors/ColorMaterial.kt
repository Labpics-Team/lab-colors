package pics.lab.colors

private class FieldDraw(val render: (ColorMaterialRenderInput) -> MaterialRasterImage) : ColorFieldRenderer {
    override fun draw(input: ColorMaterialRenderInput): MaterialRasterImage = input.use { render(it) }
}

/** Рисует полное поле из подготовленных красок в текущем окружении. */
fun ColorProgram.preferCleaner(
    current: ColorCompositionContext,
    presentation: ColorFieldPresentation = ColorFieldPresentation.SCENE,
    draw: (ColorMaterialRenderInput) -> MaterialRasterImage
): ColorCleanlinessChoice = preferCleaner(current, presentation, FieldDraw(draw))

/** Сопоставляет всю сцену с авторским рендером. Порядок материалов по-прежнему задаёт автор. */
fun ColorProgram.preferAuthoredField(
    current: ColorCompositionContext,
    draw: (ColorMaterialRenderInput) -> MaterialRasterImage
): ColorCleanlinessChoice = preferAuthoredField(current, FieldDraw(draw))

/** Draw each full registered field. The input handle is valid for this invocation. */
fun ColorProgram.compareMaterialRaster(
    surfaces: Map<String, ProgramRgb8>,
    gradients: Map<String, ColorGradient>? = null,
    opacities: Map<String, Double>? = null,
    sameViewingContext: Boolean = false,
    draw: (ColorMaterialRenderInput, Boolean, UByte) -> MaterialRasterImage
): ColorMaterialRasterResult {
    val render = draw
    val renderer = object : ColorMaterialRenderer {
        override fun draw(input: ColorMaterialRenderInput, reference: Boolean, byte: UByte): MaterialRasterImage =
            input.use { render(it, reference, byte) }
    }
    return compareMaterialRaster(surfaces, renderer, gradients, opacities, sameViewingContext)
}

/** Одна физическая краска на все 256 состояний объявленной координаты. */
fun ColorSystem.compile(outputs: List<ColorUse>, materialField: ColorMaterialField): ColorProgram =
    compileMaterialColors(this, outputs, materialField)

fun ColorSystem.compile(outputs: List<ColorUse>, coordinate: String, opacities: List<ColorOpacityRange>): ColorProgram =
    compileColorOpacityRanges(this, outputs, coordinate, opacities)

/** Наносит выбранные RGB на локальную подложку. Явная opacity заменяет прежнюю. */
fun ColorSystem.reapply(application: ColorUse, surface: ColorSurface, opacity: Double? = null,
                        contrast: Wcag22Criterion? = null): ColorUse =
    reapplyColor(this, application, surface, opacity, contrast)

/** Исходная доля принадлежит материалу, текущая передаётся вместе с поверхностями. */
fun ColorSystem.opacity(name: String, reference: Double): ColorOpacity =
    declareColorOpacity(this, name, reference)

/** Core выбирает общую долю этой краски вместе с её RGB. */
fun ColorSystem.opacity(preferred: Double, alternatives: List<Double>): ColorOpacity =
    selectColorOpacity(this, ColorOpacityDomain.Values(preferred, alternatives))

fun ColorSystem.opacity(fromByte: UByte, throughByte: UByte): ColorOpacity =
    selectColorOpacity(this, ColorOpacityDomain.Unorm8(fromByte, throughByte))

fun ColorSystem.reapply(application: ColorUse, surface: ColorSurface, opacity: ColorOpacity,
                        contrast: Wcag22Criterion? = null): ColorUse =
    reapplyColorWithOpacity(this, application, surface, opacity, contrast)

/** Each factor multiplies the preceding material. Without an override, reapply keeps them all. */
fun ColorSystem.reapply(application: ColorUse, surface: ColorSurface, opacity: List<ColorOpacity>,
                        contrast: Wcag22Criterion? = null): ColorUse =
    reapplyColorWithOpacityFactors(this, application, surface, opacity, contrast)

fun ColorRole.on(surface: ColorSurface, opacity: List<ColorOpacity>, contrast: Wcag22Criterion? = null,
                 tone: ColorToneCurve? = null): ColorUse =
    applyColorWithOpacityFactors(this, surface, opacity, contrast, tone)

fun ColorRole.on(surface: ColorSurface, opacity: List<ColorOpacity>, contrast: Wcag22Criterion? = null,
                 tone: ColorTone): ColorUse = when (tone) {
    ColorTone.REFERENCE -> applyReferenceToneWithOpacityFactors(this, surface, opacity, contrast)
}

fun ColorRole.on(surface: ColorSurface, opacity: ColorOpacity, contrast: Wcag22Criterion? = null,
                 tone: ColorToneCurve? = null): ColorUse =
    applyColorWithOpacity(this, surface, opacity, contrast, tone)

fun ColorRole.on(surface: ColorSurface, opacity: Double = 1.0, contrast: Wcag22Criterion? = null,
                 tone: ColorTone): ColorUse = when (tone) {
    ColorTone.REFERENCE -> onReferenceTone(surface, opacity, contrast)
}

fun ColorRole.on(surface: ColorSurface, opacity: ColorOpacity, contrast: Wcag22Criterion? = null,
                 tone: ColorTone): ColorUse = when (tone) {
    ColorTone.REFERENCE -> applyReferenceToneWithOpacity(this, surface, opacity, contrast)
}

fun ColorProgram.resolve(surfaces: Map<String, ProgramRgb8>, anchors: Map<String, ProgramRgb8>,
                         opacities: Map<String, Double>? = null,
                         priority: ColorResolutionPriority = ColorResolutionPriority.QUALITY): ColorFrame =
    resolveAnchors(surfaces, anchors, priority, opacities)

fun ColorProgram.resolveWith(surfaces: Map<String, ProgramRgb8>, anchors: Map<String, ProgramRgb8>,
                             opacities: Map<String, Double>? = null,
                             priority: ColorResolutionPriority = ColorResolutionPriority.QUALITY, host: ColorUpdateHost): ColorUpdate =
    resolveAnchorsWith(surfaces, anchors, host, priority, opacities)

fun ColorProgram.resolve(surfaces: Map<String, ProgramRgb8>, opacities: Map<String, Double>? = null,
                         priority: ColorResolutionPriority): ColorFrame =
    resolvePointColors(this, surfaces, priority, opacities)

fun ColorProgram.resolveWith(surfaces: Map<String, ProgramRgb8>, opacities: Map<String, Double>? = null,
                             priority: ColorResolutionPriority, host: ColorUpdateHost): ColorUpdate =
    resolvePointColorsWith(this, surfaces, priority, host, opacities)

fun ColorProgram.resolve(surfaces: Map<String, ProgramRgb8>, opacities: Map<String, Double>): ColorFrame =
    resolveColorOpacities(this, surfaces, opacities)

fun ColorProgram.resolveWith(surfaces: Map<String, ProgramRgb8>, opacities: Map<String, Double>,
                             host: ColorUpdateHost): ColorUpdate =
    resolveColorOpacitiesWith(this, surfaces, opacities, host)

fun ColorProgram.resolvePixels(planes: Map<String, ColorPixelPlane>, opacities: Map<String, Double>,
                               surfaces: Map<String, ProgramRgb8>? = null): ColorFrame =
    resolvePixelOpacities(this, planes, opacities, surfaces)

fun ColorProgram.resolvePixelsWith(planes: Map<String, ColorPixelPlane>, opacities: Map<String, Double>,
                                   host: ColorUpdateHost, surfaces: Map<String, ProgramRgb8>? = null): ColorUpdate =
    resolvePixelOpacitiesWith(this, planes, opacities, host, surfaces)

fun ColorProgram.resolveScene(scene: ColorPixelScene, opacities: Map<String, Double>): ColorFrame =
    resolveSceneOpacities(this, scene, opacities)

fun ColorProgram.resolveSceneWith(scene: ColorPixelScene, opacities: Map<String, Double>,
                                 host: ColorUpdateHost): ColorUpdate =
    resolveSceneOpacitiesWith(this, scene, opacities, host)

fun ColorProgram.resolveScene(scene: ColorPixelScene, anchors: Map<String, ProgramRgb8> = emptyMap(),
                              opacities: Map<String, Double>? = null, priority: ColorResolutionPriority): ColorFrame =
    resolvePixelSceneWithPriority(this, scene, anchors, opacities, priority)

fun ColorProgram.resolveSceneWith(scene: ColorPixelScene, anchors: Map<String, ProgramRgb8> = emptyMap(),
                                  opacities: Map<String, Double>? = null, priority: ColorResolutionPriority,
                                  host: ColorUpdateHost): ColorUpdate =
    resolvePixelSceneWithHostAndPriority(this, scene, anchors, opacities, priority, host)
