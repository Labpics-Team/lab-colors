# Lab Colors

Библиотека адаптивных цветов для интерфейсов и дизайн-систем.
Объявите исходные цвета, места применения и связи между ними. Одна акцентная
роль получает подходящий цвет на каждой поверхности; заливка и её текст
подбираются вместе. При смене контекста приложение передаёт новые входы,
а Lab Colors пересчитывает связанный граф.

[Открыть живой пример](https://raw.githack.com/Labpics-Team/lab-colors/radix-demo/index.html) и выбрать свой фирменный цвет, фон карточки и прозрачность статусов.

Cleanliness входит в замысел системы как самостоятельное качество конечной
композиции. [Контракт качества и карта исследований](https://github.com/Labpics-Team/lab-colors/blob/main/docs/explanation/color-quality.md)
разделяют реализованные возможности, ограниченные модели и обязательное
направление развития.

[![npm](https://img.shields.io/npm/v/%40labpics%2Fcolors)](https://www.npmjs.com/package/@labpics/colors)
[![CI](https://github.com/Labpics-Team/lab-colors/actions/workflows/ci.yml/badge.svg)](https://github.com/Labpics-Team/lab-colors/actions/workflows/ci.yml)
[![Код: MIT](https://img.shields.io/badge/code-MIT-blue)](https://github.com/Labpics-Team/lab-colors/blob/main/LICENSE)

## Установка

```sh
npm install @labpics/colors
```

JavaScript и TypeScript, ESM. Ядро на Rust/WASM включено в пакет.
Сохраните lockfile, чтобы закрепить версию.

<a id="первый-маршрут"></a>

## Первый запуск в браузере

Создайте два файла в одной папке. Кнопка переключит фон карточки между
светлым и тёмным, а Lab Colors подберёт цвета кнопки, надписи и ссылки.

### Объявление ролей

В `theme.js` задайте один синий. Он станет заливкой кнопки и цветом ссылки.

```js
import { createColors } from "@labpics/colors";

export const light = "#e6ddd0";
export const dark = "#283548";
export const ui = await createColors({
  surfaces: ["canvas"],
  palette: { accent: { color: "#0067f4", input: true }, ink: "#242424" },
  tokens: {
    fill: { color: "accent", on: "canvas", as: "ui" },
    label: { color: "ink", on: "fill", as: "text" },
    link: { color: "accent", on: "canvas", as: "text" },
    text: { color: "ink", on: "canvas", as: "text" },
  },
});
```

### Подключение к интерфейсу

В `index.html` подключите тему к карточке:

```html
<!doctype html>
<html lang="ru">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Смена фона</title>
<style>
  #project { background: var(--canvas); color: var(--text); padding: 24px; }
  #project button { background: var(--fill); color: var(--label); border: 0; padding: 8px 12px; }
  #project a { color: var(--link); }
</style>
<section id="project">
  <button type="button" aria-pressed="false" disabled>Тёмный фон</button>
  <a href="#project-details">Все материалы</a>
  <p id="project-details">Документы и решения команды.</p>
</section>
<script type="module">
  import { ui, light, dark } from "./theme.js";

  const project = document.querySelector("#project");
  const view = await ui.attach(project, { surfaces: { canvas: light } });
  const button = project.querySelector("button");
  let wantDark = false;

  button.disabled = false;
  button.onclick = async () => {
    wantDark = !wantDark;
    const canvas = wantDark ? dark : light;
    try {
      const result = await view.update({ surfaces: { canvas } });
      if (result.ok) {
        button.ariaPressed = String(canvas === dark);
        return;
      }
      console.warn(result.frame.diagnostics);
    } catch (error) {
      if (error.name === "AbortError") return;
      console.error(error);
    }
    wantDark = button.ariaPressed === "true";
  };
</script>
</html>
```

Запустите сервер разработки проекта. Если начали с пустой папки, используйте
[`npx vite`](https://vite.dev/guide/) с Node.js 22.12+. Откройте адрес
из терминала и нажмите «Тёмный фон». При быстрых нажатиях `update` отменяет
предыдущий расчёт с `AbortError`. Кнопка показывает уже применённую тему.

Вызывайте `view.dispose()` при удалении карточки. Когда тема больше не
нужна, `ui.dispose()` снимает стили со всех её элементов.

В браузере без сборщика разрешите `@labpics/colors` через import map в
установленный ESM-пакет; публикуйте `pkg/labcolors_bg.wasm` рядом с
`pkg/labcolors.js`. Если WASM расположен отдельно, можно заранее вызвать
`init({ module_or_path: wasmUrl })`.

### Как меняются цвета

В `surfaces` задают фон, в `palette` — исходные цвета, в `tokens` — их применение.
Здесь кнопка (`fill`) должна выделяться на фоне карточки (`canvas`), а надпись
(`label`) — читаться на самой кнопке. Ссылка использует тот же исходный синий,
но её контраст проверяется относительно карточки.

Назначение `as` задаёт минимальный контраст видимых цветов после наложения:

- [Текст](https://www.w3.org/TR/WCAG22/#contrast-minimum): `text` — 4,5:1, `large-text` — 3:1.
- [Усиленный контраст](https://www.w3.org/TR/WCAG22/#contrast-enhanced): `enhanced-text` — 7:1, `enhanced-large-text` — 4,5:1.
- [Элементы управления и графика](https://www.w3.org/TR/WCAG22/#non-text-contrast): `ui` и `graphic` — 3:1.
- `surface` и `decorative` сами по себе не требуют контраста.

Список `surfaces: ["canvas"]` задаёт вход. Передайте фактический фон при
`resolve` или первом `attach`. Если есть утверждённая исходная композиция,
передайте её в `createColors` как `surfaces: { canvas: "#e6ddd0" }`. Тогда цвета этого окружения
служат опорой при адаптации и начальным фоном по умолчанию. Такая композиция
нужна для `distinct`, `hierarchy`, `tone: "reference"` и `separation: { reference: … }`.
Порядок светлоты и контраста сравнивает применения в текущем окружении.

`await ui.attach(element, changes)` возвращает область с первым пригодным кадром в
`view.current`. Если ядру не удалось подобрать такой кадр, вызов завершается
ошибкой `color_unavailable` с диагностикой в `error.cause`.
`await view.update(changes)` применяет изменения к последним принятым опорам
и окружению. Область применяет фон и зависимые краски атомарно. При `ok: false`
область сохраняет прежний кадр и опоры.

Для градиента передайте в `surfaces` его остановки. `ui.resolve` возвращает
модельный кадр с `frame.state === "modeled"`, если одна композиция подходит
по всей длине градиента. Для показа используйте тот же интерфейс в режиме
предпросмотра. Элемент читает `background: var(--canvas)`.

```js
const view = await ui.preview(element, {surfaces: {
  canvas: {kind: "affine-srgb8", from: "#f4eadb", to: "#d7c5a8"},
}});
```

`view.current.frame.coverage.rendering` у модельного кадра равно `"unknown"`.
Если приложение уже рисует фон, передайте его снимок и маску надписи в общей
сетке физических пикселей. Область устанавливает только рассчитанные краски.

```js
import { pixelGrid } from "@labpics/colors";

const grid = pixelGrid({width: image.width, height: image.height});
const canvas = grid.surface(image);
const view = await ui.attach(element, {
  surfaces: {canvas}, placements: {label: grid.mask(glyphAlpha)},
});
await view.update({surfaces: {canvas: canvas.patch(changedRect, changedPixels)}});
```

Core проверяет цвет надписи на подложках под всеми ненулевыми пикселями маски.
При обновлении снимка прежнее размещение сохраняется. Передайте новый набор
`placements` при перемещении надписи или `placements: {}` для всей поверхности.
Те же входы в `ui.resolve` дают синхронный расчёт без подключения к DOM.

В примере над фотографией лежит чёрный слой `#000000`. Передайте исходное фото,
непрозрачность слоя и маску букв в одной сетке. Если слой другого цвета,
задайте в палитре его фактический RGB. Core подбирает цвет букв и силу
повторного нанесения этого слоя под заголовком.

```js
const caption = await createColors({
  surfaces: {photo: "#ffffff"},
  materials: {scrim: 0.7, strength: {preferred: 0, alternatives: [0.25, 0.5, 0.75, 1]}},
  palette: {black: {color: "#000000", fixed: true}, ink: "#ffffff"},
  tokens: {
    shade: {color: "black", on: "photo", as: "surface", opacity: "scrim"},
    repeat: {paint: "shade", on: "shade", as: "surface", opacity: ["scrim", "strength"]},
    title: {color: "ink", on: "repeat", as: "text"},
  },
  outputs: ["title", "strength"],
});
const pixels = pixelGrid({width: photo.width, height: photo.height});
const title = await caption.attach(element, {
  surfaces: {photo: pixels.surface(photo)},
  materials: {scrim: pixels.coverage(scrimAlpha)},
  placements: {title: pixels.mask(glyphAlpha)},
});
```

Каждый байт `scrimAlpha` задаёт непрозрачность исходного слоя в пикселе.
Поместите между этим слоем и текстом его отдельную копию с той же геометрией.
Задайте копии `opacity: var(--strength)`, а буквам — `color: var(--title)`.
При нулевой силе виден только исходный слой. Область устанавливает оба
значения вместе. При изменении рисунка передайте его новую прозрачность
через `await title.update({materials: {scrim: pixels.coverage(nextAlpha)}})`.

Если компонент добавляет CSS-переход к `color` или `background-color`, браузер
сам смешивает краски между кадрами. При смене темы отключите такие переходы
на связанных красках либо передавайте фазы анимации в общий граф и применяйте
их готовыми кадрами. Два читаемых конца перехода могут дать нечитаемую середину.

Браузер выполняет полный поиск в Web Worker. Когда готов ранний кадр,
его уже можно показать. Для снимка после автоматического уточнения
дождитесь `view.settled`. Если поступит новый ввод, незавершённый
`update` завершится ошибкой `AbortError`. Отменённое уточнение возвращает
последний принятый кадр.

При размонтировании компонента до готовности первой темы передайте
`{ signal: controller.signal }` третьим аргументом `attach`. Вызов
`controller.abort()` сразу освобождает узел для нового подключения.

Для CSP передайте nonce стиля в `await ui.attach(element, changes, { nonce })`
и разрешите загрузку модуля Worker политикой `worker-src`. В среде без
Web Worker используйте `ui.resolve(changes)` для синхронного расчёта.

### Отношения и материалы

```js
import { createColors, colorFamily } from "@labpics/colors";

const statuses = await createColors({
  surfaces: { canvas: "#ffffff" },
  tokens: { pending: "fill-warning" },
  families: [
    colorFamily({
      error: "#ff3b30",
      warning: "#ffa100",
      success: "#34c759",
    }, {
      "fill-*": { on: "canvas", as: "surface" },
      "label-*": {
        on: "fill-*", as: "text",
        character: { strength: 0.12, at: "#101012" },
      },
      "icon-*": {
        on: "fill-*", as: "graphic",
        character: { strength: 0.32, at: "#303030" },
      },
      "tint-*": {
        paint: "fill-*", on: "canvas", as: "surface", opacity: 0.12,
      },
      "link-*": {
        on: "tint-*", as: "text", character: { strength: 0.7 },
      },
    }, {
      distinct: ["fill-*"],
      hierarchy: [["label-*", "icon-*"]],
    }),
  ],
});
```

`character: {sample: "#113264"}` позволяет взять цвет из уже принятой темы.
При смене опоры Core переносит положение образца по светлоте, поворот оттенка
и долю цветности в LCS. Если вся палитра наследует одну принятую пару, укажите
её один раз в шаблоне семейства, например `character: {from: "#0090ff", sample: "#113264"}`.
Текст на каждой подложке по-прежнему должен удовлетворять своему назначению.

Для явного управления характером доступны два параметра.
`strength` — доля его хроматического вектора [LCS](https://github.com/Labpics-Team/lab-colors/blob/main/docs/reference/lcs.md)
(0 — нейтральная ось, 1 — исходный характер), `at` — независимый образец
светлоты `J′`. Без `at` сохраняется светлота пигмента. Это не opacity, не
абсолютная граница воспринимаемой насыщенности и не формула CSS.
Core формирует физическую reference-краску с gamut compression и
квантованием, но сохраняет хроматическую опору независимо от `at`.
При адаптации допустима потеря части chroma для выполнения обязательных
условий; равенство исходной доле и ненулевой оттенок не гарантированы.
Явные identity-ограничения остаются обязательными для производной краски.
Числа примера — авторский выбор, а не значения по умолчанию для компонентов.
Если адаптация изменила смысл оттенка, см.
[как защитить цвет статуса, не ослабляя контраст](https://github.com/Labpics-Team/lab-colors/blob/main/docs/how-to/test-adaptive-contract.md#если-оранжевый-статус-стал-коричневым).

`colorFamily` разворачивает шаблоны для каждого члена палитры.
Если все краски и применения заданы в `families`, отдельные `palette` и `tokens` не нужны.
`*` подставляет имя члена; без `color` используется его пигмент.
`distinct` связывает одноимённые применения разных членов, а
`hierarchy` и `lightness` внутри семейства — разные применения одного члена.
Когда заголовок должен оставаться контрастнее описания, достаточно
`contrastOrder: [["title", "description"]]`. Core сравнивает каждую надпись
с её собственной видимой подложкой. Чтобы разрешить равенство, укажите
`contrastOrder: [{members: ["title", "description"], ties: "allow"}]`.

Иерархия `hierarchy` сохраняет исходные отношения контраста сильнее → слабее на общей
подложке и общую полярность; lightness задаёт порядок видимой светлоты.
Различимость сохраняет исходное геометрическое расстояние видимых цветов,
а не утверждает равный воспринимаемый вес или категориальную гарантию.

В createColors исходная композиция отношений остаётся неизменной при смене
опор. Редактируемые опоры объявляются явно:
`{ color: "#0067f4", input: true }`. При `update.palette` исходный
пигмент и все его производные получают новую опору вместе. Изменение
замысла требует новой декларации.

Строка-токен — псевдоним того же применения.
`{ paint: "fill-warning", on: "other" }` повторно наносит ту же выбранную
RGB-краску. Назначение и opacity наследуются; локальные ограничения
отделения задаются для нового применения. Новый `color` создаёт
самостоятельный выбор, а `character` — производный цвет с отдельной
хроматической опорой. Даже от fixed-пигмента можно явно образовать
адаптивную производную краску; исходная fixed-заливка не меняется.

Для регулируемой opacity объявите `materials: { tint: 0.12 }` и укажите
`opacity: "tint"` в токенах. `await view.update({ materials: { tint: 0.2 } })`
меняет общий физический параметр. `{ preferred, alternatives }` или
`{ fromByte, throughByte }` вместо фиксированной доли разрешают Core
выбирать материал. Пигмент `{ color: "#ffffff", fixed: true }` не изменяется
решателем.

## Node.js

Для статической темы или SSR в Node.js 22.11+ скопируйте [объявление ролей](#объявление-ролей)
и код ниже в один файл `render.mjs`. `createColors` загрузит WASM из пакета.
Разметка и `attach` не нужны:

```js
for (const canvas of [light, dark]) {
  const result = ui.resolve({ surfaces: { canvas } });
  console.log(result); // при ok: css для stylesheet, values для renderer
}
ui.dispose();
```

Непереданные значения берутся из исходной декларации. Для независимого
бренда передайте `palette: { accent: "#8055cc" }`. Для native SDK сохраните
из `ui.encode()` байты программы, имена входов и выходов и карту `anchors`.
Kotlin и Swift загружают их через `compileColorSystem(bytes, streamId, anchors)`.
В декларации `colors()` вызов `system.encode(outputs, {anchors: {accent: "#8055cc"}})`
сохраняет замену в самих байтах. Минимальные различия и иерархия,
заданные по образцу, остаются привязаны к исходным краскам и после следующих
замен в установленной программе. Для исходного профиля с таким поведением
передайте `{anchors: {}}`.
У каждого имени выхода `slot` указывает цвет готового кадра, а `occurrence`
передаётся в `RegisteredPixelInputs.place` вместе с маской глифа или фигуры.
У полученной программы `withPalette` принимает пигменты по тем же именам
с `input: true`, включая все производные краски. [Пример передачи в Kotlin и Swift](../../conformance/portable-material-scene/README.md).
Обновления view
патчат последнюю принятую композицию. При отказе результат не содержит
готовых CSS-переменных.

## Расширенный граф

Точечная декларация `createColors` — обычный путь для дизайн-систем.
`colors()` остаётся API низшего уровня для зарегистрированных пикселей,
градиентов, точных координат материалов, исследовательских моделей и
существующих интеграций. Оба пути используют один граф и Core.
Следующие примеры показывают расширенный граф.

## Настройки

Обычная роль адаптируется по умолчанию. Core сохраняет её характер и пересекает
обязательные условия для конечной композиции. Параметры `identity`, `tone`,
`opacity`, `contrast`, `separation` и `fixed` описаны в
[справке авторского API](https://github.com/Labpics-Team/lab-colors/blob/main/docs/reference/javascript-program.md#настройки).

## Cleanliness в рабочем пути

Каждый готовый кадр содержит `frame.cleanliness`. Обычная декларация без
применимой модели возвращает `status: "not-assessed"`: успешный подбор по
идентичности и контрасту не выдаётся за оценку Cleanliness.

Чтобы тема выбирала краски по реальному изображению при каждом обновлении, подключите рендерер приложения вместе с темой.

```js
const scope = await ui.attach(panel, changes, {
  preferCleaner: {
    reference: "authored",
    draw: (input, signal) => renderer.readPixels(input, signal),
  },
});
await scope.update({ palette: { brand: "#d6409f" } });
const selected = await scope.settled;
```

Здесь `renderer.readPixels` — функция приложения. Она рисует каждую пробу
отдельно от видимого интерфейса и возвращает полный sRGB `ImageData`,
сразу или через `Promise`. Первый допустимый кадр появляется сразу.
После сравнения `scope.current` и CSS содержат выбранные краски,
а `selected.observation.decision` объясняет выбор. Для разового расчёта
с синхронным рендерером есть `ui.preferCleaner(changes, observation)`.

Повторная передача тех же входных цветов и областей сохраняет выбранную
краску. Если изменился сам рисунок, например загрузился шрифт, вызовите
`await scope.update()`. Область сохраняет принятую краску, пока рендерер
считывает новое изображение.

При `reference: "authored"` ядро
сравнит реальные пиксели с рисунком той же палитры в авторском окружении.
`toward-reference` предлагает допустимый материал без ухудшения совпадения
ни в одном канале ни одного пикселя. Отношение описывает верность авторскому образцу.
Ядро также может изменить несколько красок под общей плёнкой и вернуть `restored`,
если каждый пиксель вновь совпал с образцом. При одинаковых условиях просмотра
передайте `sameViewingContext: true` рядом с `reference: "authored"`.
Тогда `fieldRelation` равен `not-dirtier` для совпавших полей и `incomparable`
для различных. Без подтверждения условий он равен `unavailable`.
В `preview` этот выбор доступен и для градиента. Кадр сохраняет статус `modeled`,
а сравнение относится к двум переданным изображениям. Если авторский кадр получить
не удалось или его снимок содержит прозрачные пиксели, остаётся обычная краска с решением `reference-unavailable`.
[Когда это полезно и как работает NoMove](https://github.com/Labpics-Team/lab-colors/blob/main/docs/reference/javascript-program.md#приблизить-композицию-к-авторскому-образцу).

Для отдельно предъявленной однородной плашки `presentation: "isolated-swatch"`
сопоставляет полный растр с измеренными номиналами. При установленном
порядке `improved` возвращает готовый материал и изображение.
[Какие замены поддерживают оценки участников](https://github.com/Labpics-Team/lab-colors/blob/main/docs/explanation/cleanliness-ordinal-swatches.md).

### Номинальная конвенция sRGB8

Если дизайн-система выбирает опубликованную номинальную конвенцию sRGB8,
она подключается одной настройкой и участвует в обычном автоматическом поиске:

```js
import { colors } from "@labpics/colors";

const c = colors({ cleanliness: "nominal-srgb8-v2" });
const canvas = c.surface("canvas");
const material = c.role("material", "#00c740", { maxChange: 0.01 }).on(canvas);
const program = await c.compile({ material });
const frame = program.resolve({ canvas: "#ffffff" });
if (frame.state === "ready") {
  console.log(frame.values.material, frame.cleanliness);
}
program.dispose();
```

Профиль проверяет опорный конечный encoded-sRGB8 цвет после наложения, включая
участвующие промежуточные поверхности. Core пересекает его с `identity`, `maxChange`,
контрастом и другими обязательствами, затем перепроверяет результат. Исходные
опоры и `fixed` сохраняются. Противоречие даёт обычную диагностику
`requirement: "cleanliness"`; `attach` сохраняет прежнюю композицию при отказе.

Оценка содержит `profile`, `basis: "declared-convention"`,
`scope: "declared-final-points"` и числа принятых, отвергнутых и недоступных
клеток. Это объём покрытия, не балл качества. Профиль не является общим
человеческим отношением `Cleaner`/`NotDirtier`, не оценивает пространственное
поле целиком и не включается скрыто: его границы могут исключать нужные
тёмные и приглушённые оттенки. Общая контекстная Cleanliness остаётся
обязательной незавершённой способностью продукта.

## Одно правило для разных композиций

Клиент может переиспользовать один закон поверхностей, сохраняя произвольную
топологию интерфейса. Следующее объявление независимо от первого примера:

```js
import { colors } from "@labpics/colors";

const c = colors();
const canvas = c.surface("canvas");
const paper = c.role("paper", "#efe6d8");
const warm = c.role("warm", "#b85d35");
const ink = c.role("ink", "#242424");
const text = { contrast: "wcag22-text" };
const layer = {
  tone: { from: canvas, curve: [[0, "#1a1a1a"], [0.5, 0.58], [1, "#f5f5f5"]] },
  separation: [0.02, 0.35],
};

// Первая композиция: общая поверхность → панель → текст.
const panel = paper.on(canvas, layer);
const panelText = ink.on(panel, text);

// Другая композиция: общая поверхность → прозрачный материал → текст.
const notice = warm.on(canvas, { ...layer, opacity: 0.72 });
const noticeText = ink.on(notice, text);

// Локальная поверхность не меняется при смене внешнего контекста.
const island = c.fixed("note-paper", "#f4eadb").on(canvas);
const islandText = ink.on(island, text);

const program = await c.compile({ panel, panelText, notice, noticeText, island, islandText });
```

### Результат без DOM

У расширенного графа `program.resolve` принимает контекст напрямую:

```js
for (const canvas of ["#e6ddd0", "#283548"]) {
  console.log(program.resolve({ canvas }));
}
program.dispose();
```

Для динамического применения такого графа используйте `program.attach` и
передавайте полный новый контекст в `view.set`. В отличие от `ui.attach`,
подключения расширенного API освобождаются владельцем через `view.dispose()`.

Кривая `tone` связывает светлоту входа с предпочтительной светлотой роли.
Каждая координата принимает число Oklab L в `0..1` или цветовой образец в
формате `"#RRGGBB"` либо `[r, g, b]`. Ядро берёт светлоту образца и сохраняет
цветовой характер роли. Нужны хотя бы две точки с возрастающими абсциссами
от чёрного до белого. Между ними Core интерполирует линейно.
[Кривая для вложенных слоёв](https://github.com/Labpics-Team/lab-colors/blob/main/docs/reference/javascript-program.md#настройки)

`opacity` сериализуется в alpha цвета, например `rgb(… / 0.72)`, и считается
как source-over над объявленной подложкой. Не заменяйте его CSS `opacity` на
всей группе: это другая композиция. Характер и предпочтение относятся к
опорному encoded-sRGB8 цвету; обязательные contrast и separation также
учитывают [численную точность наложения](https://github.com/Labpics-Team/lab-colors/blob/main/docs/explanation/material-emission.md).
Конкретный browser paint остаётся ответственностью renderer.
Обычная адаптация с `opacity: 1` меняет непрозрачный RGB.

### Изменение исходного замысла

Чтобы поменять authored цвет, материал или связи, скомпилируйте новую
декларацию и замените весь кадр:

```js
const replacement = view.replace(nextProgram, { canvas: "#283548" });
if (replacement.state === "committed") {
  // Новый handle имеет типы outputs новой программы; прежний больше не активен.
  const nextView = replacement.view;
  // Сохраните nextView у владельца интерфейса.
}
```

Успешная замена удаляет старые owned CSS variables и устанавливает новые в
той же транзакции. При отказе прежний view продолжает работать. Программы
не владеют runtime уже созданных views; каждый такой view освобождается
своим `dispose()`.

## Результат и диагностика

`resolve` возвращает готовый кадр с `values` либо причину, по которой свежего
результата нет. Допустимость результата и завершённость поиска лучшего значения
различаются. [Справка состояний и диагностики](https://github.com/Labpics-Team/lab-colors/blob/main/docs/reference/javascript-program.md#результат-и-диагностика)
описывает `ready`, `conflict`, `unresolved`, `unknown`, `stale` и типизированные ошибки.

## Низкоуровневый Program API

`colors()` компилирует тот же Program, что и `compileProgramWire` →
`ProgramRuntime` → `ProgramSnapshot`. V1 с фиксированными значениями,
V2 с явными конечными вариантами и V3 с вычисляемыми целями остаются доступны.
Ни DOM, ни авторские имена ролей не входят в математическое ядро.

[Справка JavaScript Program](https://github.com/Labpics-Team/lab-colors/blob/main/docs/reference/javascript-program.md)
описывает wire builders, output table, оценки, типизированные отказы, прямую
транзакцию runtime, point attachments, certificate envelopes и WASM ownership.
Точные публичные типы включены в пакет.
