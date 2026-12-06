"""Sufficient five-category empirical orders in Skilters et al. (2023); requires PyMuPDF.
Usage: python scripts/compare_ordinal_swatches.py publisher.pdf [--pixels 2]
Percent round-off, unknown per-item n <= 304, and padded Fig. 3 edges are explicit.
Bounds use a superset of feasible responses; failure to certify is inconclusive.
"""

import argparse
from fractions import Fraction as F
from hashlib import sha256
import json
from itertools import combinations, product
from functools import cache
from math import ceil, floor
from pathlib import Path

import pymupdf

SOURCE = "https://www.bjmc.lu.lv/fileadmin/user_upload/lu_portal/projekti/bjmc/Contents/11_3_01_Skilters.pdf"
HASH = "a4a6bbb3a4c6814b8c97edb1b9b686247799fc811ea160b3efda22904bd1c5b1"
RUST_DATA = (
    Path(__file__).resolve().parents[1]
    / "crates/labcolors-core/src/cleanliness/ordinal_swatch_data.rs"
)

# Fig. 1, p. 364, Clean-Dirty: lower hinge, median, upper hinge. Section 3,
# Table 3 and Fig. 3: percentages on each side among ALL responses, with neutral.
# Fig. 3: x coordinates (left edge, moderate/strict divider, right edge), native 991x359.
# A missing percentage indicates that this analysis uses only the printed constraints below.
DATA = {
    "black": ("#000000", (-2, 0, 1), 41, 35, None),
    "blue": ("#00A3E8", (-2, -1, -1), 81, None, (20, 85, 164)),
    "brown": ("#B97A57", (0, 1, 2), None, 65, (813, 883, 930)),
    "green": ("#23B14D", (-2, -1, 0), 70, None, (615, 681, 741)),
    "orange": ("#FF7F26", (-1, 0, 1), 45, 31, None),
    "pink": ("#FEAEC9", (-2, -1, 0), 64, None, (417, 475, 531)),
    "purple": ("#A349A3", (-1, -1, 0), 55, None, (417, 478, 515)),
    "red": ("#ED1B24", (-2, -1, 0), None, None, None),
    "white": ("#FFFFFF", (-2, -2, -2), 86, None, (219, 232, 372)),
    "yellow": ("#FEF200", (-2, -1, -1), 77, None, (20, 83, 158)),
}


def probability_interval(percent):
    # Both endpoints included so a tie-rounding convention cannot cause rejection.
    return F(2 * percent - 1, 200), F(2 * percent + 1, 200)


def fraction_constraints(name, pixels):
    code, _, clean, dirty, edges = DATA[name]
    cdf = [[F(0), F(1)] for i in range(4)]
    if clean is not None:
        cdf[1] = list(probability_interval(clean))
    if dirty is not None:
        lower, upper = probability_interval(dirty)
        cdf[2] = [1 - upper, 1 - lower]
    if name == "red":
        # Left column in Table 3 is strictly over 50%; allow equality to be conservative.
        cdf[1][0] = F(1, 2)
    if edges and pixels is not None:
        start, middle, end = edges
        low, high = probability_interval(dirty if name == "brown" else clean)
        # Extremal ratio (e-m)/(e-s) when each of e,m,s is known within +/- pixels.
        # Multiply by the total on the indicated side; relaxing joint uncertainty is safe.
        low *= F(max(0, end - middle - 2 * pixels), end - start)
        high *= min(F(1), F(end - middle + 2 * pixels, end - start))
        if name == "brown":
            cdf[3] = [1 - high, 1 - low]
        else:
            cdf[0] = [low, high]
    return cdf


@cache
def possible_rank_pairs(n, quartile, value, definition):
    p = F(quartile, 4)
    if definition == "empirical":
        # P(X < q) <= p <= P(X <= q). A central gap may contain the chosen quantile.
        # These yield X_(ceil(np)) <= q <= X_(floor(np)+1), not equality.
        # Enforced separately by bounds_for_n.
        return ((),)
    m = (0, 0, -F(1, 2), 0, F(1, 2), p, 1 - p, (p + 1) / 3, p / 4 + F(3, 8))[
        definition - 1
    ]
    position = n * p + m
    rank = floor(position)
    remainder = position - rank
    weight = remainder
    if definition == 1:
        weight = int(remainder != 0)
    elif definition == 2:
        weight = F(1, 2) if remainder == 0 else 1
    elif definition == 3:
        weight = int(remainder != 0 or rank % 2 != 0)
    lo_rank = min(n, max(1, rank))
    hi_rank = min(n, max(1, rank + 1))
    if weight == 0 or weight == 1 or lo_rank == hi_rank:
        return (((lo_rank if weight == 0 else hi_rank, value),),)
    return tuple(
        ((lo_rank, left), (hi_rank, right))
        for left in range(-2, 3)
        for right in range(left, 3)
        if (1 - weight) * left + weight * right == value
    )


def bounds_for_n(name, n, cdf, definition):
    lo, hi = zip(*[(ceil(low * n), floor(high * n)) for low, high in cdf])
    lo, hi = list(lo), list(hi)
    # Both endpoints occur for every colour (whiskers or outliers of Figs 1/2).
    lo[0] = max(lo[0], 1)
    hi[3] = min(hi[3], n - 1)
    # Outliers at +1 as well as +2 for blue/yellow, and at -1,0,+1,+2 for white.
    positive = [
        0,
        int(name == "white"),
        int(name == "white"),
        int(name in ("yellow", "blue", "white")),
    ]
    if definition == "empirical":
        for q, value in enumerate(DATA[name][1], 1):
            cut = F(n * q, 4)
            if value < 2:
                lo[value + 2] = max(lo[value + 2], ceil(cut))
            if value > -2:
                hi[value + 1] = min(hi[value + 1], floor(cut))
    groups = [
        possible_rank_pairs(n, q, x, definition) for q, x in enumerate(DATA[name][1], 1)
    ]
    lows, highs = [n + 1] * 4, [-1] * 4
    for ranks in product(*groups):
        lower, upper = list(lo), list(hi)
        for qranks in ranks:
            for rank, value in qranks:
                # X_(rank)=value exactly if C[value-1]<rank<=C[value].
                if value < 2:
                    lower[value + 2] = max(lower[value + 2], rank)
                if value > -2:
                    upper[value + 1] = min(upper[value + 1], rank - 1)
        for k in range(1, 4):
            lower[k] = max(lower[k], lower[k - 1] + positive[k])
        for k in (2, 1, 0):
            upper[k] = min(upper[k], upper[k + 1] - positive[k + 1])
        if all(low <= high for low, high in zip(lower, upper)):
            lows = list(map(min, lows, lower))
            highs = list(map(max, highs, upper))
    if highs[0] >= 0:
        return (lows, highs)


def summary(n_values, pixels, definition=7):
    per_color = {}
    for color in DATA:
        constraints = fraction_constraints(color, pixels)
        bounds = [
            (n, pair)
            for n in n_values
            if (pair := bounds_for_n(color, n, constraints, definition))
        ]
        if not bounds:
            raise ValueError(f"No feasible margins for {color}")
        per_color[color] = (
            [min(F(b[0][k], n) for n, b in bounds) for k in range(4)],
            [max(F(b[1][k], n) for n, b in bounds) for k in range(4)],
        )
    return per_color, certified_pairs(per_color)


def certified_pairs(per_color):
    certified = {}
    for a, b in combinations(per_color, 2):
        for clean, dirty in [(a, b), (b, a)]:
            diff = [x - y for x, y in zip(per_color[clean][0], per_color[dirty][1])]
            if min(diff) >= 0 and max(diff) > 0:
                certified[clean, dirty] = diff
    return certified


def runtime_bounds():
    # The quartile definition is shared; item denominators can vary independently.
    by_type = [summary(range(1, 305), 2, t) for t in range(1, 10)]
    envelope = {
        color: (
            [min(b[color][0][k] for b, _ in by_type) for k in range(4)],
            [max(b[color][1][k] for b, _ in by_type) for k in range(4)],
        )
        for color in DATA
    }
    # An envelope relaxes the common-type condition. Check every directed decision
    # and each certified margin against the nine individual definitions.
    shared_type_pairs = set.intersection(*(set(pairs) for _, pairs in by_type))
    shared_type_margins = {
        pair: [min(pairs[pair][k] for _, pairs in by_type) for k in range(4)]
        for pair in shared_type_pairs
    }
    if certified_pairs(envelope) != shared_type_margins:
        raise ValueError("A common quartile definition requires per-type runtime bounds")
    return envelope


def render_rust(bounds):
    def fractions(values):
        return ", ".join(f"({v.numerator}, {v.denominator})" for v in values)

    lines = [
        "// SPDX-License-Identifier: CC-BY-SA-4.0",
        "// Clean–Dirty responses for MS Paint 7 swatches (Šķilters et al., 2023).",
        "// Generated by scripts/compare_ordinal_swatches.py --write-rust. See NOTICE.md.",
        f"// Publisher PDF SHA-256: {HASH}",
        "use super::Swatch;",
        "",
        f"pub(super) const SWATCHES: [Swatch; {len(bounds)}] = [",
    ]
    for name, (lower, upper) in bounds.items():
        code = DATA[name][0]
        r, g, b = bytes.fromhex(code[1:])
        lines.extend([
            "    Swatch {",
            f"        rgb: [{r}, {g}, {b}],",
            f"        lower: [{fractions(lower)}],",
            f"        upper: [{fractions(upper)}],",
            "    },",
        ])
    return "\n".join([*lines, "];", ""])


def luminance(code):
    srgb = [int(code[i : i + 2], 16) / 255 for i in (1, 3, 5)]
    lin = [c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4 for c in srgb]
    return sum(x * y for x, y in zip(lin, (0.2126, 0.7152, 0.0722)))


def check_figure(document):
    # Independent of the printed labels: compare raster bar lengths with the
    # 0% and 75% tick coordinates of the native image, on a row without lettering.
    (fig,) = document[14].get_images()
    pix = pymupdf.Pixmap(document, fig[0])
    if (pix.width, pix.height, pix.n) != (991, 359, 3):
        raise ValueError("Unexpected Figure 3 raster")
    samples = pix.samples

    def luminance_at(x, y):
        pos = 3 * (y * pix.width + x)
        return sum(samples[pos : pos + 3])

    # Native y and the x coordinate of the tick for 75%.
    ticks = {
        "blue": (64, 154),
        "white": (44, 352),
        "purple": (106, 551),
        "green": (86, 749),
        "yellow": (264, 154),
        "pink": (305, 551),
        "brown": (264, 947),
    }
    measured = {}
    for name, (y, tick75) in ticks.items():
        _, _, clean, dirty, positions = DATA[name]
        # Locate the three black strokes independently around the manual reading.
        edges = [
            min(range(x - 2, x + 3), key=lambda j: luminance_at(j, y))
            for x in positions
        ]
        start, middle, end = edges
        measured[name] = 75 * (end - start) / (tick75 - start)
        printed = dirty if name == "brown" else clean
        if abs(measured[name] - printed) > 1.5 or not start < middle < end:
            raise ValueError(f"Figure 3 bar {name} does not match printed percentage")
    return measured


def export_bounds(path, bounds, pixels):
    def rational(row):
        return [[v.numerator, v.denominator] for v in row]

    output = {
        "model": "skilters-2023-clean-dirty-type7-v1",
        "source": SOURCE,
        "article_license": "CC-BY-SA-4.0",
        "attribution": "Skilters, Zarina, Luguzis, Balina, Umbrasko & Apse (2023), DOI 10.22364/bjmc.2023.11.3.01",
        "derivation": "Cumulative-frequency bounds computed from published summaries",
        "licence_url": "https://creativecommons.org/licenses/by-sa/4.0/",
        "sha256": HASH,
        "scope": "nominal uniform opaque sRGB8",
        "quantity": "empirical P(rating <= threshold)",
        "thresholds": [-2, -1, 0, 1],
        "denominators": [1, 304],
        "quantile": "R type 7, unweighted",
        "integer_percent_tolerance": "0.5 percentage points",
        "figure3_edge_padding_px": pixels,
        "bounds": {
            DATA[key][0]: {"lower": rational(low), "upper": rational(high)}
            for key, (low, high) in bounds.items()
        },
    }
    path.write_text(json.dumps(output, indent=2) + "\n", encoding="utf-8")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pdf", type=Path)
    parser.add_argument("--pixels", type=int, default=2)
    parser.add_argument(
        "--export",
        type=Path,
        help="write the per-item denominator, R type-7 model as JSON",
    )
    parser.add_argument(
        "--sensitivity",
        action="store_true",
        help="also check R types 1–9 and empirical quantiles",
    )
    rust = parser.add_mutually_exclusive_group()
    rust.add_argument("--write-rust", action="store_true", help="regenerate the embedded bounds")
    rust.add_argument("--check-rust", action="store_true", help="verify the embedded bounds")
    args = parser.parse_args()
    if args.pixels < 0:
        parser.error("--pixels must be nonnegative")
    data = args.pdf.read_bytes()
    if sha256(data).hexdigest() != HASH:
        raise ValueError(
            "Expected the verified BJMC publisher PDF for DOI 10.22364/bjmc.2023.11.3.01"
        )
    with pymupdf.open(stream=data, filetype="pdf") as d:
        if not all(
            d[7].search_for(row[0]) for row in DATA.values()
        ) or "In total 304 subjects" not in d[7].get_text(sort=True):
            raise ValueError("Unexpected Table 1 nominal or participant count")
        print(
            "Fig. 3, bar widths as percentages:",
            {k: round(v, 2) for k, v in check_figure(d).items()},
        )
    if args.write_rust or args.check_rust:
        if args.pixels != 2:
            parser.error("the embedded model uses two pixels of edge padding")
        source = render_rust(runtime_bounds())
        if args.write_rust:
            RUST_DATA.write_text(source, encoding="utf-8", newline="\n")
        elif RUST_DATA.read_bytes() != source.encode("utf-8"):
            raise ValueError("Embedded bounds differ from the publisher-derived model")
        print("Verified 10 swatches and 90 directions against all nine quartile definitions.")
        if not (args.export or args.sensitivity):
            return
    if args.export:
        export_bounds(args.export, summary(range(1, 305), args.pixels)[0], args.pixels)
    if args.sensitivity:
        for definition in ["empirical", *range(1, 10)]:
            for condition, ns in [("all-304", [304]), ("per-item", range(1, 305))]:
                _, pairs = summary(ns, args.pixels, definition)
                print(
                    condition,
                    "quantile",
                    definition,
                    ":",
                    ", ".join(f"{a}>{b}" for a, b in pairs),
                )
    for label, ns, pad in [
        ("all 304 answered", [304], args.pixels),
        ("item-specific denominators, 1..304", range(1, 305), args.pixels),
        ("ignoring the Fig. 3 segment widths", range(1, 305), None),
    ]:
        bounds, pairs = summary(ns, pad)
        print(label)
        for (a, b), df in pairs.items():
            against = luminance(DATA[a][0]) < luminance(DATA[b][0])
            print(
                f"{a:6} over {b:6} {'darker' if against else '      '} min CDF difference",
                " ".join(f"{100 * float(x):6.2f}%" for x in df),
                "exact",
                ",".join(map(str, df)),
            )
        for a, b in [("black", "brown"), ("white", "brown")]:
            print(
                f"{a}/{b} conservative exact CDF differences:",
                [str(x - y) for x, y in zip(bounds[a][0], bounds[b][1])],
            )


if __name__ == "__main__":
    main()
