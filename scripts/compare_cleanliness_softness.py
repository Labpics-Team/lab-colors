"""Check a shared paint change against You's printed Clean–Dirty and Hard–Soft ratings."""
import argparse
import hashlib
import json
from collections import Counter, defaultdict
from itertools import combinations
from pathlib import Path

import pymupdf

from compare_cleanliness_matched_context import read_shape_singles
from compare_cleanliness_shapes import (
    AMBIGUOUS_PAIR_PAINTS, GROUPS, PDF_SHA256, STUDY_SHAPES, agree, direction, read_observations,
)


def changes(scores, shape, before, after):
    return [tuple(b - a for a, b in zip(scores[shape, group, before], scores[shape, group, after]))
            for group in GROUPS]


def preferred_end(deltas):
    return agree(sign for clean, hard in deltas for sign in (direction(clean), -direction(hard)))


def result(chosen, deltas):
    if not chosen:
        return "keep"
    if any(chosen * direction(clean) < 0 for clean, _ in deltas):
        return "cleanliness_decreased"
    if any(chosen * direction(hard) > 0 for _, hard in deltas):
        return "hardness_increased"
    return "both_improved" if chosen == preferred_end(deltas) else "rounding_unresolved"


def compare(palettes, fields, singles, ratios):
    counts = defaultdict(Counter)
    shared = Counter()
    shared_from_given_paint = Counter()
    comparisons = []
    for before, after in combinations(palettes, 2):
        changed = [(a, b) for a, b in zip(before, after) if a != b]
        if len(changed) != 1:
            continue
        observed = {s: changes(fields, s, before, after) for s in STUDY_SHAPES}
        measured = {s: preferred_end(deltas) for s, deltas in observed.items()}
        for s, deltas in observed.items():
            others = [t for t in STUDY_SHAPES if t != s]
            single = changes(singles, s, *changed[0])
            choices = {
                "keep": 0,
                "known_field_clean_only": agree(direction(clean) for clean, _ in deltas),
                "known_field_both": measured[s],
                "single_paint_same_shape": preferred_end(single),
                "other_shapes_same_area": agree(measured[t] for t in others if ratios[t] == ratios[s]),
                "all_other_shapes": agree(measured[t] for t in others),
            }
            for method, chosen in choices.items():
                counts[method][result(chosen, deltas)] += 1
            comparisons.append({"before": before, "after": after, "shape": s, "fraction_a": ratios[s],
                                "pair_clean_hard": deltas, "single_clean_hard": single, "choices": choices})
        for s, t in combinations(STUDY_SHAPES, 2):
            if measured[s] and measured[s] == measured[t]:
                shared["common_change"] += 1
            elif measured[s] or measured[t]:
                shared["independent_only"] += 1
            else:
                shared["keep_both"] += 1
            for move in (1, -1):
                allowed = int(measured[s] == move) + int(measured[t] == move)
                shared_from_given_paint[("keep_both", "independent_only", "common_change")[allowed]] += 1
    return {"methods": counts, "two_uses": shared, "two_uses_from_given_paint": shared_from_given_paint,
            "comparisons": comparisons}


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("pdf", type=Path)
    cli.add_argument("--details", action="store_true", help="include per-group deltas in units of 0.0001")
    args = cli.parse_args()
    source = args.pdf.read_bytes()
    if hashlib.sha256(source).hexdigest() != PDF_SHA256:
        cli.error("unexpected You 2012 thesis PDF")
    with pymupdf.open(stream=source, filetype="pdf") as doc:
        clean, palettes, ratios = read_observations(doc)
        hard, _, _ = read_observations(doc, scale_index=5)
        single_clean = read_shape_singles(doc)
        single_hard = read_shape_singles(doc, scale_index=5)
    fields = {key: (value[1], hard[key][1]) for key, value in clean.items()}
    singles = {key: (value, single_hard[key]) for key, value in single_clean.items()}
    strict = [p for p in palettes if AMBIGUOUS_PAIR_PAINTS.isdisjoint(p)]
    report = {}
    for label, selected in (("strict", strict),
                            ("without_disputed_beige", [p for p in strict if {"5YR6/4", "5YR9/2"}.isdisjoint(p)])):
        report[label] = compare(selected, fields, singles, ratios)
        if not args.details:
            del report[label]["comparisons"]
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
