package pics.lab.colors

/** Applies an authored color preference to every local use of this role. */
fun ColorSystem.role(name: String, anchor: ProgramRgb8, neutral: Boolean = false,
                     prefer: ColorRolePreference): ColorRole =
    roleWithPreference(this, name, anchor, neutral, prefer)
