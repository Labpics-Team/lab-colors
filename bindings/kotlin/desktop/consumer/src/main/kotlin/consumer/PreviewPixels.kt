package consumer

import example.Preview
import java.awt.Color
import java.awt.Rectangle
import java.awt.image.BufferedImage
import javax.swing.SwingUtilities
import kotlin.math.pow

private fun Preview.render(): BufferedImage {
    setSize(preferredSize)
    doLayout()
    val image = BufferedImage(width, height, BufferedImage.TYPE_INT_RGB)
    val graphics = image.createGraphics()
    try {
        printAll(graphics)
    } finally {
        graphics.dispose()
    }
    return image
}

private fun BufferedImage.pixels(area: Rectangle) =
    getRGB(area.x, area.y, area.width, area.height, null, 0, area.width)

private fun luminance(color: Color): Double {
    fun linear(value: Int): Double {
        val x = value / 255.0
        return if (x <= 0.04045) x / 12.92 else ((x + 0.055) / 1.055).pow(2.4)
    }
    return 0.2126 * linear(color.red) + 0.7152 * linear(color.green) + 0.0722 * linear(color.blue)
}

private fun BufferedImage.checkText(area: Rectangle, foreground: Color, background: Color) {
    val pixels = pixels(area)
    check(foreground.rgb in pixels && background.rgb in pixels) { "Missing text or background in $area" }
    val a = luminance(foreground)
    val b = luminance(background)
    check((maxOf(a, b) + 0.05) / (minOf(a, b) + 0.05) >= 4.5)
}

fun verifyPreview() = SwingUtilities.invokeAndWait {
    Preview().use { preview ->
        val light = preview.render()
        val originalInk = preview.headingLabel.foreground
        check(light.getRGB(0, 0) == Color(248, 246, 240).rgb)
        light.checkText(preview.headingLabel.bounds, originalInk, preview.background)
        val cover = preview.coverLabel
        check(cover.background == Color(40, 76, 136))
        light.checkText(cover.bounds, cover.foreground, cover.background)

        preview.switch.doClick(0)
        val dark = preview.render()
        check(dark.getRGB(0, 0) == Color(31, 38, 48).rgb)
        check(preview.headingLabel.foreground != originalInk)
        dark.checkText(preview.headingLabel.bounds, preview.headingLabel.foreground, preview.background)
        check(light.pixels(cover.bounds).contentEquals(dark.pixels(cover.bounds)))

        preview.switch.doClick(0)
        val frame = Rectangle(0, 0, light.width, light.height)
        check(light.pixels(frame).contentEquals(preview.render().pixels(frame)))
    }
}
