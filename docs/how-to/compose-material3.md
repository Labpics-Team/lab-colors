# РџРѕРґРѕР±СЂР°С‚СЊ С†РІРµС‚Р° РґР»СЏ MaterialTheme

РќР° СЃС‚СЂР°РЅРёС†Рµ РѕР±С‹С‡РЅС‹Р№ `Button` РёСЃРїРѕР»СЊР·СѓРµС‚ `primary` РєР°Рє Р·Р°Р»РёРІРєСѓ. РќР° РїСЂРёРїРѕРґРЅСЏС‚РѕР№ РєР°СЂС‚РѕС‡РєРµ РїСЂРѕР·СЂР°С‡РЅС‹Р№ `TextButton` РёСЃРїРѕР»СЊР·СѓРµС‚ С‚РѕС‚ Р¶Рµ `primary` РєР°Рє С†РІРµС‚ С‚РµРєСЃС‚Р°. Р§С‚РѕР±С‹ РЅР°РґРїРёСЃСЊ С‡РёС‚Р°Р»Р°СЃСЊ, СЃРѕРѕР±С‰РёС‚Рµ Lab Colors С†РІРµС‚ РєР°СЂС‚РѕС‡РєРё РїРѕСЃР»Рµ С‚РѕРЅР°Р»СЊРЅРѕР№ С‚РѕРЅРёСЂРѕРІРєРё Material.

РџРѕРґРєР»СЋС‡РёС‚Рµ Material 3 Рё Kotlin SDK РґР»СЏ СЃРІРѕРµР№ РїР»Р°С‚С„РѕСЂРјС‹. Р’ РїСЂРёРјРµСЂР°С… РёСЃРїРѕР»СЊР·СѓСЋС‚СЃСЏ С‚РёРїС‹ РёР· `pics.lab.colors`, `androidx.compose.material3`, Р° С‚Р°РєР¶Рµ `Color`, `toArgb` Рё `Dp` РёР· Compose UI. [Android](../../bindings/kotlin/README.md#РїРѕРґРєР»СЋС‡РµРЅРёРµ) В· [Desktop](../../bindings/kotlin/desktop/README.md#РїРѕРґРєР»СЋС‡РёС‚СЊ-РІ-СЃРІРѕС‘Рј-РїСЂРѕРµРєС‚Рµ).

## РћР±СЉСЏРІРёС‚Рµ РєСЂР°СЃРєРё РѕРґРёРЅ СЂР°Р·

РЈ Р±СЂРµРЅРґР° РѕРґРЅР° РѕРїРѕСЂР°, Сѓ С‚РµРєСЃС‚Р° РґСЂСѓРіР°СЏ. РљРЅРѕРїРєРµ РЅСѓР¶РЅС‹ Р·Р°Р»РёРІРєР° Рё РЅР°РґРїРёСЃСЊ РЅР° РЅРµР№. РќР° РєР°СЂС‚РѕС‡РєРµ `reapply` СЃРѕС…СЂР°РЅСЏРµС‚ РѕР±С‰РёР№ РїРёРіРјРµРЅС‚ `primary` РґР»СЏ СЃСЃС‹Р»РєРё Рё РѕР±С‰РёР№ `onSurface` РґР»СЏ РїРѕРґРїРёСЃРё. РўСЂРё РІС‹С…РѕРґР° РїСЂРѕРіСЂР°РјРјС‹ СЃРѕРѕС‚РІРµС‚СЃС‚РІСѓСЋС‚ С‚СЂС‘Рј С†РІРµС‚Р°Рј Material.

```kotlin
fun compileReaderTheme(): ColorProgram {
    val handles = mutableListOf<AutoCloseable>()
    fun <T : AutoCloseable> T.owned() = also { handles.add(it) }

    try {
        val c = colors().owned()
        val page = c.surface("page").owned()
        val card = c.surface("card").owned()
        val brand = c.role("brand", ProgramRgb8(0u, 103u, 192u),
            prefer = ColorRolePreference.HUE_AND_CHROMA).owned()
        val ink = c.role("ink", ProgramRgb8(56u, 56u, 64u)).owned()
        val text = Wcag22Criterion.SC143_TEXT_DEFAULT

        val fill = brand.on(page).owned()
        val label = fill.surface().use { ink.on(it, contrast = text) }.owned()
        val heading = ink.on(page, contrast = text).owned()
        val link = c.reapply(fill, card, contrast = text).owned()
        val caption = c.reapply(heading, card, contrast = text).owned()
        return c.compile(listOf(link, label, caption))
    } finally {
        handles.asReversed().forEach { it.close() }
    }
}
```

## РћР±РЅРѕРІРёС‚Рµ С‚РµРјСѓ С†РµР»РёРєРѕРј

Р¦РІРµС‚ СЃС‚СЂР°РЅРёС†С‹ Рё С„РёСЂРјРµРЅРЅС‹Р№ РїРёРіРјРµРЅС‚ Р·РґРµСЃСЊ РЅРµРїСЂРѕР·СЂР°С‡РЅС‹Рµ sRGB8. РџСЂРёР»РѕР¶РµРЅРёРµ РёСЃРїРѕР»СЊР·СѓРµС‚ РїРёРіРјРµРЅС‚ РґР»СЏ С‚РѕРЅРёСЂРѕРІРєРё РїРѕРІРµСЂС…РЅРѕСЃС‚Рё. Р¦РІРµС‚ РїРѕРґ С‚РµРєСЃС‚РѕРј РєР°СЂС‚РѕС‡РєРё РІС‹С‡РёСЃР»СЏРµС‚ СЃР°Рј Material С‡РµСЂРµР· `surfaceColorAtElevation`.

```kotlin
fun ProgramRgb8.toColor() = Color(red.toInt(), green.toInt(), blue.toInt())

fun Color.toRgb8(): ProgramRgb8 {
    val argb = toArgb()
    return ProgramRgb8((argb ushr 16).toUByte(), (argb ushr 8).toUByte(), argb.toUByte())
}

fun ColorProgram.scheme(base: ColorScheme, page: ProgramRgb8, brand: ProgramRgb8,
                        elevation: Dp): ColorScheme? {
    val material = base.copy(surface = page.toColor(), surfaceTint = brand.toColor())
    val surfaces = mapOf("page" to page, "card" to material.surfaceColorAtElevation(elevation).toRgb8())
    val anchors = mapOf("brand" to brand)
    for (priority in listOf(ColorResolutionPriority.FIRST_FRAME, ColorResolutionPriority.QUALITY)) {
        resolve(surfaces, anchors = anchors, priority = priority).use { frame ->
            val paints = frame.copyPaints() ?: return@use
            val (link, label, caption) = paints
            return material.copy(primary = link.rgb.toColor(), onPrimary = label.rgb.toColor(),
                                 onSurface = caption.rgb.toColor())
        }
    }
    return null
}
```

Р’Р»Р°РґРµР»РµС† СЌРєСЂР°РЅР° РІС‹Р·С‹РІР°РµС‚ `compileReaderTheme()` РѕРґРёРЅ СЂР°Р· Рё Р·Р°РєСЂС‹РІР°РµС‚ РїСЂРѕРіСЂР°РјРјСѓ РїСЂРё РІС‹С…РѕРґРµ. Р”Р»СЏ РїРµСЂРІРѕРіРѕ РїРѕРєР°Р·Р° Рё РїРѕСЃР»РµРґСѓСЋС‰РёС… РѕР±РЅРѕРІР»РµРЅРёР№ РѕРЅ РїРѕСЃР»РµРґРѕРІР°С‚РµР»СЊРЅРѕ РІС‹Р·С‹РІР°РµС‚ `scheme` РІРЅРµ СЂРµРєРѕРјРїРѕР·РёС†РёРё. Р Р°РЅРЅРёР№ РєР°РґСЂ СѓР¶Рµ РїСЂРѕС…РѕРґРёС‚ РІСЃРµ СѓСЃР»РѕРІРёСЏ РіСЂР°С„Р°. Р•СЃР»Рё РµРіРѕ РїРѕР»СѓС‡РёС‚СЊ РЅРµ СѓРґР°Р»РѕСЃСЊ, С‚РѕС‚ Р¶Рµ РІС‹Р·РѕРІ РїСЂРѕРґРѕР»Р¶Р°РµС‚ РїРѕРґР±РѕСЂ СЃ РїСЂРёРѕСЂРёС‚РµС‚РѕРј РєР°С‡РµСЃС‚РІР°.

РџРµСЂРµРґР°Р№С‚Рµ РіРѕС‚РѕРІСѓСЋ СЃС…РµРјСѓ РІ СЃРѕСЃС‚РѕСЏРЅРёРµ Compose РѕРґРЅРёРј РїСЂРёСЃРІР°РёРІР°РЅРёРµРј. РџРѕРєР° СЂР°СЃС‡С‘С‚ РёРґС‘С‚, РѕСЃС‚Р°РІСЊС‚Рµ РїСЂРµРґС‹РґСѓС‰СѓСЋ СЃС…РµРјСѓ РёР»Рё РїРѕРєР°Р¶РёС‚Рµ Р·Р°РіСЂСѓР·РєСѓ РїСЂРё РїРµСЂРІРѕРј РІС…РѕРґРµ. Р•СЃР»Рё РѕР±Рµ РїРѕРїС‹С‚РєРё Р·Р°РІРµСЂС€РёР»РёСЃСЊ Р±РµР· РєР°РґСЂР°, СЃРѕС…СЂР°РЅРёС‚Рµ РїСЂРµР¶РЅСЋСЋ С‚РµРјСѓ, Р° РїСЂРё РїРµСЂРІРѕРј РІС…РѕРґРµ РїРѕРєР°Р¶РёС‚Рµ СЃРѕСЃС‚РѕСЏРЅРёРµ РѕС€РёР±РєРё. [РЎРѕСЃС‚РѕСЏРЅРёСЏ РєР°РґСЂР° Рё РґРёР°РіРЅРѕСЃС‚РёРєР°](../../bindings/kotlin/README.md#РёСЃРїРѕР»СЊР·РѕРІР°РЅРёРµ).

```kotlin
MaterialTheme(colorScheme = scheme) {
    Surface(contentColor = scheme.onSurface) {
        Column {
            Text("РџРѕР»РµРІС‹Рµ Р·Р°РјРµС‚РєРё")
            Button(onClick = openIssue) { Text("РћС‚РєСЂС‹С‚СЊ РІС‹РїСѓСЃРє") }
            Surface(tonalElevation = elevation, contentColor = scheme.onSurface) {
                Row {
                    Text("РљРѕР»Р»РµРєС†РёСЏ")
                    TextButton(onClick = openCollection) { Text("РЎРјРѕС‚СЂРµС‚СЊ") }
                }
            }
        }
    }
}
```

РЇРІРЅС‹Р№ `contentColor` Сѓ РѕР±РµРёС… РїРѕРІРµСЂС…РЅРѕСЃС‚РµР№ РїСЂРёРІСЏР·С‹РІР°РµС‚ С‚РµРєСЃС‚ Рє `onSurface`, РґР°Р¶Рµ РєРѕРіРґР° РЅРµСЃРєРѕР»СЊРєРѕ СЂРѕР»РµР№ Material РёРјРµСЋС‚ РѕРґРёРЅР°РєРѕРІС‹Р№ RGB. РљРЅРѕРїРєРё РЅР°СЃР»РµРґСѓСЋС‚ С†РІРµС‚Р° РёР· С‚РµРјС‹. Р”Р»СЏ СЌС‚РѕРіРѕ СЌРєСЂР°РЅР° Р·Р°РґР°Р№С‚Рµ РѕРґРЅСѓ РІС‹СЃРѕС‚Сѓ РєР°СЂС‚РѕС‡РєРё РїСЂРё РїРѕРґР±РѕСЂРµ Рё РѕС‚СЂРёСЃРѕРІРєРµ. Р•СЃР»Рё РІС‹СЃРѕС‚Р° РјРµРЅСЏРµС‚СЃСЏ, РїСѓР±Р»РёРєСѓР№С‚Рµ РµС‘ РІРјРµСЃС‚Рµ СЃРѕ СЃС…РµРјРѕР№. Р’Рѕ РІР»РѕР¶РµРЅРЅС‹С… РїРѕРІРµСЂС…РЅРѕСЃС‚СЏС… Material СЃРєР»Р°РґС‹РІР°РµС‚ С‚РѕРЅР°Р»СЊРЅСѓСЋ РІС‹СЃРѕС‚Сѓ РїСЂРµРґРєРѕРІ. [Material 3 Surface](https://developer.android.com/develop/ui/compose/designsystems/material3#elevation).
