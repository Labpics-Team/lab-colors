"""Сравните полные изображения BeauVis по прямому пункту clean в авторском EFA CSV."""

import argparse
import csv
from fractions import Fraction
import hashlib
import io
from itertools import permutations
from pathlib import Path

from extract_human_ratings import proportion_interval


SOURCE_SHA256 = "a63f083aaa1c7c95eecb9e8b24e9e4e457cf1051eca370f2217eebda54d49cef"


def compare(source):
    if hashlib.sha256(source).hexdigest() != SOURCE_SHA256:
        raise ValueError("Expected the original BeauVis EFA-ValidatedSurveyResults+Demographics.csv")
    rows = list(csv.DictReader(io.StringIO(source.decode("utf-8-sig"))))
    images = [f"vis{i:02}" for i in range(1, 16)]
    thresholds = range(2, 8)
    bounds = {}
    observed = {}
    alpha = Fraction(1, 20 * len(images) * len(thresholds))
    for image in images:
        ratings = [Fraction(row[f"{image}[clean]"]) for row in rows if row[f"{image}[clean]"]]
        counts = {k: sum(r >= k for r in ratings) for k in thresholds}
        observed[image] = [Fraction(n, len(ratings)) for n in counts.values()]
        bounds[image] = [proportion_interval(n, len(ratings), alpha) for n in counts.values()]

    for a, b in permutations(images, 2):
        points = list(zip(observed[a], observed[b]))
        if all(x >= y for x, y in points) and any(x > y for x, y in points):
            supported = all(low > high for (low, _), (_, high) in zip(bounds[a], bounds[b]))
            yield a, b, supported


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("csv", type=Path)
    args = parser.parse_args()
    pairs = list(compare(args.csv.read_bytes()))
    retained = [(a, b) for a, b, supported in pairs if supported]
    print("observed", len(pairs), "simultaneous", len(retained))
    for a, b in retained:
        print(a, b)
