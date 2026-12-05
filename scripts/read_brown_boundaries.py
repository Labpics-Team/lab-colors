"""Compare the mean brown boundaries in DeLawyer (2018), figures 3 and 5.

Usage: python scripts/read_brown_boundaries.py /path/to/dissertation.pdf
Requires PyMuPDF. The PDF is available at https://hdl.handle.net/1773/41845.
"""

import argparse
import json
from hashlib import sha256
from math import floor
from pathlib import Path

import pymupdf


PDF_SHA256 = "19eb115ee81b47dedc636e6074f6538d6a696486cad8a0c2f59d670bb378495f"
STEP = 0.98  # 85 equally spaced display levels from 0.98 to 83.3 cd/m².
EDGE_ERROR_PX = 2  # Sensitivity to reading a shaded bar edge, not observer error.


def read_bars(document, page, image_size, columns, zero_row, thirty_row):
    """Use the embedded chart's native pixels. The coordinates refer to its axes."""
    image, = document[page - 1].get_images()
    bitmap = pymupdf.Pixmap(document, image[0])
    if (bitmap.width, bitmap.height) != image_size:
        raise ValueError(f"Unexpected chart dimensions on PDF page {page}")
    scale = 30 / (zero_row - thirty_row)
    intervals = {}
    for label, x in columns.items():
        rows = []
        for y in range(thirty_row, zero_row):
            red, _, blue = bitmap.pixel(x, y)
            if red - blue > 10:  # Brown interior and bevel, omitting gray error bars.
                rows.append(y)
        intervals[label] = ((zero_row - max(rows)) * scale, (zero_row - min(rows)) * scale)
    return intervals, EDGE_ERROR_PX * scale


def lightest_level(upper):
    return STEP * floor(upper / STEP)


def classify(value, interval, error):
    low, high = interval
    if low + error <= value <= high - error:
        return "inside"
    if value < low - error:
        return "below"
    if value > high + error:
        return "above"
    return "within_reading_error"


def compare(pdf):
    if sha256(pdf.read_bytes()).hexdigest() != PDF_SHA256:
        raise ValueError("Expected the University of Washington PDF linked in the docstring")
    with pymupdf.open(pdf) as document:
        initial, first_error = read_bars(
            document, 19, (764, 614), {"A": 157, "B": 323, "C": 488}, 508, 47
        )
        transfer, second_error = read_bars(
            document, 22, (550, 285),
            {"6": 104, "12": 201, "18": 298, "24": 396, "full": 487}, 237, 14,
        )

    # Experiment 1 supplies the ratio before any ring in experiment 3 is used.
    # Propagate both possible edge displacements to its lower (darker) bound.
    full_upper = initial["A"][1]
    ring_upper = initial["B"][1]
    ratio = ring_upper / full_upper
    ratio_low = (ring_upper - first_error) / (full_upper + first_error)
    absolute_cap = lightest_level(ring_upper - first_error)
    reference_low, reference_high = transfer["full"]
    reference_upper = reference_high - second_error
    reference = lightest_level(reference_upper)
    relative_cap = lightest_level(ratio_low * reference_upper)
    settings = {
        "unchanged": reference,
        "one_step_darker": reference - STEP,
        "absolute_cap": min(reference, absolute_cap),
        "reference_scaled_cap": min(reference, relative_cap),
        "reference_midpoint": STEP * round((reference_low + reference_high) / (2 * STEP)),
    }
    held_out = {}
    for diameter, interval in transfer.items():
        if diameter != "full":
            held_out[diameter] = {
                label: classify(value, interval, second_error) for label, value in settings.items()
            }
            closest = min(reference, lightest_level(interval[1] - second_error))
            if classify(closest, interval, second_error) == "inside":
                held_out[diameter]["closest_unambiguous_destination_level_cd_m2"] = closest
            held_out[diameter]["one_step_darker_nominal"] = classify(reference - STEP, interval, 0)
    return {
        "experiment_1_mean_bounds": initial,
        "experiment_3_mean_bounds": transfer,
        "edge_reading_errors_cd_m2": [first_error, second_error],
        "probe_24_cd_m2": {key: classify(24, bounds, first_error) for key, bounds in initial.items()},
        "probe_7_84_cd_m2": {key: classify(8 * STEP, bounds, first_error) for key, bounds in initial.items()},
        "experiment_1_ring_upper_ratio": ratio,
        "experiment_1_ring_cap_cd_m2": absolute_cap,
        "experiment_3_settings_cd_m2": settings,
        "experiment_3_ring_checks": held_out,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pdf", type=Path)
    print(json.dumps(compare(parser.parse_args().pdf), indent=2))
