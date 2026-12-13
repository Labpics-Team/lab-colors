"""Can a local paint change recover an authored visual character after a change of shape?

Use You's printed Clean–Dirty and Hard–Soft category values. The author keeps
one paint in its original slot. We never compare magnitudes across the two scales.
"""
import argparse
import hashlib
import json
from collections import Counter
from fractions import Fraction
from itertools import combinations, permutations
from pathlib import Path

import pymupdf

from compare_cleanliness_matched_context import read_shape_singles
from compare_cleanliness_shapes import (
    AMBIGUOUS_PAIR_PAINTS, GROUPS, PDF_SHA256, STUDY_SHAPES, read_observations,
)


def reference_order(ordinary_minus_reference, proposed_minus_reference):
    # Each difference of independently rounded readings can be wrong by one
    # last printed unit. Strict separation also keeps an overshoot out.
    movement = ordinary_minus_reference - proposed_minus_reference
    if ((proposed_minus_reference > 1 and movement > 1)
            or (proposed_minus_reference < -1 and movement < -1)):
        return "strictly_toward"
    if ((proposed_minus_reference > 1 and movement < -1)
            or (proposed_minus_reference < -1 and movement > 1)):
        return "outside_interval"
    return "unresolved"


def improve(clean_delta, ordinary_minus_reference, proposed_minus_reference):
    return clean_delta > 1 and reference_order(ordinary_minus_reference, proposed_minus_reference) == "strictly_toward"


def accepts_transport(clean_delta, hard_delta, ordinary_minus_reference, weight=1):
    # Both the baseline-reference difference and the transported paint change
    # have two rounding errors. The sum may be wrong by two last units.
    remaining = ordinary_minus_reference + weight * hard_delta
    return clean_delta > 1 and ((hard_delta < -1 and remaining > 1 + weight)
                                or (hard_delta > 1 and remaining < -1 - weight))


def compare(rows, palettes, singles, ratios, extra_traits):
    counts = {name: Counter() for name in (
        "keep", "clean_only_measured", "clean_and_soften_measured", "measured",
        "other_shapes", "other_shapes_with_measured_baseline", "single_paint_with_measured_baseline",
    )}
    reference_sensitive = Counter()
    additional = {name: Counter() for name in extra_traits}
    details = []
    for a, b in combinations(palettes, 2):
        if sum(left != right for left, right in zip(a, b)) != 1:
            continue
        for before, after in ((a, b), (b, a)):
            slot = 0 if before[0] != after[0] else 1
            for ref, target in permutations(STUDY_SHAPES, 2):
                def gaps(shape, group):
                    clean, hard = rows[shape, group, before]
                    new_clean, new_hard = rows[shape, group, after]
                    reference_hard = rows[ref, group, before][1]
                    return new_clean - clean, hard - reference_hard, new_hard - reference_hard

                target_gaps = [gaps(target, g) for g in GROUPS]
                eligible = all(improve(*values) for values in target_gaps)
                extra = {}
                if eligible:
                    sign = [h1 > h0 for _, h0, h1 in target_gaps]
                    reference_sensitive["both_harder" if all(sign) else
                                        "both_softer" if not any(sign) else "directions_differ"] += 1
                    for name, scores in extra_traits.items():
                        orders = [reference_order(
                            scores[target, g, before][1] - scores[ref, g, before][1],
                            scores[target, g, after][1] - scores[ref, g, before][1],
                        ) for g in GROUPS]
                        if "outside_interval" in orders:
                            result = "outside_interval"
                        elif all(order == "strictly_toward" for order in orders):
                            result = "strictly_toward"
                        else:
                            result = "unresolved"
                        extra[name] = result
                        additional[name][result] += 1

                # Fully blind: outside the target and the author's original
                # shape, is this replacement desirable on every known shape?
                others = [s for s in STUDY_SHAPES if s not in (ref, target)]
                blind = all(improve(*gaps(s, g)) for s in others for g in GROUPS)
                # Partially observed: measure only the unmodified appearance at
                # target. Use every available paint shift from OTHER shapes.
                partial = all(accepts_transport(
                    rows[s, g, after][0] - rows[s, g, before][0],
                    rows[s, g, after][1] - rows[s, g, before][1],
                    rows[target, g, before][1] - rows[ref, g, before][1],
                ) for s in STUDY_SHAPES if s != target for g in GROUPS)
                fraction = Fraction(ratios[target])
                weight = fraction if slot == 0 else 1 - fraction
                single = all(accepts_transport(
                    singles[target, g, after[slot]][0] - singles[target, g, before[slot]][0],
                    singles[target, g, after[slot]][1] - singles[target, g, before[slot]][1],
                    rows[target, g, before][1] - rows[ref, g, before][1], weight,
                ) for g in GROUPS)
                decisions = {
                    "keep": False,
                    "clean_only_measured": all(c > 1 for c, _, _ in target_gaps),
                    "clean_and_soften_measured": all(c > 1 and h0-h1 > 1 for c, h0, h1 in target_gaps),
                    "measured": eligible,
                    "other_shapes": blind,
                    "other_shapes_with_measured_baseline": partial,
                    "single_paint_with_measured_baseline": single,
                }
                if eligible:
                    observed = "restored_toward_reference"
                elif any(c < -1 for c, _, _ in target_gaps):
                    observed = "lower_clean_rating"
                elif any(reference_order(h0, h1) == "outside_interval" for _, h0, h1 in target_gaps):
                    observed = "outside_reference_interval"
                else:
                    observed = "unresolved"
                for name, choose in decisions.items():
                    counts[name][observed if choose else "kept"] += 1
                details.append({"from": before, "to": after, "reference": ref, "shape": target,
                                "clean_delta_hard_before_after_relative": target_gaps,
                                "additional_traits_on_selected": extra, "choices": decisions})
    return {"methods": counts, "selected_movements": reference_sensitive,
            "additional_traits_on_selected": additional, "cases": details}


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("pdf", type=Path)
    cli.add_argument("--details", action="store_true", help="include each shape, group and actual decision")
    args = cli.parse_args()
    pdf = args.pdf.read_bytes()
    if hashlib.sha256(pdf).hexdigest() != PDF_SHA256:
        cli.error("unexpected You 2012 thesis PDF")
    with pymupdf.open(stream=pdf, filetype="pdf") as doc:
        clean, palettes, ratios = read_observations(doc)
        hard, _, _ = read_observations(doc, scale_index=5)
        extra_traits = {name: read_observations(doc, scale_index=index)[0]
                       for name, index in (("warm_cool", 0), ("fresh_stale", 7))}
        single_clean = read_shape_singles(doc)
        single_hard = read_shape_singles(doc, scale_index=5)
    fields = {key: (value[1], hard[key][1]) for key, value in clean.items()}
    singles = {key: (value, single_hard[key]) for key, value in single_clean.items()}
    strict = [p for p in palettes if AMBIGUOUS_PAIR_PAINTS.isdisjoint(p)]
    report = {}
    for label, selected in (("strict", strict),
                            ("without_disputed_beige", [p for p in strict if {"5YR6/4", "5YR9/2"}.isdisjoint(p)])):
        report[label] = compare(fields, selected, singles, ratios, extra_traits)
        if not args.details:
            del report[label]["cases"]
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
