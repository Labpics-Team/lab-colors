"""Read the two published Šķilters et al. (2023) swatches and bound the dirty-response difference."""

import argparse
from hashlib import sha256
import json
from pathlib import Path
import re
from statistics import correlation, quantiles

import pymupdf


PDF_SHA256 = "a4a6bbb3a4c6814b8c97edb1b9b686247799fc811ea160b3efda22904bd1c5b1"


def swatch(document, code, percent):
    """Match the label in Table 1 to the image immediately above it in the same column."""
    page = document[7]
    label, = page.search_for(code)
    center = (label.x0 + label.x1) / 2
    image, = [
        ref for ref, *_ in page.get_images() for rect in page.get_image_rects(ref)
        if rect.x0 < center < rect.x1 and 0 < label.y0 - rect.y1 < 10
    ]
    pixmap = pymupdf.Pixmap(document, image)
    rgb = bytes.fromhex(code[1:])
    pixels = pixmap.width * pixmap.height
    if pixmap.n != 3 or pixmap.samples != rgb * pixels:
        raise ValueError(f"Pixels in Table 1 do not match {code}")
    return {"rgb": list(rgb), "dirty_percent": percent, "publication_pixels": pixels}


def integer_percent(paragraph, pattern):
    match = re.search(pattern, paragraph)
    if not match:
        raise ValueError(f"Could not read published result for {pattern}")
    return int(match[1])


def possible_counts(percent, size):
    return [n for n in range(size + 1) if 2 * abs(100 * n - percent * size) < size]


def compatible_joint(table, count_bounds):
    # Constructed counts by brown row and orange column; -2 is cleanest in Fig. 1.
    brown, orange = [], []
    for i, row in enumerate(table):
        for j, n in enumerate(row):
            brown.extend([i - 2] * n)
            orange.extend([j - 2] * n)
    assert sum(v > 0 for v in brown) in count_bounds["brown_dirty"]
    assert sum(v > 0 for v in orange) in count_bounds["orange_dirty"]
    assert sum(v < 0 for v in orange) in count_bounds["orange_clean"]
    assert quantiles(brown, method="inclusive") == [0, 1, 2]
    assert quantiles(orange, method="inclusive") == [-1, 0, 1]
    # Table 5 reports Spearman coefficients over 0.3; this colour pair is absent.
    assert abs(correlation(brown, orange, method="ranked")) < 0.09
    return {
        "brown_margins": list(map(sum, table)), "orange_margins": list(map(sum, zip(*table))),
        "cleaner": sum(o < b for b, o in zip(brown, orange)),
        "dirtier": sum(o > b for b, o in zip(brown, orange)),
    }


def report(document):
    text = " ".join(document[11].get_text(sort=True).split())
    paragraph = text.split("Clean-Dirty.", 1)[1].split("Harmonious-Disharmonious.", 1)[0]
    brown = integer_percent(paragraph, r"brown is the only color considered dirty \((\d+)%\)")
    orange = integer_percent(paragraph, r"around one third \((\d+)%\) rated it as dirty")
    clean = integer_percent(paragraph, r"orange is most frequently rated as clean \((\d+)%\)")
    n = integer_percent(document[7].get_text(sort=True), r"In total (\d+) subjects")
    bounds = {
        "brown_dirty": possible_counts(brown, n),
        "orange_dirty": possible_counts(orange, n),
        "orange_clean": possible_counts(clean, n),
    }
    # Witnesses for opposite individual majorities with the same published marginals.
    witnesses = [
        compatible_joint(table, bounds) for table in (
            [[0, 0, 0, 0, 30], [39, 0, 0, 0, 6], [0, 31, 0, 0, 0], [15, 0, 73, 0, 32], [0, 52, 0, 21, 5]],
            [[0, 30, 0, 0, 0], [0, 0, 45, 0, 0], [5, 0, 0, 21, 5], [49, 1, 2, 0, 68], [0, 52, 26, 0, 0]],
        )
    ]
    for key in ("brown_margins", "orange_margins"):
        assert witnesses[0][key] == witnesses[1][key] and sum(witnesses[0][key]) == n
    assert witnesses[0]["cleaner"] > n / 2 and witnesses[1]["dirtier"] > n / 2
    return {
        "pdf_sha256": PDF_SHA256,
        "swatches": {"brown": swatch(document, "#B97A57", brown), "orange": swatch(document, "#FF7F26", orange)},
        "if_all_participants_rated_both": {
            "n": n, "rounded_count_ranges": bounds,
            "dirty_count_difference": [min(bounds["brown_dirty"]) - max(bounds["orange_dirty"]),
                                       max(bounds["brown_dirty"]) - min(bounds["orange_dirty"])],
            "constructed_witnesses": witnesses,
        },
    }


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("pdf", type=Path)
    data = cli.parse_args().pdf.read_bytes()
    if sha256(data).hexdigest() != PDF_SHA256:
        raise ValueError("Expected the Baltic Journal of Modern Computing publisher PDF")
    with pymupdf.open(stream=data, filetype="pdf") as doc:
        print(json.dumps(report(doc), indent=2))
