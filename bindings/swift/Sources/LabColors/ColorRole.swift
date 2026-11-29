public extension ColorSystem {
    /// Applies an authored color preference to every local use of this role.
    func role(name: String, anchor: ProgramRgb8, neutral: Bool = false,
              prefer: ColorRolePreference) throws -> ColorRole {
        try roleWithPreference(system: self, name: name, anchor: anchor, neutral: neutral, prefer: prefer)
    }
}
