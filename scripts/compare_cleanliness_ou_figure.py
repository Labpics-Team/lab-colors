"""Which single-paint choices survive the unlabelled pair markers in You (2012), Fig. 4.9?"""

import argparse
from collections import Counter
from hashlib import sha256
from itertools import combinations
import json
from pathlib import Path

import pymupdf

from compare_cleanliness_booth import PROFILES, read_pairs
from compare_cleanliness_shapes import PDF_SHA256


CLEAN = 3  # fourth adjective in Appendix pp. 62–63 and Fig. 4.9
PRINTED_HALF_UNIT = 0.00005


def extract(document):
    page = document[48]  # printed p. 32, all ten panels and the single/pair symbol key
    drawings = page.get_drawings()
    frames = [d["rect"] for d in drawings if d["fill"] == (1., 1., 1.)
              and 112 < d["rect"].width < 120 and 112 < d["rect"].height < 120]
    frames.sort(key=lambda r: (round(r.y0), r.x0))
    symbols = [[d["rect"] for d in drawings if box.contains(d["rect"]) and
                3 < d["rect"].width < 5 and 3 < d["rect"].height < 5 and
                len(d["items"]) in (16, 18)] for box in frames]
    if len(frames) != 10 or any(len(panel) != 10 for panel in symbols):
        raise ValueError("Expected ten panels with ten outlined pair symbols each")
    frame = frames[CLEAN]
    # The grey vertical axis is the thickness used for the registration sensitivity below.
    axis, = [d["rect"] for d in drawings if 0 < d["rect"].width < 1 and
             abs(d["rect"].height - frame.height) < 1 and
             abs(d["rect"].x0 - (frame.x0 + frame.x1) / 2) < 1 and
             abs(d["rect"].y0 - frame.y0) < 1]
    combined = {}
    appendix = document[78].get_text(sort=True).split("3. Combined", 1)[1]
    for line in appendix.splitlines():
        f = line.split()
        if f[:2] == ["Rectangle", "Pair"]:
            if len(f) != 15 or f[4] != "0.500":
                raise ValueError(f"Unexpected published pair row: {line}")
            combined[tuple(f[2:4])] = [float(score) for score in f[5:]]
    profiles = read_pairs(document)
    if set(combined) != set(profiles) | {("R1084", "N7004")}:
        raise ValueError("Expected the nine matching pairs and the inconsistent pair label")
    return frames, symbols, axis.width, combined, profiles


def x_matches(box, marker, rating, extra):
    # [-5,5] on the printed scale. Either rounded endpoint may overlap the expanded glyph.
    x = box.x0 + (rating + 5) * box.width / 10
    radius = extra + PRINTED_HALF_UNIT * box.width / 10
    return marker.x0 - radius <= x <= marker.x1 + radius


def bijections(options):
    # Use all ten rows, including the unmatched printed label as a nuisance stimulus.
    order = sorted(options, key=lambda pair: len(options[pair]))

    def visit(mapping, used):
        if len(mapping) == len(order):
            yield mapping
        else:
            pair = order[len(mapping)]
            for index in options[pair]:
                if index not in used:
                    yield from visit({**mapping, pair: index}, used | {index})

    return visit({}, set())


def alternatives(combined, panel, frame, extra):
    return {pair: [i for i, marker in enumerate(panel) if x_matches(frame, marker, row[CLEAN], extra)]
            for pair, row in combined.items()}


def other_scales(frames, symbols, combined):
    # This diagnostic alone assumes the graphic objects retain their order across panels.
    controls = [c for c in range(len(frames)) if c != CLEAN]
    matches = [[pair for pair, row in combined.items() if sum(
        x_matches(frames[c], symbols[c][i], row[c], 0) for c in controls) >= len(controls) - 1]
        for i in range(len(combined))]
    if any(len(candidates) != 1 for candidates in matches) or set(p[0] for p in matches) != set(combined):
        return [], None
    mapping = {p[0]: i for i, p in enumerate(matches)}
    supporting = [c for c in controls if all(x_matches(frames[c], symbols[c][i], combined[p][c], 0)
                                              for p, i in mapping.items())]
    if any(not x_matches(frames[CLEAN], symbols[CLEAN][i], combined[p][CLEAN], 0) for p, i in mapping.items()):
        return supporting, None
    return supporting, mapping


def compare(assignments, panel, profiles, axis_width, lightness, details):
    changes = [(a, b) for a, b in combinations(profiles, 2) if sum(x != y for x, y in zip(a, b)) == 1]
    possible = {change: set() for change in changes}
    count = 0
    for assignment in assignments:
        count += 1
        for a, b in changes:
            possible[a, b].add((assignment[a], assignment[b]))
    if not count:
        raise ValueError("No assignment is consistent with all ten rows")
    scores = {name: Counter() for name in ("corresponding", "disjoint", "lightness_all", "lightness_on_corresponding")}
    rows = []
    for (a, b), alternatives in possible.items():
        pairs = [(panel[i], panel[j]) for i, j in alternatives]
        # Positive means a is above b. Top and bottom bound every common relative position
        # on two copies of the same pair symbol, including their centres. The second test
        # permits two entirely unrelated vertical positions within the printed contours.
        common = [gap for x, y in pairs for gap in (y.y0 - x.y0, y.y1 - x.y1)]
        entire = [gap for x, y in pairs for gap in (y.y0 - x.y1, y.y1 - x.y0)]
        by_rule = {}
        for rule, gaps, margin in (("corresponding", common, axis_width), ("disjoint", entire, 0)):
            by_rule[rule] = int(min(gaps) > margin) - int(max(gaps) < -margin)
        light_gap = sum(lightness[c] for c in a) - sum(lightness[c] for c in b)
        by_rule["lightness_all"] = int(light_gap > 0) - int(light_gap < 0)
        by_rule["lightness_on_corresponding"] = by_rule["lightness_all"] if by_rule["corresponding"] else 0
        deltas = [profiles[a][g] - profiles[b][g] for g in PROFILES]
        for rule, prediction in by_rule.items():
            oriented = [prediction * d for d in deltas]
            if not prediction:
                outcome = "abstained"
            elif min(oriented) > 1:
                outcome = "higher_in_all"
            elif min(oriented) < -1:
                outcome = "lower_in_some"
            else:
                outcome = "unresolved"
            scores[rule][outcome] += 1
        if details:
            rows.append({"a": a, "b": b, "a_minus_b_sign": by_rule, "common_anchor_pdf_points": [min(common), max(common)],
                         "full_contours_pdf_points": [min(entire), max(entire)], "you_gaps_1e4": dict(zip(PROFILES, deltas))})
    return {"bijections": count, "outcomes": scores, **({"changes": rows} if details else {})}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pdf", type=Path)
    parser.add_argument("--details", action="store_true")
    args = parser.parse_args()
    data = args.pdf.read_bytes()
    if sha256(data).hexdigest() != PDF_SHA256:
        raise ValueError("Expected the UNIST edition of You (2012)")
    with pymupdf.open(stream=data, filetype="pdf") as document:
        frames, symbols, width, combined, profiles = extract(document)
    # You's measured L* from Table 3.2. Area is 1:1 and only one slot changes.
    lightness = {"R1080": 41.80, "Y1030": 85.08, "G2060": 60.66, "R90B3050": 48.68, "N7000": 44.10}
    frame, panel = frames[CLEAN], symbols[CLEAN]
    supporting, shared_order = other_scales(frames, symbols, combined)
    results = {}
    for pad in (0, width, 1, 2, 4, 6):
        assignments = bijections(alternatives(combined, panel, frame, pad))
        results[f"{pad:.4f}"] = compare(assignments, panel, profiles, width, lightness, args.details)
    conditional = None
    if shared_order is not None:
        conditional = compare([shared_order], panel, profiles, width, lightness, args.details)
        if args.details:
            conditional["pair_at_graphic_index"] = [list(p) for p in sorted(shared_order, key=shared_order.get)]
    print(json.dumps({
        "pdf_sha256": PDF_SHA256, "axis_width_pt": width,
        "plot_height_pt_for_ten_units": frame.height, "pair_glyph_height_pt": [min(r.height for r in panel), max(r.height for r in panel)],
        "horizontal_extra_pt": results, "non_clean_scales_matching_shared_order_1_based": [i + 1 for i in supporting],
        "conditional_on_common_object_order": conditional,
    }, indent=2))


if __name__ == "__main__":
    main()
