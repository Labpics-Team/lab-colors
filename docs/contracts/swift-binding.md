# Swift API

`LabColors` предоставляет публичные операции Program через UniFFI из
`labcolors-ffi`. Swift builder кодирует канонический ProgramWire, но не содержит
решателя. [Подключение и пример](../../bindings/swift/DISTRIBUTION.md),
[сборка и проверки](../../bindings/swift/README.md) описаны отдельно.

В обычном API границы характера задаются один раз для всей роли.
Например, `try c.role(name: "ink", anchor: anchor, options: .init(chroma: .init(minimum: 0.04, maximum: 0.07)))`
ограничивает цветность Oklch. Поля `maxHueDeviation`, `lightness` и `maxChange`
задают допустимый угол в градусах, интервал светлоты и наибольшее расстояние
Oklab от опоры. [Характер роли и материал](../explanation/color-system.md#характер-и-свойства-применения).

## Программа и наблюдения

`ProgramWireBuilderV1` поддерживает источники, фиксированные и конечные цели,
семейства, поверхности, прозрачность, композицию, контексты, ограничения и выходы.
`ProgramWireBuilderV2` добавляет `selectionRelease`: приоритет полных состояний
с атомарным выбором цвета и прозрачности. Ошибка добавления декларации сохраняет
ранее принятые builder-байты. `finish()` возвращает независимый `Data`.

`ProgramWireBuilderV3` добавляет `colorTarget` с характером цвета и кривой
предпочтительной светлоты, `computedTarget` с явной областью поиска,
`pointOccurrence`, `visibleSeparationHard`, а также `compose` и
`composeReference` для единого подбора. Неуказанные настройки идентичности
сохраняют дефолты Core. Пустой `compose` допустим для графа из фиксированных
цветов; одна композиция объявляется один раз и не заменяется повторно.
В `compose` и `composeReference` аргумент `opacities:` принимает идентификаторы
управляемых `opacityInput`. Передавайте значения при обновлении словарём `[UInt32: Double]` по этим идентификаторам.

`visiblePairSeparationHard(_:left:right:minimum:maximum:)` задаёт включённый
диапазон расстояния Oklab между итоговыми цветами двух разных `pointOccurrence`.
Каждое применение учитывает собственную подложку и прозрачность. Обе границы
конечны и удовлетворяют `0 ≤ minimum ≤ maximum ≤ 2`.
При заданном `reference` вызов `c.separate(left:right:)` сохраняет нижнюю
границу расстояния, которую Core подтвердил для этой пары в исходной композиции.
На уровне wire ему соответствует `visiblePairSeparationHard(_:left:right:)`.
При конфликте `snapshot.pairSeparationRange(constraintId:)` возвращает
обе границы по идентификатору из `ColorViolation.detail`.

`ProgramWireColorOptionsV3(referenceAppearance: occurrenceId)` объявляет
исходный вид применения. Его нельзя совмещать с `appearance`.

`compose(_:options:)` принимает `ProgramWireComposeOptionsV3(reference:)`, а
`composeReference(_:reference:)` — массив `ProgramWireReferenceInputV3(port:rgb:)`
напрямую. Они задают опорные входные поверхности без повторяющихся port.
`nil` оставляет reference неуказанным, `[]` явно задаёт reference без входных
поверхностей.

У отдельного нанесения можно выбрать цель. Например,
`try ink.matching(.visible).on(surface: paper, opacity: 0.5)` подбирает краску
под видимый результат на бумаге. Без исходной сцены цель задаёт цвет роли
с её `character`. В утверждённой сцене это исходный результат наложения.
С `.matching(.pigment)` цель относится к самой краске.

В системе с исходной композицией `ink.on(surface: paper, opacity: 0.5, tone: .reference)`
задаёт предпочтение исходного видимого цвета этого нанесения. Core берёт
координаты Oklab после наложения на исходную подложку. Можно передать именованный
вход `ColorOpacity`. В wire builder вызов `colorTarget(_:anchor:options:tone:prefer:)`
с `tone: .reference` требует `referenceAppearance`.

`preserveTonalHierarchy(_:occurrences:)` принимает минимум два различных
occurrence. Общий Core выводит и сохраняет отношения их исходного тонального
контраста. Потребителю не нужно вычислять величину отношения или назначать
встроенную роль. [Семантика и границы reference](../explanation/reference-appearance.md)
общие для Swift, Kotlin и JavaScript. Все массивы принимаются по значению;
ошибка reference или иерархии также сохраняет ранее принятые builder-байты.

`compileProgramWire(bytes:streamId:)` создаёт `ProgramRuntime`.
`updateObserved` принимает ревизию, идентификаторы сценариев и плоский RGB8-буфер:
сначала все поверхности первого сценария, затем второго и так далее.
`surfaceCount` задаёт число поверхностей в каждом сценарии.
`updateUnknown` передаёт явную неизвестность с идентификатором причины.
Ревизия имеет тип `UInt64`, идентификаторы имеют тип `UInt32`.

`ProgramSnapshot` предоставляет `state()`, `outputCount()`, `outputSlot`,
`outputRgb`, `outputOpacity` и `copyOutputTable()`. `ready` отличается от
`waiting`, `stale` и `failed`. В V3 `unsatisfied` означает, что допустимых
значений в объявленном домене нет, а `incomplete` — что бюджет исчерпан до
нахождения допустимого результата. У `ready` отдельный `optimality()` равен
`exact` или `unfinished`; обязательные условия выполнены в обоих случаях.
`assessmentReport()` содержит типизированные оценки, а `diagnostics()` —
диагностику поиска и нарушения конкретной проверенной попытки.
`referenceSelections()` возвращает те же записи, что
`assessmentReport().referenceSelections`: исходный и фактический вид, контраст,
полярность, потерю силы, квадрат расстояния до виртуальной опоры
(`virtualDistanceSquared`) и оценку достижимой силы.
Пары иерархии находятся в `assessmentReport().tonalHierarchy`. У состояния,
отличного от `ready`, `referenceSelections()` возвращает `nil`.
Снимок и полученные значения не изменяются после следующего обновления.
Точный повтор ревизии и конфликтующее содержимое одной ревизии различаются Core.
Отклонённый ввод не занимает ревизию и не публикует частичное состояние.

## Чтение всех выходов

`try snapshot.copyOutputTable()` у `ProgramSnapshot` и `ProgramAttachedSnapshot`
возвращает независимый `[Double]` длиной `outputCount() * 5`. Каждая строка
содержит `[slot, red, green, blue, opacity]`; её порядок совпадает с
поштучными геттерами того же снимка. u32-слот и каналы sRGB8 `0..255` точно
представимы в `Double`, а straight opacity сохраняет исходное f64 без округления.
Поштучные методы остаются доступны для чтения отдельных выходов.

Проверяйте `state() == "ready"` перед применением цветов. У V1/V2 таблица
`failed` или `stale` может содержать последние проверенные значения; они не
удостоверены для текущего контекста. V3 возвращает outputs только у текущего
`ready`. Снимок без outputs возвращает пустой массив.
Изменение массива не меняет снимок или следующую копию; сохранённый массив
остаётся доступен после обновления, `dispose` и освобождения native-объектов.
Если Rust не может выделить таблицу, метод бросает `LabColorsError.Refused`
с `code: "program_resource_exhausted"` и `operation: "copyOutputTable"`.
Отказ не меняет снимок.

## Связь с отображением

Для отдельно показанной плашки вызовите
`try program.preferCleaner(current: context, presentation: .isolatedSwatch) { input in … }`.
Замыкание рисует всё поле по краскам и подложке из `ColorMaterialRenderInput`
и возвращает `MaterialRasterImage` в sRGB8 RGBA. В `ColorCleanlinessChoice`
входят решение, имя применённой модели, распознанные номиналы, выбранный кадр
и его фактический растр. При неготовом кадре `image` равен `nil`, диагностика
доступна в `frame`. Значение `presentation` по умолчанию — `.scene`; при нём
`model` равен `nil` даже у однотонного поля.
[Область модели для плашки](../explanation/cleanliness-ordinal-swatches.md)

Для согласованной установки поверхности и связанных выходов V3 используйте
`runtime.updateObservedWith`. Метод готовит независимый снимок, передаёт его
в `ProgramUpdateHost.accept` и возвращает `Bool`: `true` принимает новую
ревизию, `false` сохраняет предыдущую. Исключение до внешней установки также
сохраняет ревизию. Обработчик сначала проверяет `state() == "ready"` и готовит
весь кадр; подтверждение допустимо после его атомарной установки. Нужный снимок
обработчик сохраняет сам. Callback синхронный; повторный вход в тот же runtime
возвращает `program_busy`. Обычный `updateObserved` принимает уже наблюдённые
внешние факты.

`attachProgramWire` связывает программу V1/V2 с `ProgramPointSinkHost`.
`tryInstall` получает типизированный `ProgramPointSinkIntent` с операцией,
ревизией, старой и новой последовательностью, binding epoch и целевым выходом.
Host подтверждает всю команду или сохраняет прежнее внешнее состояние.
Callback исполняется синхронно на вызывающем потоке; поток UI выбирает приложение.

Attachment предоставляет обновления, `ProgramAttachedSnapshot`, render и
`materializationAuthority`. `materializationAuthorityFor` проверяет ожидаемые
revision, content identity и binding epoch; старое свидетельство не становится
текущим. Render и authority раскрывают контекст, терминальный композит и
`rendererProvenance`. Значение `unverified` не удостоверяет физический экран.

Приложение сначала отзывает весь внешний scope, затем вызывает
`dispose(confirmed: true)`. Неподтверждённый отзыв отклоняется. После завершения
обновления запрещены. ARC освобождает память, но не отзывает чужой UI;
обратную ссылку host на attachment храните слабо.

Изменяемая сессия имеет одного исполнителя. Её можно передать другому потоку;
пересекающиеся вызовы и повторный вход не ждут замок, а получают отказ.
Независимые сессии не используют общую блокировку.

## Метаданные и численные операции

`numericalCapabilityManifest` возвращает полный реестр численных возможностей.
`issueSourceCertificateEnvelope` выдаёт envelope источника Core, а
`decodeCertificateEnvelope` возвращает только недоверенные метаданные,
не payload или producer capability. Source certificate относится к исходному
Git-дереву, не к hash исполняемого файла и не к человеческому восприятию.

Скалярные `contrast`, `recheck`, `evaluateWcag22`, `solveContrast`, `composite`
и `minAlpha` сохранены. `solveContrast` подбирает нейтральный цвет; для произвольных
разрешённых пар цвета и прозрачности используйте конечные цели Program.

## Отказы

Program и envelope возвращают `LabColorsError.Refused` с машинными `code` и
`operation`. Ошибки wire, графа, обновления, ресурсов, host и устаревшего
свидетельства остаются различимыми. Отказ host не стирает предыдущий head.

У скалярных операций сохранён `ColorError`: `InvalidColor`, `InvalidAlpha`,
`Failure`, `IncompatibleCoreContract`. `FailureCategory` различает отсутствие
решения, незавершённый поиск и недопустимый запрос. Неизвестный вариант Core
не преобразуется в ложный успешный результат.
