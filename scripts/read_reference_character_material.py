"""Extract local rendering inputs from You's Figure 3.9, pp. 21–23 and appendix.

Only the caller's files contain the publication drawings. The SVG masks illustrate
physical paint commands; they are not the original PowerPoint stimulus files.
"""
import argparse
import hashlib
import json
import re
import xml.etree.ElementTree as ET
from pathlib import Path

import numpy as np
import pymupdf

from compare_cleanliness_shapes import GROUPS, PDF_SHA256, direction, read_observations
from compare_reference_character import reference_order


# The official Figure 3.9 stores each garment as lower and upper vector regions,
# drawn back to front. Shape (e) also contains panels, pocket flaps and buttons.
FIGURE = {
    "shape(a)": ((1, 2), (3, 4)),
    "shape(d)": ((9, 10), (11, 12)),
    "shape(e)": (tuple(range(17, 23)), tuple(range(23, 34))),
}
SOURCE = "shape(d)"
BEFORE = ("5R4/14", "5Y9/2")
AFTER = ("5R4/14", "N9")


def supports(rows, ref, targets, before, after):
    if not targets or before == after or sum(a != b for a, b in zip(before, after)) != 1:
        return "unavailable"
    required = ({(ref, g, before) for g in GROUPS} |
                {(s, g, paint) for s in targets for g in GROUPS for paint in (before, after)})
    if not required <= rows.keys():
        return "unavailable"
    for shape in targets:
        for group in GROUPS:
            reference = rows[ref, group, before][1:]
            clean, *ordinary = rows[shape, group, before]
            revised_clean, *revised = rows[shape, group, after]
            if direction(revised_clean-clean) <= 0 or any(
                reference_order(old-anchor, new-anchor) != "strictly_toward"
                for anchor, old, new in zip(reference, ordinary, revised, strict=True)
            ):
                return "no-supported-change"
    return "select"


def display_proxies(page):
    # Table 3.6 XYZ radiances relative to the measured white Y. Inverse sRGB
    # matrix for D65, no chromatic adaptation to the study monitor.
    rows = {}
    for label in ("Carmine", "Light Yellow", "White", "Grey_BG", "D65 white"):
        for line in page.get_text(sort=True).splitlines():
            if line.strip().startswith(label + " "):
                values = re.findall(r"-?\d+\.\d+", line)
                rows[label] = np.array([float(v) for v in values[:3]])
                break
    if len(rows) != 5:
        raise ValueError("Table 3.6 is incomplete")
    matrix = np.array([[3.24096994, -1.53738318, -0.49861076],
                       [-0.96924364, 1.87596750, 0.04155506],
                       [0.05563008, -0.20397696, 1.05697151]])
    colors = {}
    for label, xyz in rows.items():
        linear = np.clip(matrix @ (xyz / rows["D65 white"][1]), 0, 1)
        encoded = np.where(linear <= 0.0031308, 12.92*linear, 1.055*linear**(1/2.4)-0.055)
        colors[label] = np.rint(255*encoded).astype(int).tolist()
    return colors


def svg_masks(page):
    svg = "{http://www.w3.org/2000/svg}"
    ET.register_namespace("", svg[1:-1])
    original = ET.fromstring(page.get_svg_image(text_as_path=False))
    shapes = page.get_drawings()
    paths = iter(path for group in original if group.tag != svg+"defs" for path in group.iter(svg+"path"))
    # MuPDF emits one SVG path per fill or stroke in these drawings.
    operations = [(i, operation, next(paths)) for i, shape in enumerate(shapes) for operation in shape["type"]]
    if next(paths, None) is not None:
        raise ValueError("Unexpected Figure 3.9 path count")
    drawings = {}
    for name, (lower, upper) in FIGURE.items():
        extent = pymupdf.Rect()
        for i in (*upper, *lower):
            extent |= shapes[i]["rect"]
        extent += (-2, -2, 2, 2)
        view_box = " ".join(map(str, (extent.x0, extent.y0, extent.width, extent.height)))
        fragment = ET.Element(svg+"svg", {"viewBox": view_box, "width": "200", "height": "360"})
        for i, operation, path in operations:
            if i not in lower and i not in upper:
                continue
            attrs = dict(path.attrib)
            if operation == "f":
                if attrs.get("fill") != "#ffffff":
                    raise ValueError("Expected the figure's white paper fill")
                attrs["fill"] = "UPPER" if i in upper else "LOWER"
            elif operation != "s" or attrs.get("stroke") is None:
                raise ValueError("Unexpected Figure 3.9 stroke")
            ET.SubElement(fragment, svg+"path", attrs)
        drawings[name] = ET.tostring(fragment, encoding="unicode")
    return drawings


def upper_fraction(svg, *, include_ink):
    # Black background and black contours contribute zero. Count interiors
    # and all nonzero edge samples separately, before an area is assigned to
    # any mixed pixel. MuPDF returns the gray channel premultiplied by alpha.
    counts = []
    for white in ("UPPER", "LOWER"):
        mask = svg.replace(white, "#ffffff").replace("UPPER", "#000000").replace("LOWER", "#000000")
        stroke = 'stroke="#000000"' if include_ink else 'stroke="none"'
        mask = re.sub(r'stroke="#[0-9a-fA-F]{6}"', stroke, mask)
        with pymupdf.open(stream=mask.encode(), filetype="svg") as drawing:
            pix = drawing[0].get_pixmap(matrix=pymupdf.Matrix(4, 4), colorspace=pymupdf.csGRAY, alpha=True)
            gray = np.frombuffer(pix.samples, dtype=np.uint8).reshape(-1, 2)[:, 0]
            counts.append((int(np.count_nonzero(gray == 255)), int(np.count_nonzero(gray))))
    (upper_min, upper_max), (lower_min, lower_max) = counts
    return [upper_min / (upper_min + lower_max), upper_max / (upper_max + lower_min)]


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("pdf", type=Path)
    cli.add_argument("output", type=Path)
    args = cli.parse_args()
    raw = args.pdf.read_bytes()
    if hashlib.sha256(raw).hexdigest() != PDF_SHA256:
        cli.error("unexpected You 2012 thesis PDF")
    with pymupdf.open(stream=raw, filetype="pdf") as doc:
        clean, _, ratios = read_observations(doc)
        hard, _, _ = read_observations(doc, scale_index=5)
        warm, _, _ = read_observations(doc, scale_index=0)
        colors = display_proxies(doc[37])
        geometry = svg_masks(doc[39])
    fields = {key: (value[1], hard[key][1]) for key, value in clean.items()}
    with_warmth = {key: (*values, warm[key][1]) for key, values in fields.items()}
    targets = ("shape(a)", "shape(e)")
    result = {
        "source": SOURCE, "targets": targets, "figures": geometry, "colors": colors,
        "figure_areas": {shape: {
            "appendix_fraction_A": ratios[shape], "upper_with_ink": upper_fraction(svg, include_ink=True),
            "upper_without_strokes": upper_fraction(svg, include_ink=False),
        } for shape, svg in geometry.items()},
        "joint": supports(fields, SOURCE, targets, BEFORE, AFTER),
        "joint_with_warmth": supports(with_warmth, SOURCE, targets, BEFORE, AFTER),
        "reversed_uses": supports(fields, SOURCE, tuple(reversed(targets)), BEFORE, AFTER),
        "with_incompatible_use": supports(fields, SOURCE, (*targets, "shape(b)"), BEFORE, AFTER),
        "unknown_shape": supports(fields, SOURCE, (*targets, "unmeasured"), BEFORE, AFTER),
        "intermediate_paint": supports(fields, SOURCE, targets, BEFORE, (BEFORE[0], "half-cover")),
    }
    with args.output.open("x", encoding="utf-8") as out:
        json.dump(result, out, ensure_ascii=False)


if __name__ == "__main__":
    main()
