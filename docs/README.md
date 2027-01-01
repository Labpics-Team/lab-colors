# Lab Colors

Поменяйте фон карточки и посмотрите, какие краски вместе с ним выберет ядро для кнопки, ссылки и текста. [Первая тема в браузере](../packages/colors/README.md#первый-запуск-в-браузере).

## Выполнить задачу

- [Описать свою дизайн-систему](../.agents/skills/design-system/SKILL.md)
- [Перенести тему Radix](how-to/radix-themes.md)
- [Связать MaterialTheme с Lab Colors](how-to/compose-material3.md)
- [Выбрать одну краску для нескольких фонов](reference/javascript-program.md#роли-и-локальные-применения)
- [Ограничить выбор заданными вариантами](how-to/adapt-contrast.md)
- [Оценить цвет через CLI](../crates/labcolors-evaluate-cli/README.md)

## Контракты

[Совместное обновление фона и цветов](contracts/program-transaction.md) · [Результаты CLI](contracts/evaluation-cli-v1.md) · [Ядро](../crates/labcolors-core/README.md) · [Транспорт](../crates/labcolors-transport-cli/README.md)

[JavaScript и WASM](../packages/colors/README.md) · [Swift](contracts/swift-binding.md) · [Android](../bindings/kotlin/README.md) · [Возможности адаптеров](contracts/native-adapters.md)

## Устройство и качество

- [Как роли зависят друг от друга](explanation/color-system.md)
- [Что влияет на чистоту цвета](explanation/color-quality.md) и [где применимы результаты исследований](explanation/color-quality.md#исследовательская-база)
- [Как разделены декларация, вычисление и отображение](whitepaper.md) · [Принятые решения](decisions/)

## Проверить реализацию и данные

- [Проверить математику ядра](how-to/formal-core.md) · [Происхождение констант](empirical-inventory.md)
- [Повторить расчёт clean-set](how-to/reproduce-nominal-clean-set.md) · [Оценки участников опытов Sato и Inoue](contracts/human-ratings.md)
- [Сверить сборку с исходниками](how-to/source-audit.md) · [Что проверяет CI](contracts/ci-evidence.md)
