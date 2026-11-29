package pics.lab.colors

/** Наносит выбранные RGB на локальную подложку. Явная opacity заменяет прежнюю. */
fun ColorSystem.reapply(application: ColorUse, surface: ColorSurface, opacity: Double? = null,
                        contrast: Wcag22Criterion? = null): ColorUse =
    reapplyColor(this, application, surface, opacity, contrast)
