# Данные и атрибуция

Исходный код `labcolors-core` распространяется по MIT из файла `LICENSE`.
Встроенная таблица
`contracts/clean-set-srgb8-v2/point-clean-set-srgb8-column-rle-v1.bin`
— адаптированный набор данных по условиям CC-BY-4.0 и CC-BY-SA-4.0.
Полные тексты находятся в `LICENSES/CC-BY-4.0.txt` и
`LICENSES/CC-BY-SA-4.0.txt`.

## Sato и Inoue

Keiko Sato, Takaaki Inoue. *Perception of color emotions for single colors
in red-green defective observers*. PeerJ 4:e2751 (2016), DOI
`10.7717/peerj.2751`. Data S1, Table S1 и текст статьи: CC-BY-4.0.

Две сессии усреднены внутри участника; участники имеют равный вес в каждой
объявленной когорте. Граница выбрана постфактум по 48 средним оценкам `>= 5`
при принятом направлении 0 = clean, 10 = dirty. Это объявленная политика,
а не независимо проверенная человеческая конвенция.

Интерпретация столбцов и связь raw ID с xyY-строками условны: авторского
кодбука нет. Совместные ограничения всей опубликованной Table 3 несовместимы;
этот конфликт сохранён. Напечатанные xyY не имеют опубликованной границы
измерительной ошибки. Эти предпосылки не скрыты точностью вычисления.

## CIE 1931 2° и D65

International Commission on Illumination:

- *Colour-matching functions of CIE 1931 standard colorimetric observer*
  (2019), DOI `10.25039/CIE.DS.xvudnb9b`, CC-BY-SA-4.0.
- *CIE standard illuminant D65* (2019), DOI `10.25039/CIE.DS.hjfjmt59`,
  CC-BY-SA-4.0.

Дискретная модель использует 421 исходную десятичную строку 360..780 нм
с единичными относительными весами. Номинальный sRGB8-мост задаётся точными
dyadic значениями закреплённых binary64-литералов. Это не непрерывный спектр,
идеальная алгебраическая IEC transfer-функция или физическая модель дисплея.

## Точное происхождение и изменения

Labpics связал лицензированные источники с объявленной номинальной моделью,
проверил точные рациональные сертификаты и преобразовал конечную таблицу
в канонический column-RLE-кодек. Независимые проверки охватывают первичные
ответы, условную связь стимулов, цифровой мост, все 65 536 колонок и все
16 777 216 sRGB8-точек.

- Выпуск: `exact-nominal-srgb8-point-clean-set-v2`.
- Raw table SHA-256:
  `cf42419977850c435ede3e5be05a0a74b14ad98255418aac7d396f5bb501550e`.
- Runtime codec SHA-256:
  `ad4a72b6e3b18950f38544d19998052abf9ab6e12387613eed4ad0d83dfa4a8f`.

[Полные источники, спецификация и проверяющий код](https://github.com/Labpics-Team/lab-colors/tree/main/proof/clean-set-srgb8/v2)
поставляются с исходным кодом продукта. Полная проверка работает офлайн.
Выпуск v2 заменяет v1 с невосстановленным историческим выводом; это новый
набор с отдельной идентичностью. 109 262 точки переходят из Rejected в
Accepted; обратных переходов нет. У 7 483 302 по-прежнему отклонённых точек
меняются границы интервала в evidence. Старые идентичности не выбирают новый набор.

Использование источников не означает одобрения Labpics их авторами или
издателями. Дополнительные гарантии сверх соответствующих лицензий не
предоставляются.

## Оценки Clean–Dirty десяти цветов MS Paint 7

Jurģis Šķilters, Līga Zariņa, Artis Luguzis, Signe Bāliņa, Solvita Umbraško и
Linda Apse. *Color-Emotion Mappings and their Demographic Dependencies in Digital
Environment: Online Test Evidence Using MS Paint 7 Color Palette*. Baltic Journal
of Modern Computing, 11(3), 354–382 (2023). [Статья](https://doi.org/10.22364/bjmc.2023.11.3.01)
· [Лицензия журнала](https://www.bjmc.lu.lv/licence-information/)

Labpics преобразовал номиналы, сводные проценты и рисунки публикации в
рациональные границы частот для четырёх порогов пятиступенчатой шкалы.
Полученная таблица `src/cleanliness/ordinal_swatch_data.rs` распространяется
по CC BY-SA 4.0. Условия приведены в `LICENSES/CC-BY-SA-4.0.txt`.
[Метод и воспроизведение](https://github.com/Labpics-Team/lab-colors/blob/main/docs/explanation/cleanliness-ordinal-swatches.md)
· [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/)
