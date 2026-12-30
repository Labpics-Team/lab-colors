# Связать Radix Themes с Lab Colors

У `Button variant="solid"` разные заливки в покое и при наведении, но один цвет текста. Опишите эти два фона в `on` одной надписи. Тогда при смене бренда не придётся искать краску, которая годится для обеих заливок.

```js
import { createColors } from "@labpics/colors";

const ui = await createColors({
  surfaces: { page: "#f5f4f0" },
  palette: { accent: { color: "#3a5bc7", input: true }, ink: "#ffffff" },
  tokens: {
    solid: { color: "accent", on: "page", as: "ui" },
    hover: { color: "accent", on: "page", as: "ui", character: { sample: "#2b48b3" } },
    caption: { color: "ink", on: ["solid", "hover"], as: "text" },
  },
  distinct: [["solid", "hover"]],
});
const view = await ui.attach(document.querySelector(".radix-themes.product"));
```

На `<Theme accentColor="indigo" className="product">` свяжите [переменные Radix](https://www.radix-ui.com/themes/docs/theme/color#customization) после импорта стилей библиотеки:

```css
.radix-themes.product {
  --color-background: var(--page);
  --indigo-9: var(--solid);
  --indigo-10: var(--hover);
  --indigo-contrast: var(--caption);
}
```

Передайте новый фон в `await view.update({ surfaces: { page: "#171924" } })`. Для нового бренда измените `palette.accent`. При удалении области вызовите `view.dispose()`.

Проверьте кнопку и при нажатии. В Radix Themes 3.3.0 `filter` меняет вид текста и заливки одновременно. Если активная кнопка должна показывать именно `--indigo-10`, снимайте фильтр только с этой кнопки. Проверьте пиксели: `getComputedStyle` до применения фильтра показывает прежние цвета.

У `Popover` укажите `container` внутри этой области. Портал под `body` не наследует переменные через React context. Если он намеренно находится снаружи, подключите там свою область с фактической подложкой.
