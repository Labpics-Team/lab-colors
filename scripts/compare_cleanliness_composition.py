"""Exploratory composition transfer; no production model or guarantee.

Run on the hash-verified You thesis with the existing Sato/Jiang adapters.
All model families, scales and penalty are fixed; never select on target outcomes.
"""
import argparse
import hashlib
import json
from collections import Counter, defaultdict
from itertools import product
from pathlib import Path

import numpy as np
import pymupdf

from compare_cleanliness_studies import (
    lcd_coordinates, observations, patches, shirts,
)
from compare_cleanliness_shapes import (
    PDF_SHA256, direction, outcome, agree, blind_limits,
)

RIDGE = 1.0  # mean squared loss + ||w||² after training-only RMS scaling
EPS = 1e-12
SOURCE_NAMES = ("Sato", "Jiang")
MODELS = {
    "fitted_lightness": (0,),
    "additive_physical": (0, 1),
    "pair_variance": (0, 1, 2, 3),
    "source_rank_sato": (4,),
    "source_rank_jiang": (5,),
    "source_rank_pair": (4, 5, 2, 3),
}


def physical(a, b, p):
    """Mean L*, mean C*, lightness and chromatic-coordinate variance in Lab/100."""
    a, b = np.asarray(a) / 100, np.asarray(b) / 100
    d = a - b
    return np.array([p*a[0] + (1-p)*b[0],
                     p*np.linalg.norm(a[1:]) + (1-p)*np.linalg.norm(b[1:]),
                     p*(1-p)*d[0]**2, p*(1-p)*np.dot(d[1:], d[1:])])


def rank_reference(histograms, coords):
    """Each stimulus has equal weight; mid-distribution rank is ordinal-invariant."""
    groups = sorted({g for g, _ in histograms})
    ranks = {}
    for g in groups:
        ref = Counter()
        for i in coords:
            h = histograms[g, i]
            for k, count in h.items():
                ref[k] += count / h.total() / len(coords)
        mid, cumulative = {}, 0.0
        for k, mass in sorted(ref.items()):
            mid[k] = cumulative + mass / 2
            cumulative += mass
        for i in coords:
            h = histograms[g, i]
            ranks[g, i] = sum(mid[k]*count for k, count in h.items()) / h.total()
    return {i: np.mean([ranks[g, i] for g in groups]) for i in coords}


def source_options(source, target):
    """Nearest and runner-up by the historical, unadapted Lab coordinate bridge."""
    coords, hist = source
    rank = rank_reference(hist, coords)
    return {k: [(i, float(d), float(rank[i])) for d, i in
                sorted((np.linalg.norm(np.array(v)-t), i)
                       for i, v in coords.items())[:2]]
            for k, t in target.items()}


def features(pair, p, coords, options, selection):
    base = physical(*(coords[k] for k in pair), p)
    pooled = [sum(w*opts[k][selection.get((s, k), 0)][2]
                  for w, k in zip((p, 1-p), pair))
              for s in SOURCE_NAMES for opts in (options[s],)]
    return np.r_[base, pooled]


def differences(case, coords, options, selection=None):
    _, _, ratio, a, b, _ = case
    p = float(ratio)
    selection = selection or {}
    return features(b, p, coords, options, selection) - features(a, p, coords, options, selection)


def fit(cases, coords, options, indices):
    """Weight each unique replacement equally, not every repeated shape/ratio."""
    X = np.array([differences(c, coords, options)[list(indices)] for c in cases])
    y = np.array([[direction(v) for v in c[-1]] for c in cases])
    if np.any(y == 0):
        raise ValueError("Training contains rounding-unresolved differences; do not encode as a tie")
    keys = [(c[3], c[4]) for c in cases]
    repeats = Counter(keys)
    weights = np.array([1/repeats[k] for k in keys])
    weights /= weights.sum()
    rms = np.sqrt((weights[:, None]*X**2).sum(axis=0))
    rms[rms < EPS] = 1
    Z = X/rms
    w = np.linalg.solve(Z.T @ (weights[:, None]*Z) + RIDGE*np.eye(len(indices)),
                        Z.T @ (weights[:, None]*y))
    return w/rms[:, None]


def sign(x):
    return int(x > EPS) - int(x < -EPS)


def predict(case, coords, options, indices, w, robust):
    # Mapping uncertainty is propagated consistently per paint, including shared paints.
    # This is a local nearest/runner-up sensitivity, not a confidence interval.
    keys = [(s, k) for s, idx in zip(SOURCE_NAMES, (4, 5)) if idx in indices
            for k in sorted(set(case[3]+case[4]))] if robust else []
    directions = []
    for bits in product((0, 1), repeat=len(keys)):
        d = differences(case, coords, options, dict(zip(keys, bits)))[list(indices)]
        directions.extend(sign(x) for x in d @ w)
    return agree(directions)


def summarize(cases, predictions):
    counts = Counter(outcome(p, c[-1]) for c, p in zip(cases, predictions))
    by_contrast = defaultdict(Counter)
    by_context = defaultdict(Counter)
    for c, p in zip(cases, predictions):
        result = outcome(p, c[-1])
        by_contrast[" / ".join("+".join(x) for x in (c[3], c[4]))][result] += 1
        by_context[f"{c[1]}:{c[2]}"][result] += 1
    return dict(counts=counts, by_contrast=by_contrast, by_context=by_context)


def cross_experiment(cases, coords, options):
    results = {}
    for held in ("area", "garment"):
        train = [c for c in cases if c[0] != held]
        test = [c for c in cases if c[0] == held]
        methods = {"area_weighted_L": [sign(differences(c, coords, options)[0]) for c in test]}
        # A non-fitted source-only control: direction agreement over both source rank summaries.
        methods["source_ranks_unfitted"] = [
            agree(sign(x) for x in differences(c, coords, options)[4:]) for c in test]
        methods["source_ranks_unfitted_mapping_sensitivity"] = [
            predict(c, coords, options, (4, 5), np.eye(2), True) for c in test]
        for i, source in enumerate(SOURCE_NAMES, start=4):
            methods["unfitted_" + source.lower()] = [
                predict(c, coords, options, (i,), np.ones((1, 1)), False) for c in test]
            methods["unfitted_" + source.lower() + "_mapping_sensitivity"] = [
                predict(c, coords, options, (i,), np.ones((1, 1)), True) for c in test]
        params = {}
        for name, indices in MODELS.items():
            w = fit(train, coords, options, indices)
            params[name] = w.tolist()
            methods[name] = [predict(c, coords, options, indices, w, False) for c in test]
            if any(i >= 4 for i in indices):
                methods[name+"_mapping_sensitivity"] = [
                    predict(c, coords, options, indices, w, True) for c in test]
        results[held] = {
            "training_contrasts": len({(c[3], c[4]) for c in train}),
            "held_contrasts": len({(c[3], c[4]) for c in test}),
            "models": {k: summarize(test, p) for k, p in methods.items()},
            "on_common_choices_with_lightness": {
                k: {"model": summarize([c for c, a, b in zip(test, p, methods['area_weighted_L']) if a and b],
                                       [a for a, b in zip(p, methods['area_weighted_L']) if a and b])["counts"],
                    "lightness": summarize([c for c, a, b in zip(test, p, methods['area_weighted_L']) if a and b],
                                           [b for a, b in zip(p, methods['area_weighted_L']) if a and b])["counts"]}
                for k, p in methods.items()},
            "coefficients": params,
            "directions": [{"shape": c[1], "ratio": str(c[2]), "a": c[3], "b": c[4],
                            "gaps": c[-1], "predictions": {k: p[i] for k, p in methods.items()}}
                           for i, c in enumerate(test)],
        }
    return results


def field_features(field, lags):
    """Finite-window variogram in Lab/100; no padding/wrapping or false viewing calibration."""
    x = np.asarray(field, dtype=float)/100
    if x.ndim != 3 or x.shape[-1] != 3 or not np.isfinite(x).all():
        raise ValueError("expected finite H×W×3 Lab field")
    result = []
    for lag in lags:
        if not isinstance(lag, int) or not 0 < lag < min(x.shape[:2]):
            raise ValueError("lag must fit field in both directions")
        horizontal = (x[:, lag:] - x[:, :-lag])**2
        vertical = (x[lag:, :] - x[:-lag, :])**2
        mean = (horizontal.sum(axis=(0, 1)) + vertical.sum(axis=(0, 1))) / (
            np.prod(horizontal.shape[:2]) + np.prod(vertical.shape[:2]))
        result.append([float(mean[0]), float(mean[1:].sum())])
    return np.array(result)


def spatial_fixture():
    """Equal histogram, different layout. A representational test, not human evidence."""
    n = 64
    row, col = np.indices((n, n))
    masks = {"split": col >= n//2, "stripes": col % 2 == 0,
             "checker": (row+col) % 2 == 0,
             "equal_bands": (col//16) % 2 == 0,
             "unequal_bands": ((col < 8) | ((col >= 16) & (col < 40)))}
    lags = (1, 2, 3, 4, 5, 8, 12, 16)
    a, b = np.array([35., 15., 20.]), np.array([75., -15., -20.])
    data = {}
    for name, mask in masks.items():
        field = np.where(mask[..., None], a, b)
        data[name] = {"fraction": float(mask.mean()), "mean_lab": field.mean((0, 1)).tolist(),
                      "variogram": field_features(field, lags).tolist()}
    assert len({tuple(v["mean_lab"]) for v in data.values()}) == 1
    assert len({v["fraction"] for v in data.values()}) == 1
    assert len({tuple(np.ravel(v["variogram"])) for v in data.values()}) == len(masks)
    assert np.allclose(data['equal_bands']['variogram'][0], data['unequal_bands']['variogram'][0])
    assert not np.allclose(data['equal_bands']['variogram'], data['unequal_bands']['variogram'])
    assert np.allclose(physical(a, b, .3), physical(b, a, .7))
    assert np.allclose(field_features(np.broadcast_to(a, (n, n, 3)), lags), 0)
    return {"lags_in_pixels_not_visual_degrees": lags, "fields": data}


def homometric_fixture():
    """Equal second-order measurements at the tested lags, different triples."""
    points = ((0, 1, 4, 10, 12, 17), (0, 1, 8, 11, 13, 17))
    differences = [Counter(b-a for i, a in enumerate(p) for b in p[i+1:]) for p in points]
    assert differences[0] == differences[1]
    fields, triples = [], []
    for p in points:
        mask = np.zeros((64, 64), dtype=bool)
        mask[:, np.array(p)+20] = True
        field = np.where(mask[..., None], [35., 15., 20.], [75., -15., -20.])
        fields.append(field_features(field, tuple(range(1, 17))))
        triples.append(int(np.count_nonzero(mask[:, :-4] & mask[:, 1:-3] & mask[:, 4:])))
    assert np.allclose(fields[0], fields[1])
    assert triples[0] != triples[1]
    return {"columns_before_offset": points, "lags_equal": list(range(1, 17)),
            "triple_counts_at_offsets_0_1_4": triples,
            "human_cleanliness_observations": None}


def scenario_agreement(first, second):
    result = {}
    for held in first:
        a, b = first[held]["directions"], second[held]["directions"]
        assert [(x["shape"], x["ratio"], x["a"], x["b"], x["gaps"]) for x in a] == [
            (x["shape"], x["ratio"], x["a"], x["b"], x["gaps"]) for x in b]
        cases = [(held, x["shape"], x["ratio"], x["a"], x["b"], x["gaps"]) for x in a]
        result[held] = {k: summarize(cases, [
            agree((x["predictions"][k], y["predictions"][k])) for x, y in zip(a, b)])
                        for k in a[0]["predictions"]}
    return result


def han_direction_challenge(results):
    """External published aggregate: known development challenge, not blind holdout.

    Han/Park Table 5, clean=1, dirty=7. Their matched mean is Munsell Value,
    not measured mean CIELAB L*. Contrast and density co-vary. Compare only
    the conditional sign of the L-variance coefficient (holding all else fixed).
    """
    dirty = [318, 383, 418]  # printed hundredths, solid/low/high
    assert dirty[0] < dirty[1] < dirty[2]
    predictions = {}
    for name, result in results.items():
        predictions[name] = {
            "trained_on_" + ("garment" if held == "area" else "area"):
            [sign(x) for x in fold["coefficients"]["pair_variance"][2]]
            for held, fold in result.items()}
    return {"source": "https://doi.org/10.15187/adr.2025.11.38.4.333",
            "table": "5, p. 340", "dirty_in_hundredths": dirty,
            "controlled_mean_munsell_value_baseline_direction": 0,
            "conditional_variance_sign_compatible_with_aggregate": -1,
            "learned_clean_increasing_variance_coefficient_signs": predictions,
            "not_a_quantitative_transfer_test": True}


def shape_bound(cases):
    samples, ratios = defaultdict(dict), {}
    for experiment, shape, ratio, a, b, gaps in cases:
        if experiment == "garment":
            samples[a, b][shape] = gaps
            ratios[shape] = str(ratio)
    return blind_limits(samples, ratios)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pdf", type=Path)
    args = parser.parse_args()
    raw = args.pdf.read_bytes()
    if hashlib.sha256(raw).hexdigest() != PDF_SHA256:
        parser.error("unexpected You source PDF")
    with pymupdf.open(stream=raw, filetype="pdf") as doc:
        target = lcd_coordinates(doc)
        cases = observations(doc)
    source = {"Sato": patches(), "Jiang": shirts()}
    scenarios = {"as_printed": target, "beige_swapped": dict(target)}
    swapped = scenarios["beige_swapped"]
    swapped["5YR6/4"], swapped["5YR9/2"] = target["5YR9/2"], target["5YR6/4"]
    results, matching = {}, {}
    for scenario, coords in scenarios.items():
        options = {s: source_options(v, coords) for s, v in source.items()}
        matching[scenario] = options
        results[scenario] = cross_experiment(cases, coords, options)
    report = {"you_pdf_sha256": PDF_SHA256, "ridge": RIDGE, "models": MODELS,
              "matching": matching, "results": results,
              "both_coordinate_interpretations": scenario_agreement(*results.values()),
              "spatial_representation_fixture": spatial_fixture(),
              "shape_blind_bound": shape_bound(cases),
              "homometric_representation_fixture": homometric_fixture(),
              "han_direction_challenge": han_direction_challenge(results),
              "limitations": [
                  "Retrospective transfer between two experiments in one thesis; not independent replication.",
                  "Group estimates only: no participant-level confidence intervals.",
                  "Nearest/runner-up and beige swap are sensitivity scenarios, not calibrated matches.",
                  "No actual spatial stimulus or viewing transformation measured in this run.",
              ]}
    print(json.dumps(report, indent=2, ensure_ascii=True))


if __name__ == "__main__":
    main()
