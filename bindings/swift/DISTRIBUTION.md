# Lab Colors для Swift

Самостоятельный SwiftPM-пакет для macOS и iOS. Вычисления выполняет общее
Rust-ядро, уже включённое в XCFramework. Rust, Cargo и Node.js потребителю не нужны.

## Подключить пакет

Распакуйте `LabColors.swiftpm.zip`. Добавьте каталог `LabColors` как локальный
пакет в Xcode или зависимость своего SwiftPM-проекта:

```swift
.package(path: "Vendor/LabColors")
```

Цель приложения подключает `.product(name: "LabColors", package: "LabColors")`.
Сохраните архив и `SHA256SUMS` вместе с версией приложения. Это распространяемый
пакет, а не каталог разработки `bindings/swift` из репозитория.

Архив содержит macOS arm64/x86_64, iOS arm64 и iOS Simulator arm64/x86_64.
Минимальные версии платформ и идентичность сборки записаны в
`build-metadata.json`. История исходников определяется `sourceCommit`,
а `coreTree` относится только к исходникам математического ядра.

## Объявить краску и обновить её при смене фона

Объявите входную поверхность, опору роли и место, где будет нарисован текст.
Сохраните применение `title` для чтения при каждом обновлении.

```swift
import LabColors

let c = colors()
let page = try c.surface(name: "page")
let ink = try c.role(name: "ink", anchor: ProgramRgb8(red: 80, green: 80, blue: 80))
let title = try ink.on(surface: page, contrast: .sc143TextDefault)
let program = try c.compile(outputs: [title])

for paper in [UInt8(255), UInt8(0)] {
    let frame = try program.resolve(surfaces: ["page": ProgramRgb8(red: paper, green: paper, blue: paper)])
    if let paint = try frame.paint(application: title) {
        print(paint.rgb, paint.opacity)
    }
}
```

Для вложенного текста передайте `panel.surface()` в `ink.on(surface:)`,
где `panel` — применение с заданной `opacity`. Каждый вызов `on` создаёт
локальную краску. Если два элемента используют `title`, оба читают одну краску.
При конфликте `try frame.violations()` возвращает роли и пути подложек всех
затронутых применений. Для конкретной надписи вызовите
`try frame.violations(application: title)`. При потере наблюдения
`frame.missingInputs()` содержит имена отсутствующих поверхностей.

Цветной роли можно задать предпочтение один раз для всех применений.

```swift
let ink = try c.role(name: "accent", anchor: ProgramRgb8(red: 31, green: 45, blue: 92),
                     prefer: .hueAndChroma)
let tint = try ink.on(surface: page, opacity: 0.5)
```

При смене фона Core старается сохранить оттенок и насыщенность исходной краски.
У полупрозрачного `tint` её видимый цвет определяется наложением. Обязательные
условия применения и явная локальная кривая `tone` сохраняют приоритет.

Чтобы вывести лёгкий оттенок надписи из краски заливки, переиспользуйте
опору через `withCharacter(strength:at:)`. Даже у закреплённой опоры
это даёт отдельное адаптивное нанесение, не меняя саму заливку:

```swift
let reference = ["page": ProgramRgb8(red: 255, green: 255, blue: 255)]
let c = colorsWithStableRelations(reference: reference)
let page = try c.surface(name: "page")
let brand = try c.fixed(name: "brand", anchor: .init(red: 255, green: 59, blue: 48))
let fill = try brand.on(surface: page)
let label = try brand.withCharacter(strength: 0.12, at: .init(red: 16, green: 16, blue: 18))
    .on(surface: fill.surface(), contrast: .sc143TextDefault)
let program = try c.compile(outputs: [fill, label])
let frame = try program.resolve(surfaces: reference, anchors: ["brand": .init(red: 52, green: 199, blue: 89)])
```

`strength` от `0` до `1` задаёт долю хроматического характера; `at` задаёт
только опорную светлоту и может быть опущен. Замена `anchors` обновляет исходный
пигмент всех применений роли, в том числе производного текста.
`colorsWithStableRelations` сохраняет исходную базу `separate(left:right:)`
без числовых границ и `preserveTonalHierarchy(uses:)`, даже когда меняются опоры.
Обычный `colors(reference:)` сохраняет прежнее поведение: база следует палитре.

### Попробовать другой пигмент

Для предпросмотра нового пигмента откройте черновик от текущей палитры.
Все применения сохраняются, поэтому один черновик подходит и для плашки,
и для карточки.

```swift
func previewPigment(_ pigment: ProgramRgb8) throws {
    let draft = try program.preview(anchors: ["brand": pigment])
    let choice = try draft.preferCleaner(current: context, presentation: .isolatedSwatch, draw: draw)
    guard let image = choice.image, confirmPreview(image) else { return }
    program = draft
}
```

`confirmPreview` показывает выбранное покрытие и возвращает решение пользователя.
При отмене ARC освобождает локальный черновик при выходе из функции.
Обычный `resolve` подбирает материал по декларации.

### Сравнить совмещённые текстуры

Прочитайте обе видимые подложки из одного кадра, в единой системе координат
устройства и с одной пиксельной фазой. Передайте построчные непрозрачные
данные RGBA8 sRGB из общего прямоугольника.

```swift
let grid = try ColorPixelGrid(x: x, y: y, width: width, height: height)
let planes = ["left": try grid.rgba8(bytes: leftRgba), "right": try grid.rgba8(bytes: rightRgba)]
let frame = try program.resolvePixels(planes: planes)
if let paint = try frame.paint(application: label) { drawLabel(paint) }
for issue in try frame.pixelViolations(application: label) {
    if let pixel = issue.pixel { highlight(x: pixel.x, y: pixel.y) }
}
```

Локальное изменение можно передать как `try left.patchRgba8(x:y:width:height:bytes:)`, где `left` — плоскость, возвращённая `grid.rgba8(bytes:)`. Координаты абсолютные. Полученную плоскость передайте в следующее обновление. Прежняя сохраняет свои пиксели.

Параметр `surfaces:` принимает дополнительные однотонные подложки.
Для общей установки краски и подложек используйте `resolvePixelsWith(planes:host:)`.
Область `frame.observedPixelRegion()` описывает предоставленные дискретные пиксели.
Свидетельство указывает первое место этого сочетания цветов в порядке строк.
При смене кадра или расположения подложек передайте новое наблюдение.

### Проверить текст там, где он нарисован

Передайте маску глифа из рендерера. Любой ненулевой байт включает пиксель.
Одна и та же краска должна пройти проверку на всех включённых пикселях.

```swift
let glyphs = try grid.mask(bytes: glyphCoverage)
let scene = try grid.scene(planes: ["paper": paper], placements: [label.at(area: glyphs)])
let frame = try program.resolveScene(scene: scene)
```

Для прямоугольника используйте `grid.rectangle(x:y:width:height:)`.
Отдельные области сравниваются независимо. Если рендерер сопоставляет точки
один к одному, задайте их порядок через `points(points:)` и передайте обеим
областям одну ось через `onAxis(axis:)`. В `placedPixelViolations()` у каждого
участника свои координаты. Для управляемого обновления используйте
`resolveSceneWith(scene:host:)`.

Сцена `grid.scene(planes: planes, placements: [])` охватывает всю
зарегистрированную сетку. С масками и без них вызовите
`program.resolveScene(scene: scene, priority: .firstFrame)` для раннего кадра
и передайте ту же сцену с `.quality` для уточнения.

## Работать с явной wire-программой

```swift
import Foundation
import LabColors

let program = try ProgramWireBuilderV2()
    .finiteTarget(21, candidates: [
        ProgramCandidate(id: 201, rgb: [0, 0, 0], opacity: 1),
        ProgramCandidate(id: 202, rgb: [255, 255, 255], opacity: 1),
    ])
    .selectionRelease(1, rankGroups: [
        [ProgramSelectionState(id: 1, choices: [ProgramSelectionChoice(target: 21, candidate: 201)])],
        [ProgramSelectionState(id: 2, choices: [ProgramSelectionChoice(target: 21, candidate: 202)])],
    ])
    .surfaceInputPort(31)
    .solidPaint(41, target: 21)
    .inputSurface(51, input: 31)
    .sourceOverOccurrence(61, subject: 41, against: 51,
        adaptingLuminance: 64, backgroundRatio: 0.2, surround: .average)
    .presentationRoot(71, terminal: 61)
    .presentationTarget(71, occurrence: 61)
    .wcag22VisibleUnary(true, id: 81, occurrence: 61, criterion: .sc143TextDefault)
    .output(91, paint: 41)
    .finish()
let runtime = try compileProgramWire(bytes: program, streamId: 1)
let snapshot = try runtime.updateObserved(revision: 1, scenarioIds: [1],
    surfaces: Data([255, 255, 255]), surfaceCount: 1)
if snapshot.state() == "ready" {
    let rgb = try snapshot.outputRgb(index: 0)
    print(Array(rgb)) // [0, 0, 0]
}
```

На чёрном фоне следующая ревизия выбирает белый цвет. Если обязательные
ограничения не выполнены, результат не является готовым. Приложение обрабатывает
`waiting`, `stale` и `failed` явно, не подменяя их успешной проверкой.
Снимок владеет своими данными и не изменяется после следующего обновления.

## Вычислять цвет из авторской опоры

V3 позволяет объявить характер цвета и получить новое значение без списка
кандидатов. Опора и условия относятся к конечному видимому применению:

```swift
let computed = try ProgramWireBuilderV3()
    .colorTarget(21, anchor: [0, 103, 244],
        options: ProgramWireColorOptionsV3(appearance: 61))
    .surfaceInputPort(31)
    .solidPaint(41, target: 21)
    .inputSurface(51, input: 31)
    .pointOccurrence(61, paint: 41, surface: 51)
    .wcag22VisibleUnary(true, id: 81, occurrence: 61, criterion: .sc143TextDefault)
    .compose([21])
    .output(91, paint: 41)
    .finish()
let runtime = try compileProgramWire(bytes: computed, streamId: 1)
let frame = try runtime.updateObserved(revision: 1, scenarioIds: [1],
    surfaces: Data([255, 255, 255]), surfaceCount: 1)
if frame.state() == "ready" {
    print(try frame.copyOutputTable())
    print(frame.optimality() as Any)
}
```

`ProgramWireColorIdentityV3` задаёт необязательные hue/chroma/lightness-границы,
`ProgramWireToneV3` — кривую предпочтительной светлоты от входной поверхности.
Для кривой от видимой подложки используйте
`colorTarget(_:anchor:options:backdropTone:)` с `compose` или `composeReference`.
В `options` укажите `appearance` или `referenceAppearance` и оставьте `tone` пустым.
Пары для `colorTarget(_:anchor:options:tone:from:)` принимают `.lightness(0.5)`
и `.swatch([244, 244, 244])` на обеих осях. Без `from` кривая читает
подложку, с `from` — указанный внешний вход. Core вычисляет Oklab L образцов
при компиляции. `ProgramWireColorOptionsV3(character: …)` принимает
`ProgramWireColorCharacterV3(strength:at:)` в `colorTarget` с `prefer: .hueAndChroma`
и `appearance` либо `referenceAppearance`. `anchor` по-прежнему содержит
исходный пигмент, не вычисленный оттенок.

`composeReference(_:reference:opacities:selectedOpacities:relationReference:)`
дополнительно принимает исходные пигменты `ProgramWireReferencePaintV3` по ID
всех targets, включая фиксированные. Они участвуют только в исходных отношениях;
для выбора краски используются текущие опоры. Обычно список составляет Core из
`colorsWithStableRelations`, а не приложение вручную.

Пропущенные настройки сохраняют пакетные дефолты Core. `computedTarget`
отдельно принимает явный RGB-box или серую ось, а `visibleSeparationHard`
ограничивает расстояние Oklab от итогового цвета до его подложки.
`compose` объявляет единый подбор вычисляемых targets и принимает
`ProgramWireComposeOptionsV3(reference:)`; пустой список проверяет
единственный authored tuple графа из фиксированных цветов. `composeReference`
передаёт исходные поверхности явно. Одна композиция объявляется один раз:
повторная заменяющая запись отклоняется без изменения принятых байт.

`ready` означает соблюдение обязательных условий; `optimality()` отдельно
возвращает `exact` или `unfinished`. `unsatisfied` доказывает отсутствие
допустимого решения в объявленном домене, `incomplete` означает исчерпание
бюджета до найденного допустимого результата. `assessmentReport()` и
`diagnostics()` возвращают типизированные данные этого снимка. Нативный
builder кодирует декларацию; он не выполняет цветовые расчёты.

## Связать результат с отображением

Для V3 `runtime.updateObservedWith` подготавливает снимок и передаёт его
в `ProgramUpdateHost.accept`. Обработчик устанавливает поверхность и связанные
цвета целиком; `true` принимает ревизию, `false` или исключение до установки
сохраняют предыдущую. Метод возвращает `Bool`, а нужный снимок обработчик
сохраняет сам. [Контракт обновления](../../docs/contracts/swift-binding.md#связь-с-отображением).

`attachProgramWire` принимает программы V1/V2 и `ProgramPointSinkHost`. Его `tryInstall` получает
полную команду `setAll`, `revokeAll` или `confirmExact` с ревизией и ожидаемым
состоянием. `true` означает, что вся команда установлена атомарно; при `false`
или ошибке внешний приёмник обязан сохранить прежнее состояние.
Callback вызывается синхронно на потоке вызывающего кода. UI-поток выбирает
приложение. Повторный вход в тот же attachment получает типизированный отказ,
а не блокирует поток. Параллельные независимые runtime не имеют общего замка.

Приложение владеет внешним отображением: сначала отзывает принадлежащий ему
scope, затем вызывает `dispose(confirmed: true)`. `false` ничего не завершает.
ARC освобождает память, но не подтверждает отзыв чужого UI. Callback, который
ссылается на attachment, должен удерживать его слабо, чтобы не создавать цикл.
Исторический снимок или materialization authority не заменяет текущую проверку
ревизии, identity и binding epoch.

## Границы результата

Program использует объявленную модель encoded-sRGB8. Ядро не читает экран и
не управляет SwiftUI/UIKit. Преобразование результата в цвет UI и получение
наблюдений принадлежат приложению. `rendererProvenance == "unverified"`
не подтверждает физические пиксели или человеческое восприятие.

Код распространяется под MIT. Встроенные данные имеют отдельные условия
CC-BY-4.0 и CC-BY-SA-4.0. Лицензии, источники и атрибуция всех перечисленных
зависимостей находятся в `THIRD-PARTY-NOTICES.md` и `dependency-licenses.json`.
