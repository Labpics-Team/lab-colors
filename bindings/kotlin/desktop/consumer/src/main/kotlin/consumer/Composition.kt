package consumer

import java.awt.AlphaComposite
import java.awt.Color
import java.awt.LinearGradientPaint
import java.awt.image.BufferedImage
import pics.lab.colors.*

private fun ProgramRgb8.awt() = Color(red.toInt(), green.toInt(), blue.toInt())

/** Draw the SDK's pass with the application's registered gradient geometry. */
private fun draw(pass: ColorCompositionPass, width: Int, height: Int): IntArray {
    val image = BufferedImage(width, height, BufferedImage.TYPE_INT_ARGB)
    val graphics = image.createGraphics()
    try {
        when (val backdrop = pass.backdrop) {
            is ColorCompositionBackdrop.Solid -> graphics.paint = backdrop.rgb.awt()
            is ColorCompositionBackdrop.Gradient -> {
                val field = backdrop.gradient
                val endX = when (field.coordinate) {
                    "diagonal" -> width.toFloat()
                    "vertical" -> 0f
                    else -> error("Unregistered axis: " + field.coordinate)
                }
                graphics.paint = LinearGradientPaint(0f, 0f, endX, height.toFloat(),
                    field.stops.map { it.at.toFloat() }.toFloatArray(),
                    field.stops.map { it.color.awt() }.toTypedArray())
            }
            null -> Unit
        }
        if (pass.backdrop != null) graphics.fillRect(0, 0, width, height)
        for (coat in pass.coats) {
            graphics.composite = AlphaComposite.SrcOver.derive(coat.opacity.toFloat())
            graphics.color = coat.rgb.awt()
            graphics.fillRect(0, 0, width, height)
        }
    } finally {
        graphics.dispose()
    }
    return image.getRGB(0, 0, width, height, null, 0, width)
}

fun verifyCompositionReplay() {
    val pigment = ProgramRgb8(232u, 175u, 53u)
    val glaze = ProgramRgb8(53u, 123u, 214u)
    val alpha = 0.375
    val system = colors()
    val lower = system.fixed("pigment", pigment)
        .on(system.surface("panel"), system.opacity("exposure", 0.0))
    val upper = system.reapply(lower, lower.surface(), system.opacity(alpha, listOf(0.0)))
    val finish = system.fixed("glaze", glaze).on(upper.surface(), 0.21875)
    val stops = listOf(
        ProgramGradientStop(0.0, ProgramRgb8(13u, 41u, 72u)),
        ProgramGradientStop(0.375, ProgramRgb8(184u, 85u, 134u)),
        ProgramGradientStop(1.0, ProgramRgb8(226u, 241u, 207u)))
    fun context(exposure: Double, axis: String) = ColorCompositionContext(emptyMap(),
        mapOf("panel" to ColorGradient(stops, axis)), mapOf("exposure" to exposure))
    val reference = context(0.0, "diagonal")
    val current = context(alpha, "diagonal")

    system.compile(listOf(finish)).use { program ->
        fun match(before: ColorCompositionContext, after: ColorCompositionContext, action: String): ColorCompositionPass {
            val result = program.matchComposition(before, after)
            result.frame.use { frame ->
                check(frame.state() == "modeled" && result.action == action) {
                    "Expected modeled $action, got ${frame.state()} ${result.action}"
                }
                check(result.fieldRelation == "unavailable")
                check((result.basis == "identical-composition-inputs") == (action != "different-composition"))
            }
            return requireNotNull(result.composition).single().also { check(it.application.sameAs(finish)) }
        }
        val authored = match(reference, reference, "preserved")
        val ordinary = match(current, current, "preserved")
        val restored = match(reference, current, "restored")
        val shifted = match(reference, context(alpha, "vertical"), "different-composition")
        check(restored.coats == listOf(ColorPaint(pigment, alpha), ColorPaint(glaze, 0.21875)))
        check(shifted.coats == ordinary.coats)
        val width = 397
        val height = 239
        val pixels = draw(authored, width, height)
        val changed = draw(ordinary, width, height)
        val fallback = draw(shifted, width, height)
        val differences = pixels.indices.count { pixels[it] != changed[it] }
        check(differences > 0 && !changed.contentEquals(fallback))
        check(pixels.contentEquals(draw(restored, width, height)))
        println("Installed Java2D composition: ${pixels.size} pixels, ${differences} ordinary differences, 0 restored")
    }
}
