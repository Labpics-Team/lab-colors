# Lab Colors

Библиотека адаптивных цветов для интерфейсов и дизайн-систем.
Объявите исходные цвета, места применения и связи между ними. Одна акцентная
роль получает подходящий цвет на каждой поверхности; заливка и её текст
подбираются вместе. При смене контекста приложение передаёт новые входы,
а Lab Colors пересчитывает связанный граф.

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
    fill: { color: "accent", on: "canvas", as: "surface" },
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

- [Текст](https://www.w3.org/TR/WCAG22/#contrast-minimum): `as: "text"` — 4,5:1. Добавьте `large: true` для крупного текста (3:1) или `strict: true` для усиленного контраста (7:1, с `large: true` — 4,5:1).
- [Элементы управления и графика](https://www.w3.org/TR/WCAG22/#non-text-contrast): `ui` и `graphic` — 3:1.
- `surface` и `decorative` сами по себе не требуют контраста. Кнопку с читаемой надписью можно сделать `surface`: её границу задаёт не контраст заливки с фоном, а сама надпись.

Список `surfaces: ["canvas"]` задаёт вход. Передайте фактический фон при
`resolve` или первом `attach`. Если есть утверждённая исходная композиция,
передайте её в `createColors` как `surfaces: { canvas: "#e6ddd0" }`. Тогда цвета этого окружения
служат опорой при адаптации и начальным фоном по умолчанию. Такая композиция
нужна для `distinct` без заданного расстояния, `hierarchy`, `tone: "reference"` и `separation: { reference: … }`.
Порядок светлоты и контраста сравнивает применения в текущем окружении.

У полупрозрачной заливки можно указать, какой цвет требуется сохранить.
Например, `{ color: "accent", on: "canvas", as: "surface", opacity: 0.5, match: "visible" }`
подбирает краску так, чтобы после наложения получился цвет `accent`.
Если задана утверждённая исходная сцена, образцом становится вид этой заливки
в ней. При `match: "pigment"` опора задаёт цвет самой краски.
Надпись с `on`, указывающим на заливку, учитывает её видимый фон в обоих случаях.

`await ui.attach(element, changes)` возвращает область с первым пригодным кадром в
`view.current`. Если ядру не удалось подобрать такой кадр, вызов завершается
ошибкой `color_unavailable` с диагностикой в `error.cause`.
`await view.update(changes)` применяет изменения к последним принятым опорам
и окружению. Область применяет фон и зависимые краски атомарно. При `ok: false`
область сохраняет прежний кадр и опоры.

Если меняются изображение или градиент, передайте их как поверхность. Для надписи на фотографии можно указать маску глифов, чтобы ядро учитывало фон под буквами. [Пиксели и размещение](https://github.com/Labpics-Team/lab-colors/blob/main/docs/reference/javascript-program.md#совместные-пиксели-нескольких-подложек) · [Материал над фотографией](https://github.com/Labpics-Team/lab-colors/blob/main/docs/reference/javascript-program.md#физическая-координата-двух-материалов).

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

Здесь три статуса получают по одному правилу для заливки, текста, иконки, подложки и ссылки. `strength` задаёт долю цветности исходной опоры в LCS, `at` задаёт исходную светлоту. Надпись остаётся читаемой на собственной заливке. Для прохладного или тёплого текста можно задать отдельную опору. [Характер и оттенок нейтралей](https://github.com/Labpics-Team/lab-colors/blob/main/docs/explanation/color-system.md#холодные-и-тёплые-нейтрали).

`color` подбирает краску для этого места. `paint` берёт уже выбранную краску для повторного нанесения. В примере `tint-*` наносит ту же заливку с прозрачностью 0,12. Если прозрачностью управляет пользователь, объявите её один раз в `materials` и передайте новое значение через `view.update({ materials })`.

У заголовка и подписи может быть **одна опора**. Порядок контраста задаёт, кто сильнее, но допускает разницу в один шаг RGB. Чтобы цвета заметно отличались, задайте ещё и расстояние:

```js
const text = { color: "ink", on: ["page", "card"], as: "text" };
const copy = await createColors({
  surfaces: ["page", "card"], palette: { ink: "#111111" },
  tokens: { title: text, hint: text },
  contrastOrder: [["title", "hint"]],
  distinct: [{ members: ["title", "hint"], jnd: [4, 30] }],
});
```

Обе связи проверяются на каждой подложке после наложения. Порядок имён в `on` не меняет пары. Если уже есть утверждённая сцена, короткая запись `distinct: [["error", "warning"]]` сохраняет исходное расстояние как минимум. [Пример на компонентах Radix](https://github.com/Labpics-Team/lab-colors/blob/main/docs/how-to/radix-themes.md).

### Свойства вместо готовых цветов

Каждое свойство задают там, где цвет применяют.

| Что нужно | Как объявить |
| --- | --- |
| Сохранить фирменный цвет заливки | `shift: 0` у заливки |
| Предпочесть белую надпись, если она читается | `color: "ink", prefer: "white"` у надписи; оба имени из палитры |
| Попасть в заданный цвет после наложения | `match: "visible"` у полупрозрачного слоя |
| Чередовать светлые слои и осветлять тёмные | `tone: { layers: [["#ffffff", "#f7f8fa", "#ffffff"], ["#101012", "#1c1c1e", "#242426"]] }` |
| Задать подписи и нижнюю, и верхнюю границу контраста | `lpc: [60, 75]` |
| Едва отделить линию от фона | `separation: { jnd: [1, 3] }` |
| Одна надпись для покоя и нажатия | `on: ["fill", "pressed"]` |
| Предпочесть чистый цвет рядом с исходным | `clean: { within: 0.03 }` |
| Выбирать только из утверждённых образцов | `domain: { palette: ["#ffffff", "#101012"] }` у цвета палитры |

`shift` у заливки задаёт, насколько она может измениться ради надписи. Значение задаётся в видимых шагах: один шаг равен 0,02 Oklab. Например, `shift: 0` закрепляет цвет, `shift: 5` разрешает сдвиг до 0,1 в Oklab, а `shift: 100` открывает весь заданный путь. Если предел не задан, заливка может сдвинуться ради надписи не дальше, чем до серого той же светлоты. Если хотя бы одно состояние кнопки не подходит, для всех состояний подбирается одна читаемая надпись из обычной краски.

`layers` переносит **светлоту**, сохраняя характер краски. Каждый образец служит подложкой следующему. После последнего уровня его шаг повторяется. Для точных цветов ограничьте `domain.palette` утверждёнными образцами.

`lpc` измеряет силу контраста от 0 до 108 по кривой SAPC и дополняет требование WCAG из `as`. Один шаг `jnd` равен 0,02 ΔE OK, как в [CSS Color 4](https://www.w3.org/TR/css-color-4/#GMA-Binary-local-MINDE).

Цвет палитры можно задать и точкой LCS: `lcsFromSrgb` переводит в неё sRGB, а изменённые `jp`, `u`, `v` принимаются и в объявлении, и в `update`.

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

Для другого бренда передайте `palette: { accent: "#8055cc" }` вместе с фактическим фоном. Если `result.ok` ложно, начните с `result.frame.state`: `unknown` — не хватает входа, `conflict` — условия несовместимы, `unresolved` с `reason: "search-limit"` — ядро не успело найти решение. В `frame.diagnostics` записи `candidate-witness` относятся к одному пробному варианту: не меняйте все перечисленные роли сразу. [Состояния расчёта](https://github.com/Labpics-Team/lab-colors/blob/main/docs/reference/javascript-program.md#результат-и-диагностика).

## Cleanliness

Для отдельно показанной плашки ядро может выбрать материал по опубликованным оценкам участников. Если нужно сохранить утверждённый рисунок, передайте его через рендерер в `cleaner`. При полном совпадении пикселей и подтверждённых одинаковых условиях просмотра (`sameViewingContext: true`) сравнение даёт `not-dirtier`. Для новых разных многоцветных полей порядок может остаться неизвестным. [Как передать рисунок и получить выбор](https://github.com/Labpics-Team/lab-colors/blob/main/docs/reference/javascript-program.md#выбор-краски-и-материала-по-оценкам-чистоты).

## Свой рендерер и native

`ui.encode()` возвращает переносимую программу с именами входов, опор и выходов. Swift и Kotlin загружают её через `compileColorSystem(bytes, streamId, anchors)`. В JavaScript `colors()` даёт прямой доступ к графу того же ядра. [Передача темы между платформами](https://github.com/Labpics-Team/lab-colors/blob/main/conformance/portable-material-scene/README.md) · [Справка JavaScript](https://github.com/Labpics-Team/lab-colors/blob/main/docs/reference/javascript-program.md).
