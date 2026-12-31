# Lab Colors для Android

Kotlin вызывает общий Rust Core через UniFFI. В `colors()` вы объявляете
цветовые опоры и их применения на поверхностях. Core подбирает краски при
изменении контекста.

Для раннего кадра на однотонных поверхностях вызовите `program.resolve(map, priority = ColorResolutionPriority.FIRST_FRAME)`. Приложение может передать карту текущих `opacities` тому же вызову. Состояние `ready` означает, что весь кадр прошёл проверку. Если стартовых предложений недостаточно, состояние будет `incomplete` и `paint` не выдаст цвет. Обычный `resolve` на тех же входах и той же программе продолжает подбор качества, заново проверяя стартовые предложения.

## Подключение

Скопируйте Maven URL и координату Android из [нативного выпуска](https://github.com/Labpics-Team/lab-colors/releases?q=colors-native).
Для установки из архива распакуйте `LabColors.android.zip` и укажите путь к вложенному `repository` вместо URL.
Версия и точный Git commit находятся в `build-metadata.json`; архив и каждый
файл привязаны SHA-256 в `android-release-manifest.json`. Замените `<version>`
значением `version` из этого манифеста: разные исходные ревизии не используют
одну Maven-координату. Артефакт из PR требует
успешных Android consumer jobs этой же ревизии и сам по себе не является релизом.
Публикация в Maven Central не выполняется автоматически.

```kotlin
// settings.gradle.kts
repositories {
    maven { url = uri("<Maven URL>"); content { includeGroup("pics.lab") } }
    google()
    mavenCentral()
}
// build.gradle.kts приложения, Android Gradle Plugin 8.0 или новее
android {
    compileOptions {
        isCoreLibraryDesugaringEnabled = true
        sourceCompatibility = JavaVersion.VERSION_1_8
        targetCompatibility = JavaVersion.VERSION_1_8
    }
}
dependencies {
    coreLibraryDesugaring("com.android.tools:desugar_jdk_libs:2.1.5")
    implementation("pics.lab:colors-android:<version>")
}
```

POM и Gradle metadata передают Kotlin и JNA зависимости. Подключение отдельного
AAR через `files(...)` теряет эти метаданные и не является поддерживаемым
маршрутом. Rust, Cargo, NDK и внутренние пути Lab Colors приложению не нужны.
Consumer-правила R8 входят в AAR. Для API 23 приложению нужен показанный выше
core-library desugaring: JNA использует Java API, добавленные в Android API 24.
Этот флаг приложения не передаётся через POM; одной установки Java 8
source/target недостаточно. Desugaring совместим с R8.

Поставка содержит arm64-v8a, armeabi-v7a, x86 и x86_64; минимальный Android API 23.
CI исполняет внешний debug-потребитель и приложение после R8 на x86_64
эмуляторах API 23 и Android с 16-КБ страницами. ARM ABI проверяются сборкой и
инспекцией ELF, не запуском на физическом телефоне. Все нативные зависимости
конечного APK проверяются на выравнивание; проверяется и упаковка ZIP.

[Тема Compose Material 3 с кнопками на разных поверхностях](../../docs/how-to/compose-material3.md).

## Использование

Объявите краску для текста на поверхности страницы. При смене фона приложение
передаёт наблюдаемый цвет и читает краску по сохранённому применению `title`.

```kotlin
import pics.lab.colors.*

val c = colors()
val page = c.surface("page")
val ink = c.role("ink", ProgramRgb8(80u, 80u, 80u))
val title = ink.on(page, contrast = Wcag22Criterion.SC143_TEXT_DEFAULT)
c.compile(listOf(title)).use { program ->
    for (paper in listOf<UByte>(255u, 0u)) {
        program.resolve(mapOf("page" to ProgramRgb8(paper, paper, paper))).use { frame ->
            frame.paint(title)?.let { paint -> println("${paint.rgb} @ ${paint.opacity}") }
        }
    }
}
```

`val accent = ink.preferClean(within = 0.01).on(page)` — предпочесть более чистую краску в радиусе 0.01 Oklab. Если такой нет, допустимый цвет останется. Другие применения `ink` не меняются.

Для вложенного текста укажите `ink.on(panel.surface())`, где `panel` — применение
со своей `opacity`. Повторный вызов `on` создаёт отдельную краску. Если два
элемента используют `title`, оба читают один результат. При конфликте
`frame.violations()` возвращает роли и пути подложек затронутых применений.
Для конкретной надписи вызовите `frame.violations(title)`. При потере наблюдения
`frame.missingInputs()` содержит имена отсутствующих поверхностей.

Цветной роли можно задать предпочтение один раз для всех применений.

```kotlin
val ink = c.role("accent", ProgramRgb8(31u, 45u, 92u), prefer = ColorRolePreference.HUE_AND_CHROMA)
val tint = ink.on(page, opacity = 0.5)
```

При смене фона Core старается сохранить оттенок и насыщенность исходной краски.
У полупрозрачного `tint` её видимый цвет определяется наложением. Обязательные
условия применения и явная локальная кривая `tone` сохраняют приоритет.

Если плёнка должна сохранять видимый цвет при смене подложки, примените
`ink.matching(ColorMatch.VISIBLE).on(page, opacity = 0.5)`. Без исходной сцены
целью служит цвет опоры с её `character`. При утверждённой сцене целью служит
исходный результат наложения. Для печати той же краской задайте
`ink.matching(ColorMatch.PIGMENT)`.

Чтобы вывести оттенок надписи из краски заливки, переиспользуйте опору через
`withCharacter(strength, at)`. Даже закреплённая опора может дать отдельное
адаптивное нанесение, не меняя саму заливку:

```kotlin
val reference = mapOf("page" to ProgramRgb8(255u, 255u, 255u))
val c = colorsWithStableRelations(reference)
val page = c.surface("page")
val brand = c.fixed("brand", ProgramRgb8(255u, 59u, 48u))
val fill = brand.on(page)
val label = brand.withCharacter(0.12, ProgramRgb8(16u, 16u, 18u)).use { tint ->
    tint.on(fill.surface(), contrast = Wcag22Criterion.SC143_TEXT_DEFAULT)
}
c.compile(listOf(fill, label)).use { program ->
    program.resolve(reference, anchors = mapOf("brand" to ProgramRgb8(52u, 199u, 89u))).use { frame ->
        frame.paint(label)?.let { println(it.rgb) }
    }
}
```

`strength` от `0` до `1` задаёт долю хроматического характера. Необязательный
`at` задаёт только опорную светлоту. Замена `anchors` обновляет пигмент всех
применений роли, в том числе производного текста. `colorsWithStableRelations`
сохраняет исходную базу `separate(left, right)` без числовых границ и
`preserveTonalHierarchy(uses)`, даже когда опоры меняются. Обычный
`colors(reference)` сохраняет прежнее поведение: база следует палитре.

Можно задать обязательные границы всей роли, например
`c.role("ink", anchor, ColorRoleOptions(chroma = ColorRange(0.04, 0.07)))`.
`maxHueDeviation` задаёт угол в градусах, `chroma` — цветность Oklch,
`lightness` — светлоту Oklab, `maxChange` — расстояние Oklab от опоры.
Обе границы каждого диапазона включены. [Характер роли в композиции](../../docs/explanation/color-system.md#характер-и-свойства-применения).

В системе с `reference` вызов `ink.on(page, opacity = 0.5, tone = ColorTone.REFERENCE)`
выбирает краску по исходному видимому цвету этого нанесения. Core учитывает
исходную прозрачность и подложку. При смене фона он стремится сохранить
исходные координаты Oklab после наложения. Для именованного входа непрозрачности
применяется та же форма вызова.

### Одна обводка на весь переход прозрачностей

Материалы получают общий байт: при `k=0` видна заглушка, при `k=255` — фотография. Обводка должна отличаться от видимого изображения на всём переходе.

```kotlin
val outgoing = c.opacity("outgoing", 1.0)
val incoming = c.opacity("incoming", 0.0)
val placeholder = c.fixed("placeholder", placeholderRgb).on(matte, opacity = outgoing)
val photo = c.fixed("photo", imageRgb).on(placeholder.surface(), opacity = incoming)
val stroke = c.role("outline", outlineRgb).on(photo.surface())
c.separate(stroke, photo, minimum = 0.09, maximum = 2.0)
val field = ColorMaterialField("load", direct = listOf(incoming), complement = listOf(outgoing))
c.compile(listOf(stroke), materialField = field).use { program ->
    val matteGradient = ColorGradient(listOf(ProgramGradientStop(0.0, fromRgb),
                                             ProgramGradientStop(1.0, toRgb)), coordinate = "position")
    program.resolve(gradients = mapOf("matte" to matteGradient), anchors = mapOf("outline" to nextOutline)).use { frame ->
        frame.paint(stroke)?.let { drawOutline(it.rgb) }
    }
}
```

Один пигмент подходит для всех положений градиента и 256 пар непрозрачностей. Остальные однотонные входы и скалярные прозрачности передаются в том же вызове через `surfaces` и `opacities`. У пригодного градиентного кадра состояние `modeled`, результат растеризации неизвестен. При отказе `frame.fieldViolations(stroke)` возвращает нарушенное отношение. Для проверки, зависящей от градиента, `gradients["matte"]` содержит позицию и номинальный цвет. Для проверки, зависящей от перехода, `materialByte` сообщает его байт. Пространственная координата и байт материала независимы, совпадающие имена отклоняются. [Композиция и область применимости](../../docs/reference/javascript-program.md#физическая-координата-двух-материалов).

Когда несколько градиентов одной оси имеют разные остановки, `sharedRegion` задаёт общее положение нарушения. `At` указывает точку, `Between` — открытый интервал. У каждой границы есть имя входа, номер исходного сегмента и точная дробь внутри него. Локальные позиции в `gradients` по отдельности воспроизводят номинальные цвета каждого входа. Для одновременного воспроизведения используйте `sharedRegion`: внутри узкого интервала может не существовать представимого `Double`.

### Подобрать краску для отдельно показанной плашки

`program.preferCleaner(current, ColorFieldPresentation.ISOLATED_SWATCH) { input -> … }`
сравнивает допустимые материалы в одном `ColorCompositionContext`. Внутри обработчика
прочитайте краски через `input.paint(application)`, нарисуйте всё поле и верните
`MaterialRasterImage` с построчными пикселями sRGB8 RGBA. Для готового результата
`choice.frame` и `choice.image` относятся к одному выбранному материалу.
Без аргумента `presentation` применяется `SCENE`. Для сцены модель отсутствует,
включая случай, когда все пиксели оказались одного цвета.
[Пример Java2D](desktop/consumer/src/main/kotlin/consumer/Composition.kt) ·
[Измеренные номиналы и область модели](../../docs/explanation/cleanliness-ordinal-swatches.md)

В редакторе откройте черновик от текущей палитры. На нём можно сравнивать
образец и карточку, используя те же применения красок.

```kotlin
val draft = program.preview(mapOf("brand" to pigment))
try {
    val choice = draft.preferCleaner(current, ColorFieldPresentation.ISOLATED_SWATCH, draw)
    val image = try { choice.image } finally { choice.destroy() }
    if (image != null && confirmPreview(image)) {
        val previous = program
        program = draft
        previous.close()
    }
} finally {
    if (program !== draft) draft.close()
}
```

`confirmPreview` показывает выбранное покрытие и возвращает решение пользователя.
Редактор владеет текущей `program` и закрывает её при выходе. Обычный
`resolve` подбирает материал по декларации.

### Сравнить две текстуры в одном кадре

Снимите обе видимые подложки в одной системе координат устройства, с одинаковой
пиксельной фазой. Зарегистрируйте их на одной сетке. В примере `leftRgba` и
`rightRgba` содержат построчные непрозрачные пиксели RGBA8 sRGB этого прямоугольника.

```kotlin
val grid = ColorPixelGrid(x, y, width, height)
val planes = mapOf("left" to grid.rgba8(leftRgba), "right" to grid.rgba8(rightRgba))
program.resolvePixels(planes).use { frame ->
    frame.paint(label)?.let { drawLabel(it) }
    for (issue in frame.pixelViolations(label)) issue.pixel?.let { highlight(it.x, it.y) }
}
```

Локальное изменение можно передать как `left.patchRgba8(x, y, width, height, bytes)`, где `left` — плоскость, возвращённая `grid.rgba8`. Полученную плоскость передайте в следующее обновление. Координаты абсолютные, прежняя плоскость сохраняет свои пиксели.

Для однотонных подложек передайте дополнительную карту `surfaces`. При
управляемой замене используйте `resolvePixelsWith(planes, host)`. Установщик
принимает краски вместе с подготовленным кадром. `observedPixelRegion()`
возвращает проверенный набор дискретных мест. Координата в нарушении указывает
на первое наблюдавшееся место этого сочетания цветов. Новая позиция, фаза
или кадр требуют актуальных наблюдений.

### Проверить текст там, где он нарисован

Передайте маску глифа из рендерера. Каждый ненулевой байт включает пиксель,
на котором Core проверяет одну общую краску надписи.

```kotlin
val glyphs = grid.mask(glyphCoverage)
val scene = grid.scene(mapOf("paper" to paper), listOf(label.at(glyphs)))
program.resolveScene(scene).use { frame -> frame.paint(label)?.let(::drawLabel) }
```

Область также можно задать через `rectangle` или упорядоченные `points`.
Разные области сравниваются независимо. Если соответствие точек известно,
создайте ось вызовом `a.correspondence()` и передайте её в `onAxis` обеих
областей. В `placedPixelViolations()` у каждого участника свои координаты.
Для управляемого обновления используйте `resolveSceneWith(scene, host)`.

С пустым списком размещений `grid.scene(planes, emptyList())` охватывает
всю зарегистрированную сетку. В обоих случаях вызовите
`program.resolveScene(scene, priority = ColorResolutionPriority.FIRST_FRAME)`
для раннего кадра и передайте ту же сцену с `QUALITY` для уточнения.

## Работать с явной wire-программой

```kotlin
import pics.lab.colors.*

val wire = ProgramWireBuilderV3().apply {
    colorTarget(21u, byteArrayOf(0, 103, 244.toByte()),
        ProgramWireColorOptionsV3(appearance = 61u))
    surfaceInputPort(31u)
    solidPaint(41u, 21u)
    inputSurface(51u, 31u)
    pointOccurrence(61u, 41u, 51u)
    wcag22VisibleUnary(true, 81u, 61u, Wcag22Criterion.SC143_TEXT_DEFAULT)
    output(91u, 41u)
    compose(listOf(21u))
}.finish()
compileProgramWire(wire, 1u).use { runtime ->
    val backgrounds = listOf(byteArrayOf(-1, -1, -1), byteArrayOf(0, 0, 0))
    for ((index, background) in backgrounds.withIndex()) {
        runtime.updateObserved((index + 1).toULong(), listOf(1u), background, 1u).use { snapshot ->
            check(snapshot.state() == "ready")
            val channels = snapshot.outputRgb(0u).map { it.toInt() and 255 }
            println("${snapshot.outputSlot(0u)}: $channels; ${snapshot.optimality()}")
        }
    }
}
```

Один синий источник здесь связан с местом использования. Смена фона меняет
вычисленное значение, сохраняя объявленный характер и требование для текста.
Числовые ID задаёт приложение; Core не назначает им роли дизайн-системы.

`UInt` и `ULong` сохраняют полный диапазон идентификаторов и ревизий.
`ByteArray` содержит необработанные байты, а `finish()` выдаёт независимую копию.
Прежний JVM-метод `assignment` удалён из публичного builder-API: используйте
`compose` или `composeReference`, а `ProgramWireColorOptionsV3` принимает
`referenceAppearance` и `character`. Одна композиция объявляется один раз;
повторная заменяющая запись отклоняется без изменения принятой декларации.
Builder принадлежит одному вызывающему контексту. Сессия допускает перенос
между потоками, но одновременная запись и повторный вход получают явный отказ,
не скрытую очередь.

## Настройки цвета и связи

`colorTarget(id, anchor, options)` принимает исходный sRGB8 и
`ProgramWireColorOptionsV3`. Неуказанные поля `identity` передаются как
неуказанные; значения по умолчанию определяет общий Core.

| Поле | Значение |
| --- | --- |
| `domain` | `SRGB` или `NEUTRAL` для нейтрального видимого цвета. |
| `identity.maxHueDeviation` | Допустимое отклонение тона Oklab в градусах, `0..180`. |
| `identity.chroma`, `identity.lightness` | Пара упорядоченных границ в `0..1`. |
| `maxChange` | Максимальное расстояние Oklab от исходного цвета, `0..2`; по умолчанию `2`. |
| `appearance` | ID occurrence, на котором оценивается характер видимого цвета. |
| `referenceAppearance` | ID occurrence с исходным видом на объявленной опорной поверхности; не совмещается с `appearance`. |
| `tone` | `ProgramWireToneV3(from, curve)`: предпочтительная светлота относительно входной поверхности. Кривая содержит минимум две пары, начинается с входа `0`, заканчивается `1`; входы строго возрастают, обе координаты в `0..1`. |
| `character` | `ProgramWireColorCharacterV3(strength, at)` для производного характера. Требует occurrence в `appearance` или `referenceAppearance`. `anchor` остаётся исходным пигментом. |

Аргумент `opacities` у `compose` и `composeReference` принимает идентификаторы
управляемых `opacityInput`. При обновлении передавайте значения в `Map<UInt, Double>` по этим идентификаторам.
В `composeReference(targets, reference, opacities, selectedOpacities, relationReference)`
последний аргумент задаёт исходные пигменты `ProgramWireReferencePaintV3` по ID
всех targets, включая фиксированные. Эти краски используются только для
исходных отношений; подбор получает текущие опоры. Обычно список составляет
Core из `colorsWithStableRelations`.

Для кривой от видимой подложки используйте
`colorTarget(id, anchor, options, backdropTone = curve)` с `compose` или
`composeReference`. В `options` укажите `appearance` или `referenceAppearance`
и оставьте `tone` пустым. Выбор одной и той же кривой для вложенных слоёв
связывает её с фактическим фоном каждого слоя.

В `colorTarget(id, anchor, options, tone = pairs, from = port)` обе координаты
пары могут быть `ProgramWireToneCoordinateV3.Lightness(value)` или
`ProgramWireToneCoordinateV3.Swatch(rgb)`. Без `from` кривая читает подложку.
Core вычисляет Oklab L образцов при компиляции.

`pointOccurrence(id, paint, surface)` связывает краску с поверхностью.
`occurrenceSurface` позволяет использовать результат слоя как следующую
поверхность. `visibleSeparationHard(id, occurrence, minimum, maximum)` задаёт
интервал расстояния Oklab от видимого цвета до его подложки, `0..2`.
`visiblePairSeparationHard(id, left, right, minimum, maximum)` сравнивает итоговые
цвета двух разных `pointOccurrence` с учётом их подложек и прозрачности. Обе
границы входят в интервал и удовлетворяют `0 ≤ minimum ≤ maximum ≤ 2`.
При заданном `reference` вызов `c.separate(left, right)` сохраняет нижнюю
границу расстояния, которую Core подтвердил для этой пары в исходной композиции.
На уровне wire ему соответствует `visiblePairSeparationHard(id, left, right)`.
При конфликте `frame.snapshot().pairSeparationRange(constraintId)` возвращает
обе границы по идентификатору из `ColorViolation.detail`.

`c.orderByLightness(listOf(shade, surface, highlight))` задаёт строгий порядок
видимой светлоты Oklab L. Core проверяет каждую соседнюю пару после наложения
на её подложки. При `allowTies = true` равная светлота допустима.
`visibleLightnessOrderHard(id, darker, lighter, allowTies)` задаёт одну пару
в wire V3. При нарушении `frame.violations()` указывает оба её применения.

Для собственной конечной области поиска есть
`computedTarget(id, ProgramWireDomainV3.Box(lower, upper), anchor, maxDelta)`
и `ProgramWireDomainV3.Gray(lower, upper)`. `maxDelta` неотрицателен, его квадрат
должен быть конечным. `compose(targets)` объявляется один раз и задаёт единый
подбор для вычисляемых targets; для графа только с фиксированными цветами
список пуст. Семантическую совместимость деклараций проверяет
`compileProgramWire`.

`compose(targets, ProgramWireComposeOptionsV3(reference = ...))` и
`composeReference(targets, reference)` передают исходные поверхности как список
`ProgramWireReferenceInputV3(port, rgb)`. `null` оставляет reference
неуказанным, пустой список явно задаёт reference без входных поверхностей.
Каждый port встречается один раз. Входы и RGB копируются при добавлении
декларации; дальнейшее изменение исходных коллекций её не меняет.

`preserveTonalHierarchy(id, occurrences)` связывает минимум два различных
occurrence. Core выводит исходные отношения тонального контраста из reference и
сохраняет их при адаптации. Порядок, величины отношений и роли дизайн-системы не
зашиты в Kotlin. [Семантика reference и её границы](../../docs/explanation/reference-appearance.md)
одинаковы для всех потребителей.

У готового снимка `referenceSelections()` возвращает те же записи, что
`assessmentReport().referenceSelections`: исходный и фактический вид, контраст,
полярность, потерю силы, расстояние до виртуальной опоры и оценку достижимой силы.
Пары иерархии находятся в `assessmentReport().tonalHierarchy`. У состояния,
отличного от `ready`, `referenceSelections()` возвращает `null`. Полученные
записи сохраняются после следующих обновлений и закрытия runtime.

## Чтение всех выходов

`copyOutputTable()` у `ProgramSnapshot` и `ProgramAttachedSnapshot` возвращает
независимый `List<Double>` длиной `outputCount() * 5`. Каждая строка содержит
`[slot, red, green, blue, opacity]` в порядке поштучных геттеров снимка.
`slot` сохраняет полный диапазон u32; каналы sRGB8 представлены целыми
`0..255`, opacity — исходным f64 в `0..1`. Все эти значения переносятся без
округления. `outputSlot`, `outputRgb` и `outputOpacity` доступны для отдельного
выхода; в `ByteArray` от `outputRgb` канал 255 по-прежнему представлен байтом -1.

Применяйте цвета при `state() == "ready"`. Для V3 `optimality()` показывает,
завершён ли поиск предпочтительного результата (`exact` или `unfinished`);
обязательные условия выполнены в обоих случаях. `assessmentReport()` содержит
проверки по связям, `diagnostics()` — диагностику поиска и нарушения конкретной
проверенной попытки. Таблица состояния, отличного от `ready`, может хранить прошлые значения.
Снимок без outputs возвращает пустой список.
Сохранённый список не зависит от следующих обновлений и остаётся доступен
после `dispose` и `close()` native-объектов. Если Rust не может выделить таблицу,
метод бросает `LabColorsException.Refused` с `code: "program_resource_exhausted"`
и `operation: "copyOutputTable"`; снимок остаётся прежним.

## Привязка к интерфейсу и ресурсы

`runtime.updateObservedWith(revision, scenarioIds, surfaces, surfaceCount, host)`
передаёт готовый независимый `ProgramSnapshot` в `ProgramUpdateHost.accept`.
В обработчике скопируйте нужные значения, подготовьте обновление поверхности
и всех цветов, затем установите их одной операцией. Возврат `true` принимает
новую ревизию Core; `false` или исключение до установки сохраняют предыдущую
ревизию. Снимок принадлежит обработчику: его можно сохранить или закрыть через
`use` прямо в `accept`. Повторный вход в тот же runtime получает `program_busy`.

`updateObserved` принимает уже наблюдённые внешние факты. Для управляемого
приложением изменения поверхности вместе с цветами используйте
`updateObservedWith`. Обработчик выполняется синхронно на вызывающем потоке;
Android main thread выбирает приложение.

`attachProgramWire` принимает `ProgramPointSinkHost`. `tryInstall` выполняется
синхронно на вызывающем потоке и подтверждает целиком установленную команду.
`false` или исключение допустимы только до внешнего эффекта. Android main thread
выбирает приложение, движок не делает скрытый dispatch. Compose/UI-kit остаются
внешними потребителями; подтверждение рендера не выводится из расчёта цвета.
Эта точечная привязка принимает ProgramWire v1/v2; связанные выходы V3
устанавливаются через `ProgramUpdateHost`.

Объекты UniFFI освобождаются через `use`/`close`. Для attachment сначала отзовите
внешнюю привязку и вызовите `dispose(true)`, затем `close()`. Освобождение памяти
не означает отзыв внешнего UI. `dispose(false)` сохраняет живую привязку для
повтора. После закрытия native handle использовать объект нельзя.

## Проверки

Полнота скомпилированного Kotlin API сверяется с реальными UniFFI-экспортами,
авторинг с публичными TypeScript-декларациями. Общие байтовые примеры и истории
исполняются на Kotlin, Swift и JS; новые функции не должны оставаться только
в одном адаптере. Численные семьи и реестр возможностей берутся из общего
conformance-пака. Матрица запускается как часть обязательного Native conformance.

При отказе Android consumer откройте артефакт `android-runtime-<sha>-<размер страницы>`.
`debug/instrumentation.txt` или `release/instrumentation.txt` показывает выполнявшийся тест.
В `device-crash.txt` сохранён доступный на момент отказа буфер Android `crash` от начала до конца.
Найдите имя процесса, PID, сигнал и его `backtrace`. В `device-logcat.txt` находятся последние
200 сообщений из общих буферов устройства. Сопоставьте PID перед тем, как связать убийство
процесса с тестом. Статус чтения и число полученных байтов записаны в одноимённых JSON-файлах.
