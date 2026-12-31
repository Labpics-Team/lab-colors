# Lab Colors

Опишите, какими должны быть цвета интерфейса и как они связаны. Lab Colors подберёт сами цвета для любого фона, темы и бренда.

<a href="docs/media/theme.mp4">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/media/theme-still.webp">
    <img src="docs/media/theme.webp" alt="Одна композиция в светлой, тёмной и графитовой темах.">
  </picture>
</a>

```js
import { createColors } from "@labpics/colors";

const ui = await createColors({
  surfaces: { page: "#ffffff" },
  palette: {
    paper: "#ffffff",
    ink: "#101012",
    brand: { color: "#007aff", input: true },
    white: "#ffffff",
  },
  tokens: {
    card: { color: "paper", on: "page", as: "surface", opacity: 0.6, tone: { layers: [
      ["#ffffff", "#f7f8fa", "#ffffff"],
      ["#101012", "#1c1c1e", "#242426"],
    ] } },
    title: { color: "ink", on: "card", as: "text" },
    hint: { color: "ink", on: "card", as: "text", lpc: [60, 75] },
    line: { color: "ink", on: "card", as: "decorative", separation: { jnd: [3, 6] } },
    button: { color: "brand", on: "card", as: "surface" },
    label: { color: "ink", prefer: "white", on: "button", as: "text" },
    link: { color: "brand", on: "card", as: "text" },
  },
  contrastOrder: [["title", "hint"]],
  distinct: [{ members: ["title", "hint"], jnd: [4, 30] }],
});

const view = await ui.attach(document.querySelector(".app"));
const next = await view.update({ surfaces: { page: "#101012" }, palette: { brand: "#ffd000" } });
if (!next.ok) console.warn(next.frame.state, next.frame.diagnostics);
```

В CSS остаются обычные переменные: `var(--card)`, `var(--title)`, `var(--button)`.

## Что здесь объявлено

<a href="docs/media/relationships.mp4">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/media/relationships-still.webp">
    <img src="docs/media/relationships.webp" alt="Идентичность, контраст, чистота, связи, различимость, материал и акцент сходятся в ядре. Из него выходят цвета текста, поверхностей, акцентов и графики.">
  </picture>
</a>

- **Кнопка сохраняет фирменный цвет, а надпись на ней белая, пока это возможно.** `prefer: "white"` просит белую надпись. Ради неё заливка может стать темнее, но остаётся узнаваемой: зелёная останется зелёной. Жёлтый и оранжевый при затемнении стали бы коричневыми, поэтому на них надпись тёмная. Если заливку нельзя менять совсем, задайте `maxChange: 0`.
- **Ссылка того же оттенка, но читается.** Она берёт тот же `brand`, а `as: "text"` требует контраста с карточкой.
- **Слои ведут себя по-разному в светлой и тёмной теме.** В `layers` перечислены образцы снизу вверх. На светлом они чередуются, на тёмном становятся светлее. Для фона, которого нет в списке, шаг берётся между соседними образцами.
- **Подпись тише заголовка.** `contrastOrder` задаёт порядок, `distinct` — насколько должны отличаться два цвета с одной опорой. `lpc` ограничивает силу контраста подписи.
- **Линия едва отделена от карточки.** `separation` задаёт расстояние в шагах CSS Color 4.

Одно правило можно применить ко всем статусам или категориям через `colorFamily`. Различие между ними сохраняет `distinct`, порядок — `hierarchy` и `lightness`.

## Начать

```sh
npm install @labpics/colors
```

[Первая тема в браузере](packages/colors/README.md#первый-запуск-в-браузере) займёт два файла. Для [Swift](bindings/swift/DISTRIBUTION.md), [Android](bindings/kotlin/README.md), [Desktop JVM](bindings/kotlin/desktop/README.md#первый-экран) и [Rust](crates/labcolors-core/README.md) работает то же ядро.

- [Как задать характер, материал и иерархию](docs/explanation/color-system.md)
- [Как сделать цвет чище](docs/explanation/color-quality.md)
- [Перенести тему Radix](docs/how-to/radix-themes.md)
- [Все руководства](docs/README.md)

Агенту, который собирает дизайн-систему, пригодятся [навыки проекта](.agents/skills/design-system/SKILL.md). Чтобы изменить саму библиотеку, начните со [сборки и проверки](docs/how-to/develop.md).

## Лицензии

Код распространяется по [MIT](LICENSE). Для встроенных данных действуют CC-BY-4.0 и CC-BY-SA-4.0. [Источники и условия использования](crates/labcolors-core/NOTICE.md).
