package pics.lab.colors

/** Chooses what this application matches before it is placed on its surface. */
fun ColorRole.matching(target: ColorMatch): ColorRole = matchingColor(this, target)

/** Объявляет характер краски один раз для всех применений роли. */
fun ColorSystem.role(name: String, anchor: ProgramRgb8, options: ColorRoleOptions): ColorRole =
    roleWithOptions(name, anchor, options)

/** Включённые границы хромы в долях текущего пигмента или его производной краски. */
fun ColorSystem.role(name: String, anchor: ProgramRgb8, chromaRelative: ColorRange,
                     options: ColorRoleOptions = ColorRoleOptions(), palette: List<ProgramRgb8>? = null): ColorRole =
    roleWithRelativeChroma(this, name, anchor, chromaRelative, options, palette)

/** Сохраняет гарантированное различие двух красок в авторской композиции. */
fun ColorSystem.separate(left: ColorUse, right: ColorUse) = separateReferenceColors(this, left, right)

/** Applies an authored color preference to every local use of this role. */
fun ColorSystem.role(name: String, anchor: ProgramRgb8, neutral: Boolean = false,
                     prefer: ColorRolePreference): ColorRole =
    roleWithPreference(this, name, anchor, neutral, prefer)
