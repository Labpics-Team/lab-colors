package example

import pics.lab.colors.*
import java.awt.BorderLayout
import java.awt.Color
import java.awt.Dimension
import java.awt.Font
import java.awt.event.WindowAdapter
import java.awt.event.WindowEvent
import javax.swing.*

internal val paper = ProgramRgb8(248u, 246u, 240u)
internal val graphite = ProgramRgb8(31u, 38u, 48u)

private fun ProgramRgb8.awt() = Color(red.toInt(), green.toInt(), blue.toInt())

/** One ink appears on the page and on a fixed cover. Each use has its own backdrop. */
internal class Preview : JPanel(BorderLayout(0, 12)), AutoCloseable {
    private val colors = colors()
    private val page = colors.surface("page")
    private val cover = colors.fixed("cover", ProgramRgb8(40u, 76u, 136u)).use { it.on(page) }
    private val ink = colors.role("ink", ProgramRgb8(42u, 49u, 59u))
    private val text = Wcag22Criterion.SC143_TEXT_DEFAULT
    private val heading = ink.on(page, contrast = text)
    private val caption = cover.surface().use { ink.on(it, contrast = text) }
    private val program = colors.compile(listOf(cover, heading, caption))

    internal val headingLabel = JLabel("Мои издания")
    internal val coverLabel = JLabel("Полевые заметки", SwingConstants.CENTER)
    internal val switch = JButton("Сменить фон")

    init {
        border = BorderFactory.createEmptyBorder(20, 20, 20, 20)
        preferredSize = Dimension(360, 240)
        headingLabel.font = headingLabel.font.deriveFont(Font.BOLD, 24f)
        coverLabel.font = headingLabel.font.deriveFont(Font.BOLD, 20f)
        coverLabel.isOpaque = true
        add(headingLabel, BorderLayout.NORTH)
        add(coverLabel, BorderLayout.CENTER)
        add(switch, BorderLayout.SOUTH)
        var current = paper
        check(showPage(current))
        switch.addActionListener {
            val next = if (current == paper) graphite else paper
            if (showPage(next)) current = next
        }
    }

    private fun showPage(background: ProgramRgb8): Boolean {
        check(SwingUtilities.isEventDispatchThread())
        val update = program.resolveWith(mapOf("page" to background), object : ColorUpdateHost {
            override fun accept(frame: ColorFrame) = frame.use {
                val fill = checkNotNull(it.paint(cover)).rgb.awt()
                val title = checkNotNull(it.paint(heading)).rgb.awt()
                val label = checkNotNull(it.paint(caption)).rgb.awt()
                this@Preview.background = background.awt()
                headingLabel.foreground = title
                coverLabel.background = fill
                coverLabel.foreground = label
                true
            }
        })
        update.frame.close()
        return update.accepted
    }

    override fun close() {
        program.close()
        caption.close()
        heading.close()
        ink.close()
        cover.close()
        page.close()
        colors.close()
    }
}

fun main() = SwingUtilities.invokeLater {
    val preview = Preview()
    JFrame("Lab Colors").apply {
        defaultCloseOperation = WindowConstants.DISPOSE_ON_CLOSE
        addWindowListener(object : WindowAdapter() {
            override fun windowClosed(event: WindowEvent) = preview.close()
        })
        add(preview, BorderLayout.CENTER)
        pack()
        setLocationByPlatform(true)
        isVisible = true
    }
}
