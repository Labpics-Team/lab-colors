# Подобрать цвета для MaterialTheme

На странице обычный `Button` использует `primary` как заливку. На приподнятой карточке прозрачный `TextButton` использует тот же `primary` как цвет текста. Чтобы надпись читалась, сообщите Lab Colors цвет карточки после тональной тонировки Material.

![Одна страница Material 3 с синим и охристым акцентами на светлом фоне, затем с охристым акцентом на тёмном.](../media/compose-material3.png)

На светлой карточке учёт тонировки поднял контраст охристой ссылки с 4,09 до 4,51:1. На тёмной карточке контраст подписи вырос с 3,58 до 4,55:1. На снимках меняются только исходный пигмент и цвет страницы.

Подключите Material 3 и Kotlin SDK для своей платформы. В примерах используются типы из `pics.lab.colors`, `androidx.compose.material3`, а также `Color`, `toArgb` и `Dp` из Compose UI. [Android](../../bindings/kotlin/README.md#подключение) · [Desktop](../../bindings/kotlin/desktop/README.md#подключить-в-своём-проекте).

## Объявите краски один раз

У бренда одна опора, у текста другая. Кнопке нужны заливка и надпись на ней. На карточке `reapply` сохраняет общий пигмент `primary` для ссылки и общий `onSurface` для подписи. Три выхода программы соответствуют трём цветам Material.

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

## Обновите тему целиком

Цвет страницы и фирменный пигмент здесь непрозрачные sRGB8. Приложение использует пигмент для тонировки поверхности. Цвет под текстом карточки вычисляет сам Material через `surfaceColorAtElevation`.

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

Владелец экрана вызывает `compileReaderTheme()` один раз и закрывает программу при выходе. Для первого показа и последующих обновлений он последовательно вызывает `scheme` в фоне. Если во время расчёта пришёл новый ввод, публикуйте результат только для актуальных значений. Ранний кадр уже проходит все условия графа. Если его получить не удалось, тот же вызов продолжает подбор с приоритетом качества.

Передайте готовую схему в состояние Compose одним присваиванием. Пока расчёт идёт, оставьте предыдущую схему или покажите загрузку при первом входе. Если обе попытки завершились без кадра, сохраните прежнюю тему, а при первом входе покажите состояние ошибки. [Состояния кадра и диагностика](../../bindings/kotlin/README.md#использование).

```kotlin
MaterialTheme(colorScheme = scheme) {
    Surface(contentColor = scheme.onSurface) {
        Column {
            Text("Полевые заметки")
            Button(onClick = openIssue) { Text("Открыть выпуск") }
            Surface(tonalElevation = elevation, contentColor = scheme.onSurface) {
                Row {
                    Text("Коллекция")
                    TextButton(onClick = openCollection) { Text("Смотреть") }
                }
            }
        }
    }
}
```

Явный `contentColor` у обеих поверхностей привязывает текст к `onSurface`, даже когда несколько ролей Material имеют одинаковый RGB. Кнопки наследуют цвета из темы. Для этого экрана задайте одну высоту карточки при подборе и отрисовке. Если высота меняется, публикуйте её вместе со схемой. Во вложенных поверхностях Material складывает тональную высоту предков. [Material 3 Surface](https://developer.android.com/develop/ui/compose/designsystems/material3#elevation).
