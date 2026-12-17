public extension ColorSystem {
    /// Объявляет характер краски один раз для всех применений роли.
    func role(name: String, anchor: ProgramRgb8, options: ColorRoleOptions) throws -> ColorRole {
        try roleWithOptions(name: name, anchor: anchor, options: options)
    }

    /// Включённые границы хромы в долях текущего пигмента или его производной краски.
    func role(name: String, anchor: ProgramRgb8, chromaRelative: ColorRange,
              options: ColorRoleOptions = ColorRoleOptions(), palette: [ProgramRgb8]? = nil) throws -> ColorRole {
        try roleWithRelativeChroma(system: self, name: name, anchor: anchor, chromaRelative: chromaRelative, options: options, palette: palette)
    }

    /// Задаёт порядок видимых применений от самого тёмного к самому светлому.
    func orderByLightness(_ uses: [ColorUse], allowTies: Bool = false) throws {
        try orderByLightness(uses: uses, allowTies: allowTies)
    }

    /// Сравнивает контраст каждого применения с его видимой подложкой.
    func orderByContrast(_ uses: [ColorUse], allowTies: Bool = false) throws {
        try orderByContrast(uses: uses, allowTies: allowTies)
    }

    /// Сохраняет гарантированное различие двух красок в авторской композиции.
    func separate(left: ColorUse, right: ColorUse) throws {
        try separateReferenceColors(system: self, left: left, right: right)
    }

    /// Applies an authored color preference to every local use of this role.
    func role(name: String, anchor: ProgramRgb8, neutral: Bool = false,
              prefer: ColorRolePreference) throws -> ColorRole {
        try roleWithPreference(system: self, name: name, anchor: anchor, neutral: neutral, prefer: prefer)
    }
}

public extension ColorRole {
    /// Chooses what this application matches before it is placed on its surface.
    func matching(_ target: ColorMatch) -> ColorRole { matchingColor(role: self, target: target) }
}
