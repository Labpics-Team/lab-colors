"""Replay choices in Han, Appendix 2, pp. 101–102, and inspect the illustrated grids.

Usage: python scripts/compare_cleanliness_checks.py path/to/Han-thesis.pdf
Requires PyMuPDF, NumPy and Pillow. No participant records or figures are copied.
"""
import hashlib
import json
import math
from collections import Counter
from io import BytesIO
from itertools import combinations
from pathlib import Path
import sys

import numpy as np
from PIL import Image
import pymupdf

# Rows: 5R, 5Y, 5G, 5B, 5P. Columns: solid, low- and high-contrast grid.
# Printed means ×10. The lower category is clean, clear or liked respectively.
RATINGS = {
    "clean": ((37, 46, 46), (38, 48, 46), (32, 33, 36), (23, 28, 41), (31, 38, 41)),
    "clear": ((38, 53, 48), (43, 51, 50), (30, 34, 45), (27, 33, 47), (34, 38, 42)),
    "like": ((32, 31, 46), (32, 40, 42), (33, 33, 48), (23, 31, 47), (24, 28, 45)),
}


def directions(scales, i, j, grid):
    # A 0.1 difference can touch after outward ±0.05 rounding of each mean.
    gaps = (RATINGS[scale][i][grid] - RATINGS[scale][j][grid] for scale in scales)
    return {(gap > 1) - (gap < -1) for gap in gaps}


def compare(scales):
    supported = 0
    transfers = Counter()
    for i, j in combinations(range(5), 2):
        for grid in (1, 2):
            observed = directions(scales, i, j, grid)
            if len(observed) != 1 or 0 in observed:
                transfers["abstain"] += 1
                continue
            supported += 1
            other = directions(scales, i, j, 3 - grid)
            if observed == other:
                transfers["confirmed"] += 1
            elif -next(iter(observed)) in other:
                transfers["worse_on_at_least_one_scale"] += 1
            else:
                transfers["unresolved_by_rounding"] += 1
    return {"measured_choices": supported, "when_used_on_other_grid": transfers}


def inspect_illustration(thesis):
    # The graphs and display figure are JPEGs; PDF metadata can differ per download.
    images = {}
    with pymupdf.open(thesis) as document:
        for page, digest in (
            (45, "57f3c5151e87e907cd11489a84e997923ac0f30f85f3ed0563d5a01866888dc5"),
            (114, "85ca80fab0e1540a9bb0de407ad443487365ad7b9dc0f336cd51a95e9302c0c8"),
            (115, "29a509acd592271e904a5b3806922b0f1ac4146c80a241758f22a33630658ae8"),
        ):
            for entry in document[page].get_images():
                encoded = document.extract_image(entry[0])["image"]
                if hashlib.sha256(encoded).hexdigest() == digest:
                    images[page] = encoded
                    break
            else:
                raise ValueError(f"expected Han's published figure on PDF page {page + 1}")
    pixels = np.asarray(Image.open(BytesIO(images[45])).convert("RGB"))
    rows = (350, 765, 1180, 1590, 2000)
    result = {}
    # Interior 360-pixel scanline in each ~376-pixel figure tile, without white borders.
    for x, condition in ((1171, "low"), (1582, "high")):
        crossings = []
        for y in rows:
            total = pixels[y, x + 8:x + 368].astype(int).sum(axis=1)
            crossings.append(int(np.count_nonzero(np.diff(total > np.median(total)))))
        result[condition] = crossings
    side_cm = 2 * 60 * math.tan(math.radians(10 / 2))
    return {"middle_360px_transitions": result, "nominal_10deg_side_cm_at_60cm": side_cm,
            "reported_full_width_cycles": [side_cm * density for density in (4.4, 5.3)]}


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    illustration = inspect_illustration(Path(sys.argv[1]))
    groups = (("clean",), ("clean", "clear"), ("clean", "clear", "like"))
    print(json.dumps({"choices_from_20_pattern_comparisons": {
        "+".join(group): compare(group) for group in groups
    }, "printed_figure": illustration}, indent=2))
