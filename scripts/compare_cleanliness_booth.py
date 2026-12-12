"""Single-slot paint choices in You's physical viewing-booth experiment (2012)."""

import argparse
from collections import Counter, defaultdict
from decimal import Decimal
from fractions import Fraction
from hashlib import sha256
from itertools import combinations
import json
from pathlib import Path
import re

import pymupdf

from compare_cleanliness_matched_context import read_area_pairs
from compare_cleanliness_shapes import GROUPS, PDF_SHA256, agree, direction
from compare_cleanliness_studies import lcd_coordinates


PROFILES = ("English", "Korean", "Male", "Female")


def read_pairs(document, profiles=PROFILES):
    """Extract ordered pairs from the booth experiment, appendix pp. 62–63."""
    paints = {"R1080", "Y1030", "G2060", "R90B3050", "N7000"}  # Table 3.2
    rows = defaultdict(dict)
    section = None
    for page in document[78:80]:
        for line in page.get_text(sort=True).splitlines():
            fields = line.split()
            if re.match(r"^[1-5]\. ", line.strip()):
                section = fields[1]
            if fields[:2] != ["Rectangle", "Pair"] or section not in profiles:
                continue
            pair = tuple(fields[2:4])
            if pair == ("R1084", "N7004"):
                continue  # Appendix labels conflict with the roster in Table 3.2.
            if len(fields) != 15 or fields[4] != "0.500" or not set(pair) <= paints or section in rows[pair]:
                raise ValueError(f"Unexpected printed pair: {line}")
            rows[pair][section] = int(Decimal(fields[8]) * 10_000)  # fourth of ten scales
    if len(rows) != 9 or any(set(profile) != set(profiles) for profile in rows.values()):
        raise ValueError("Incomplete set of ordered booth pairs")
    return rows


def compare(rows):
    actions = defaultdict(dict)
    comparisons = []
    for left, right in combinations(sorted(rows), 2):
        changes = [i for i in range(2) if left[i] != right[i]]
        if len(changes) != 1:
            continue
        slot, = changes
        anchor = left[1 - slot]
        gaps = {group: rows[right][group] - rows[left][group] for group in PROFILES}
        actions[slot, left[slot], right[slot]][anchor] = gaps
        sign = agree(direction(gap) for gap in gaps.values())
        higher = {-1: left, 0: None, 1: right}[sign]
        comparisons.append({"from": left, "to": right, "gaps_in_printed_units": gaps, "higher_in_all_four_profiles": higher})

    transfers = []
    for (slot, first, second), by_anchor in actions.items():
        if len(by_anchor) < 2:
            continue
        for anchor, target in by_anchor.items():
            # Choose before reading this anchor. The later Korean session uses the same people.
            training = [gaps for other, gaps in by_anchor.items() if other != anchor]
            prediction = agree(direction(gaps["English"]) for gaps in training)
            guarded = agree(direction(gaps[group]) for gaps in training for group in PROFILES)
            observed = {g: direction(target[g]) for g in PROFILES}
            if not guarded:
                guarded_outcome = "abstains"
            elif all(guarded * obs == 1 for obs in observed.values()):
                guarded_outcome = "higher_in_all"
            elif any(guarded * obs == -1 for obs in observed.values()):
                guarded_outcome = "lower_in_some"
            else:
                guarded_outcome = "unresolved"
            transfers.append({
                "slot": ("A", "B")[slot], "change": [first, second], "held_anchor": anchor,
                "prediction_from_english": prediction, "prediction_from_all_profiles": guarded,
                "held_signs": observed, "all_profile_outcome": guarded_outcome,
            })
    sign_outcomes = {1: "agrees", -1: "reverses", 0: "unresolved"}
    return {
        "pdf_sha256": PDF_SHA256, "comparisons": comparisons, "transfers": transfers,
        "english_training_counts": {
            group: Counter(sign_outcomes[t["prediction_from_english"] * t["held_signs"][group]]
                           for t in transfers) for group in ("English", "Korean")
        },
        "all_profile_training_counts": Counter(t["all_profile_outcome"] for t in transfers),
    }


def display_transfer(booth, area, coordinates):
    """Match paint labels across media, retaining each actual printed order."""
    palettes = sorted({pair for pair, _, _ in area})
    ratios = sorted({ratio for _, ratio, _ in area})
    source = {}
    for palette in palettes:
        matches = [pair for pair in booth if set(pair) == set(palette)]
        if len(matches) != 1:
            raise ValueError(f"Cannot identify one booth palette for {palette}: {matches}")
        source[palette] = matches[0]

    mean_lightness = {p: sum(Decimal(str(coordinates[c][0])) for c in p) / 2 for p in palettes}
    by_ratio = defaultdict(Counter)
    including_pooled = defaultdict(Counter)
    comparisons = []
    for left, right in combinations(palettes, 2):
        gaps = {g: booth[source[right]][g] - booth[source[left]][g] for g in (*PROFILES, "Combined")}
        prediction = agree(direction(value) for value in gaps.values())
        lightness_gap = mean_lightness[right] - mean_lightness[left]
        observations = []
        for ratio in ratios:
            held = {g: area[right, ratio, g] - area[left, ratio, g] for g in (*GROUPS, "All")}
            signs = {prediction * direction(held[g]) for g in GROUPS}
            if not prediction:
                outcome = "abstains"
            elif signs == {1}:
                outcome = "both_higher"
            elif signs == {-1}:
                outcome = "both_lower"
            elif signs == {-1, 1}:
                outcome = "opposing_groups"
            else:
                outcome = "unresolved"
            by_ratio[str(ratio)][outcome] += 1
            # "All Observers" reuses the same people. It checks agreement
            # between published summaries without adding an independent vote.
            consensus = agree(direction(value) for value in held.values())
            joint = {1: "all_higher", -1: "all_lower", 0: "no_common_direction"}[prediction * consensus]
            if not prediction:
                joint = "abstains"
            including_pooled[str(ratio)][joint] += 1
            observations.append({"ratio": str(ratio), "lcd_gaps": held, "outcome": outcome,
                                 "including_pooled_outcome": joint})
        comparisons.append({"lcd_from": left, "lcd_to": right, "booth_from": source[left],
                            "booth_to": source[right], "booth_gaps": gaps,
                            "booth_direction": prediction,
                            "direction_from_printed_mean_lstar_at_half": int(lightness_gap > 0) - int(lightness_gap < 0),
                            "observations": observations})
    return {
        "ordered_pairs_in_common": sum(source[p] == p for p in palettes),
        "matched_paints_ignoring_slot_order": len(source),
        "group_gap_unit": "one ten-thousandth of the printed profile score",
        "lcd_changes_preserving_one_paint_in_its_slot": sum(
            sum(a != b for a, b in zip(left, right)) == 1 for left, right in combinations(palettes, 2)),
        "equal_area_mean_lstar": [{"lcd_pair": p, "mean": str(mean_lightness[p])} for p in palettes],
        "equal_area_counts": by_ratio[str(Fraction(1, 2))],
        "all_ratio_counts": sum(by_ratio.values(), Counter()),
        "counts_by_ratio": dict(by_ratio),
        "including_pooled_counts_by_ratio": dict(including_pooled),
        "including_pooled_counts": sum(including_pooled.values(), Counter()),
        "comparisons": comparisons,
    }


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("pdf", type=Path)
    data = cli.parse_args().pdf.read_bytes()
    if sha256(data).hexdigest() != PDF_SHA256:
        raise ValueError("Expected You's UNIST thesis")
    with pymupdf.open(stream=data, filetype="pdf") as doc:
        booth = read_pairs(doc, profiles=(*PROFILES, "Combined"))
        report = compare(booth)
        report["display_transfer"] = display_transfer(booth, read_area_pairs(doc, groups=(*GROUPS, "All")),
                                                      lcd_coordinates(doc))
        print(json.dumps(report, indent=2))
