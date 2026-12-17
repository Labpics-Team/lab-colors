"""Can single-colour ordinal ratings select a recolouring of a two-colour image?

Run with the You 2012 PDF, Python 3.11+, PyMuPDF and NumPy.
The two Jiang CSVs are read from a fixed public repository revision. That repository
has no declared data license. This script supports cited research analysis only.
No participant records, images or source data are written.
"""

import argparse
import csv
import hashlib
import io
import json
import math
import re
from collections import Counter, defaultdict
from fractions import Fraction
from itertools import accumulate, combinations, permutations
from pathlib import Path
from urllib.request import urlopen

from compare_cleanliness_shapes import (
    AMBIGUOUS_PAIR_PAINTS, GROUPS, PDF_SHA256, STUDY_SHAPES, agree, outcome, read_observations,
)
from extract_human_ratings import load, stimulus_join

# The upstream repository exposes these files but declares no license. Do not treat
# this exploratory analysis as clearance for product training or redistribution.
JIANG = ("https://raw.githubusercontent.com/Easy-Shu/Color_Preference_Analysis/"
         "2142f703f97c86fd7747f18e6a9f0eaee9a2bedf/")
JIANG_BLOBS = {
    "Solid_Color.csv": "cc3f54e67265a136e59b01f920b159989bc63e73",
    "Shirts_Encoding_utf_8_sig.csv": "916bf98e6358215bea7ce95d9bc5962b89989517",
}


def read_csv(filename, blob_sha1):
    with urlopen(JIANG + filename, timeout=30) as response:
        data = response.read()
    blob = b"blob " + str(len(data)).encode() + b"\0" + data
    if hashlib.sha1(blob).hexdigest() != blob_sha1:
        raise ValueError(f"Unexpected contents of {filename}")
    return list(csv.DictReader(io.StringIO(data.decode("utf-8-sig"))))


def shirt_source_rows():
    palette = read_csv("Solid_Color.csv", JIANG_BLOBS["Solid_Color.csv"])
    if [int(row["ID"]) for row in palette] != list(range(1, 42)):
        raise ValueError("Unexpected Jiang stimulus roster")
    responses = read_csv("Shirts_Encoding_utf_8_sig.csv", JIANG_BLOBS["Shirts_Encoding_utf_8_sig.csv"])
    return palette, responses


def shirts():
    palette, responses = shirt_source_rows()
    # Table2_Regression_Analysis.py joins Group to the zero-based palette row index.
    coordinates = {index: tuple(float(row[k]) for k in ("Lab_L", "a", "b"))
                   for index, row in enumerate(palette)}
    histograms = defaultdict(Counter)
    for row in responses:
        histograms[row["Gender"], int(row["Group"])][int(row["Dirty:Clean"])] += 1
    if (set(histograms) != {(group, i) for group in ("女", "男") for i in coordinates}
            or any(h.total() != 17 or not set(h) <= {-3, -2, -1, 1, 2, 3} for h in histograms.values())):
        raise ValueError("Unexpected Dirty:Clean observations")
    return coordinates, histograms


def shirt_pair(palette, responses, before, after):
    """Compare the archived marginal ratings and, conditionally, the linked rows."""
    if before == after or not all(0 <= g < len(palette) for g in (before, after)):
        raise ValueError("Expected two distinct zero-based Jiang Group values")
    profiles = defaultdict(lambda: defaultdict(list))
    for row in responses:
        profile = tuple(row[key] for key in ("Gender", "Age", "Figure", "Job"))
        profiles[int(row["Group"])][profile].append(int(row["Dirty:Clean"]))
    roster = {p: len(scores) for p, scores in profiles[before].items()}
    if (sum(roster.values()) != 34 or set(profiles) != set(range(len(palette)))
            or any({p: len(v) for p, v in group.items()} != roster for group in profiles.values())):
        raise ValueError("Inconsistent archive profile counts across Jiang stimuli")

    # The CSV has a row index but no participant identifier. It is enough to
    # track attainable counts; duplicate permutations still count as linkages.
    def counts(selected):
        outcomes = {(0, 0, 0)}
        for profile in selected:
            left, right = profiles[before][profile], profiles[after][profile]
            block = set()
            for perm in permutations(right):
                higher = sum(b > a for a, b in zip(left, perm))
                lower = sum(b < a for a, b in zip(left, perm))
                block.add((higher, len(left) - higher - lower, lower))
            outcomes = {tuple(x + y for x, y in zip(total, increment))
                        for total in outcomes for increment in block}
        return sorted(outcomes)

    def sign_p(outcome):
        higher, _, lower = outcome
        n = higher + lower
        tail = sum(math.comb(n, k) for k in range(min(higher, lower) + 1))
        return min(1, 2 * tail / 2**n)

    def stimulus(group):
        row = palette[group]
        scores = Counter(score for values in profiles[group].values() for score in values)
        return {"group": group, "id": int(row["ID"]), "source_rgb": [float(row[k]) for k in "RGB"],
                "score_counts": dict(sorted(scores.items()))}

    outcomes = counts(roster)
    p = max(map(sign_p, outcomes))
    family = math.comb(len(palette), 2)
    left, right = stimulus(before), stimulus(after)
    # At most as many low-rated left rows can stay low as there are low right
    # rows. All excess rows must increase for every possible bijection.
    thresholds = sorted(left["score_counts"].keys() | right["score_counts"].keys())
    excess = accumulate(left["score_counts"].get(t, 0) - right["score_counts"].get(t, 0)
                        for t in thresholds)
    return {
        "before": left, "after": right,
        "archive_age_counts_per_stimulus": Counter(row["Age"] for row in responses if int(row["Group"]) == before),
        "paper_panel": "Section 3.5 reports ages 18–33; its panel is not identified with the archive.",
        "strict_increases_lower_bound_any_linkage": max(excess),
        "conditional_on_stable_profile_fields": {
            "fields": ["Gender", "Age", "Figure", "Job"],
            "compatible_linkages": math.prod(math.factorial(n) for n in roster.values()),
            "higher_equal_lower": outcomes,
            "by_gender": {name: counts(p for p in roster if p[0] == g)
                          for name, g in (("female", "女"), ("male", "男"))},
            "sign_test_assumptions": "Independent people, equally likely directions among non-ties under the null.",
            "worst_two_sided_sign_p": p,
            "dirty_clean_unordered_pairs": family, "bonferroni_upper_p": min(1, family * p),
        },
    }


def patches():
    def xyz(x, y, luminance):
        return x * luminance / y, luminance, (1 - x - y) * luminance / y

    # Sato & Inoue, Methods: measured display white (x, y, cd/m²).
    white = xyz(0.31, 0.32, 99.93)
    delta = 6 / 29

    def lab_component(t):
        return t ** (1 / 3) if t > delta ** 3 else t / (3 * delta ** 2) + 4 / 29

    coordinates = {}
    for row in sorted(stimulus_join(), key=lambda row: row["raw_stimulus_id"]):
        tokens = row["xyY_decimal_tokens"]
        stimulus = xyz(*(float(tokens[key]) for key in ("x", "y", "Y")))
        x, y, z = (lab_component(v / w) for v, w in zip(stimulus, white))
        coordinates[row["raw_stimulus_id"]] = 116 * y - 16, 500 * (x - y), 200 * (y - z)
    histograms = defaultdict(Counter)
    for response in load():
        if response.scale == "cleanliness":
            # Reverse the dirty-increasing scale. Every observer has exactly two sessions.
            histograms[response.cohort, response.stimulus][-response.centipoints] += 1
    return coordinates, histograms


def lcd_coordinates(document):
    # Tables 3.4 and 3.6, printed pp. 19 and 21. Columns: XYZ, xy, Lab, Ch.
    paint = re.compile(r"(R90B\s*3050|[RYG]\d{4}|N\d+|\d+(?:YR|BG|PB|R|Y|P)\s*\d+/\d+)\s*$")
    coordinates = {}
    for page in (35, 37):
        for line in document[page].get_text(sort=True).splitlines():
            fields = line.split()
            if len(fields) < 11:
                continue
            label = paint.search(" ".join(fields[:-10]))
            if label is not None:
                coordinates[label[1].replace(" ", "")] = tuple(map(float, fields[-5:-2]))
    if len(coordinates) != 15:
        raise ValueError("Unexpected LCD coordinate table")
    return coordinates


def observations(document):
    area = {}
    group = None
    for page in document[80:82]:
        for line in page.get_text(sort=True).splitlines():
            fields = line.split()
            if fields[-1:] == ["Observers"]:
                group = fields[-2]
            if group not in GROUPS or fields[:2] != ["Rectangle", "Pair"]:
                continue
            a, b, ratio = fields[2:5]
            if (a, b) == ("G2060", "R1080"):
                continue  # The area article and the thesis disagree on these slot labels.
            key = group, (a, b), Fraction(ratio)
            if key in area:
                raise ValueError("Duplicate area observation")
            area[key] = int(Fraction(fields[8]) * 10_000)

    cases = []
    for ratio in sorted({r for _, _, r in area}):
        for a, b in combinations(sorted({p for _, p, _ in area}), 2):
            gaps = [area[g, b, ratio] - area[g, a, ratio] for g in GROUPS]
            cases.append(("area", "Rectangle", ratio, a, b, gaps))

    rows, pairs, ratios = read_observations(document)
    pairs = [p for p in pairs if AMBIGUOUS_PAIR_PAINTS.isdisjoint(p)]
    for shape in STUDY_SHAPES:
        for a, b in combinations(pairs, 2):
            if sum(x != y for x, y in zip(a, b)) == 1:
                gaps = [rows[shape, g, b][1] - rows[shape, g, a][1] for g in GROUPS]
                cases.append(("garment", shape, Fraction(ratios[shape]), a, b, gaps))
    if len(area) != 42 or Counter(c[0] for c in cases) != {"area": 21, "garment": 54}:
        raise ValueError("Incomplete target comparisons")
    return cases


def nearest_samples(source, target):
    coords, histograms = source
    matches = {}
    for label, lab in target.items():
        nearest, second = sorted((math.dist(lab, v), i) for i, v in coords.items())[:2]
        if nearest[0] == second[0]:
            raise ValueError(f"Ambiguous nearest sample for {label}")
        matches[label] = {"id": nearest[1], "delta_e_ab": nearest[0]}
    groups = [{label: histograms[g, m["id"]] for label, m in matches.items()}
              for g in sorted({group for group, _ in histograms})]
    return matches, groups


def empirical_order(group, a, b, ratio):
    """+1 if the low tail of B is everywhere <= A and somewhere strictly lower."""
    first = ratio.numerator
    second = ratio.denominator - first
    difference = Counter()
    distributions = [group[paint] for paint in (*a, *b)]
    if len({h.total() for h in distributions}) != 1:
        raise ValueError("Different observation counts within a source cohort")
    for weight, h in zip((first, second, -first, -second), distributions):
        for score, count in h.items():
            difference[score] += weight * count
    tails = list(accumulate(difference[score] for score in sorted(difference)))
    return int(min(tails) >= 0 and max(tails) > 0) - int(max(tails) <= 0 and min(tails) < 0)


def evaluate(cases, target, sources, details):
    matches, groups = {}, {}
    for study, source in sources.items():
        matches[study], groups[study] = nearest_samples(source, target)
    counts = defaultdict(lambda: defaultdict(Counter))
    shared = defaultdict(lambda: defaultdict(Counter))
    records = []
    for experiment, shape, ratio, a, b, gaps in cases:
        def compare(cohorts, fraction):
            return agree(empirical_order(g, a, b, fraction) for g in cohorts)

        predictions = {s: compare(cohorts, ratio) for s, cohorts in groups.items()}
        predictions["both_studies"] = agree(predictions.values())
        predictions["equal_areas"] = agree(compare(cohorts, Fraction(1, 2)) for cohorts in groups.values())
        lightness = sum(weight * (target[y][0] - target[x][0])
                        for weight, x, y in zip((ratio, 1 - ratio), a, b))
        predictions["area_weighted_L"] = int(lightness > 0) - int(lightness < 0)
        for method, sign in predictions.items():
            result = outcome(sign, gaps)
            counts[experiment][method][result] += 1
            if sign and predictions["both_studies"]:
                shared[experiment][method][result] += 1
        if details:
            records.append({"experiment": experiment, "shape": shape, "area_A": str(ratio),
                            "a": a, "b": b, "direction_to_b": predictions,
                            "male_female_gaps_in_1e-4": gaps})
    report = {"counts": counts, "on_common_choices_of_both_studies": shared}
    if details:
        report.update(matches=matches, comparisons=records)
    return report


def main():
    import pymupdf

    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("pdf", type=Path, nargs="?")
    cli.add_argument("--jiang-pair", nargs=2, type=int, metavar=("BEFORE", "AFTER"),
                     help="compare two original shirt Group values (0–40) on Dirty:Clean")
    cli.add_argument("--details", action="store_true", help="include each prediction and nearest sample")
    args = cli.parse_args()
    if args.jiang_pair is not None:
        if args.pdf is not None or args.details:
            cli.error("--jiang-pair is a separate comparison without a You PDF or --details")
        before, after = args.jiang_pair
        if before == after or not all(0 <= g <= 40 for g in (before, after)):
            cli.error("expected two distinct Jiang Group values (0–40)")
        print(json.dumps(shirt_pair(*shirt_source_rows(), before, after), indent=2))
        return
    if args.pdf is None:
        cli.error("provide the You dissertation PDF or use --jiang-pair")
    data = args.pdf.read_bytes()
    if hashlib.sha256(data).hexdigest() != PDF_SHA256:
        cli.error("expected the You 2012 dissertation from UNIST")
    with pymupdf.open(stream=data, filetype="pdf") as document:
        target = lcd_coordinates(document)
        cases = observations(document)
    swapped = dict(target)
    swapped["5YR6/4"], swapped["5YR9/2"] = target["5YR9/2"], target["5YR6/4"]
    sources = {"Jiang": shirts(), "Sato": patches()}
    print(json.dumps({k: evaluate(cases, t, sources, args.details)
                      for k, t in (("as_printed", target), ("beige_rows_swapped", swapped))}, indent=2))


if __name__ == "__main__":
    main()
