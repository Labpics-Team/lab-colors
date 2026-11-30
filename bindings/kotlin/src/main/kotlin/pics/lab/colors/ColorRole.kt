package pics.lab.colors

/** Сохраняет гарантированное различие двух красок в авторской композиции. */
fun ColorSystem.separate(left: ColorUse, right: ColorUse) = separateReferenceColors(this, left, right)

/** Applies an authored color preference to every local use of this role. */
fun ColorSystem.role(name: String, anchor: ProgramRgb8, neutral: Boolean = false,
                     prefer: ColorRolePreference): ColorRole =
    roleWithPreference(this, name, anchor, neutral, prefer)
