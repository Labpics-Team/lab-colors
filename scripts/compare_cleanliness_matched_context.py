"""Retrospective within-You comparison with actually measured single-colour controls.

No nearest-neighbour mapping for endpoint judgements; no production scoring.
All target values are group-level category estimates, not individual responses.
"""
import argparse
import hashlib
import json
import re
from collections import Counter, defaultdict
from decimal import Decimal
from fractions import Fraction
from itertools import combinations
from pathlib import Path

import numpy as np
import pymupdf

from compare_cleanliness_shapes import (
    AMBIGUOUS_PAIR_PAINTS, GROUPS, PAINT, PDF_SHA256, STUDY_SHAPES,
    agree, direction, outcome, read_observations,
)
from compare_cleanliness_studies import lcd_coordinates

SINGLE = re.compile(r"^(Rectangle|shape\([a-e]\))\s+Single\s+(.+?)\s+-\s+1\.000\s+(.+)$")
PENALTY = 1.0


def read_shape_singles(document, *, scale_index=3):
    rows = {}
    group = None
    for page in document[82:91]:
        for line in page.get_text(sort=True).splitlines():
            heading = re.fullmatch(r"[123]\. (All|Male|Female) Observers?", line.strip())
            if heading:
                group = heading[1]
            row = SINGLE.fullmatch(line.strip())
            if group not in GROUPS or row is None:
                continue
            shape, label, values = row.groups()
            label = label.replace(" ", "")
            if not PAINT.fullmatch(label) or len(values.split()) != 11:
                raise ValueError(f"Unrecognized single row: {line}")
            key = shape, group, label
            if key in rows:
                raise ValueError(f"Duplicate single row {key}")
            rows[key] = int(Decimal(values.split()[scale_index]) * 10_000)
    colors = {k[2] for k in rows}
    if len(colors) != 10 or set(rows) != {(s, g, c) for s in STUDY_SHAPES for g in GROUPS for c in colors}:
        raise ValueError("Incomplete single-colour shape table")
    return rows


def read_area_pairs(document, groups=GROUPS):
    rows = {}
    group = None
    for page in document[80:82]:
        for line in page.get_text(sort=True).splitlines():
            fields = line.split()
            if fields[-1:] == ["Observers"]:
                group = fields[-2]
            if group not in groups or fields[:2] != ["Rectangle", "Pair"]:
                continue
            a, b, ratio = fields[2:5]
            if (a, b) == ("G2060", "R1080"):
                continue  # order disagreement with the article, same as #929
            key = (a, b), Fraction(ratio), group
            if key in rows or len(fields) != 15:
                raise ValueError(f"Unexpected area row: {line}")
            rows[key] = int(Decimal(fields[8])*10_000)
    if len(rows) != 21 * len(groups):
        raise ValueError("Incomplete area table")
    return rows


def endpoint_values(singles, shape, group, pair):
    return tuple(singles[shape, group, k] for k in pair)


def weighted(values, p):
    return p * values[0] + (1-p) * values[1]


def range_relation(endpoints, observed):
    """Pure ordering: every internal mean remains between its two inputs."""
    if direction(observed-max(endpoints)) > 0:
        return "above_both"
    if direction(observed-min(endpoints)) < 0:
        return "below_both"
    if observed-min(endpoints) > 1 and max(endpoints)-observed > 1:
        return "strictly_inside"
    return "rounding_boundary"


def range_audit(rows, singles, palettes):
    cells, group_counts, joint_counts = [], defaultdict(Counter), Counter()
    for shape in STUDY_SHAPES:
        for pair in palettes:
            verdicts = []
            for group in GROUPS:
                endpoints = endpoint_values(singles, shape, group, pair)
                p, y = rows[shape, group, pair]
                verdict = range_relation(endpoints, y)
                verdicts.append(verdict)
                group_counts[group][verdict] += 1
                cells.append({"shape": shape, "group": group, "pair": pair,
                              "single_scores": endpoints, "pair_score": y, "relation": verdict})
            joint_counts[" / ".join(verdicts)] += 1
    return {"by_group": group_counts, "joint": joint_counts, "cells": cells}


def ordered_endpoints(singles, shape, group, a, b):
    """Equality is by stimulus identity, never merely by equality of rounded scores."""
    ea = endpoint_values(singles, shape, group, a)
    eb = endpoint_values(singles, shape, group, b)
    signs = [0 if x == y else direction(v-u)
             for x, y, u, v in zip(a, b, ea, eb)]
    if any(x != y and s == 0 for x, y, s in zip(a, b, signs)):
        return 0
    if max(signs) == 1 and min(signs) >= 0:
        return 1
    if min(signs) == -1 and max(signs) <= 0:
        return -1
    return 0


def cases_for(rows, palettes, ratios):
    for shape in STUDY_SHAPES:
        p = Fraction(ratios[shape])
        for a, b in combinations(palettes, 2):
            gaps = [rows[shape, g, b][1]-rows[shape, g, a][1] for g in GROUPS]
            yield shape, p, a, b, gaps


def physical_sign(coords, p, a, b):
    # The measured L* entries have two printed decimals, unlike category scores.
    return direction(weighted([round(coords[k][0]*100) for k in b], p)
                     - weighted([round(coords[k][0]*100) for k in a], p))


def count_methods(records, methods):
    out = {}
    for method in methods:
        selected = [(r, r["directions"][method]) for r in records]
        common = [(r, v) for r, v in selected if v and r["directions"]["lightness"]]
        out[method] = {
            "outcomes": Counter(outcome(v, r["gaps"]) for r, v in selected),
            "by_shape": {s: Counter(outcome(v, r["gaps"]) for r, v in selected if r["shape"] == s)
                         for s in STUDY_SHAPES},
            "common_with_lightness": {
                "model": Counter(outcome(v, r["gaps"]) for r, v in common),
                "lightness": Counter(outcome(r["directions"]["lightness"], r["gaps"]) for r, v in common),
            },
        }
    return out


def endpoint_audit(rows, singles, palettes, ratios, coords):
    records, adverse, eligible = [], [], Counter()
    for shape, p, a, b, gaps in cases_for(rows, palettes, ratios):
        point_directions = [ordered_endpoints(singles, shape, g, a, b) for g in GROUPS]
        weighted_directions = [direction(weighted(endpoint_values(singles, shape, g, b), p)
                                      - weighted(endpoint_values(singles, shape, g, a), p)) for g in GROUPS]
        rect_directions = [ordered_endpoints(singles, "Rectangle", g, a, b) for g in GROUPS]
        pred = {"lightness": physical_sign(coords, p, a, b),
                "rectangle_single_order": agree(rect_directions),
                "same_shape_single_order": agree(point_directions),
                "same_shape_weighted": agree(weighted_directions)}
        record = {"shape": shape, "ratio": str(p), "a": a, "b": b, "gaps": gaps,
                  "changed_slots": sum(x != y for x, y in zip(a, b)), "directions": pred}
        records.append(record)
        for group, d, gap in zip(GROUPS, point_directions, gaps):
            if d:
                eligible[group] += 1
            if d*direction(gap) < 0:
                adverse.append({"shape": shape, "group": group, "a": a, "b": b,
                                "single_a": endpoint_values(singles, shape, group, a),
                                "single_b": endpoint_values(singles, shape, group, b),
                                "observed_gap": gap})
    return {"all_comparisons": count_methods(records, pred),
            "one_slot": count_methods([r for r in records if r["changed_slots"] == 1], pred),
            "eligible_group_monotonicity_comparisons": eligible,
            "group_monotonicity_violations": adverse, "records": records}


def area_audit(rows):
    reports, shared_reversals = [], []
    for pair in sorted({k[0] for k in rows}):
        ratios = sorted({k[1] for k in rows if k[0] == pair})
        if len(ratios) != 7:
            raise ValueError("Expected seven ratios")
        diffs = [(a, b, [direction(rows[pair, b, g]-rows[pair, a, g]) for g in GROUPS])
                 for a, b in combinations(ratios, 2)]
        both_up = [(str(a), str(b)) for a, b, ds in diffs if ds == [1, 1]]
        both_down = [(str(a), str(b)) for a, b, ds in diffs if ds == [-1, -1]]
        for j, g in enumerate(GROUPS):
            up = sum(ds[j] == 1 for _, _, ds in diffs)
            down = sum(ds[j] == -1 for _, _, ds in diffs)
            # Even an oracle choosing increasing/decreasing cannot get all order constraints right.
            reports.append({"pair": pair, "group": g, "increases": up, "decreases": down,
                            "unresolved": len(diffs)-up-down,
                            "oracle_minimum_strict_order_violations": min(up, down),
                            "scores": [[str(p), rows[pair, p, g]] for p in ratios]})
        if both_up and both_down:
            shared_reversals.append({"pair": pair, "both_increase": both_up, "both_decrease": both_down})
    return {"by_pair_and_group": reports, "both_groups_nonmonotonic": shared_reversals}


def residual_features(pair, p, endpoints, coords, model):
    a, b = [np.array(coords[k])/100 for k in pair]
    delta = a-b
    balance = float(p*(1-p))
    # These are distributional interactions, not spatial measurements.
    if model == "endpoint_gap":
        return np.array([balance, balance*abs(endpoints[0]-endpoints[1])/10_000])
    if model == "physical_pair":
        return np.array([balance, balance*delta[0]**2, balance*np.dot(delta[1:], delta[1:])])
    raise ValueError(model)


def train_residual(rows, singles, train_shapes, train_palettes, ratios, coords, group, model):
    X, y = [], []
    for shape in train_shapes:
        p = Fraction(ratios[shape])
        for pair in train_palettes:
            ep = endpoint_values(singles, shape, group, pair)
            X.append(residual_features(pair, p, ep, coords, model))
            y.append(float(rows[shape, group, pair][1]-weighted(ep, p))/10_000)
    X, y = np.array(X), np.array(y)
    rms = np.sqrt(np.mean(X**2, axis=0))
    rms[rms == 0] = 1
    Z = X/rms
    w = np.linalg.solve(Z.T @ Z/len(y)+PENALTY*np.eye(len(rms)), Z.T @ y/len(y))
    return w/rms


def crossed_holdout(rows, singles, palettes, ratios, coords):
    records, fits = [], {}
    for shape, p, a, b, gaps in cases_for(rows, palettes, ratios):
        same = [x for x, y in zip(a, b) if x == y]
        if len(same) != 1:
            continue
        neighbor = same[0]
        train_shapes = [s for s in STUDY_SHAPES if s != shape]
        train_palettes = [pair for pair in palettes if neighbor not in pair]
        if not train_palettes or a in train_palettes or b in train_palettes:
            raise ValueError("invalid crossed holdout")
        pred = {"lightness": physical_sign(coords, p, a, b)}
        ds = [float(weighted(endpoint_values(singles, shape, g, b), p)
                    - weighted(endpoint_values(singles, shape, g, a), p)) for g in GROUPS]
        pred["same_shape_weighted"] = agree(direction(v) for v in ds)
        for model in ("endpoint_gap", "physical_pair"):
            signs = []
            for group, base_gap in zip(GROUPS, ds):
                key = shape, neighbor, group, model
                if key not in fits:
                    fits[key] = train_residual(rows, singles, train_shapes, train_palettes, ratios, coords, group, model)
                w = fits[key]
                xa = residual_features(a, p, endpoint_values(singles, shape, group, a), coords, model)
                xb = residual_features(b, p, endpoint_values(singles, shape, group, b), coords, model)
                signs.append(direction(base_gap+10_000*float((xb-xa) @ w)))
            pred[model] = agree(signs)
        records.append({"shape": shape, "neighbor": neighbor, "ratio": str(p), "a": a, "b": b,
                        "gaps": gaps, "train_pairs": len(train_palettes), "train_shapes": train_shapes,
                        "directions": pred})
    return {"counts": count_methods(records, pred), "records": records}


def combine_scenarios(a, b):
    assert [(r["shape"], r["a"], r["b"], r["gaps"]) for r in a] == [
        (r["shape"], r["a"], r["b"], r["gaps"]) for r in b]
    records = [{**x, "directions": {k: agree((v, y["directions"][k])) for k, v in x["directions"].items()}}
               for x, y in zip(a, b)]
    return {"counts": count_methods(records, records[0]["directions"]), "records": records}


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("pdf", type=Path)
    args = cli.parse_args()
    raw = args.pdf.read_bytes()
    if hashlib.sha256(raw).hexdigest() != PDF_SHA256:
        cli.error("unexpected source PDF")
    with pymupdf.open(stream=raw, filetype="pdf") as doc:
        rows, palettes, ratios = read_observations(doc)
        singles = read_shape_singles(doc)
        area = read_area_pairs(doc)
        coords = lcd_coordinates(doc)
    palettes = [p for p in palettes if AMBIGUOUS_PAIR_PAINTS.isdisjoint(p)]
    if len(palettes) != 12:
        raise ValueError("unexpected strict palette count")
    alternative = dict(coords)
    alternative["5YR6/4"], alternative["5YR9/2"] = coords["5YR9/2"], coords["5YR6/4"]
    direct = {name: endpoint_audit(rows, singles, palettes, ratios, c)
              for name, c in (("printed", coords), ("swapped", alternative))}
    fit = {name: crossed_holdout(rows, singles, palettes, ratios, c)
           for name, c in (("printed", coords), ("swapped", alternative))}
    # A stricter label-only sensitivity: neither disputed beige paint is needed.
    no_beige = [p for p in palettes if not set(p) & {"5YR6/4", "5YR9/2"}]
    print(json.dumps({"pdf_sha256": PDF_SHA256, "strict_palettes": palettes,
                      "range": range_audit(rows, singles, palettes), "direct": direct,
                      "without_beige_paints": {
                          "range": range_audit(rows, singles, no_beige),
                          "direct": endpoint_audit(rows, singles, no_beige, ratios, coords),
                      },
                      "area": area_audit(area), "crossed_holdout": fit,
                      "crossed_both_beige_scenarios": combine_scenarios(*[v["records"] for v in fit.values()])},
                     indent=2, ensure_ascii=True))


if __name__ == "__main__":
    main()
