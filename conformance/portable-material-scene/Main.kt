package consumer

import com.google.gson.Gson
import pics.lab.colors.*
import java.io.File
import java.util.Base64

private typealias Paints = Map<String, List<Double>>

private data class Port(val name: String, val port: Int)
private data class Output(val name: String, val slot: Int)
private data class Pixel(val x: Int, val y: Int)
private data class Region(val x: Int, val y: Int, val width: Int, val height: Int)
private data class Frame(val action: String, val rgba: List<Int>, val materials: Map<String, Double>,
                         val expected: Paints?, val witness: Pixel?)
private data class Scene(val bytes: String, val region: Region, val solids: List<Int>, val planeSlots: List<Int>,
                         val opacities: List<Port>, val outputs: List<Output>, val staticPaints: Paints,
                         val frames: List<Frame>, val anchors: Map<String, List<Int>>?,
                         val palette: Map<String, List<Int>>?, val rebranded: Paints?)
private data class Installed(val revision: ULong, val rgba: ByteArray, val paints: Paints)
private fun List<Int>.bytes() = ByteArray(size) { get(it).toByte() }

private fun Scene.paints(snapshot: ProgramSnapshot): Paints {
    val bySlot = snapshot.copyOutputTable().chunked(5).associate { row -> row[0].toInt() to row.drop(1) }
    return outputs.associate { it.name to bySlot.getValue(it.slot) }
}

fun main(args: Array<String>) {
    val scene = File(args.single()).bufferedReader().use { Gson().fromJson(it, Scene::class.java) }
    val region = scene.region.run { ColorObservedPixelRegion(ColorDevicePixel(x, y), width.toUInt(), height.toUInt()) }
    val anchors = scene.anchors.orEmpty().mapValues { (_, ids) -> ids.map(Int::toUInt) }
    compileColorSystem(Base64.getDecoder().decode(scene.bytes), 1u, anchors).use { runtime ->
        var installed: Installed? = null
        var revision = 1uL
        for (frame in scene.frames) {
            val before = installed
            val rgba = frame.rgba.bytes()
            val opacities = scene.opacities.associate { it.port.toUInt() to frame.materials.getValue(it.name) }
            var calls = 0
            val accepted = runtime.updateObservedPixelsWithOpacitiesAndHost(revision, region, scene.solids.bytes(),
                scene.planeSlots.map(Int::toUInt), rgba, opacities, object : ProgramUpdateHost {
                    override fun accept(snapshot: ProgramSnapshot): Boolean = snapshot.use {
                        calls++
                        check(it.revision() == revision && it.observedPixelRegion() == region)
                        if (it.state() != "ready") {
                            check(frame.action == "conflict" && it.state() == "unsatisfied")
                            check(it.observedPixelWitness(0u) == frame.witness!!.run { ColorDevicePixel(x, y) })
                            return false
                        }
                        val paints = scene.paints(it)
                        check(paints == frame.expected)
                        if (frame.action == "initial") check(paints == scene.staticPaints)
                        if (frame.action == "veto") return false
                        installed = Installed(revision, rgba.copyOf(), paints)
                        true
                    }
                })
            check(calls == 1 && accepted == (frame.action != "veto" && frame.action != "conflict"))
            val current = checkNotNull(installed)
            if (accepted) {
                check(current.revision == revision && current.rgba.contentEquals(rgba) && current.paints == frame.expected)
                revision++
            } else {
                check(current === before)
            }
            println("Kotlin ${frame.action}: installed revision ${current.revision}, ${current.paints}")
        }
        scene.palette?.let { palette ->
            val changes = palette.mapValues { (_, rgb) -> ProgramRgb8(rgb[0].toUByte(), rgb[1].toUByte(), rgb[2].toUByte()) }
            checkNotNull(runtime.withPalette(changes)).use { edited ->
                val materials = scene.opacities.associate { it.port.toUInt() to scene.frames.first().materials.getValue(it.name) }
                edited.updateObservedWithOpacities(1uL, listOf(1u), scene.solids.bytes(), (scene.solids.size / 3).toUInt(), materials).use { frame ->
                    check(frame.state() == "ready")
                    val paints = scene.paints(frame)
                    check(paints == scene.rebranded)
                    println("Kotlin rebrand: ${changes.keys} updated, ${paints.size} paints match the authored declaration")
                }
            }
        }
    }
}
