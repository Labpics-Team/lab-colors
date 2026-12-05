"""Reproduce the published Clean–Dirty comparisons with one study shape held out.

Run with the official You 2012 thesis PDF, Python 3, NumPy and PyMuPDF.
Figure 3.9 shows one rectangle and five women's garment silhouettes. The
similarity proxy uses all dark drawing pixels, including internal lines.
Table 3.6 and appendix pp. 66–74 provide paint labels, area fractions and
group-level category estimates. No PDF or drawing is exported.
"""

import argparse
import hashlib
import json
import re
from collections import Counter, defaultdict
from decimal import Decimal
from itertools import combinations
from pathlib import Path

import numpy as np


SOURCE_RECORD = "https://scholarworks.unist.ac.kr/handle/201301/1117"
PDF_SOURCE = "https://unist.dcollection.net/common/orgView/000001230505"
PDF_SHA256 = "80bf8f6e4bf0d4ba1337cadae2cafd237a763815d5800f0c59b6977bd014d877"
STUDY_SHAPES = ("Rectangle", "shape(a)", "shape(b)", "shape(c)", "shape(d)", "shape(e)")
GROUPS = ("Male", "Female")
REFERENCE_PIXELS_PER_POINT = 6
SENSITIVITY_PIXELS_PER_POINT = 3
# Pair 5PB3/2 agrees with the appendix's single-color rows but differs from
# Table 3.6 (5PB5/8). Pair 5P3/4 agrees with Table 3.6 but differs from the
# appendix's single-color rows (6P3/4). Do not reconstruct either paint.
AMBIGUOUS_PAIR_PAINTS = {"5P3/4", "5PB3/2"}
ROW = re.compile(r"^(Rectangle|shape\([a-e]\))\s+Pair\s+(.+?)\s+([01]\.\d{3})\s+(.+)$")
PAINT = re.compile(r"N\d+|\d+(?:YR|BG|PB|R|Y|P)\s*\d+/\d+")


def read_observations(document, *, scale_index=3):
    rows = {}
    group = None
    for page in document[82:91]:
        for line in page.get_text(sort=True).splitlines():
            heading = re.fullmatch(r"[123]\. (All|Male|Female) Observers?", line.strip())
            if heading:
                group = heading[1]
            row = ROW.fullmatch(line.strip())
            if group not in GROUPS or not row:
                continue
            shape, labels, ratio, values = row.groups()
            labels = [label.replace(" ", "") for label in PAINT.findall(labels)]
            values = values.split()
            if len(labels) != 2 or len(values) != 11:
                raise ValueError("Unexpected appendix row")
            key = shape, group, tuple(labels)
            if key in rows:
                raise ValueError(f"Repeated source row {key}")
            # Appendix column 3 (zero-based) is Clean–Dirty, column 5 is Hard–Soft.
            # Keep the four printed decimals as integer units so rounding is explicit.
            rows[key] = ratio, int(Decimal(values[scale_index]) * 10_000)
    palettes = sorted({pair for _, _, pair in rows})
    if len(palettes) != 20 or len(rows) != len(palettes) * len(STUDY_SHAPES) * len(GROUPS):
        raise ValueError("The 20 printed pairs were not recovered for every shape and group")
    ratios = {}
    for shape in STUDY_SHAPES:
        printed = {rows[shape, group, p][0] for group in GROUPS for p in palettes}
        if len(printed) != 1:
            raise ValueError(f"Inconsistent printed areas for {shape}")
        ratios[shape] = printed.pop()
    return rows, palettes, ratios


def normalized_ink(gray):
    # Otsu retains every dark pixel in the drawing, including internal lines.
    histogram = np.bincount(gray.ravel(), minlength=256).astype(float)
    counts = histogram.cumsum()
    sums = (histogram * np.arange(256)).cumsum()
    valid = (counts > 0) & (counts < counts[-1])
    if not valid.any():
        raise ValueError("No ink in the drawing")
    between = np.full(256, -np.inf)
    between[valid] = ((sums[-1] * counts[valid] - sums[valid] * counts[-1]) ** 2
                      / (counts[valid] * (counts[-1] - counts[valid])))
    cloud = np.argwhere(gray <= np.argmax(between))
    extent = np.ptp(cloud, axis=0).max()
    centered = cloud - (cloud.min(axis=0) + cloud.max(axis=0)) / 2
    # The longest side spans 94 coordinate units before rounding to the common grid.
    return np.unique(np.rint(centered * (94 / extent)).astype(np.int16), axis=0)


def printed_ink_fields(page, pixels_per_point):
    import pymupdf

    words = page.get_text("words")
    # Captions locate the six study drawings; retain the complete dark-ink field.
    labels = sorted((w for w in words if w[4] in {"rectangle", *STUDY_SHAPES[1:]} and w[1] < 155),
                    key=lambda w: w[0])
    if len(labels) != len(STUDY_SHAPES):
        raise ValueError("Figure 3.9 labels were not located")
    centers = [(w[0] + w[2]) / 2 for w in labels]
    limits = ([centers[0] - (centers[1] - centers[0]) / 2]
              + [(a + b) / 2 for a, b in zip(centers, centers[1:])]
              + [centers[-1] + (centers[-1] - centers[-2]) / 2])
    y0 = max(w[3] for w in labels) + 2
    y1 = min(w[1] for w in words if w[4] == "3.9.") - 3
    result = {}
    for i, word in enumerate(labels):
        crop = pymupdf.Rect(limits[i], y0, limits[i + 1], y1)
        pix = page.get_pixmap(matrix=pymupdf.Matrix(pixels_per_point, pixels_per_point),
                              colorspace=pymupdf.csGRAY,
                              alpha=False, clip=crop)
        gray = np.frombuffer(pix.samples, dtype=np.uint8).reshape(pix.height, pix.width)
        name = "Rectangle" if word[4] == "rectangle" else word[4]
        result[name] = normalized_ink(gray)
    return result


def ink_field_distance(a, b):
    """Symmetric mean nearest-ink-point distance over normalized drawing ink."""
    b_min = np.full(len(b), np.inf)
    a_sum = 0.0
    for start in range(0, len(a), 128):
        displacement = a[start:start + 128].astype(float)[:, None] - b
        squared = np.einsum("ijk,ijk->ij", displacement, displacement)
        b_min = np.minimum(b_min, squared.min(axis=0))
        a_sum += np.sqrt(squared.min(axis=1)).sum()
    return (a_sum / len(a) + np.sqrt(b_min).mean()) / 2


def nearest_ink_fields(ink_fields):
    neighbors = {}
    for shape, query in ink_fields.items():
        distances = {s: ink_field_distance(query, ink_fields[s]) for s in STUDY_SHAPES if s != shape}
        neighbors[shape] = {
            "nearest": [s for s, d in distances.items() if d == min(distances.values())],
            "distances": distances,
        }
    return neighbors


def direction(gap):
    # Nearest rounding of each group estimate allows gap uncertainty of one printed unit.
    return int(gap > 1) - int(gap < -1)


def agree(signs):
    signs = set(signs)
    return signs.pop() if len(signs) == 1 else 0


def transfer(training_gaps, groups, majority=False):
    by_group = [[direction(training_gaps[s][g]) for s in groups] for g in range(len(GROUPS))]
    if majority:
        return agree(int(sum(v) > 0) - int(sum(v) < 0) for v in by_group)
    return agree(item for v in by_group for item in v)


def outcome(prediction, gaps):
    if not prediction:
        return "abstained"
    signs = [prediction * direction(gap) for gap in gaps]
    if min(signs) < 0:
        return "one_or_both_profiles_lower"
    return "both_profiles_higher" if min(signs) > 0 else "unresolved"


def audit(samples, ratios, neighbors):
    folds, paired, details = {}, defaultdict(lambda: defaultdict(Counter)), []
    for shape, neighborhood in neighbors.items():
        train = [s for s in STUDY_SHAPES if s != shape]
        nearest = neighborhood["nearest"]
        same_ratio = [s for s in train if ratios[s] == ratios[shape]]
        counts = defaultdict(Counter)
        for (a, b), gaps in samples.items():
            training = {s: gaps[s] for s in train}
            predictions = {"nearest_ink_field": transfer(training, nearest),
                           "same_ratio_unanimity": transfer(training, same_ratio),
                           "all_other_shapes": transfer(training, train),
                           "majority": transfer(training, train, majority=True)}
            judged = {k: outcome(p, gaps[shape]) for k, p in predictions.items()}
            for key, result in judged.items():
                counts[key][result] += 1
            for control in ("same_ratio_unanimity", "majority"):
                comparison = paired[control]
                nearest_direction = predictions["nearest_ink_field"]
                control_direction = predictions[control]
                if nearest_direction and control_direction:
                    comparison["nearest_ink_field"][judged["nearest_ink_field"]] += 1
                    comparison["control"][judged[control]] += 1
                    agreement = "same" if nearest_direction == control_direction else "opposite"
                    comparison["direction_agreement"][agreement] += 1
                elif nearest_direction:
                    comparison["nearest_only"][judged["nearest_ink_field"]] += 1
                elif control_direction:
                    comparison["control_only"][judged[control]] += 1
                else:
                    comparison["both_abstained"]["count"] += 1
            details.append({"held": shape, "a": a, "b": b, "B_minus_A_in_1e-4": gaps[shape],
                            "direction_to_B": predictions})
        folds[shape] = {"nearest_ink_field": nearest, "counts": counts}
    return folds, paired, details


def blind_limits(samples, ratios):
    lower = coverage = decisive_lower = mixed = unresolved = 0
    reversals, consistent = [], []
    for (a, b), gaps in samples.items():
        sign = agree(direction(v) for row in gaps.values() for v in row)
        if sign:
            consistent.append({"a": a, "b": b, "direction_to_b": sign})
        for ratio in sorted(set(ratios.values())):
            group = {s: [direction(v) for v in row] for s, row in gaps.items() if ratios[s] == ratio}
            up = [s for s, signs in group.items() if min(signs) > 0]
            down = [s for s, signs in group.items() if max(signs) < 0]
            mixed += sum(min(v) < 0 < max(v) for v in group.values())
            unresolved += sum(0 in v for v in group.values())
            # A rule seeing only paints + printed ratio makes one decision for this whole class.
            lower += min(sum(min(v) < 0 for v in group.values()),
                         sum(max(v) > 0 for v in group.values()))
            decisive_lower += min(len(up), len(down))
            if len(up) == len(group) or len(down) == len(group):
                coverage += len(group)
            if up and down:
                reversals.append({"a": a, "b": b, "ratio": ratio, "both_higher_for_b": up,
                                  "both_higher_for_a": down})
    return {"forced_minimum_lower_profile_cases": lower, "conflicting_profiles": mixed,
            "minimum_errors_on_unanimous_profiles": decisive_lower, "rounding_unresolved": unresolved,
            "maximum_cases_with_both_profiles_higher_everywhere": coverage, "reversals": reversals,
            "same_direction_on_all_observed_shapes": consistent}


def main():
    import pymupdf

    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("pdf", type=Path)
    cli.add_argument("--exclude-ambiguous-paints", action="store_true",
                     help="restrict comparisons to pairs whose paint labels agree across the source")
    cli.add_argument("--details", action="store_true", help="include all held-out predictions and gaps")
    args = cli.parse_args()
    raw = args.pdf.read_bytes()
    if hashlib.sha256(raw).hexdigest() != PDF_SHA256:
        raise ValueError(
            f"Expected the official You 2012 thesis PDF from {PDF_SOURCE} "
            f"(record {SOURCE_RECORD}), SHA-256 {PDF_SHA256}"
        )
    with pymupdf.open(stream=raw, filetype="pdf") as document:
        rows, printed_palettes, ratios = read_observations(document)
        neighbors = {scale: nearest_ink_fields(printed_ink_fields(document[39], scale))
                     for scale in (REFERENCE_PIXELS_PER_POINT, SENSITIVITY_PIXELS_PER_POINT)}
    palettes = printed_palettes
    if args.exclude_ambiguous_paints:
        palettes = [p for p in printed_palettes if AMBIGUOUS_PAIR_PAINTS.isdisjoint(p)]
    samples = {(a, b): {s: [rows[s, g, b][1] - rows[s, g, a][1] for g in GROUPS] for s in STUDY_SHAPES}
               for a, b in combinations(palettes, 2) if sum(x != y for x, y in zip(a, b)) == 1}
    folds, paired, details = audit(samples, ratios, neighbors[REFERENCE_PIXELS_PER_POINT])
    sensitivity_folds, sensitivity_paired, _ = audit(samples, ratios, neighbors[SENSITIVITY_PIXELS_PER_POINT])
    report = {
        "source_record": SOURCE_RECORD,
        "pdf_source": PDF_SOURCE,
        "pdf_sha256": PDF_SHA256,
        "study_shapes": STUDY_SHAPES,
        "study_shape_count": len(STUDY_SHAPES),
        "distance_metric": "symmetric mean nearest-ink-point distance over normalized figure ink",
        "nearest_rule": "direction transferred from the nearest ink field",
        "same_ratio_rule": "unanimity across training shapes with the same printed area fraction",
        "all_other_shapes_rule": "unanimity across all other study shapes",
        "majority_rule": "per-group majority, requiring both group directions to agree",
        "printed_pairs": len(printed_palettes),
        "included_pairs": len(palettes),
        "ambiguous_pair_paints": sorted(AMBIGUOUS_PAIR_PAINTS),
        "single_slot_replacements": len(samples),
        "printed_fractions": ratios,
        "folds": folds,
        "paired_decisions": paired,
        "reference_pixels_per_pdf_point": REFERENCE_PIXELS_PER_POINT,
        "ink_neighborhoods_by_pixels_per_pdf_point": neighbors,
        "raster_sensitivity": {
            "pixels_per_pdf_point": SENSITIVITY_PIXELS_PER_POINT,
            "folds": sensitivity_folds,
            "paired_decisions": sensitivity_paired,
        },
        "shape_blind_bounds": blind_limits(samples, ratios),
    }
    if args.details:
        report["held_out_predictions"] = details
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
