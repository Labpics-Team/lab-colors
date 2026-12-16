# Lab Colors

Библиотека адаптивных цветов для интерфейсов и дизайн-систем.

Задайте исходные цвета, поверхности и связи между ними. При изменении
окружения Lab Colors пересчитывает цвета с учётом характера исходной
композиции и заданных ограничений. Не нужно составлять отдельную палитру
для каждой темы.

[Открыть живой пример](https://raw.githack.com/Labpics-Team/lab-colors/radix-demo/index.html) и выбрать свой фирменный цвет, фон карточки и прозрачность статусов.

<a href="docs/media/theme.mp4">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/media/theme-still.webp">
    <img src="docs/media/theme.webp" alt="Одна композиция в светлой, тёмной и графитовой темах. Основной текст сохраняет акцент.">
  </picture>
</a>

## Как это работает

Кнопка и ссылка могут использовать один фирменный синий, но получать
разные оттенки. Ссылка должна читаться на странице, а надпись на кнопке — на её
заливке. Lab Colors учитывает эти связи при подборе цветов.

![Кнопка «Опубликовать» и ссылка «Предпросмотр» на кремовом и грифельном фонах.](docs/media/accent-contexts.png)

Между этими снимками изменился только входной цвет фона. На грифельном
фоне кнопка и ссылка стали светлее, а надпись на кнопке — тёмной.
Исходные цвета остались прежними.

### Связи в дизайн-системе

Исходный цвет задаёт характер роли. Каждое её применение связано с
конкретной поверхностью, а вычисленная заливка сама может стать фоном для
другого цвета. Один и тот же принцип работает для вложенных поверхностей
и полупрозрачных материалов.

Дизайн-система определяет, какие свойства нужно сохранить: контраст текста,
тональные отношения, различимость акцентов и характер материалов. Связанные
цвета рассчитываются вместе, а обязательные условия проверяются для всего
результата. Имена ролей и структуру поверхностей задаёт приложение.

<a href="docs/media/relationships.mp4">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/media/relationships-still.webp">
    <img src="docs/media/relationships.webp" alt="Примеры связей через Core. Контраст влияет на текст, материал — на поверхности, различимость — на акценты и графику.">
  </picture>
</a>

## Попробовать в браузере

```sh
npm install @labpics/colors
```

[Попробуйте переключить фон в примере с HTML и CSS](packages/colors/README.md#первый-запуск-в-браузере).
В приложении со сборщиком подключите тему к своему элементу `.app`:

```js
import { createColors } from "@labpics/colors";

const ui = await createColors({
  surfaces: ["canvas"],
  palette: { accent: { color: "#0067f4", input: true }, ink: "#ffffff" },
  tokens: {
    action: { color: "accent", on: "canvas", as: "ui" },
    actionLabel: { color: "ink", on: "action", as: "text" },
    link: { color: "accent", on: "canvas", as: "text" },
  },
});

const view = await ui.attach(document.querySelector(".app"), { surfaces: { canvas: "#f5f3ed" } });
await view.update({ surfaces: { canvas: "#44515f" } });
```

Задайте `.app` фон `var(--canvas)`, кнопке — фон `var(--action)` и цвет
надписи `var(--actionLabel)`, ссылке — цвет `var(--link)`.
Ядро на Rust поставляется в пакете как WASM.
При обновлении через `view.update` фон и связанные цвета применяются вместе.
Пока браузер ждёт пригодный кадр, интерфейс показывает предыдущий.

## Качество цвета

Когда дизайн-система задаёт несколько допустимых красок, выбор может учитывать
то, что увидит человек. Для отдельно показанных плашек ядро умеет выбирать по
опубликованным оценкам чистоты. Для целой композиции можно передать пиксели
рендерера и подобрать материал, который восстановит утверждённый рисунок.
Полное совпадение при тех же условиях просмотра даёт `NotDirtier`. Для двух
разных новых интерфейсов общий порядок чистоты пока неизвестен.
[Что измерено и как применяется](docs/explanation/color-quality.md).

## Документация

- [JavaScript и WASM](packages/colors/README.md) · [Rust](crates/labcolors-core/README.md) · [Swift](bindings/swift/DISTRIBUTION.md) · [Android](bindings/kotlin/README.md) · [Первый экран на desktop JVM](bindings/kotlin/desktop/README.md#первый-экран) · [CLI](crates/labcolors-evaluate-cli/README.md)
- [Как задать характер, материал и иерархию](docs/explanation/color-system.md) · [Как переносится исходная композиция](docs/explanation/reference-appearance.md)
- [Архитектура](docs/whitepaper.md) · [Воспроизводимые замеры производительности](docs/how-to/benchmark-program.md)
- [Сборка и проверка библиотеки](docs/how-to/develop.md) · [Все руководства](docs/README.md)

## Лицензии

Код распространяется по [MIT](LICENSE). Для встроенных данных действуют
CC-BY-4.0 и CC-BY-SA-4.0. [Источники и условия использования](crates/labcolors-core/NOTICE.md).
