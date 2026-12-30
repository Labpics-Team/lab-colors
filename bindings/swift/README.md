# Lab Colors для Swift

[Подключение готового пакета и пример](DISTRIBUTION.md) не требуют Rust или
JavaScript. Пакет включает общий движок, сгенерированный UniFFI API и Swift
builder канонических Program-байтов. [Справочник API](../../docs/contracts/swift-binding.md)
описывает операции и жизненный цикл.

Компактный документ LCMF v1 принимает `try compileProgramWire(bytes: data, streamId: 1)`.
Направления портов находятся в документе. При изменении поверхности обычный
`updateObserved` проверяет всю байтную координату. [Подготовка документа и входные данные](../../docs/reference/javascript-program.md#физическая-координата-двух-материалов).

Для раннего кадра на однотонных поверхностях вызовите `program.resolve(surfaces: map, priority: .firstFrame)`. Приложение может передать карту текущих `opacities` тому же вызову. Состояние `ready` означает, что весь кадр прошёл проверку. Если стартовых предложений недостаточно, состояние будет `incomplete` и `paint` не выдаст цвет. Обычный `resolve` на тех же входах и той же программе продолжает подбор качества, заново проверяя стартовые предложения.

`let accent = try ink.preferClean(within: 0.01).on(surface: page)` — предпочесть более чистую краску в радиусе 0.01 Oklab. Если такой нет, допустимый цвет останется. Другие применения `ink` не меняются.

## Одна обводка на весь переход прозрачностей

```swift
let outgoing = try c.opacity(name: "outgoing", reference: 1)
let incoming = try c.opacity(name: "incoming", reference: 0)
let first = try c.fixed(name: "placeholder", anchor: placeholderRGB).on(surface: matte, opacity: outgoing)
let photo = try c.fixed(name: "photo", anchor: imageRGB).on(surface: first.surface(), opacity: incoming)
let stroke = try c.role(name: "outline", anchor: outlineRGB).on(surface: photo.surface())
try c.separate(left: stroke, right: photo, minimum: 0.09, maximum: 2)
let load = ColorMaterialField(coordinate: "load", direct: [incoming], complement: [outgoing])
let program = try c.compile(outputs: [stroke], materialField: load)
let gradient = ColorGradient(stops: [.init(at: 0, color: fromRGB), .init(at: 1, color: toRGB)], coordinate: "position")
let frame = try program.resolve(gradients: ["matte": gradient], anchors: ["outline": nextOutline])
if let paint = try frame.paint(application: stroke) { drawOutline(paint.rgb) }
```

Один пигмент обводки удовлетворяет условиям на всём градиенте для 256 пар непрозрачностей `k/255` и `(255−k)/255`. Состояние `modeled` относится к номинальному градиенту, точность растеризации неизвестна. При отказе `try frame.fieldViolations(application: stroke)` возвращает причину и координаты, от которых зависит нарушенное условие. У градиента `gradients["matte"]` указывает сегмент и локальную позицию, у перехода `materialByte` — байт прозрачности. Однотонные входы и скалярные прозрачности можно передать тем же вызовом через `surfaces` и `opacities`. Пространство и байтовый переход должны иметь разные имена. [Композиция и область применимости](../../docs/reference/javascript-program.md#физическая-координата-двух-материалов).

Когда несколько градиентов одной оси имеют разные остановки, `sharedRegion` задаёт общее положение нарушения. `.at` указывает точку, `.between` — открытый интервал. У каждой границы есть имя входа, номер исходного сегмента и точная дробь внутри него. Локальные позиции в `gradients` по отдельности воспроизводят номинальные цвета каждого входа. Для одновременного воспроизведения используйте `sharedRegion`: внутри узкого интервала может не существовать представимого `Double`.

## Проверить изменение

Версии Rust, Swift, Xcode и образ Linux-потребителя задаёт
[worker](../../.github/workflows/native-conformance-worker.yml).
Обе проверки обязательны для PR и кандидата очереди слияния. Их запускает
[CI](../../.github/workflows/ci-gate.yml). После push в main и при ручном запуске тот же
worker вызывает [Native conformance](../../.github/workflows/native-conformance.yml).

* Linux: Rust-производитель собирает библиотеку из точного Git-снимка.
  Отдельный Swift-контейнер получает только готовую библиотеку, публичные
  Swift-файлы и тестовые данные, без исходников Rust и Cargo.
* Apple: создаётся самостоятельный SwiftPM-архив с XCFramework. Другой проект
  устанавливает архив, выполняет тесты на macOS и iOS Simulator и собирается
  для iOS-устройства. Физическое устройство этим прогоном не проверяется.

При обновлении PR Apple-проверка сверяет свой коммит с текущим head перед
сборкой, перед созданием iOS Simulator и после его тестов. Подтверждённый
новый потомок завершает старую попытку с ошибкой. Запущенная команда Xcode
успевает закончиться, созданный симулятор удаляется. Если GitHub недоступен
или история разошлась, проверка идёт дальше.

Скрипты находятся в `ci/`. `run-conformance.sh` требует объявленные
`SWIFT_TOOLCHAIN` и `SWIFT_IMAGE_V1`; Rust выбирается из корневого
`rust-toolchain.toml`. `build-apple.py` требует macOS с выбранным Xcode. Исполняйте их в CI,
используя настройки точной проверяемой ревизии.

Каталог `bindings/swift` является исходным пакетом разработки: файлы
`labcolors.swift`, заголовок и module map генерируются перед проверкой.
Не подключайте этот каталог как готовую зависимость стороннего приложения.
Самостоятельный пакет получается из `build-apple.py`.

## Полнота и одинаковые результаты

`native_surface.rs` сравнивает обнаруженные экспорты WASM и UniFFI, включая
число аргументов. Apple-проверка затем сверяет нативные операции и методы
публичных TypeScript builders с символами реально собранного Swift SDK.
Новая публичная операция не становится покрытой от одной записи в документе.

[Общие истории Program](../../conformance/program-runtime-v1.json) исполняются
через Rust FFI, Swift и JS/WASM. Независимые канонические байты сравниваются
с обоими языковыми builders. Тесты также проверяют отказы, повтор ревизии,
сохранение предыдущего состояния, повторный вход, смену потока и отзыв scope.

`try c.orderByLightness([shade, surface, highlight])` задаёт строгий порядок
видимой светлоты Oklab L. Core сравнивает каждую соседнюю пару с учётом
подложек и прозрачности. Параметр `allowTies: true` разрешает равенство.
При нарушении `frame.violations()` указывает оба применения пары.

[Wire-векторы V3](../../conformance/program-authoring-v3.json) независимо
задают байты computed domains, visible identity, tone, separation, reference
appearance, тональной иерархии и пустого assignment. Swift, Kotlin и JavaScript
сравнивают полные декларации с ними. Нативный потребитель проверяет смену
светлого и тёмного контекста, возврат к исходному виду, типизированные оценки
reference и сохранность предыдущего снимка после освобождения runtime.

Четыре численных семейства [conformance-пака](../../conformance/README.md)
сохраняют собственные правила сравнения: численные поля с `driftTol`, композит
побайтно, HEX решателя в пределах ±1 единицы 8-битного канала.
Согласие не подтверждает пиксели неизвестного рендерера или восприятие человека.

## Измерить авторинг

Ручной запуск `Native conformance` принимает необязательный
`authoring_baseline`: полный SHA предыдущей реализации Swift builder.
После проверки установленного Apple SDK CI собирает предыдущий и текущий
builders в одном внешнем release-потребителе и чередует измерения. Сравнение
включает создание, кодирование, освобождение и точное равенство байтов.
Исходные выборки остаются в журнале, сводка в job summary. Оно не измеряет
скорость решателя или отрисовки UI.
