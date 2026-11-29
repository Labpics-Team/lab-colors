# Composition cleanliness: research, not a production contract

## Question and evidence

PR [#929](https://github.com/Labpics-Team/lab-colors/pull/929) tested the transfer of single-colour distributions to two-colour compositions. Additive area weighting cannot represent a reversal when only one paint changes: the common term cancels, leaving the positive area times a difference of two point values. Even nonlinear histogram statistics cannot distinguish spatial permutations with identical histograms.

Primary sources and limits:

- [Sato et al.](https://pmc.ncbi.nlm.nih.gov/articles/PMC5149061/): point ratings, repeated sessions and three observer cohorts. Not spatial cleanliness measurements.
- [Jiang et al.](https://doi.org/10.3390/su11082405): point ratings, two cohorts; [author data at pinned revision](https://github.com/Easy-Shu/Color_Preference_Analysis/tree/2142f703f97c86fd7747f18e6a9f0eaee9a2bedf). No inference of a common cardinal scale.
- [You, thesis](https://scholarworks.unist.ac.kr/handle/201301/1117), [PDF](https://unist.dcollection.net/common/orgView/000001230505), [area experiment](https://doi.org/10.2352/CIC.2010.18.1.art00010): published group summaries of rectangles at different area ratios and garment shapes. Repeated paint combinations, not independent pair trials; uncertain beige mapping and omitted incompatible labels as in #929.
- [Ou et al., two-colour emotion](https://doi.org/10.1002/col.20024): 190 pairs, evidence for additivity under their presentation and rating task, not a universal spatial law or preference model.
- [Han and Park (2025)](https://doi.org/10.15187/adr.2025.11.38.4.333), Table 5: 30 observers, five hues; mean dirty scores 3.18 (solid), 3.83 (low contrast checker), 4.18 (high contrast checker). Matched mean Munsell Value, not measured equal L* or Y; cell density and contrast change together. Aggregate means cannot isolate causal mechanisms.
- [Brown and MacLeod](https://doi.org/10.1016/S0960-9822(06)00372-1), [Faul et al.](https://doi.org/10.1167/8.3.30): appearance depends on surround; local structure is a competing account of gamut expansion. Neither measures cleanliness. [S-CIELAB](https://github.com/wandell/SCIELAB-1996) motivates channel-dependent spatial filtering, not a cleanliness metric. [Koo and Kwak](https://doi.org/10.1002/col.21857) and [Yuan and Chu](https://doi.org/10.82019/JAIC.3702) are additional context-dependent colour-emotion/appearance evidence, not substitute individual cleanliness observations.

## Models to distinguish

H0: fixed area-weighted L*, historical stochastic dominance, source-only rank controls. In future include L*(mean Y) separately: averaging nonlinear lightness does not equal averaging luminance.

H1 (distribution): global colour moments and pair interactions. For two paints with fractions p and 1-p, the variance terms are p(1-p)(delta L*)² and p(1-p)((delta a*)²+(delta b*)²). A reliable effect of rearranging an identical histogram rejects sufficiency of this family. The retrospective transfer below is negative for the tested linear moment model, not all nonlinear histogram functions.

H2 (adjacency): integrate a learned local boundary response g(colour difference, local surround, direction of induction) over shared boundaries per visible area. A graph may be induced by the visible field; do not rely on arbitrary component labels. Control edge energy and the colour histogram, vary long-range arrangement: a reliable residual rejects a purely immediate-neighbour model.

H3 (multiscale appearance): calibrated emitted XYZ and viewing conditions → spatial opponent-channel response and local adaptation → distributions of local contrast/appearance across scales in visual degrees → an ordinal judgement model. Compare channel-specific spatial scales and direction-sensitive surround terms; no arbitrary blur of Lab as a physical model. Test changes with arrangement, spatial frequency, distance and surround while holding histogram fixed. Reject if improvement over H0/H2 does not transfer to unseen stimulus families and a separate experiment. The code only measures finite-window Lab variograms at pixel lags; it neither implements calibrated viewing nor estimates a human spatial response.

H4 (grouping/higher order): augment H3 only if stimuli matched on second-order statistics show reproducible residual effects of grouping, junctions or segregation. The included homometric fixture has identical tested variograms but different triple counts. It proves representational non-identifiability, not that humans judge those fields differently.

No hypothesis assumes that variance, edge contrast, or lightness has a universally favourable sign. Cleanliness is distinct from preference, contrast, harmony and legibility.

## Reproduce the completed retrospective experiment

From repository root, Python with NumPy and PyMuPDF installed:

```sh
python scripts/compare_cleanliness_composition.py --help
python scripts/compare_cleanliness_composition.py PATH_TO_YOU_PDF
python -m unittest discover -s scripts -p test_compare_cleanliness_composition.py
```

The You PDF SHA-256 is checked by the existing adapter: 80bf8f6e4bf0d4ba1337cadae2cafd237a763815d5800f0c59b6977bd014d877. Source parsing, pinned Jiang data, Sato raw distributions, group directions and uncertain pair handling reuse the #929 adapters. The report includes all decisions, match distances, grouped counts and common-coverage comparisons, not only favourable examples.

For each source cohort the point rank is P(R_colour > R_reference) + 0.5 P(equal), where the reference is an equally weighted mixture of that source's stimuli. Cohort ranks are averaged within a source for the exploratory predictor; they are not paired preference probabilities or guarantees for every cohort. Sato and Jiang separately transfer to You without fitting, and an agreement rule combines their signs. These are direct between-study tests, not cardinal pooling.

Fit the predefined feature families separately to each of You's two group direction signs, with the other You experiment wholly held out. Features are area-weighted L*, C*, two variance terms (Lab scaled by 100), and/or the two source ranks. Training-only RMS scaling and ridge penalty 1 are fixed; each ordered palette contrast has equal total weight across repeated forms/ratios. Reject training labels whose signs are unresolved by source rounding. No tuning on the seven #929 failures. A nonzero prediction requires agreement across the two fitted directions. Report success only when both published group directions improve, adverse when either worsens, unresolved separately. These are descriptive group-summary outcomes; neither repeated shapes nor derived pair contrasts constitute independent observers.

Sensitivity: refit under both interpretations of the beige coordinates and require sign agreement; additionally replace nearest source points by runner-up points in all combinations at prediction time, consistently for each paint within a comparison. The latter is a local sensitivity test with fitted weights fixed, not a confidence region or a full refitting over all plausible mappings. Unadapted Lab distances do not establish sample equivalence.

## Results (good / adverse / abstained; no unresolved targets)

| Model | Held-out rectangles, 21 | Held-out garments, 54 |
|---|---:|---:|
| Fixed weighted L* | 5 / 16 / 0 | 38 / 16 / 0 |
| Source ranks, agreement, no fit | 2 / 12 / 7 | 38 / 16 / 0 |
| Fitted L* | 5 / 16 / 0 | 5 / 49 / 0 |
| Additive L* + C* | 3 / 11 / 7 | 4 / 26 / 24 |
| Pair variance | 3 / 14 / 4 | 9 / 39 / 6 |
| Fitted source ranks + pair variance | 4 / 17 / 0 | 9 / 39 / 6 |
| Same, runner-up sensitivity | 0 / 0 / 21 | 9 / 27 / 18 |

As-printed interpretation. At common coverage pair variance vs fixed L*: rectangles 3/14 vs 3/14; garments 9/39 vs 32/16. Robust fitted ranks + variance on garments 9/27 vs 21/15. On both coordinate interpretations and nearest/runner-up sensitivity, direct Sato gives 2/9/10 and 37/11/6; Jiang gives 0/0/21 and 20/10/24; agreement gives 0/0/21 and 20/10/24. This does not demonstrate a transferable improvement. The fitted lightness coefficient changes sign between You experiments. Han's published direction is compatible with the conditional negative lightness-variance coefficient fitted to rectangles, not the positive sign fitted to garments as printed; alternate coordinates produce disagreement between garment group signs. This is only a qualitative external challenge, not prediction on measured matched fields.

Shape-blind bound: grouping garment rows by exact ordered colour replacement and area, a forced shared direction incurs at least 13 adverse rows out of 54, even with an oracle using target labels; among unanimously rated rows at least two errors remain. At most 32 rows can receive a non-abstaining direction improving both groups in every observed member of their class. E.g. N9 + 5BG3/2 → N9 + 5P5/10 improves both groups in rectangle and shape (c) but worsens both in (a) at ratio 0.45. At 0.5 it improves (e) and worsens (d). This is an optimistic in-sample bound, not generalization. There are only three area contrast families and nine garment contrast families, with overlapping palettes and repeated observers. No p-values or confidence intervals computed from the 75 rows.

Synthetic diagnostics: same histogram/mean lightness, different edge and multiscale statistics (split, stripes, checker); two bands fixtures match immediate-neighbour energy but differ at longer lag; two homometric fields match all tested lags 1–16 yet have 64 vs 0 selected triples. These are exact checks of representational capacity, not empirical cleanliness data. The nine tests include direct scalar pair enumeration, rank monotonicity invariance, palette permutation and uniform limit, consistent shared-colour matching, duplication-block weighting and held-out-label independence.

## Prospective distinguishing experiment (not yet run)

Freeze stimuli, splits, features, contrasts, evaluation and minimally meaningful effect before recruiting or inspecting outcomes. Use a pilot only to estimate observer/contrast variance and simulate required sample size for the fixed confirmatory comparisons. No sample count inferred from the current aggregates.

1. Cross area ratios (e.g. .25/.50/.75) using isoluminant palettes; for separate luminance-contrast blocks control mean L* and mean Y in separate matched designs. Vary luminance contrast and chromatic contrast independently. Use pixel permutations to hold colour histogram, area and mean exactly fixed; compare single boundary, bands, checker, equal immediate-edge-energy patterns and second-order-matched grouping fixtures.
2. Cross neutral/chromatic surrounds at matched luminance, figure/ground arrangements at matched histogram, viewing distance/visual angle and spatial frequency. Record calibrated monitor white, emitted XYZ, luminance, ambient, distance, adaptation and material assumptions; use identical rendered image files and hashes. Match visible raster rather than nominal design tokens. Include a whole set of held-out real UI compositions for transfer.
3. Use randomized within-observer paired cleanliness judgement (cleaner / dirtier / tie), plus separate ordinal ratings. Counterbalance order and left/right, repeat selected trials to measure consistency. Give a neutral definition and do not conflate cleanliness with preference. Measure source correspondence in the same display context, preserve original coordinates and ambiguity; never choose mapping based on held-out judgements.
4. Fit hierarchical ordinal or paired-choice models with observer effects/slopes and stimulus-family effects; separate study thresholds and allow study/viewing interactions. Reserve complete palettes, shapes, observers and an independent site/study, not random pair rows. Compare fixed lightness, H1, H2, H3, H4 in nested training folds only; use blocked resampling over independent observer and stimulus families where data support it. Report risk versus coverage, matched-coverage contrasts, group-wise simultaneous uncertainty and independent-study calibration. If a family lacks supported mapping/viewing measurements, report inapplicability, not an extrapolated result.
5. Predeclare failure: no reproducible conditional effect for the isolating manipulation or no practically meaningful improvement over the simpler family at comparable coverage and bounded adverse risk on external data. An absence of evidence is not equivalence; specify noninferiority/equivalence margins and confidence procedure in advance. Test identifiability of the higher-order terms before paying their complexity cost.

Keep these as research hypotheses and diagnostics. Do not change production models, public claims or the NotDirtier guarantee. Current evidence does not justify a universal guarantee; exact equality of the rendered field under fixed observation conditions is a different, narrower fact. A new probabilistic decision contract would require separate evidence and product design.
