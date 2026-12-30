package pics.lab.colors.conformance

import pics.lab.colors.*
import pics.lab.colors.ProgramWireToneCoordinateV3.Lightness
import pics.lab.colors.ProgramWireToneCoordinateV3.Swatch

private fun rgb(vararg channels: Int) = channels.map { it.toByte() }.toByteArray()
private fun String.wireBytes() = chunked(2).map { it.toInt(16).toByte() }.toByteArray()
private fun bytesEqual(expected: ByteArray, actual: ByteArray) = check(expected.contentEquals(actual))

private fun contextualOptions() = ProgramWireColorOptionsV3(
    identity = ProgramWireColorIdentityV3(12.0, 0.02 to 0.35, 0.2 to 0.9),
    maxChange = 1.5, appearance = 61u,
    tone = ProgramWireToneV3(31u, listOf(0.0 to 0.25, 0.5 to 0.55, 1.0 to 0.9)),
)

private fun graph(builder: ProgramWireBuilderV3, contrast: Boolean = true) = builder.apply {
    surfaceInputPort(31u); solidPaint(41u, 21u); inputSurface(51u, 31u)
    pointOccurrence(61u, 41u, 51u)
    if (contrast) wcag22VisibleUnary(true, 81u, 61u, Wcag22Criterion.SC143_TEXT_DEFAULT)
    output(91u, 41u)
}

private fun referenceProgram(hierarchy: Boolean) = ProgramWireBuilderV3().apply {
    colorTarget(10u, rgb(68, 68, 68), ProgramWireColorOptionsV3(referenceAppearance = 5u))
    if (hierarchy) colorTarget(20u, rgb(102, 102, 102), ProgramWireColorOptionsV3(referenceAppearance = 15u))
    assignment(if (hierarchy) listOf(10u, 20u) else listOf(10u),
        ProgramWireAssignmentOptionsV3(listOf(ProgramWireReferenceInputV3(2u, rgb(255, 255, 255)))))
    surfaceInputPort(2u); solidPaint(3u, 10u); inputSurface(4u, 2u); pointOccurrence(5u, 3u, 4u)
    if (hierarchy) {
        solidPaint(13u, 20u); pointOccurrence(15u, 13u, 4u); preserveTonalHierarchy(30u, listOf(5u, 15u))
    }
    wcag22VisibleUnary(true, 6u, 5u, Wcag22Criterion.SC143_TEXT_DEFAULT); output(7u, 3u)
    if (hierarchy) { wcag22VisibleUnary(true, 16u, 15u, Wcag22Criterion.SC143_TEXT_DEFAULT); output(17u, 13u) }
}.finish()

private fun verifyAuthoredComposition() {
    fun wire(reverse: Boolean, tone: Boolean) = ProgramWireBuilderV3().apply {
        val ids = if (reverse) listOf(20u, 10u) else listOf(10u, 20u)
        for (id in ids) {
            val channel = if (id == 10u) 68 else 102
            colorTarget(id, rgb(channel, channel, channel), ProgramWireColorOptionsV3(
                domain = ProgramWireColorDomainV3.NEUTRAL,
                referenceAppearance = if (id == 10u) 5u else 15u,
                tone = if (tone) ProgramWireToneV3(2u, listOf(0.0 to 0.7, 1.0 to 0.7)) else null,
            ))
        }
        compose(ids, ProgramWireComposeOptionsV3(listOf(ProgramWireReferenceInputV3(2u, rgb(255, 255, 255)))))
        surfaceInputPort(2u); inputSurface(4u, 2u)
        solidPaint(3u, 10u); pointOccurrence(5u, 3u, 4u)
        solidPaint(13u, 20u); pointOccurrence(15u, 13u, 4u)
        preserveTonalHierarchy(30u, listOf(5u, 15u))
        wcag22VisibleUnary(true, 6u, 5u, Wcag22Criterion.SC143_TEXT_DEFAULT)
        wcag22VisibleUnary(true, 16u, 15u, Wcag22Criterion.SC143_TEXT_DEFAULT)
        output(7u, 3u); output(17u, 13u)
    }.finish()
    var expected: List<Double>? = null
    for (reverse in listOf(false, true)) {
        compileProgramWire(wire(reverse, true), 1u).use { runtime ->
            val first = runtime.updateObserved(1uL, listOf(1u), rgb(0, 0, 0), 1u)
            try {
                check(first.state() == "ready" && first.optimality() == "unfinished")
                val components = requireNotNull(first.selectionComponents())
                check(components == requireNotNull(first.assessmentReport()).selectionComponents)
                check(components.single().mode == ProgramSelectionMode.JOINT_POINT_V1)
                check(components.single().targets.toSet() == setOf(10u, 20u))
                val references = requireNotNull(first.referenceSelections())
                check(references.size == 2 && references.all {
                    it.preference == ProgramReferencePreference.EXPLICIT_TONE && it.capacity == null
                })
                val table = first.copyOutputTable()
                expected?.let { check(it == table) }
                expected = table
                runtime.updateUnknown(2uL, 7u).use { check(it.selectionComponents() == null) }
                check(first.selectionComponents() == components && first.copyOutputTable() == table)
            } finally { first.close() }
        }
    }
    compileProgramWire(wire(false, false), 1u).use { runtime ->
        runtime.updateObserved(1uL, listOf(1u), rgb(0, 0, 0), 1u).use { snapshot ->
            check(snapshot.state() == "ready")
            check(requireNotNull(snapshot.selectionComponents()).single().mode == ProgramSelectionMode.ORDERED_REFERENCE_V1)
        }
    }
}

private fun verifyVisiblePairComparesFinalColorsOnTheirOwnSurfaces() {
    val wire = ProgramWireBuilderV3().apply {
        source(1u, rgb(0, 0, 0)); fixedTarget(2u, 1u)
        opacityInput(3u, 0.5); solidPaint(4u, 2u); opacityPaint(5u, 4u, 3u)
        surfaceInputPort(6u); surfaceInputPort(7u); inputSurface(8u, 6u); inputSurface(9u, 7u)
        pointOccurrence(10u, 5u, 8u); pointOccurrence(11u, 5u, 9u)
        visiblePairSeparationHard(12u, 10u, 11u, 0.25, 2.0)
        output(13u, 5u); assignment(emptyList())
    }.finish()
    compileProgramWire(wire, 1u).use { runtime ->
        runtime.updateObserved(1uL, listOf(1u), rgb(0, 0, 0, 200, 200, 200), 2u).use { distinct ->
            check(distinct.state() == "ready")
            val cell = requireNotNull(distinct.assessmentReport()).cells.single()
            val pair = cell.assessment as ProgramConstraintAssessment.VisiblePairSeparation
            check(cell.constraintId == 12u && pair.verdict == ProgramAssessmentVerdict.PASS)
            check(pair.left == ProgramRgb8(0u, 0u, 0u) && pair.right == ProgramRgb8(100u, 100u, 100u))
            check(pair.distanceLower >= pair.minimum && pair.distanceUpper <= pair.maximum)
        }
        fun failure(snapshot: ProgramSnapshot) = requireNotNull(snapshot.diagnostics()?.witness)
            .violations.filterIsInstance<ProgramDiagnostic.HardConstraint>().first()
        runtime.updateObserved(2uL, listOf(1u), ByteArray(6), 2u).use {
            check(it.state() == "unsatisfied" && failure(it).fieldCase == null)
        }
        fun field(input: UInt, from: UByte, to: UByte) = ProgramGradientField(inputIndex = input,
            stops = listOf(ProgramGradientStop(0.0, ProgramRgb8(from, from, from)),
                ProgramGradientStop(1.0, ProgramRgb8(to, to, to))), coordinate = "time")
        val fields = listOf(field(1u, 240u, 239u), field(0u, 0u, 1u))
        runtime.updateGradientFields(3uL, ByteArray(6), fields).use { modeled ->
            check(modeled.state() == "ready")
            val reports = modeled.coordinateFieldAssessments()
            check(reports.map { it.field.inputIndex } == listOf(0u, 1u))
            check(reports.all { it.coordinateInputIndex == 0u && it.caseOffset == 0uL })
            check(reports[0].field.witnesses.map { it.local.nominal.red.toInt() } == listOf(0, 1, 1))
            check(reports[1].field.witnesses.map { it.local.nominal.red.toInt() } == listOf(240, 240, 239))
        }
        runtime.updateGradientFields(4uL, ByteArray(6), listOf(field(0u, 64u, 65u), field(1u, 65u, 64u))).use {
            check(it.state() == "unsatisfied")
            val origin = requireNotNull(failure(it).fieldCase)
            val group = it.coordinateFieldAssessments().filter { row -> row.coordinateInputIndex.toULong() == origin.inputIndex }
            check(group.size == 2)
            val witnesses = group.map { row -> row.field.witnesses[origin.caseIndex.toInt()].local }
            check(witnesses[0].numerator == witnesses[1].numerator && witnesses[0].denominator == witnesses[1].denominator)
            check(it.sharedGradientRegions(0u) == null)
        }
        val descending = ProgramGradientField(inputIndex = 1u, coordinate = "time", stops = listOf(
            ProgramGradientStop(0.0, ProgramRgb8(64u, 64u, 64u)),
            ProgramGradientStop(0.5, ProgramRgb8(63u, 63u, 63u)),
            ProgramGradientStop(1.0, ProgramRgb8(63u, 63u, 63u))))
        runtime.updateGradientFields(5uL, ByteArray(6), listOf(descending, field(0u, 63u, 65u))).use {
            val regions = requireNotNull(it.sharedGradientRegions(0u))
            val event = (regions[1] as ProgramGradientRegion.At).at
            check(event.inputIndex == 0u && event.segmentIndex == 0u)
            check(event.numerator.toInt() == 1 && event.denominator.toInt() == 4)
            check(it.sharedGradientRegions(1u) == null)
        }
    }
}

private fun verifyPublishedV03AuthoringAbi() {
    // Эти JVM-сигнатуры взяты из опубликованного SDK v0.3: пересборка Kotlin-клиента скрыла бы их потерю.
    val optionsType = ProgramWireColorOptionsV3::class.java
    val fields = arrayOf(ProgramWireColorDomainV3::class.java, ProgramWireColorIdentityV3::class.java,
        Double::class.javaObjectType, UInt::class.java, ProgramWireToneV3::class.java)
    val marker = Class.forName("kotlin.jvm.internal.DefaultConstructorMarker")
    val legacy = optionsType.getConstructor(*fields, marker).newInstance(
        ProgramWireColorDomainV3.NEUTRAL, null, 1.5, 0u, null, null) as ProgramWireColorOptionsV3
    check(legacy.domain == ProgramWireColorDomainV3.NEUTRAL && legacy.appearance == 0u)
    check(legacy.referenceAppearance == null)
    val defaults = optionsType.getConstructor(*fields, Int::class.javaPrimitiveType!!, marker).newInstance(
        null, null, null, null, null, 31, null) as ProgramWireColorOptionsV3
    check(defaults == ProgramWireColorOptionsV3())

    val reference = ProgramWireColorOptionsV3(referenceAppearance = 5u)
    val copied = optionsType.getMethod("copy-iC4mN9g", *fields).invoke(
        reference, reference.domain, reference.identity, reference.maxChange, reference.appearance, reference.tone)
    check(copied == reference)
    val defaultCopy = optionsType.getMethod("copy-iC4mN9g\$default", optionsType, *fields,
        Int::class.javaPrimitiveType!!, Any::class.java).invoke(null,
        reference, null, null, 1.0, null, null, 27, null) as ProgramWireColorOptionsV3
    check(defaultCopy.maxChange == 1.0 && defaultCopy.referenceAppearance == 5u)

    val builder = ProgramWireBuilderV3()
    ProgramWireBuilderV3::class.java.getMethod("assignment", List::class.java).invoke(builder, emptyList<UInt>())
    bytesEqual(builder.finish(), ProgramWireBuilderV3().assignment(emptyList(), ProgramWireAssignmentOptionsV3()).finish())
}

private fun verifyGradient(wire: ByteArray) {
    val stops = listOf(ProgramGradientStop(0.0, ProgramRgb8(0u, 0u, 0u)),
        ProgramGradientStop(0.125, ProgramRgb8(1u, 1u, 1u)), ProgramGradientStop(1.0, ProgramRgb8(3u, 3u, 3u)))
    compileProgramWire(wire, 1u).use { runtime ->
        runtime.updateGradient(1uL, rgb(0, 0, 0), 0u, stops).use { snapshot ->
            val field = requireNotNull(snapshot.gradientAssessment())
            check(field.stops == stops && field.regionCount == 11uL && field.rendering == "unknown")
            val witness = field.witnesses.last()
            check(witness.segmentIndex == 1u && witness.local == ProgramFieldWitness(3u, 4u, stops.last().color))
        }
    }
}

private fun verifyDeclaredField(wire: ByteArray) {
    val start = ProgramRgb8(0u, 0u, 0u)
    val end = ProgramRgb8(2u, 2u, 2u)
    val expected = ProgramFieldAssessment(0u, start, end,
        "opaque-affine-encoded-srgb8-half-up-v1", "whole-field", "unknown", 7u, listOf(
            ProgramFieldWitness(0u, 1u, start),
            ProgramFieldWitness(1u, 4u, ProgramRgb8(1u, 1u, 1u)),
            ProgramFieldWitness(3u, 4u, end),
        ))
    var rejected: ProgramSnapshot? = null
    var accepted: ProgramSnapshot? = null
    val ownedReport: ProgramFieldAssessment
    try {
        ownedReport = compileProgramWire(wire, 1u).use { runtime ->
            val table = runtime.updateObserved(1uL, listOf(9u), rgb(255, 255, 255), 1u).use { previous ->
                check(previous.state() == "ready" && previous.fieldAssessment() == null)
                previous.copyOutputTable()
            }
            val host = object : ProgramUpdateHost {
                override fun accept(snapshot: ProgramSnapshot): Boolean {
                    rejected = snapshot
                    return false
                }
            }
            check(!runtime.updateDeclaredFieldWith(2uL, rgb(17, 17, 17), 0u, start, end, host))
            requireNotNull(rejected).let {
                check(it.state() == "ready" && it.revision() == 2uL)
                check(it.fieldAssessment() == expected)
            }
            runtime.updateObserved(1uL, listOf(9u), rgb(255, 255, 255), 1u).use { replay ->
                check(replay.revision() == 1uL && replay.fieldAssessment() == null)
                check(replay.copyOutputTable() == table)
            }
            val field = runtime.updateDeclaredField(2uL, rgb(199, 199, 199), 0u, start, end)
            accepted = field
            check(field.state() == "ready")
            val report = requireNotNull(field.fieldAssessment())
            check(report == expected)
            try {
                runtime.updateDeclaredField(2uL, rgb(0, 0, 0), 0u, end, start).close()
                error("reversed field replaced an accepted revision")
            } catch (failure: LabColorsException.Refused) {
                check(failure.code == "program_update" && failure.operation == "updateDeclaredField")
            }
            runtime.updateDeclaredField(2uL, rgb(199, 199, 199), 0u, start, end).use { fieldReplay ->
                check(fieldReplay.state() == "ready" && fieldReplay.revision() == 2uL)
                check(fieldReplay.fieldAssessment() == report)
            }
            runtime.updateDeclaredField(3uL, rgb(0, 0, 0), 0u, end, start).use { reversed ->
                val reverseReport = requireNotNull(reversed.fieldAssessment())
                check(reverseReport.from == end && reverseReport.to == start)
                check(reverseReport.regionCount == expected.regionCount)
            }
            runtime.updateObserved(4uL, listOf(9u), rgb(255, 255, 255), 1u).use { restored ->
                check(restored.fieldAssessment() == null)
                check(restored.copyOutputTable() == table)
            }
            report
        }
        check(requireNotNull(rejected).fieldAssessment() == expected)
        check(requireNotNull(accepted).fieldAssessment() == ownedReport)
    } finally {
        rejected?.close()
        accepted?.close()
    }
    check(ownedReport == expected)
}

private fun verifyRasterReference() {
    // The trial graph observes the opacity supplied by Core. Every drawn key
    // is backed by a ready graph snapshot from the actual environment.
    fun makeRuntime(observed: Boolean): ProgramRuntime {
        val builder = ProgramWireBuilderV3().apply {
            source(1u, rgb(0, 0, 0)); fixedTarget(2u, 1u)
            opacityInput(3u, 0.5); solidPaint(4u, 2u); opacityPaint(5u, 4u, 3u)
            surfaceInputPort(6u); inputSurface(8u, 6u); pointOccurrence(10u, 5u, 8u); output(13u, 5u)
            if (observed) compose(emptyList(), opacities = listOf(3u))
            else compose(emptyList(), selectedOpacities = mapOf(3u to ProgramWireOpacityAlternativesV3.Values(listOf(1.0))))
        }
        return compileProgramWire(builder.finish(), 1u)
    }
    makeRuntime(false).use { program -> makeRuntime(true).use { trials ->
        val white = rgb(255, 255, 255)
        val paints = mutableMapOf(0u to program.updateObserved(1uL, listOf(1u), white, 1u).use { it.outputOpacity(0u) })
        val proposals = object : MaterialRasterProposals {
            override fun prepare(action: String, opacities: Map<UInt, Double>, slot: UInt): MaterialRasterPreparation {
                check(action == "try-opacity")
                return trials.updateObservedWithOpacities(slot.toULong(), listOf(1u), white, 1u, opacities).use {
                    check(it.state() == "ready")
                    paints[slot] = it.outputOpacity(0u)
                    MaterialRasterPreparation.Ready(slot)
                }
            }
        }
        val phases = mutableListOf<UByte>()
        val renderer = object : MaterialRasterRenderer {
            override fun draw(input: UInt?, byte: UByte): MaterialRasterImage {
                if (input == null) phases.add(byte)
                val channel = if (input != null && byte == 37.toUByte()) (255 * (1 - paints.getValue(input))).toInt() else 0
                return MaterialRasterImage(1u, 1u, rgb(channel, byte.toInt(), 0, 255))
            }
        }
        val result = program.compareMaterialRasters(false, true, emptyMap(), proposals, renderer)
        check(result.action == "restored" && result.fieldRelation == "not-dirtier" && paints.getValue(result.input) == 1.0)
        check(phases == ((0..37).toList() + (0..255).toList()).map { it.toUByte() })
    } }
    val original = rgb(120, 120, 120, 255, 30, 31, 32, 255)
    val changed = original.copyOf().apply { this[4] = 29 }
    check(captureRasterReference(2u, 1u, changed.copyOf(4)) == null)
    check(paintProposal(rgb(120, 120, 120), rgb(159, 159, 159), 0.5) == 0x515151u)
    check(paintProposal(rgb(0, 0, 0), rgb(255, 255, 255), 0.5) == null)
    val choice = requireNotNull(captureRasterReference(2u, 1u, original)).use { reference ->
        reference.start(2u, 1u, original, true).use {
            check(it.action() == "preserved")
            check(it.fieldRelation(false) == "unavailable")
            check(it.fieldRelation(true) == "not-dirtier")
        }
        reference.start(2u, 1u, changed, true).use {
            it.proposalLimit()
            it.refused(false)
            check(it.action() == "proposal-limit")
            check(it.fieldRelation(true) == "incomparable")
        }
        reference.start(2u, 1u, changed, true)
    }
    // The choice retains its captured reference after the native wrapper closes.
    choice.use {
        check(it.action() == "try-inverse")
        it.inspect(2u, 1u, changed)
        check(it.action() == "try-visible")
        it.inspect(2u, 1u, original)
        check(it.action() == "restored")
        check(it.fieldRelation(true) == "not-dirtier")
    }
}

/** The same external consumer checks run against installed Android and JVM packages. */
private fun verifyLocalColorApplications() {
    verifyManagedMaterialOpacities()
    verifySelectedMaterial()
    verifyHalfOpaqueRolePreference()
    verifyExplicitToneRoleReport()
    verifyUnavailableColorApplication()
    verifyRegisteredPixels()
    verifyPlacedPixelViews()
    fun gray(v: UByte) = ProgramRgb8(v, v, v)
    val day = mapOf("page" to gray(255u), "rail" to gray(0u))
    val night = mapOf("page" to gray(0u), "rail" to gray(255u))
    colors(reference = day).use { c ->
        val page = c.surface("page")
        val rail = c.surface("rail")
        val panel = c.fixed("glass", gray(32u)).on(rail, opacity = 0.5)
        val ink = c.role("lettering", gray(102u), neutral = true)
        val body = ink.on(page, contrast = Wcag22Criterion.SC143_TEXT_DEFAULT)
        fun stop(input: UByte, desired: UByte) =
            ColorToneStop(ColorToneValue.Swatch(gray(input)), ColorToneValue.Swatch(gray(desired)))
        val label = ink.on(panel.surface(), contrast = Wcag22Criterion.SC143_TEXT_DEFAULT,
            tone = ColorToneCurve(listOf(stop(0u, 240u), stop(255u, 32u))))
        c.separate(body, label, minimum = 0.05, maximum = 2.0)
        val tint = c.reapply(body, rail, opacity = 0.03)
        val outputs = listOf(tint, label, panel, label, body)
        c.compile(outputs).use { program ->
            program.resolve(day).use { light ->
                program.resolve(night).use { dark ->
                    check(light.state() == "ready" && dark.state() == "ready")
                    for (frame in listOf(light, dark)) {
                        check(frame.copyPaints() == outputs.map { requireNotNull(frame.paint(it)) })
                    }
                    check(light.paint(panel)?.opacity == 0.5)
                    light.snapshot().use { check(it.outputCount() == 4uL) }
                    val firstBody = requireNotNull(light.paint(body))
                    val firstLabel = requireNotNull(light.paint(label))
                    val nextBody = requireNotNull(dark.paint(body))
                    val nextTint = requireNotNull(dark.paint(tint))
                    check(nextTint.rgb == nextBody.rgb && nextTint.opacity == 0.03)
                    check(firstBody.rgb != firstLabel.rgb && firstBody.rgb != nextBody.rgb)
                    check(light.paint(body) == firstBody)
                }
            }
        }
    }
}

private fun verifyChangedAnchors() {
    fun gray(code: UByte) = ProgramRgb8(code, code, code)
    colors().use { c ->
        val page = c.surface("page")
        val dark = c.fixed("dark", gray(32u)).on(page)
        val light = c.fixed("light", gray(120u)).on(page)
        c.orderByLightness(listOf(dark, light))
        val context = mapOf("page" to gray(255u))
        c.compile(listOf(dark, light)).use { p ->
            p.resolve(context, anchors = mapOf("dark" to gray(70u))).use { check(it.paint(dark)?.rgb == gray(70u)) }
            val refused = p.resolveWith(context, anchors = mapOf("dark" to gray(120u)), host = object : ColorUpdateHost {
                override fun accept(frame: ColorFrame): Boolean = error("conflict reached the host")
            })
            refused.frame.use { check(!refused.accepted && it.state() == "unsatisfied") }
            p.resolve(context).use { check(it.paint(dark)?.rgb == gray(70u)) }
        }
    }
}

private fun verifyStableReferenceRelations() {
    fun gray(code: UByte) = ProgramRgb8(code, code, code)
    val reference = mapOf("page" to gray(255u))
    for (hierarchy in listOf(false, true)) for (stable in listOf(false, true)) {
        val declaration = if (stable) colorsWithStableRelations(reference) else colors(reference)
        declaration.use { c ->
            val page = c.surface("page")
            val strong = c.fixed("strong", gray(32u)).on(page)
            val weak = c.fixed("weak", gray(120u)).on(page)
            if (hierarchy) c.preserveTonalHierarchy(listOf(strong, weak)) else c.separate(strong, weak)
            c.compile(listOf(strong)).use { program ->
                program.resolve(reference).use { check(it.state() == "ready") }
                val edits = mapOf("strong" to gray(if (hierarchy) 80u else 120u))
                if (stable) {
                    val declined = program.resolveWith(reference, anchors = edits, host = object : ColorUpdateHost {
                        override fun accept(frame: ColorFrame): Boolean = error("a conflicting frame reached the installer")
                    })
                    declined.frame.use { frame ->
                        check(!declined.accepted && frame.state() == "unsatisfied")
                        val requirement = if (hierarchy) ColorRequirement.TONAL_HIERARCHY else ColorRequirement.PAIR_SEPARATION
                        check(frame.violations(strong).first().requirement == requirement)
                    }
                    program.resolve(reference).use { check(it.paint(strong)?.rgb == gray(32u)) }
                } else {
                    program.resolve(reference, anchors = edits).use { frame ->
                        check(frame.state() == "ready" && frame.paint(strong)?.rgb == edits.getValue("strong"))
                    }
                }
            }
        }
    }
}

private fun verifyDerivedCharacterUsesTheCurrentPigment() {
    val red = ProgramRgb8(255u, 59u, 48u)
    val green = ProgramRgb8(52u, 199u, 89u)
    val reference = mapOf("page" to ProgramRgb8(255u, 255u, 255u))
    colorsWithStableRelations(reference).use { c ->
        val page = c.surface("page")
        val brand = c.fixed("brand", red)
        check(runCatching { brand.withCharacter(Double.NaN) }.exceptionOrNull() is LabColorsException)
        val fill = brand.on(page)
        val alpha = c.opacity("label-alpha", 1.0)
        val label = brand.withCharacter(0.12, ProgramRgb8(16u, 16u, 18u)).use { tinted ->
            tinted.on(fill.surface(), alpha, contrast = Wcag22Criterion.SC143_TEXT_DEFAULT)
        }
        val repeated = c.reapply(label, page)
        c.compile(listOf(fill, label, repeated)).use { program ->
            for (pigment in listOf(red, green)) {
                program.resolve(reference, anchors = mapOf("brand" to pigment), opacities = mapOf("label-alpha" to 1.0)).use { frame ->
                    check(frame.state() == "ready" && frame.paint(fill)?.rgb == pigment)
                    val ink = requireNotNull(frame.paint(label))
                    check(ink == frame.paint(repeated) && ink.opacity == 1.0)
                    check(if (pigment == red) ink.rgb.red > ink.rgb.green else ink.rgb.green > ink.rgb.red)
                }
            }
        }
    }
}

private fun verifyVisibleLightnessOrder() {
    fun gray(code: UByte) = ProgramRgb8(code, code, code)
    for (allowTies in listOf(false, true)) {
        colors().use { c ->
            val clear = c.fixed("clear", gray(0u))
            val applications = listOf("low", "middle", "high").map { clear.on(c.surface(it), opacity = 0.0) }
            if (allowTies) c.orderByLightness(applications, allowTies = true) else c.orderByLightness(applications)
            c.compile(listOf(applications.first())).use { program ->
                val surfaces = mapOf("low" to gray(0u), "middle" to gray(128u), "high" to gray(255u))
                program.resolve(surfaces).use { ready ->
                    ready.snapshot().use { snapshot ->
                        val pairs = requireNotNull(snapshot.assessmentReport()).cells.mapNotNull {
                            it.assessment as? ProgramConstraintAssessment.VisibleLightnessOrder
                        }
                        check(pairs.map { it.darker to it.lighter } == listOf(gray(0u) to gray(128u), gray(128u) to gray(255u)))
                        check(pairs.all { it.verdict == ProgramAssessmentVerdict.PASS && it.allowTies == allowTies &&
                            it.delta > 0 && it.deltaLower == it.delta && it.deltaUpper == it.delta })
                    }
                }
                program.resolve(surfaces + ("high" to gray(128u))).use { tied ->
                    check(tied.state() == if (allowTies) "ready" else "unsatisfied")
                    if (!allowTies) {
                        val issue = tied.violations(applications[1]).single()
                        check(issue.requirement == ColorRequirement.LIGHTNESS_ORDER)
                        check(issue.participants.map { it.backdrop } == listOf(listOf("middle"), listOf("high")))
                        check(tied.violations(applications[0]).isEmpty())
                    }
                }
            }
        }
    }
}

private fun verifyReferencePairSeparation(wire: ByteArray) {
    val white = ProgramRgb8(255u, 255u, 255u)
    val black = ProgramRgb8(0u, 0u, 0u)
    val reference = mapOf("page" to white, "rail" to black)
    colors(reference).use { c ->
        val transparent = c.fixed("clear", black)
        val left = transparent.on(c.surface("page"), opacity = 0.0)
        val right = transparent.on(c.surface("rail"), opacity = 0.0)
        c.separate(left, right)
        c.separate(left, right, minimum = 0.25, maximum = 2.0)
        c.separate(right, left)
        c.compile(listOf(left)).use { program ->
            val expected = compileProgramWire(wire, 1u).use { runtime ->
                runtime.updateObserved(1uL, listOf(1u), rgb(255, 255, 255, 0, 0, 0), 2u).use {
                    requireNotNull(it.assessmentReport()).cells
                }
            }
            program.resolve(reference).use { ready ->
                ready.snapshot().use { check(requireNotNull(it.assessmentReport()).cells == expected) }
            }
            program.resolve(mapOf("page" to white, "rail" to white)).use { failed ->
                failed.snapshot().use { snapshot ->
                    val issues = failed.violations(right)
                    check(issues.isNotEmpty())
                    for (violation in issues) {
                        val id = (violation.detail as ProgramDiagnostic.HardConstraint).constraintId
                        val pair = expected.single { it.constraintId == id }.assessment as ProgramConstraintAssessment.VisiblePairSeparation
                        val range = requireNotNull(snapshot.pairSeparationRange(id))
                        check(range.minimum == pair.minimum && range.maximum == pair.maximum)
                    }
                }
            }
        }
    }
}

private fun verifyReferenceTone() {
    fun gray(code: UByte) = ProgramRgb8(code, code, code)
    colors(mapOf("paper" to gray(255u))).use { c ->
        val paper = c.surface("paper")
        val ink = c.role("ink", gray(100u), neutral = true)
        val constant = ink.on(paper, opacity = 0.5, tone = ColorTone.REFERENCE)
        val managed = ink.on(paper, opacity = c.opacity("alpha", 0.5), tone = ColorTone.REFERENCE)
        c.compile(listOf(constant, managed)).use { program ->
            program.resolve(mapOf("paper" to gray(128u)), mapOf("alpha" to 0.5)).use { frame ->
                val first = requireNotNull(frame.paint(constant))
                check(frame.paint(managed) == first)
                check(kotlin.math.abs((first.rgb.red.toInt() + 129) / 2 - 178) <= 2)
            }
        }
    }
}

private fun verifySharedGradientWitness() {
    fun gray(value: Int) = ProgramRgb8(value.toUByte(), value.toUByte(), value.toUByte())
    fun gradient(vararg stops: Pair<Double, Int>) =
        ColorGradient(stops.map { ProgramGradientStop(it.first, gray(it.second)) }, "x")
    colors().use { c ->
        val ink = c.fixed("mark", gray(0))
        val fade = c.opacity("fade", 0.0)
        val left = ink.on(c.surface("left"), opacity = fade)
        val right = ink.on(c.surface("right"), opacity = 0.0)
        c.separate(left, right, minimum = 0.001, maximum = 2.0)
        val fields = mapOf("left" to gradient(0.0 to 66, 1.0 to 65),
            "right" to gradient(0.0 to 65, Double.MIN_VALUE to 65, 1.0 to 66))
        val material = ColorMaterialField("k", direct = listOf(fade))
        c.compile(listOf(right), materialField = material).use { program ->
            program.resolve(gradients = fields).use { frame ->
                val violations = frame.fieldViolations(right)
                val interior = violations.first { it.materialByte == 0.toUByte() }
                check(interior.gradients.keys == setOf("left", "right"))
                check(interior.gradients.values.all { it.local.nominal == gray(65) })
                check(interior.sharedRegion == ColorGradientRegion.Between(
                    ColorGradientEvent("left", 0u, 1u, 2u), ColorGradientEvent("right", 1u, 1u, 2u)))
                check(violations.any { it.materialByte == 1.toUByte() &&
                    it.sharedRegion == ColorGradientRegion.At(ColorGradientEvent("left", 0u, 0u, 1u)) })
            }
        }
    }
}

private fun verifyAuthoredMaterialField(expected: Map<String, List<Int>>) {
    fun color(r: Int, g: Int, b: Int) = ProgramRgb8(r.toUByte(), g.toUByte(), b.toUByte())
    fun pigment(key: String) = expected.getValue(key).let { (r, g, b) -> color(r, g, b) }
    colors().use { c ->
        val outgoing = c.opacity("outgoing", 1.0)
        val incoming = c.opacity("incoming", 0.0)
        val first = c.fixed("placeholder", color(241, 245, 249)).on(c.surface("matte"), opacity = outgoing)
        val photo = c.fixed("photo", color(255, 247, 237)).on(first.surface(), opacity = incoming)
        val role = c.role("outline", color(141, 187, 206), ColorRoleOptions(
            maxHueDeviation = 6.0, chroma = ColorRange(0.045, 0.07), prefer = ColorRolePreference.HUE_AND_CHROMA))
        val outline = role.on(photo.surface())
        c.separate(outline, photo, minimum = 0.09, maximum = 2.0)
        val transition = ColorMaterialField("load", direct = listOf(incoming), complement = listOf(outgoing))
        val context = mapOf("matte" to color(18, 18, 18))
        c.compile(listOf(outline), materialField = transition).use { program ->
            program.resolve(context).use { original ->
                check(original.materialCoordinate() == "load")
                check(original.paint(outline)?.rgb == pigment("dark"))
                val cells = requireNotNull(original.snapshot().use { it.assessmentReport() }).cells
                check(cells.map { it.caseIndex }.toSet() == (0uL..255uL).toSet())
                program.resolve(context, anchors = mapOf("outline" to color(189, 155, 196))).use { changed ->
                    check(changed.paint(outline)?.rgb == pigment("purpleOnDark"))
                }
                check(original.paint(outline)?.rgb == pigment("dark"))
            }
            val spatial = ColorGradient(
                listOf(ProgramGradientStop(0.0, color(16, 16, 16)), ProgramGradientStop(1.0, color(20, 20, 20))), "position")
            val fields = mapOf("matte" to spatial)
            program.resolve(gradients = fields).use { modeled ->
                check(modeled.state() == "modeled" && modeled.paint(outline)?.rgb == pigment("purpleOnDark"))
                check(modeled.snapshot().use { it.gradientAssessment() }?.rendering == "unknown")
            }
            val refused = program.resolveWith(gradients = fields, anchors = mapOf("outline" to color(141, 187, 206)),
                host = object : ColorUpdateHost {
                    override fun accept(frame: ColorFrame): Boolean {
                        check(frame.state() == "modeled" && frame.paint(outline)?.rgb == pigment("dark"))
                        return false
                    }
                })
            refused.frame.use { check(!refused.accepted) }
            program.resolve(gradients = fields).use { check(it.paint(outline)?.rgb == pigment("purpleOnDark")) }
            fun band(lo: Int) = mapOf("matte" to ColorGradient(
                listOf(ProgramGradientStop(0.0, color(lo,lo,lo)), ProgramGradientStop(1.0, color(lo+2,lo+2,lo+2))), "x"))
            val originalAnchor = mapOf("outline" to color(141,187,206))
            program.resolve(gradients = band(18), anchors = originalAnchor).use {
                check(it.paint(outline)?.rgb == pigment("dark"))
            }
            program.resolve(gradients = band(60), priority = ColorResolutionPriority.FIRST_FRAME).use {
                check(it.state() == "modeled" && it.paint(outline)?.rgb == pigment("dark"))
            }
            program.resolve(gradients = band(60)).use { check(it.paint(outline)?.rgb == pigment("lighterBand")) }
            program.resolve(gradients = band(18)).close()
            program.resolve(gradients = band(15), priority = ColorResolutionPriority.FIRST_FRAME).use {
                check(it.state() == "modeled" && requireNotNull(it.paint(outline)).rgb != pigment("dark"))
            }
            val early = program.resolveWith(gradients = band(15), anchors = mapOf("outline" to color(0, 85, 255)),
                priority = ColorResolutionPriority.FIRST_FRAME,
                host = object : ColorUpdateHost { override fun accept(frame: ColorFrame): Boolean = error("unverified field") })
            early.frame.use { check(!early.accepted && it.state() == "incomplete" && it.paint(outline) == null) }
            try {
                program.resolve(gradients = mapOf("matte" to spatial.copy(coordinate = "load"))).close()
                error("spatial and material coordinates cannot be aliased")
            } catch (e: LabColorsException.Refused) { check(e.code == "color_unsupported_context") }
        }
    }
}

private fun verifyRoleLightnessBounds() {
    fun gray(code: UByte) = ProgramRgb8(code, code, code)
    colors().use { c ->
        val ink = c.role("ink", gray(250u), ColorRoleOptions(
            neutral = true, lightness = ColorRange(0.416, 0.417)))
        val uses = listOf("page", "card").map { ink.on(c.surface(it)) }
        c.compile(uses).use { program ->
            program.resolve(mapOf("page" to gray(240u), "card" to gray(48u))).use { frame ->
                check(uses.all { frame.paint(it)?.rgb == gray(76u) })
            }
        }
    }
}

private fun verifyExplicitToneRoleReport() {
    val white = ProgramRgb8(255u, 255u, 255u)
    val dark = ProgramRgb8(36u, 37u, 36u)
    val anchor = ProgramRgb8(110u, 20u, 76u)
    colors(reference = mapOf("surface" to white)).use { c ->
        val ink = c.role("ink", anchor, prefer = ColorRolePreference.HUE_AND_CHROMA)
        val tone = ColorToneCurve(listOf(0.0, 1.0).map {
            ColorToneStop(ColorToneValue.Lightness(it), ColorToneValue.Lightness(0.9))
        })
        val use = ink.on(c.surface("surface"), tone = tone)
        c.compile(listOf(use)).use { program ->
            program.resolve(mapOf("surface" to dark)).use { frame ->
                frame.snapshot().use { snapshot ->
                    val report = requireNotNull(snapshot.referenceSelections()).single()
                    check(snapshot.referencePrefersHueChroma(report.targetId) == true)
                    check(report.preference == ProgramReferencePreference.EXPLICIT_TONE && report.capacity == null)
                    val observed = report.cases.single()
                    check(observed.referenceVisible == anchor && observed.actualBackdrop == dark)
                    check(observed.actualVisible == requireNotNull(frame.paint(use)).rgb)
                }
            }
        }
    }
}

private fun verifyHalfOpaqueRolePreference() {
    fun rgb(r: UByte, g: UByte, b: UByte) = ProgramRgb8(r, g, b)
    val white = rgb(255u, 255u, 255u)
    val navy = rgb(31u, 45u, 92u)
    colors(reference = mapOf("paper" to white)).use { c ->
        val ink = c.role("ink", navy, prefer = ColorRolePreference.HUE_AND_CHROMA)
        val film = ink.on(c.surface("paper"), opacity = 0.5)
        c.compile(listOf(film)).use { program ->
            for ((paper, expected) in listOf(rgb(248u, 244u, 240u) to rgb(28u, 42u, 89u),
                    rgb(21u, 22u, 23u) to rgb(150u, 171u, 228u), white to navy)) {
                program.resolve(mapOf("paper" to paper)).use { frame ->
                    check(frame.state() == "ready")
                    val paint = requireNotNull(frame.paint(film))
                    check(paint.opacity == 0.5 && paint.rgb == expected)
                }
            }
        }
    }
}

private fun verifySelectedMaterial() {
    fun gray(code: UByte) = ProgramRgb8(code, code, code)
    val reference = mapOf("page" to gray(255u), "card" to gray(128u))
    colors(reference).use { c ->
        val page = c.surface("page")
        val card = c.surface("card")
        val material = c.opacity(fromByte = 38u, throughByte = 255u)
        val ink = c.role("ink", gray(0u), ColorRoleOptions(neutral = true, maxChange = 0.0))
        val mark = ink.on(page, material)
        val repeat = c.reapply(mark, card)
        val backing = c.fixed("clear", gray(0u)).on(card, opacity = 0.0)
        c.separate(repeat, backing)
        c.compile(listOf(mark, repeat)).use { program ->
            for ((bg, rgb, alpha) in listOf(Triple(128, 0, 38), Triple(0, 22, 42), Triple(17, 87, 57), Triple(128, 0, 38))) {
                program.resolve(reference + ("card" to gray(bg.toUByte()))).use { frame ->
                    val paint = requireNotNull(frame.paint(mark))
                    check(frame.paint(repeat) == paint && paint.opacity == alpha / 255.0 && paint.rgb == gray(rgb.toUByte()))
                }
            }
        }
        val solid = c.fixed("black", gray(0u))
        val shape = c.opacity("shape", 0.6)
        val strength = c.opacity(preferred = 0.0, alternatives = listOf(1.0))
        val scaled = solid.on(page, listOf(shape, strength), contrast = Wcag22Criterion.SC143_TEXT_DEFAULT)
        val retained = c.reapply(scaled, card)
        val changed = c.reapply(scaled, page, opacity = listOf(shape, shape))
        c.compile(listOf(scaled, retained, changed)).use { program ->
            program.resolve(reference, mapOf("shape" to 0.8)).use { frame ->
                check(frame.paint(scaled)?.opacity == 0.8)
                check(frame.paint(retained) == frame.paint(scaled))
                check(frame.paint(changed)?.opacity == 0.8 * 0.8)
            }
        }
        val label = solid.on(page, c.opacity(0.1, listOf(0.90123, 1.0)), contrast = Wcag22Criterion.SC143_TEXT_DEFAULT)
        val local = c.reapply(label, page, opacity = 0.25)
        c.compile(listOf(label, local)).use { program ->
            program.resolve(mapOf("page" to gray(255u))).use { frame ->
                check(frame.paint(label)?.opacity == 0.90123 && frame.paint(local)?.opacity == 0.25)
            }
        }
    }
}

private fun verifyJointOpacityChoices() {
    fun gray(code: UByte) = ProgramRgb8(code, code, code)
    colors().use { c ->
        val paper = c.surface("paper")
        val white = mapOf("paper" to gray(255u))
        val ink = c.fixed("ink", gray(0u))
        val first = c.opacity(0.5, listOf(1.0))
        val second = c.opacity(0.5, listOf(1.0))
        val bottom = ink.on(paper, first)
        val top = ink.on(bottom.surface(), second, contrast = Wcag22Criterion.SC143_TEXT_DEFAULT)
        c.compile(listOf(bottom, top)).use { program ->
            program.resolve(white).use { frame ->
                check(frame.state() == "ready" && frame.reason() == null)
                check(frame.paint(bottom)?.opacity == 0.5 && frame.paint(top)?.opacity == 1.0)
            }
        }

        val parallel = ink.on(paper, second)
        c.separate(bottom, parallel, minimum = 0.05, maximum = 2.0)
        for (outputs in listOf(listOf(bottom, parallel), listOf(bottom), listOf(parallel))) {
            c.compile(outputs).use { program ->
                program.resolve(white).use { frame ->
                    check(frame.state() == "incomplete" && frame.reason() == "ambiguous-preference")
                    frame.snapshot().use { check(it.reason() == frame.reason()) }
                    check(frame.paint(outputs.first()) == null && frame.violations().isEmpty())
                }
            }
        }
        val text = c.role("text", gray(102u)).on(paper, opacity = 0.98, contrast = Wcag22Criterion.SC143_TEXT_DEFAULT)
        c.compile(listOf(text)).use { program ->
            program.resolve(white, priority = ColorResolutionPriority.FIRST_FRAME).close()
            val context = mapOf("paper" to gray(102u))
            program.resolve(context, priority = ColorResolutionPriority.FIRST_FRAME).use { stopped ->
                check(stopped.reason() == "limit" && stopped.paint(text) == null)
            }
            program.resolve(context).use { check(it.state() == "ready") }
        }
    }
}

private fun verifyDistinctMaterialRanks() {
    colors().use { c ->
        val base = c.surface("backdrop")
        val cyan = c.fixed("cyan", ProgramRgb8(0u, 65u, 88u)).on(base, c.opacity(0.12, listOf(0.4, 0.85, 1.0)))
        val rose = c.fixed("rose", ProgramRgb8(89u, 16u, 82u)).on(base, c.opacity(0.15, listOf(0.5, 0.91)))
        val yellow = c.fixed("yellow", ProgramRgb8(255u, 217u, 64u)).on(cyan.surface(), c.opacity(0.09, listOf(0.6, 0.8, 1.0)))
        c.separate(cyan, rose, minimum = 0.07, maximum = 0.4)
        c.separate(rose, yellow, minimum = 0.13, maximum = 0.53)
        c.compile(listOf(cyan, rose, yellow)).use { program ->
            val context = mapOf("backdrop" to ProgramRgb8(255u, 255u, 255u))
            program.resolve(context, priority = ColorResolutionPriority.FIRST_FRAME).close()
            program.resolve(context).use { quality ->
                check(quality.reason() == "ambiguous-preference" && quality.paint(yellow) == null)
            }
        }
    }
}

private fun verifyFirstFrameRefinement() {
    fun rgb(red: Int, green: Int, blue: Int) = ProgramRgb8(red.toUByte(), green.toUByte(), blue.toUByte())
    val anchor = rgb(128, 0, 38)
    colors(reference = mapOf("map" to rgb(255, 255, 255))).use { c ->
        val ink = c.role("ink", anchor).on(c.surface("map"), c.opacity("alpha", 0.7), tone = ColorTone.REFERENCE)
        val context = mapOf("map" to rgb(112, 112, 112))
        val alpha = mapOf("alpha" to 0.7)
        c.compile(listOf(ink)).use { program ->
            program.resolve(context, alpha, priority = ColorResolutionPriority.FIRST_FRAME).use { early ->
                check(early.state() == "ready")
                program.resolve(context, alpha).use { refined ->
                    val initial = requireNotNull(early.paint(ink))
                    check(initial.rgb == anchor && initial.opacity == 0.7)
                    val paint = requireNotNull(refined.paint(ink))
                    check(paint.rgb == rgb(183, 66, 100))
                    program.resolve(context, alpha, priority = ColorResolutionPriority.FIRST_FRAME).use { displayed ->
                        check(displayed.paint(ink) == paint)
                    }
                }
            }
        }
    }
}

private fun verifyManagedMaterialOpacities() {
    val surfaces = mapOf("paper" to ProgramRgb8(255u, 255u, 255u))
    val c = colors(reference = surfaces)
    val paper = c.surface("paper")
    val ink = c.fixed("ink", ProgramRgb8(0u, 0u, 0u))
    val title = ink.on(paper, c.opacity("secondary", 1.0), contrast = Wcag22Criterion.SC143_TEXT_DEFAULT)
    val film = c.reapply(title, paper, opacity = c.opacity("film", 0.6))
    val echo = c.reapply(film, paper)
    val current = mapOf("secondary" to 0.95, "film" to 0.3)
    c.compile(listOf(title, film, echo)).use { p ->
        p.resolve(surfaces, current).use { old ->
            check(old.state() == "ready" && old.paint(title)?.opacity == 0.95)
            check(old.paint(film)?.opacity == 0.3 && old.paint(echo)?.opacity == 0.3)
            val refusal = p.resolveWith(surfaces, mapOf("secondary" to 0.0, "film" to 1.0), object : ColorUpdateHost {
                override fun accept(frame: ColorFrame): Boolean = error("unreadable title reached host")
            })
            check(!refusal.accepted)
            refusal.frame.use { frame ->
                check(frame.state() == "unsatisfied" && frame.violations(title).first().requirement == ColorRequirement.CONTRAST)
            }
            p.resolve(surfaces, current).use { restored ->
                check(restored.paint(title) == old.paint(title) && restored.paint(film) == old.paint(film))
                old.snapshot().use { a -> restored.snapshot().use { b -> check(b.revision() == a.revision() + 1uL) } }
            }
            p.resolve(surfaces, mapOf("secondary" to 1.0)).use { check(it.missingInputs() == listOf("film")) }
            check(old.paint(echo)?.opacity == 0.3)
        }
    }
}

private fun verifyPlacedPixelViews() {
    val c = colors()
    val paper = c.surface("paper")
    val clear = c.fixed("clear", ProgramRgb8(0u, 0u, 0u))
    val left = clear.on(paper, opacity = 0.0)
    val right = clear.on(paper, opacity = 0.0)
    c.separate(left, right, minimum = 0.5, maximum = 2.0)
    val grid = ColorPixelGrid(3, -2, 4u, 1u)
    val bytes = listOf(0, 255, 0, 255).flatMap { listOf(it, it, it, 255) }.map { it.toByte() }.toByteArray()
    val planes = mapOf("paper" to grid.rgba8(bytes))
    val a = grid.mask(byteArrayOf(1, 1, 0, 0))
    val axis = a.correspondence()
    val first = left.at(a.onAxis(axis))
    val reversed = grid.points(listOf(ColorDevicePixel(6, -2), ColorDevicePixel(5, -2)))
    val good = grid.scene(planes, listOf(first, right.at(reversed.onAxis(axis))))
    val same = grid.rectangle(5, -2, 2u, 1u).onAxis(axis)
    val bad = grid.scene(planes, listOf(first, right.at(same)))
    c.compile(listOf(left, right)).use { program ->
        program.resolveScene(good, priority = ColorResolutionPriority.FIRST_FRAME).use { accepted ->
            check(accepted.state() == "ready")
            val rejected = program.resolveSceneWith(bad, object : ColorUpdateHost {
                override fun accept(frame: ColorFrame): Boolean = error("an unsatisfied frame reached the host")
            })
            check(!rejected.accepted)
            rejected.frame.use { frame ->
                val violations = frame.placedPixelViolations(right)
                check(violations.isNotEmpty())
                for (violation in violations) {
                    val p = violation.pixels.single { it.application.sameAs(left) }.pixel
                    val q = violation.pixels.single { it.application.sameAs(right) }.pixel
                    check(p.x in 3..4 && p.y == -2 && q == ColorDevicePixel(p.x + 2, -2))
                }
            }
            check(accepted.locatedPixelRegion()?.origin == ColorDevicePixel(3, -2))
            check(accepted.paint(left) != null)
            program.resolveScene(good).use { next -> next.snapshot().use { check(it.revision() == 2uL) } }
            grid.scene(planes, emptyList()).use { whole ->
                val result = program.resolveSceneWith(whole, priority = ColorResolutionPriority.QUALITY,
                    host = object : ColorUpdateHost {
                        override fun accept(frame: ColorFrame): Boolean = error("identical samples reached the host")
                    })
                result.frame.use { frame ->
                    check(!result.accepted && frame.state() == "unsatisfied")
                    check(frame.observedPixelRegion()?.origin == ColorDevicePixel(3, -2))
                }
            }
        }
    }
}

private fun verifyRegisteredPixels() {
    fun rgba(vararg gray: Int) = gray.flatMap { listOf(it, it, it, 255) }.map { it.toByte() }.toByteArray()
    val c = colors()
    val ink = c.fixed("clear", ProgramRgb8(0u, 0u, 0u))
    val left = ink.on(c.surface("left"), opacity = 0.0)
    val right = ink.on(c.surface("right"), opacity = 0.0)
    c.separate(left, right, minimum = 0.5, maximum = 2.0)
    val grid = ColorPixelGrid(-4, 7, 2u, 2u)
    val a = grid.rgba8(rgba(0,255,255,0))
    val b = grid.rgba8(rgba(255,0,0,255))
    val changed = b.patchRgba8(-3, 8, 1u, 1u, rgba(0))
    changed.copyRgba8().also { copy ->
        check(copy.contentEquals(rgba(255,0,0,0)))
        copy.fill(0)
    }
    check(changed.copyRgba8().contentEquals(rgba(255,0,0,0)))
    check(b.copyRgba8().contentEquals(rgba(255,0,0,255)))
    c.compile(listOf(left, right)).use { program ->
        val context = mapOf("left" to a, "right" to b)
        program.resolvePixels(context).use { old ->
            check(old.state() == "ready" && old.observedPixelRegion()?.width == 2u)
            val rejected = program.resolvePixelsWith(mapOf("left" to a, "right" to changed), object : ColorUpdateHost {
                override fun accept(frame: ColorFrame): Boolean = error("an unsatisfied frame reached the host")
            })
            check(!rejected.accepted)
            rejected.frame.use { frame ->
                val issue = frame.pixelViolations(right).single()
                check(issue.pixel == ColorDevicePixel(-3, 8) && issue.violation.requirement == ColorRequirement.PAIR_SEPARATION)
            }
            check(old.paint(left) != null)
            program.resolvePixels(context).use { restored -> restored.snapshot().use { check(it.revision() == 2uL) } }
        }
    }
}

private fun verifyUnavailableColorApplication() {
    val white = ProgramRgb8(255u, 255u, 255u)
    val black = ProgramRgb8(0u, 0u, 0u)
    val c = colors()
    val page = c.surface("page")
    val tray = c.surface("tray")
    val ink = c.fixed("legend", black)
    val body = ink.on(page, contrast = Wcag22Criterion.SC143_TEXT_DEFAULT)
    val label = ink.on(tray, contrast = Wcag22Criterion.SC143_TEXT_LARGE_SCALE)
    c.compile(listOf(body, label)).use { program ->
        program.resolve(mapOf("page" to white, "tray" to white)).use { first ->
            val host = object : ColorUpdateHost {
                override fun accept(frame: ColorFrame): Boolean = error("An unusable frame reached the installer")
            }
            val rejected = program.resolveWith(mapOf("page" to white, "tray" to black), host)
            check(!rejected.accepted)
            rejected.frame.use { frame ->
                val issue = frame.violations().single()
                val participant = issue.participants.single()
                check(issue.requirement == ColorRequirement.CONTRAST && participant.role == "legend")
                check(participant.backdrop == listOf("tray") && participant.application.sameAs(label))
                check(frame.violations(body).isEmpty())
                program.resolve(mapOf("page" to white)).use { lost ->
                    check(lost.state() == "stale" && lost.missingInputs() == listOf("tray"))
                    lost.snapshot().use { actual -> frame.snapshot().use { check(actual.revision() == it.revision()) } }
                    check(first.paint(label) != null && lost.paint(label) == null)
                    check(lost.copyPaints() == null)
                }
            }
        }
    }
}

private fun verifyContinuousComposition() {
    val c = colors()
    val alpha = 1.0 / 1024
    val black = ProgramRgb8(0u, 0u, 0u)
    val white = ProgramRgb8(255u, 255u, 255u)
    val lower = c.fixed("white", white).on(c.surface("ramp"), c.opacity("exposure", 0.0))
    val top = c.reapply(lower, lower.surface(), c.opacity(alpha, listOf(0.0)))
    val ramp = ColorGradient(listOf(ProgramGradientStop(0.0, black), ProgramGradientStop(1.0, white)), "clock")
    fun context(exposure: Double) = ColorCompositionContext(emptyMap(), mapOf("ramp" to ramp), mapOf("exposure" to exposure))
    c.compile(listOf(top)).use { program ->
        val result = program.matchComposition(context(0.0), context(alpha))
        check(result.action == "restored" && result.fieldRelation == "unavailable")
        result.frame.use { frame -> check(frame.paint(top)?.opacity == 0.0) }
        check(requireNotNull(result.composition).single().coats == listOf(ColorPaint(white, alpha)))
    }
}

private fun verifyDerivedCharacterWire(fixtures: Map<String, String>) {
    val pigment = rgb(255, 59, 48)
    val prefer = ProgramWireColorPreferenceV3.HUE_AND_CHROMA
    val reference = listOf(ProgramWireReferenceInputV3(31u, rgb(255, 255, 255)))
    val ordinary = graph(ProgramWireBuilderV3().colorTarget(21u, pigment,
        ProgramWireColorOptionsV3(appearance = 61u, character = ProgramWireColorCharacterV3(0.12, rgb(16, 16, 18))),
        prefer), contrast = false).compose(listOf(21u)).finish()
    val referenceTone = graph(ProgramWireBuilderV3().colorTarget(21u, pigment,
        ProgramWireColorOptionsV3(referenceAppearance = 61u, character = ProgramWireColorCharacterV3(0.7)),
        tone = ColorTone.REFERENCE, prefer = prefer), contrast = false).composeReference(listOf(21u), reference).finish()
    val sample = rgb(247, 204, 200)
    fun sampled(current: ByteArray, original: ByteArray? = null) = graph(ProgramWireBuilderV3().colorTarget(
        21u, current, ProgramWireColorOptionsV3(appearance = 61u), ProgramWireCharacterSampleV3(sample, original)),
        contrast = false).compose(listOf(21u)).finish()
    val moved = sampled(rgb(36, 101, 169), pigment)
    val original = sampled(pigment)
    bytesEqual(original, sampled(pigment, pigment))
    compileProgramWire(original, 1u).use { runtime ->
        runtime.updateObserved(1uL, listOf(1u), reference.single().rgb, 1u).use { frame ->
            bytesEqual(sample, frame.outputRgb(0u))
        }
    }
    for ((name, wire) in listOf("derivedCharacter" to ordinary, "derivedCharacterReferenceTone" to referenceTone,
                                "sampledCharacter" to moved)) {
        bytesEqual(requireNotNull(fixtures[name]).wireBytes(), wire)
        compileProgramWire(wire, 1u).use { runtime ->
            runtime.updateObserved(1uL, listOf(1u), reference.single().rgb, 1u).use { check(it.state() == "ready") }
        }
    }
}

private fun verifyDerivedVisibleFilm() {
    val paper = rgb(120, 80, 120)
    val brand = rgb(100, 150, 160)
    val replacement = rgb(110, 145, 155)
    val originalPaint = rgb(80, 220, 200)
    // At half chromatic strength the visible samples are (126,144,148) and (127,141,145).
    // Each paint below reproduces its sample at 50% over paper.
    val halfPaint = rgb(132, 208, 176)
    val reboundHalfPaint = rgb(134, 202, 170)
    fun wire(character: ProgramWireColorCharacterV3?) = ProgramWireBuilderV3().apply {
        colorTarget(21u, brand, ProgramWireColorOptionsV3(appearance = 61u, maxChange = 0.0,
            character = character, palette = listOf(originalPaint, halfPaint, reboundHalfPaint)))
        compose(listOf(21u)); surfaceInputPort(31u); inputSurface(51u, 31u)
        solidPaint(41u, 21u); opacityInput(42u, 0.5); opacityPaint(43u, 41u, 42u)
        pointOccurrence(61u, 43u, 51u); output(91u, 43u)
    }.finish()
    fun checkFilm(runtime: ProgramRuntime, paint: ByteArray) {
        runtime.updateObserved(1uL, listOf(1u), paper, 1u).use { frame ->
            check(frame.state() == "ready")
            bytesEqual(paint, frame.outputRgb(0u))
            check(frame.outputOpacity(0u) == 0.5)
        }
    }
    compileProgramWire(wire(null), 1u).use { checkFilm(it, originalPaint) }
    compileProgramWire(wire(ProgramWireColorCharacterV3(0.5)), 1u).use { runtime ->
        checkFilm(runtime, halfPaint)
        requireNotNull(runtime.withAnchors(listOf(21u), replacement)).use { edited -> checkFilm(edited, reboundHalfPaint) }
    }
}

fun verifyReferenceBackdropSeparationWire(fixture: String) {
    val builder = ProgramWireBuilderV3()
        .referenceBackdropSeparationHard(0x01020304u, 0x10203040u, 0.375, 3.25)
        .referenceBackdropSeparationHard(UInt.MAX_VALUE, 0x80706050u, -0.0, 1.0)
        .referenceBackdropSeparationHard(0u, UInt.MAX_VALUE, 1.0, Double.MAX_VALUE)
    val before = fixture.wireBytes()
    bytesEqual(before, builder.finish())
    for ((lower, upper) in listOf(-0.01 to 1.0, 1.01 to 2.0, 0.0 to 0.99, Double.NaN to 1.0,
        0.0 to Double.NaN, 0.0 to Double.POSITIVE_INFINITY)) {
        check(runCatching { builder.referenceBackdropSeparationHard(3u, 61u, lower, upper) }
            .exceptionOrNull() is ProgramWireException.InvalidDeclaration)
        bytesEqual(before, builder.finish())
    }
}

private fun verifyExactPigmentDomains(fixture: String) {
    val pigments = listOf(rgb(128, 255, 1), rgb(1, 128, 255), rgb(128, 1, 255))
    val exact = ProgramWireBuilderV3()
        .computedTarget(21u, ProgramWireDomainV3.Palette(pigments), rgb(30, 31, 32), 1.5)
        .colorTarget(22u, rgb(17, 18, 19), ProgramWireColorOptionsV3(palette = pigments))
    val encoded = fixture.wireBytes()
    bytesEqual(encoded, exact.finish())
    for (bad in listOf(emptyList(), listOf(rgb(1, 2)), listOf(pigments[0], pigments[0].copyOf()))) {
        check(runCatching { exact.computedTarget(23u, ProgramWireDomainV3.Palette(bad), rgb(0, 0, 0), 2.0) }
            .exceptionOrNull() is ProgramWireException.InvalidDeclaration)
        bytesEqual(encoded, exact.finish())
    }
    check(runCatching { exact.colorTarget(23u, rgb(1, 2, 3),
        ProgramWireColorOptionsV3(domain = ProgramWireColorDomainV3.NEUTRAL, palette = pigments)) }
        .exceptionOrNull() is ProgramWireException.InvalidDeclaration)
    bytesEqual(encoded, exact.finish())
}

private fun verifyCleanPreference(wire: ByteArray) {
    val options = ProgramWireColorOptionsV3(appearance = 5u, cleanRadius = 0.01)
    bytesEqual(wire, ProgramWireBuilderV3().apply {
        colorTarget(3u, rgb(0, 199, 64), options)
        surfaceInputPort(1u); solidPaint(4u, 3u); inputSurface(2u, 1u)
        pointOccurrence(5u, 4u, 2u); output(6u, 4u); compose(listOf(3u))
    }.finish())
    colors().use { c ->
        val page = c.surface("page")
        val anchor = ProgramRgb8(0u, 199u, 64u)
        val ink = c.role("ink", anchor)
        val accent = ink.preferClean(within = 0.01).on(page)
        val original = ink.on(page)
        c.compile(listOf(accent, original)).use { program ->
            program.resolve(mapOf("page" to ProgramRgb8(255u, 255u, 255u))).use { frame ->
                check(frame.paint(original)?.rgb == anchor)
                check(frame.paint(accent)?.rgb == ProgramRgb8(0u, 200u, 66u))
            }
        }
    }
}

fun verifyProgramAuthoringV3(fixtures: Map<String, String>, materialOutline: Map<String, List<Int>>) {
    verifyCleanPreference(fixtures.getValue("cleanPreference").wireBytes())
    verifyExactPigmentDomains(fixtures.getValue("pigmentSets"))
    verifyReferenceBackdropSeparationWire(fixtures.getValue("referenceBackdropSeparation"))
    verifyDerivedCharacterWire(fixtures)
    verifyDerivedVisibleFilm()
    verifyStableReferenceRelations()
    verifyDerivedCharacterUsesTheCurrentPigment()
    verifyContinuousComposition()
    verifyJointOpacityChoices()
    verifyDistinctMaterialRanks()
    verifyFirstFrameRefinement()
    verifyReferenceTone()
    verifyRoleLightnessBounds()
    verifyAuthoredMaterialField(materialOutline)
    verifySharedGradientWitness()
    for ((prefer, name) in listOf(null to "referenceVisibleTone",
        ProgramWireColorPreferenceV3.HUE_AND_CHROMA to "referenceVisibleToneHueChroma")) {
        val builder = graph(ProgramWireBuilderV3().colorTarget(21u, rgb(68, 68, 68),
            ProgramWireColorOptionsV3(referenceAppearance = 61u), tone = ColorTone.REFERENCE, prefer = prefer), contrast = false)
        val wire = builder.composeReference(listOf(21u), listOf(ProgramWireReferenceInputV3(31u, rgb(255, 255, 255)))).finish()
        bytesEqual(requireNotNull(fixtures[name]).wireBytes(), wire)
        compileProgramWire(wire, 1u).close()
    }
    val character = graph(ProgramWireBuilderV3().colorTarget(21u, rgb(13, 61, 56),
        ProgramWireColorOptionsV3(referenceAppearance = 61u), ProgramWireColorPreferenceV3.HUE_AND_CHROMA))
        .composeReference(listOf(21u), listOf(ProgramWireReferenceInputV3(31u, rgb(255, 255, 255)))).finish()
    compileProgramWire(character, 1u).use { runtime ->
        runtime.updateObserved(1uL, listOf(1u), rgb(115, 127, 118), 1u).use { snapshot ->
            bytesEqual(rgb(0, 21, 16), snapshot.outputRgb(0u))
            check(snapshot.referencePrefersHueChroma(21u) == true)
            check(snapshot.referencePrefersHueChroma(22u) == null)
        }
    }
    verifyLocalColorApplications()
    verifyChangedAnchors()
    verifyVisibleLightnessOrder()
    verifyReferencePairSeparation(requireNotNull(fixtures["mixedPairSeparations"]).wireBytes())
    verifyRasterReference()
    verifyPublishedV03AuthoringAbi()
    verifyAuthoredComposition()
    verifyVisiblePairComparesFinalColorsOnTheirOwnSurfaces()
    val referenceOptions = ProgramWireColorOptionsV3(referenceAppearance = 5u)
    check(referenceOptions.copy() == referenceOptions)
    check(referenceOptions.copy(maxChange = 1.0).referenceAppearance == 5u)
    check(referenceOptions.copy(referenceAppearance = 0u).referenceAppearance == 0u)
    check(referenceOptions.copy(referenceAppearance = null) != referenceOptions)
    val box = graph(ProgramWireBuilderV3().apply {
        computedTarget(21u, ProgramWireDomainV3.Box(rgb(0, 0, 0), rgb(15, 15, 15)), rgb(8, 9, 10), 2.0)
    }).assignment(listOf(21u)).finish()
    val gray = graph(ProgramWireBuilderV3().apply {
        computedTarget(21u, ProgramWireDomainV3.Gray(0u, 255u), rgb(128, 128, 128), 2.0)
    }).assignment(listOf(21u)).finish()
    fun colorWire(options: ProgramWireColorOptionsV3) = graph(ProgramWireBuilderV3().apply {
        colorTarget(21u, rgb(0, 103, 244), options)
    }, contrast = false).apply {
        visibleSeparationHard(81u, 61u, 0.05, 0.8)
    }.assignment(listOf(21u)).finish()
    val contextual = colorWire(contextualOptions())
    val relative = ProgramWireColorIdentityV3(maxHueDeviation = 12.0, chromaRelative = 2.0 / 3.0 to 1.0, lightness = 0.2 to 0.9)
    val relativeChroma = colorWire(contextualOptions().copy(identity = relative))
    val inverseTone = listOf(0.0 to 1.0, 1.0 to 0.0)
    val backdropTone = graph(ProgramWireBuilderV3().apply {
        colorTarget(21u, rgb(68, 68, 68), ProgramWireColorOptionsV3(appearance = 61u), backdropTone = inverseTone)
    }, contrast = false).compose(listOf(21u)).finish()
    compileProgramWire(backdropTone, 1u).use { runtime ->
        for ((revision, gray) in listOf(0, 255, 0).withIndex()) {
            runtime.updateObserved(revision.toULong() + 1uL, listOf(1u), rgb(gray, gray, gray), 1u).use { frame ->
                check(frame.state() == "ready")
                bytesEqual(ByteArray(3) { (255 - gray).toByte() }, frame.outputRgb(0u))
            }
        }
    }
    val swatches = listOf(Lightness(0.0) to Swatch(rgb(255, 255, 255)), Swatch(rgb(255, 0, 0)) to Swatch(rgb(34, 34, 34)),
        Swatch(rgb(255, 255, 255)) to Lightness(0.0))
    for ((from, name) in listOf(null to "sampledBackdropTone", 31u to "sampledInputTone")) {
        val wire = graph(ProgramWireBuilderV3().apply {
            colorTarget(21u, rgb(68, 68, 68), ProgramWireColorOptionsV3(appearance = 61u), tone = swatches, from = from)
        }, contrast = false).compose(listOf(21u)).finish()
        bytesEqual(requireNotNull(fixtures[name]).wireBytes(), wire)
        compileProgramWire(wire, 1u).use { runtime ->
            val samples = listOf(rgb(0, 0, 0) to 255, rgb(255, 0, 0) to 34, rgb(255, 255, 255) to 0, rgb(255, 0, 0) to 34)
            for ((index, sample) in samples.withIndex()) {
                runtime.updateObserved(index.toULong() + 1uL, listOf(1u), sample.first, 1u).use { frame ->
                    check(frame.state() == "ready")
                    bytesEqual(ByteArray(3) { sample.second.toByte() }, frame.outputRgb(0u))
                }
            }
        }
    }
    val fixed = graph(ProgramWireBuilderV3().apply {
        source(11u, rgb(0, 0, 0)); fixedTarget(21u, 11u)
    }).assignment(emptyList()).finish()
    val encodingOnly = ProgramWireBuilderV3().apply {
        colorTarget(21u, rgb(5, 7, 9))
        colorTarget(22u, rgb(80, 80, 80), ProgramWireColorOptionsV3(domain = ProgramWireColorDomainV3.NEUTRAL))
        colorTarget(23u, rgb(90, 90, 90), contextualOptions().copy(domain = ProgramWireColorDomainV3.NEUTRAL))
        computedTarget(24u, ProgramWireDomainV3.Box(rgb(1, 2, 3), rgb(4, 5, 6)), rgb(7, 8, 9), -0.0)
        computedTarget(25u, ProgramWireDomainV3.Gray(11u, 12u), rgb(13, 14, 15), 3.0)
        pointOccurrence(26u, 27u, 28u); visibleSeparationHard(29u, 26u, -0.0, 2.0)
        assignment(emptyList())
    }.finish()
    val composeTargets = listOf(0x01020304u, 0xffffffffu, 0u)
    val composeReference = listOf(ProgramWireReferenceInputV3(0x10203040u, rgb(1, 128, 255)),
        ProgramWireReferenceInputV3(0xffffffffu, rgb(254, 129, 0)))
    val materials = listOf(UInt.MAX_VALUE, 3u)
    val materialBuilder = ProgramWireBuilderV3()
    check(runCatching { materialBuilder.composeReference(composeTargets, composeReference, listOf(3u, 3u)) }
        .exceptionOrNull() is ProgramWireException.InvalidDeclaration)
    val selected = mapOf(9u to ProgramWireOpacityAlternativesV3.ThroughByte(42u),
        4u to ProgramWireOpacityAlternativesV3.Values(listOf(0.90123, 0.5)))
    bytesEqual(requireNotNull(fixtures["composeOpacityChoices"]).wireBytes(), ProgramWireBuilderV3().compose(
        composeTargets, ProgramWireComposeOptionsV3(composeReference), materials, selected).finish())
    val pigments = listOf(ProgramWireReferencePaintV3(UInt.MAX_VALUE, rgb(200, 70, 0)),
        ProgramWireReferencePaintV3(0x01020304u, rgb(10, 170, 140)), ProgramWireReferencePaintV3(0u, rgb(53, 78, 210)))
    bytesEqual(requireNotNull(fixtures["composeStableRelations"]).wireBytes(), ProgramWireBuilderV3().composeReference(
        composeTargets, composeReference, materials, selected, pigments).finish())
    val materialPeers = materialBuilder.composeReference(composeTargets, composeReference, materials).finish()
    check(materialPeers[26].toInt() == 23)
    materialPeers[26] = 22
    val materialReference = requireNotNull(fixtures["composeMaterialsReference"]).wireBytes()
    bytesEqual(materialReference, materialPeers)
    bytesEqual(materialReference, ProgramWireBuilderV3().compose(composeTargets,
        ProgramWireComposeOptionsV3(composeReference), materials).finish())
    bytesEqual(requireNotNull(fixtures["composeMaterials"]).wireBytes(),
        ProgramWireBuilderV3().compose(composeTargets, opacities = materials).finish())
    bytesEqual(requireNotNull(fixtures["compose"]).wireBytes(),
        ProgramWireBuilderV3().compose(composeTargets, opacities = emptyList()).finish())
    val peers = ProgramWireBuilderV3().composeReference(composeTargets, composeReference).finish()
    check(peers[26].toInt() == 7)
    peers[26] = 6
    bytesEqual(requireNotNull(fixtures["composeReference"]).wireBytes(), peers)
    for ((name, members, inputs) in listOf(
        Triple("compose", composeTargets, null), Triple("composeReference", composeTargets, composeReference),
        Triple("composeEmpty", emptyList(), null), Triple("composeReferenceEmpty", emptyList(), emptyList()),
    )) {
        val composition = ProgramWireBuilderV3().compose(members, ProgramWireComposeOptionsV3(inputs)).finish()
        bytesEqual(requireNotNull(fixtures[name]).wireBytes(), composition)
        check(composition[26].toInt() == if (inputs == null) 5 else 6)
        composition[26] = (composition[26] - 2).toByte()
        bytesEqual(ProgramWireBuilderV3().assignment(members, ProgramWireAssignmentOptionsV3(inputs)).finish(), composition)
    }
    for ((name, actual) in mapOf("computedBox" to box, "computedGray" to gray,
        "contextual" to contextual, "relativeChroma" to relativeChroma, "backdropTone" to backdropTone, "fixedOnly" to fixed, "encodingOnly" to encodingOnly,
        "visiblePairSeparation" to ProgramWireBuilderV3().visiblePairSeparationHard(0x01020304u,
            0x10203040u, UInt.MAX_VALUE, -0.0, 0.75).finish(),
        "referencePairSeparation" to ProgramWireBuilderV3().visiblePairSeparationHard(0x01020304u,
            0x10203040u, UInt.MAX_VALUE).finish(),
        "visibleLightnessOrder" to ProgramWireBuilderV3()
            .visibleLightnessOrderHard(0x01020304u, 0x10203040u, UInt.MAX_VALUE)
            .visibleLightnessOrderHard(0x01020305u, UInt.MAX_VALUE, 0x80706050u)
            .visibleLightnessOrderHard(0x01020306u, 0x10203040u, 0x80706050u, allowTies = true).finish(),
        "visibleContrastOrder" to ProgramWireBuilderV3()
            .visibleContrastOrderHard(0x01020304u, 0x10203040u, UInt.MAX_VALUE)
            .visibleContrastOrderHard(0x01020305u, UInt.MAX_VALUE, 0x80706050u)
            .visibleContrastOrderHard(0x01020306u, 0x10203040u, 0x80706050u, allowTies = true).finish(),
        "referenceSingleton" to referenceProgram(false), "referenceHierarchy" to referenceProgram(true),
        "referenceEmpty" to ProgramWireBuilderV3().assignment(emptyList(), ProgramWireAssignmentOptionsV3(emptyList())).finish())) {
        bytesEqual(requireNotNull(fixtures[name]) { "missing independent wire fixture $name" }.wireBytes(), actual)
    }

    val builder = ProgramWireBuilderV3().apply { colorTarget(1u, rgb(5, 7, 9)) }
    val before = builder.finish()
    fun rejects(action: () -> Unit) {
        try { action(); error("invalid declaration was accepted") }
        catch (_: ProgramWireException) { }
        bytesEqual(before, builder.finish())
    }
    rejects { builder.colorTarget(2u, rgb(1, 2)) }
    val recipes = listOf(ProgramWireColorCharacterV3(Double.NaN), ProgramWireColorCharacterV3(1.1),
        ProgramWireColorCharacterV3(0.12, rgb(16, 16)))
    for (recipe in recipes) {
        rejects { builder.colorTarget(2u, rgb(1, 2, 3), ProgramWireColorOptionsV3(appearance = 61u, character = recipe),
            ProgramWireColorPreferenceV3.HUE_AND_CHROMA) }
    }
    rejects { builder.colorTarget(2u, rgb(1, 2, 3), ProgramWireColorOptionsV3(
        character = ProgramWireColorCharacterV3(0.12))) }
    rejects { builder.colorTarget(2u, rgb(1, 2, 3), ProgramWireColorOptionsV3(), backdropTone = inverseTone) }
    rejects { builder.colorTarget(2u, rgb(1, 2, 3), contextualOptions(), backdropTone = inverseTone) }
    rejects { builder.colorTarget(21u, rgb(68, 68, 68), ProgramWireColorOptionsV3(appearance = 61u),
        tone = ColorTone.REFERENCE) }
    rejects { builder.colorTarget(2u, rgb(1, 2, 3), ProgramWireColorOptionsV3(maxChange = Double.NaN)) }
    rejects { builder.colorTarget(2u, rgb(1, 2, 3), ProgramWireColorOptionsV3(maxChange = 2.01)) }
    rejects { builder.colorTarget(2u, rgb(1, 2, 3), ProgramWireColorOptionsV3(appearance = 0u, referenceAppearance = 0u)) }
    rejects { builder.colorTarget(2u, rgb(1, 2, 3), ProgramWireColorOptionsV3(identity = ProgramWireColorIdentityV3(maxHueDeviation = 181.0))) }
    rejects { builder.colorTarget(2u, rgb(1, 2, 3), ProgramWireColorOptionsV3(identity = ProgramWireColorIdentityV3(chroma = 0.6 to 0.2))) }
    rejects { builder.colorTarget(2u, rgb(1, 2, 3), ProgramWireColorOptionsV3(identity = relative.copy(chroma = 0.0 to 0.5))) }
    rejects { builder.colorTarget(2u, rgb(1, 2, 3), ProgramWireColorOptionsV3(identity = ProgramWireColorIdentityV3(lightness = 0.0 to Double.POSITIVE_INFINITY))) }
    for (curve in listOf(emptyList(), listOf(0.0 to 0.5), listOf(0.1 to 0.5, 1.0 to 0.9),
        listOf(0.0 to 0.5, 0.0 to 0.7, 1.0 to 0.9), listOf(0.0 to 0.5, 1.0 to 1.1))) {
        rejects { builder.colorTarget(2u, rgb(1, 2, 3), ProgramWireColorOptionsV3(tone = ProgramWireToneV3(31u, curve))) }
    }
    rejects { builder.computedTarget(2u, ProgramWireDomainV3.Box(rgb(1, 2, 8), rgb(3, 4, 7)), rgb(1, 2, 3), 2.0) }
    rejects { builder.computedTarget(2u, ProgramWireDomainV3.Gray(30u, 20u), rgb(1, 2, 3), 2.0) }
    rejects { builder.computedTarget(2u, ProgramWireDomainV3.Gray(0u, 255u), rgb(1, 2, 3), Double.MAX_VALUE) }
    rejects { builder.visibleSeparationHard(3u, 61u, 0.5, 0.4) }
    for (radius in listOf(0.0, -1.0, 2.01, Double.NaN, Double.POSITIVE_INFINITY)) {
        rejects { builder.colorTarget(21u, rgb(0, 199, 64), ProgramWireColorOptionsV3(appearance = 61u, cleanRadius = radius)) }
    }
    rejects { builder.colorTarget(21u, rgb(0, 199, 64), ProgramWireColorOptionsV3(cleanRadius = 0.01)) }
    rejects { builder.visibleLpcHard(3u, 61u, 75.0, 60.0) }
    bytesEqual(requireNotNull(fixtures["visibleLpc"]).wireBytes(), ProgramWireBuilderV3()
        .visibleLpcHard(0x01020304u, 0x10203040u, 60.0, 75.5)
        .visibleLpcHard(UInt.MAX_VALUE, 0x80706050u, -0.0, 108.0).finish())
    rejects { builder.visiblePairSeparationHard(3u, 61u, 61u, 0.0, 2.0) }
    rejects { builder.visiblePairSeparationHard(3u, 61u, 61u) }
    rejects { builder.visibleLightnessOrderHard(3u, 61u, 61u) }
    for ((minimum, maximum) in listOf(-0.01 to 2.0, 0.0 to 2.01, 1.0 to 0.5, Double.NaN to 2.0, 0.0 to Double.POSITIVE_INFINITY)) {
        rejects { builder.visiblePairSeparationHard(3u, 61u, 62u, minimum, maximum) }
    }
    fun zeroPair(value: Double) = ProgramWireBuilderV3().visiblePairSeparationHard(3u, 61u, 62u, value, value).finish()
    bytesEqual(zeroPair(0.0), zeroPair(-0.0))
    rejects { builder.assignment(List(4097) { 1u }) }
    rejects { builder.compose(List(4097) { 1u }) }
    for (bad in listOf(listOf(ProgramWireReferencePaintV3(0u, rgb(1, 2))), List(2) { pigments.first() },
        List(4097) { ProgramWireReferencePaintV3(it.toUInt(), rgb(1, 2, 3)) })) {
        rejects { builder.composeReference(emptyList(), emptyList(), relationReference = bad) }
    }
    rejects { builder.preserveTonalHierarchy(7u, emptyList()) }
    rejects { builder.preserveTonalHierarchy(7u, listOf(3u)) }
    rejects { builder.preserveTonalHierarchy(7u, listOf(3u, 3u)) }
    rejects { builder.preserveTonalHierarchy(7u, List(4097) { it.toUInt() }) }
    rejects { builder.assignment(emptyList(), ProgramWireAssignmentOptionsV3(listOf(ProgramWireReferenceInputV3(0u, rgb(1, 2))))) }
    rejects { builder.assignment(emptyList(), ProgramWireAssignmentOptionsV3(List(2) { ProgramWireReferenceInputV3(0u, rgb(1, 2, 3)) })) }
    rejects { builder.assignment(emptyList(), ProgramWireAssignmentOptionsV3(List(4097) { ProgramWireReferenceInputV3(it.toUInt(), rgb(1, 2, 3)) })) }
    rejects { builder.compose(emptyList(), ProgramWireComposeOptionsV3(listOf(ProgramWireReferenceInputV3(0u, rgb(1, 2))))) }
    rejects { builder.compose(emptyList(), ProgramWireComposeOptionsV3(List(2) { ProgramWireReferenceInputV3(0u, rgb(1, 2, 3)) })) }
    rejects { builder.compose(emptyList(), ProgramWireComposeOptionsV3(List(4097) { ProgramWireReferenceInputV3(it.toUInt(), rgb(1, 2, 3)) })) }
    val reentrant = object : AbstractList<UInt>() {
        override val size = 1
        override fun get(index: Int): UInt {
            builder.source(10u, rgb(1, 2, 3))
            return 1u
        }
    }
    rejects { builder.assignment(reentrant) }
    rejects { builder.compose(reentrant) }
    val reentrantHierarchy = object : AbstractList<UInt>() {
        override val size: Int get() { builder.source(10u, rgb(1, 2, 3)); return 2 }
        override fun get(index: Int): UInt = index.toUInt()
    }
    rejects { builder.preserveTonalHierarchy(7u, reentrantHierarchy) }
    val reentrantReference = object : AbstractList<ProgramWireReferenceInputV3>() {
        override val size = 1
        override fun get(index: Int): ProgramWireReferenceInputV3 {
            builder.source(10u, rgb(1, 2, 3))
            return ProgramWireReferenceInputV3(0u, rgb(1, 2, 3))
        }
    }
    rejects { builder.assignment(emptyList(), ProgramWireAssignmentOptionsV3(reentrantReference)) }
    rejects { builder.compose(emptyList(), ProgramWireComposeOptionsV3(reentrantReference)) }
    val reentrantReferenceSize = object : AbstractList<ProgramWireReferenceInputV3>() {
        override val size: Int get() { builder.finish(); return 0 }
        override fun get(index: Int) = error("unreachable")
    }
    rejects { builder.assignment(emptyList(), ProgramWireAssignmentOptionsV3(reentrantReferenceSize)) }
    rejects { builder.compose(emptyList(), ProgramWireComposeOptionsV3(reentrantReferenceSize)) }
    builder.assignment(listOf(1u))
    val assigned = builder.finish()
    try { builder.assignment(emptyList()); error("duplicate assignment was accepted") }
    catch (_: ProgramWireException.InvalidDeclaration) { }
    try { builder.compose(emptyList()); error("composition replaced an admitted assignment") }
    catch (_: ProgramWireException.InvalidDeclaration) { }
    bytesEqual(assigned, builder.finish())

    val composedRgb = rgb(255, 128, 0)
    val composedTargets = mutableListOf(1u, 0u)
    val composedInputs = mutableListOf(ProgramWireReferenceInputV3(0u, composedRgb))
    val composed = ProgramWireBuilderV3().compose(composedTargets, ProgramWireComposeOptionsV3(composedInputs))
    val composedOwned = composed.finish()
    composedRgb.fill(0); composedTargets.clear(); composedInputs.clear()
    try { composed.assignment(emptyList()); error("assignment replaced an admitted composition") }
    catch (_: ProgramWireException.InvalidDeclaration) { }
    try { composed.compose(emptyList()); error("duplicate composition was accepted") }
    catch (_: ProgramWireException.InvalidDeclaration) { }
    bytesEqual(composedOwned, composed.finish())

    val anchor = rgb(1, 2, 3)
    val curve = mutableListOf(0.0 to 0.2, 1.0 to 0.9)
    val captured = ProgramWireBuilderV3().apply {
        colorTarget(1u, anchor, ProgramWireColorOptionsV3(tone = ProgramWireToneV3(31u, curve)))
    }
    val owned = captured.finish()
    anchor.fill(99); curve[0] = 0.0 to 0.8
    bytesEqual(owned, captured.finish())
    captured.finish().fill(0)
    bytesEqual(owned, captured.finish())

    val referenceRgb = rgb(255, 255, 255)
    val referenceInputs = mutableListOf(ProgramWireReferenceInputV3(0u, referenceRgb))
    val hierarchyMembers = mutableListOf(0u, 1u)
    val referenceCapture = ProgramWireBuilderV3()
        .preserveTonalHierarchy(7u, hierarchyMembers)
        .assignment(emptyList(), ProgramWireAssignmentOptionsV3(referenceInputs))
    val referenceOwned = referenceCapture.finish()
    referenceRgb.fill(0); referenceInputs.clear(); hierarchyMembers[1] = 0u
    bytesEqual(referenceOwned, referenceCapture.finish())
    check(!ProgramWireBuilderV3().assignment(emptyList()).finish().contentEquals(
        ProgramWireBuilderV3().assignment(emptyList(), ProgramWireAssignmentOptionsV3(emptyList())).finish()))
    check(!ProgramWireBuilderV3().colorTarget(2u, rgb(1, 2, 3), ProgramWireColorOptionsV3(referenceAppearance = 0u)).finish()
        .contentEquals(ProgramWireBuilderV3().colorTarget(2u, rgb(1, 2, 3)).finish()))

    for (hierarchy in listOf(false, true)) {
        val runtime = compileProgramWire(referenceProgram(hierarchy), 1u)
        val original = runtime.updateObserved(1uL, listOf(1u), rgb(255, 255, 255), 1u)
        val selections = requireNotNull(original.referenceSelections())
        try {
            check(original.state() == "ready")
            bytesEqual(rgb(68, 68, 68), original.outputRgb(0u))
            check(selections == requireNotNull(original.assessmentReport()).referenceSelections)
            check(selections.size == if (hierarchy) 2 else 1)
            val strong = selections.first()
            check(strong.targetId == 10u && strong.occurrenceId == 5u)
            check(strong.preference == ProgramReferencePreference.REFERENCE_STRENGTH)
            val referenceCase = strong.cases.single()
            check(referenceCase.referenceVisible == ProgramRgb8(68u, 68u, 68u))
            check(referenceCase.referenceBackdrop == ProgramRgb8(255u, 255u, 255u))
            check(referenceCase.actualContrast == referenceCase.referenceContrast && referenceCase.referenceContrast > 9.0)
            check(referenceCase.polarity == ProgramTonalPolarity.DARKER && referenceCase.strengthLoss == 0.0)
            check(referenceCase.virtualDistanceSquared == 0.0)
            val capacity = requireNotNull(strong.capacity)
            check(capacity.ratioLower <= capacity.ratioUpper && capacity.ratioLower >= 1.0)
            runtime.updateObserved(2uL, listOf(1u), rgb(0, 0, 0), 1u).use { dark ->
                check(dark.state() == "ready")
                check(!dark.outputRgb(0u).contentEquals(original.outputRgb(0u)))
                val darkSelections = requireNotNull(dark.referenceSelections())
                check(darkSelections == requireNotNull(dark.assessmentReport()).referenceSelections)
                check(darkSelections.first().cases.single().polarity == ProgramTonalPolarity.LIGHTER)
                if (hierarchy) {
                    bytesEqual(rgb(102, 102, 102), original.outputRgb(1u))
                    val authoredPair = requireNotNull(original.assessmentReport()).tonalHierarchy.single()
                    val adaptedPair = requireNotNull(dark.assessmentReport()).tonalHierarchy.single()
                    check(authoredPair.constraintId == 30u && authoredPair.strongerOccurrenceId == 5u && authoredPair.weakerOccurrenceId == 15u)
                    check(authoredPair.requiredRatio == authoredPair.actualRatio && authoredPair.requiredRatio > 1.0)
                    check(kotlin.math.abs(authoredPair.requiredGap - kotlin.math.ln(authoredPair.requiredRatio)) < 1e-12)
                    check(adaptedPair.requiredRatio == authoredPair.requiredRatio && adaptedPair.satisfied)
                    check(adaptedPair.actualRatio >= adaptedPair.requiredRatio)
                }
            }
            runtime.updateObserved(3uL, listOf(1u), rgb(255, 255, 255), 1u).use { restored ->
                bytesEqual(original.outputRgb(0u), restored.outputRgb(0u))
                if (hierarchy) bytesEqual(original.outputRgb(1u), restored.outputRgb(1u))
            }
            runtime.updateUnknown(4uL, 7u).use { check(it.referenceSelections() == null) }
        } finally { runtime.close() }
        try { check(original.referenceSelections() == selections) } finally { original.close() }
        check(selections.first().cases.single().referenceVisible == ProgramRgb8(68u, 68u, 68u))
    }

    compileProgramWire(box, 1u).use { runtime ->
        runtime.updateObserved(1uL, listOf(1u), rgb(255, 255, 255), 1u).use { snapshot ->
            check(snapshot.state() == "ready")
            bytesEqual(rgb(8, 9, 10), snapshot.outputRgb(0u))
        }
    }
    compileProgramWire(gray, 1u).use { runtime ->
        val white = runtime.updateObserved(1uL, listOf(1u), rgb(255, 255, 255), 1u)
        val whiteRgb = white.outputRgb(0u)
        val dark = runtime.updateObserved(2uL, listOf(1u), rgb(0, 0, 0), 1u)
        try {
            check(white.snapshotVersion() == 2u && dark.snapshotVersion() == 2u)
            check(white.state() == "ready" && dark.state() == "ready")
            check(!white.outputRgb(0u).contentEquals(dark.outputRgb(0u)))
            for ((snapshot, background) in listOf(white to "#FFFFFF", dark to "#000000")) {
                val channels = snapshot.outputRgb(0u).map { it.toInt() and 255 }
                check(channels.distinct().size == 1)
                val foreground = "#" + channels.joinToString("") { it.toString(16).padStart(2, '0') }
                check(evaluateWcag22(foreground, background, Wcag22Criterion.SC143_TEXT_DEFAULT).decision == Wcag22Decision.PASS)
                val report = requireNotNull(snapshot.assessmentReport())
                check(report.cleanliness.status == ProgramCleanlinessStatus.NOT_ASSESSED)
                check(report.cleanliness.profile == null)
                check(snapshot.cleanlinessAssessment() == report.cleanliness)
                val cell = report.cells.single()
                check(cell.hard && cell.constraintId == 81u)
                check((cell.assessment as ProgramConstraintAssessment.Wcag22Srgb8).verdict == ProgramAssessmentVerdict.PASS)
            }
            var proposed: ProgramSnapshot? = null
            val refuse = object : ProgramUpdateHost {
                override fun accept(snapshot: ProgramSnapshot): Boolean {
                    proposed = snapshot
                    check(snapshot.revision() == 3uL)
                    return false
                }
            }
            check(!runtime.updateObservedWith(3uL, listOf(1u), rgb(255, 255, 255), 1u, refuse))
            requireNotNull(proposed).use { candidate -> bytesEqual(white.outputRgb(0u), candidate.outputRgb(0u)) }
            // Same proposed revision with different facts is still a fresh update.
            runtime.updateObserved(3uL, listOf(1u), rgb(0, 0, 0), 1u).use { bytesEqual(dark.outputRgb(0u), it.outputRgb(0u)) }
            val brokenHost = object : ProgramUpdateHost {
                override fun accept(snapshot: ProgramSnapshot): Boolean {
                    snapshot.close()
                    error("foreign host failure before install")
                }
            }
            try {
                runtime.updateObservedWith(4uL, listOf(1u), rgb(255, 255, 255), 1u, brokenHost)
                error("foreign callback exception was ignored")
            } catch (failure: LabColorsException.Refused) {
                check(failure.code == "program_host_protocol")
            }
            runtime.updateObserved(4uL, listOf(1u), rgb(0, 0, 0), 1u).close()
            val accept = object : ProgramUpdateHost {
                override fun accept(snapshot: ProgramSnapshot): Boolean = snapshot.use {
                    bytesEqual(whiteRgb, it.outputRgb(0u))
                    try {
                        runtime.updateUnknown(9uL, 7u).close()
                        error("callback reentered the runtime")
                    } catch (failure: LabColorsException.Refused) { check(failure.code == "program_busy") }
                    true
                }
            }
            check(runtime.updateObservedWith(5uL, listOf(1u), rgb(255, 255, 255), 1u, accept))
            runtime.updateObserved(5uL, listOf(1u), rgb(255, 255, 255), 1u).use {
                check(it.state() == "ready" && it.revision() == 5uL)
                bytesEqual(whiteRgb, it.outputRgb(0u))
            }
            bytesEqual(whiteRgb, white.outputRgb(0u))
        } finally { white.close(); dark.close() }
    }
    compileProgramWire(contextual, 1u).use { runtime ->
        val white = runtime.updateObserved(1uL, listOf(1u), rgb(255, 255, 255), 1u)
        try {
            runtime.updateObserved(2uL, listOf(1u), rgb(0, 0, 0), 1u).use { dark ->
                check(white.state() == "ready" && dark.state() == "ready")
                check(!white.outputRgb(0u).contentEquals(dark.outputRgb(0u)))
                for (snapshot in listOf(white, dark)) {
                    val separation = requireNotNull(snapshot.assessmentReport()).cells.single().assessment as ProgramConstraintAssessment.VisibleSeparation
                    check(separation.verdict == ProgramAssessmentVerdict.PASS)
                    check(separation.distance in separation.minimum..separation.maximum)
                    check(separation.distanceLower in separation.minimum..separation.distance)
                    check(separation.distanceUpper in separation.distance..separation.maximum)
                }
            }
        } finally { white.close() }
    }
    compileProgramWire(fixed, 1u).use { runtime ->
        runtime.updateObserved(1uL, listOf(1u), rgb(255, 255, 255), 1u).use { check(it.state() == "ready") }
        runtime.updateObserved(2uL, listOf(1u), rgb(0, 0, 0), 1u).use {
            check(it.state() == "unsatisfied")
            check(requireNotNull(it.diagnostics()).witness?.violations?.isNotEmpty() == true)
            check(it.cleanlinessAssessment() == null)
        }
    }
    val nominal = ProgramWireBuilderV3().apply {
        source(1u, rgb(255, 255, 255)); fixedTarget(2u, 1u)
        surfaceInputPort(6u); opacityInput(5u, 0.5)
        solidPaint(3u, 2u); opacityPaint(4u, 3u, 5u); inputSurface(7u, 6u)
        pointOccurrence(8u, 4u, 7u); nominalSrgb8Visible(false, 10u, 8u)
        output(17u, 4u); assignment(emptyList())
    }.finish()
    verifyDeclaredField(nominal)
    verifyGradient(nominal)
    compileProgramWire(nominal, 1u).use { runtime ->
        runtime.updateObserved(1uL, listOf(9u), rgb(255, 255, 255), 1u).use { first ->
            val summary = requireNotNull(first.cleanlinessAssessment())
            check(summary.status == ProgramCleanlinessStatus.CONFORMS)
            check(summary.profile == "nominal-srgb8-v2" && summary.basis == "declared-convention")
            check(summary.scope == "declared-final-points")
            check(summary.accepted == 1uL && summary.rejected == 0uL && summary.unavailable == 0uL)
            check(requireNotNull(first.assessmentReport()).cleanliness == summary)
            runtime.updateObserved(2uL, listOf(9u), rgb(1, 1, 3), 1u).use { changed ->
                check(changed.state() == "ready")
                val report = requireNotNull(changed.assessmentReport())
                check(changed.cleanlinessAssessment() == report.cleanliness)
                check(report.cleanliness.status == ProgramCleanlinessStatus.VIOLATES && report.cleanliness.rejected == 1uL)
                val rejection = report.cells.single().assessment as ProgramConstraintAssessment.NominalSrgb8VisibleRejected
                check(listOf(rejection.visible.red, rejection.visible.green, rejection.visible.blue) == listOf<UByte>(128u, 128u, 129u))
                check(129 in rejection.rejectedBlueLower.toInt()..rejection.rejectedBlueUpper.toInt())
            }
            check(first.cleanlinessAssessment() == summary)
        }
    }
}
