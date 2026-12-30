# Empirical inventory — perceptual policy constants

SSOT for the R4 governance gate (`tests/empirical_inventory.rs`).
One row per POLICY const detected across the perceptual modules in `PERCEPTUAL_MODULES` (`tests/empirical_inventory.rs`).
Join-keyed on `(row#, name)`; `value` and `module` columns are load-bearing (GATE-2).

Standards and numerical identities (`HK_CHROMA_EXPONENT`, `LC_SCALE`, `DELTA_Y_MIN`, WCAG ratios, D65, L_A, Yb) are excluded by `NUMERIC_METHOD_ALLOWLIST` and must NEVER appear here (INV-3, N5).

Marker column: `SSOT-TRACKED` = has a paper trail in this table but no citation-verified standard/document yet; `GROUNDED` = attested by cited standard/document (GATE-4 verifies the citation).

Terminal classes описывают, почему число может находиться в поставляемом коде:

- **(a) DERIVED** — follows from declared mathematics or a versioned standard and is re-derived by a test;
- **(b) GROUNDED** — reproduces a cited published value inside its stated applicability;
- **(c) INTERVAL-INSENSITIVE** — output is proven invariant across the declared interval and an explicit input domain. A small nonzero exposure or invariance only on a sample does not establish this property for the full domain;
- **(e) DESIGN-CHOICE** — an explicit policy with a legal domain and sensitivity evidence, never presented as a universal perceptual law.

> Движок ролей и его калибровки удалены, а не сохранены как второй
> исполняемый эталон. Таблица содержит только оставшиеся численные политики.
> Номера строк сохраняют исходные ключи; пропуски не означают потерю данных.
> Исторические роли и их значения остаются только в истории Git.

| row# | name | value | module | marker | rationale |
|------|------|-------|--------|--------|-----------|
| 25 | `SOFT_CLAMP_THRESHOLD` | `0.022` | `lpc.rs` | GROUNDED | APCA SAPC-8 `0.0.98G-4g` published set. |
| 26 | `SOFT_CLAMP_EXP` | `1.414` | `lpc.rs` | GROUNDED | APCA SAPC-8 `0.0.98G-4g` published set. |
| 27 | `EXP_BG_LIGHT` | `0.56` | `lpc.rs` | GROUNDED | APCA SAPC-8 `0.0.98G-4g` published set. |
| 28 | `EXP_FG_LIGHT` | `0.57` | `lpc.rs` | GROUNDED | APCA SAPC-8 `0.0.98G-4g` published set. |
| 29 | `EXP_BG_DARK` | `0.65` | `lpc.rs` | GROUNDED | APCA SAPC-8 `0.0.98G-4g` published set. |
| 30 | `EXP_FG_DARK` | `0.62` | `lpc.rs` | GROUNDED | APCA SAPC-8 `0.0.98G-4g` published set. |
| 31 | `CONTRAST_SCALE` | `1.14` | `lpc.rs` | GROUNDED | APCA SAPC-8 `0.0.98G-4g` published set. |
| 32 | `LO_CLIP` | `0.1` | `lpc.rs` | GROUNDED | APCA SAPC-8 `0.0.98G-4g` published set. |
| 33 | `LO_BOW_OFFSET` | `0.027` | `lpc.rs` | GROUNDED | APCA SAPC-8 `0.0.98G-4g` published set. |
| 34 | `LO_WOB_OFFSET` | `0.027` | `lpc.rs` | GROUNDED | APCA SAPC-8 `0.0.98G-4g` published set. |
| 50 | `QUANT_BUDGET` | `1.0` | `solve.rs` | SSOT-TRACKED | **(e) DESIGN-CHOICE**. Допуск приёмки квантованного результата в единицах Lc. Тест `quant_budget_is_a_couple_of_grid_steps` сравнивает его только с медианным шагом серой сетки. `exposure_quant_budget` фиксирует изменение приёмки для **39 из 2121** целей при свипе ±50%; следовательно, полная нечувствительность к допуску не установлена и даже на этой выборке неверна. Значение 1.0 и обе проверки сохранены. |
| 52 | `FINAL_EMISSION_BISECTION_STEPS` | `48` | `solve.rs` | SSOT-TRACKED | **(e) DESIGN-CHOICE** — число разбиений binary64 для монотонного предиката финальной эмиссии, задаваемого вызывающей стороной. Разрешение по светлоте `2^-48` лежит далеко ниже масштаба решения 8-битного вывода; это только точность ограниченного поиска, а не доказательство критерия. Каждый найденный hex повторно оценивается canonical WCAG22 evaluator-ом, а `solve::tests::caller_owned_final_emission_criteria_bind_both_wcag_boundaries` проверяет ближайший удовлетворяющий байт и соседний неудовлетворяющий байт для 3:1/4.5:1 на светлой и тёмной полярностях. |
| 54 | `MODEL_LC_FLOOR` | `7.3` | `lpc.rs` | SSOT-TRACKED | **(a) DERIVED** = (LO_CLIP − LO_BOW_OFFSET) × LC_SCALE = (0.1 − 0.027) × 100 = 7.3 — минимальный ненулевой контраст модели (за низкоконтрастным клипом `contrast_core` стартует ровно с него, внутри клипа — ноль; полярности симметричны, `LO_WOB_OFFSET == LO_BOW_OFFSET`). Алгебраическая идентичность из GROUNDED APCA `0.0.98G-4g` набора; хранится литералом 7.3 (чистое число для инвентаря), тождество с формулой пиннится `model_lc_floor_is_the_published_clip_minimum` (дрейф любого из трёх APCA-входов или правка литерала ломает лок). |
| 55 | `FACE_ROUNDOFF` | `1.0e-12` | `lcs.rs` | SSOT-TRACKED | **(e) DESIGN-CHOICE** — численный допуск линейного канала при проверке грани sRGB после обратного CAM16 с поправкой CAT16, не порог восприятия. Проекция ограничивает выход кубом; проверка `exact_neutral_axis_and_continuous_round_trips_include_gamut_faces` покрывает грани и углы в двух окружениях. [Контракт LCS](reference/lcs.md). |
