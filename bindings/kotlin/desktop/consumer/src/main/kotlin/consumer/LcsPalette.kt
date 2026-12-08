package consumer

import pics.lab.colors.*

fun verifyLcsPalette() {
    val pigment = lcsFromSrgb(ProgramRgb8(255u, 59u, 48u), LcsViewing.AVERAGE)
    val tone = lcsFromSrgb(ProgramRgb8(16u, 16u, 18u), LcsViewing.AVERAGE)
    check(lcsInterpolate(pigment, tone, 0.5).jp == (pigment.jp + tone.jp) / 2)
    val edit = pigment.copy(jp = tone.jp, u = 0.12 * pigment.u, v = 0.12 * pigment.v)
    val rgb = lcsProjectSrgb(edit)
    check(rgb == ProgramRgb8(22u, 14u, 13u))
    val outside = LcsPoint(50.0, 0.0, 49.0, LcsViewing.AVERAGE)
    check(checkNotNull(lcsToXyz(outside)).z < 0)
    check(lcsProjectSrgb(outside).blue == 0.toUByte())
    check(lcsToXyz(outside.copy(jp = 0.0)) == null)
    val mismatch = runCatching { lcsInterpolate(pigment, tone.copy(viewing = LcsViewing.DIM), 0.5) }
    check((mismatch.exceptionOrNull() as? LabColorsException.Refused)?.code == "lcs_viewing_mismatch")

    colors().use { system ->
        system.surface("panel").use { panel ->
            system.fixed("mark", rgb).use { role ->
                role.on(panel).use { mark ->
                    system.compile(listOf(mark)).use { program ->
                        program.resolve(mapOf("panel" to ProgramRgb8(255u, 255u, 255u))).use { frame ->
                            check(frame.paint(mark)?.rgb == rgb)
                        }
                    }
                }
            }
        }
    }
}
