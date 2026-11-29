public extension ColorSystem {
    /// Наносит выбранные RGB на локальную подложку. Явная opacity заменяет прежнюю.
    func reapply(application: ColorUse, surface: ColorSurface, opacity: Double? = nil,
                 contrast: Wcag22Criterion? = nil) throws -> ColorUse {
        try reapplyColor(system: self, application: application, surface: surface, opacity: opacity, contrast: contrast)
    }
}
