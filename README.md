# Lab Colors

Опишите, какими должны быть цвета интерфейса и как они связаны. Lab Colors подберёт сами цвета для любого фона, темы и бренда.

![Одна карточка на белом, почти чёрном и грифельном фонах, с синим и жёлтым брендом. Кнопка сохраняет фирменный цвет, остальное подстраивается.](docs/media/themes.png)

Все шесть карточек получены из одного объявления. Между ними меняются только фон страницы и фирменный цвет.

```js
import { createColors } from "@labpics/colors";

const ui = await createColors({
  surfaces: { page: "#ffffff" },
  palette: {
    paper: "#ffffff",
    ink: "#101012",
    brand: { color: "#007aff", input: true },
    onBrand: { color: "#ffffff", domain: { palette: ["#ffffff", "#101012"] } },
  },
  tokens: {
    card: { color: "paper", on: "page", as: "surface", opacity: 0.6, tone: { layers: [
      ["#ffffff", "#f7f8fa", "#ffffff"],
      ["#101012", "#1c1c1e", "#242426"],
    ] } },
    title: { color: "ink", on: "card", as: "text" },
    hint: { color: "ink", on: "card", as: "text", lpc: [60, 75] },
    line: { color: "ink", on: "card", as: "decorative", separation: { jnd: [3, 6] } },
    button: { color: "brand", on: "card", as: "surface", maxChange: 0 },
    label: { color: "onBrand", on: "button", as: "large-text", lpc: [60, 108] },
    link: { color: "brand", on: "card", as: "text" },
  },
});

const view = await ui.attach(document.querySelector(".app"));
await view.update({ surfaces: { page: "#101012" } });
await view.update({ palette: { brand: "#ffd000" } });
```

В CSS остаются обычные переменные: `var(--card)`, `var(--title)`, `var(--button)`.

## Что здесь объявлено

- **Кнопка всегда фирменного цвета.** `maxChange: 0` запрещает его менять. Подстраивается надпись.
- **Ссылка того же оттенка, но читается.** Она берёт тот же `brand`, а `as: "text"` требует контраста с карточкой.
- **Слои ведут себя по-разному в светлой и тёмной теме.** В `layers` перечислены образцы снизу вверх. На светлом они чередуются, на тёмном становятся светлее. Для фона, которого нет в списке, шаг берётся между соседними образцами.
- **Подпись тише заголовка.** `lpc` задаёт силу контраста сверху и снизу, одинаково для тёмного на светлом и светлого на тёмном.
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
