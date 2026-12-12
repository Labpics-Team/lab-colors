"""Generate an outcome-free, matched-raster psychophysical pilot.

All matching is on decoded sRGB8 pixels, not calibrated emitted light.
This is a research stimulus/schedule generator, never a cleanliness evaluator.
"""
import argparse
import csv
import hashlib
import json
import random
from pathlib import Path

import numpy as np
from PIL import Image, PngImagePlugin

SIDE = 64
SCALE = 4
LAGS = tuple(range(1, 16*SCALE+1))
PALETTES = {
    "neutral-strong": ("development", (64, 64, 64), (192, 192, 192)),
    "red-blue-near-y": ("development", (180, 75, 60), (50, 109, 185)),
    "neutral-weak": ("holdout", (105, 105, 105), (155, 155, 155)),
    "violet-green-near-y": ("holdout", (130, 75, 180), (55, 113, 70)),
}
# The contrast families are fixed before collecting any human responses.
CONTRASTS = {
    "boundary-density": ("split", "bands-even"),
    "arrangement-at-fixed-edges": ("bands-even", "bands-uneven"),
    "checker-scale": ("checker-coarse", "checker-fine"),
    "higher-order-at-fixed-pairs": ("homometric-a", "homometric-b"),
}


def masks():
    y, x = np.indices((SIDE, SIDE))
    return {
        "split": x < 32,
        "bands-even": (x < 16) | ((x >= 32) & (x < 48)),
        "bands-uneven": (x < 8) | ((x >= 16) & (x < 40)),
        "checker-coarse": (x//8+y//8)%2 == 0,
        "checker-fine": (x//2+y//2)%2 == 0,
        # Homometric sets: same multiset of pairwise differences but different triples.
        "homometric-a": np.isin(x, np.array([0, 1, 4, 10, 12, 17])+20),
        "homometric-b": np.isin(x, np.array([0, 1, 8, 11, 13, 17])+20),
    }


def nominal_y(rgb):
    u = np.asarray(rgb, dtype=float)/255
    linear = np.where(u <= .04045, u/12.92, ((u+.055)/1.055)**2.4)
    return float(linear @ np.array([.2126, .7152, .0722]))


def render(mask, a, b):
    expanded = np.repeat(np.repeat(mask, SCALE, axis=0), SCALE, axis=1)
    return np.where(expanded[..., None], a, b).astype(np.uint8)


def rgb_stats(pixels, a, b):
    """Exact binary statistics computed on actual displayed-file pixel values."""
    if pixels.shape != (SIDE*SCALE, SIDE*SCALE, 3):
        raise ValueError("unexpected raster dimensions")
    is_a = np.all(pixels == a, axis=2)
    is_b = np.all(pixels == b, axis=2)
    if a == b or not np.all(is_a ^ is_b):
        raise ValueError("raster contains unexpected colors")
    n = int(is_a.sum())
    hist = [n, int(is_b.sum())]
    h = [int(np.count_nonzero(is_a[:, k:] != is_a[:, :-k])) for k in LAGS]
    v = [int(np.count_nonzero(is_a[k:, :] != is_a[:-k, :])) for k in LAGS]
    # One explicit third-order witness at offsets 0, 1, 4 original tiles.
    triples = int(np.count_nonzero(is_a[:, :-4*SCALE] &
                                   is_a[:, SCALE:-3*SCALE] &
                                   is_a[:, 4*SCALE:]))
    return {"histogram": hist, "horizontal_mismatches": h,
            "vertical_mismatches": v, "triple_0_1_4_tiles": triples,
            "pixel_sha256": hashlib.sha256(pixels.tobytes()).hexdigest()}


def assert_design(stats):
    for left, right in CONTRASTS.values():
        a, b = stats[left], stats[right]
        if a["histogram"] != b["histogram"] or a["pixel_sha256"] == b["pixel_sha256"]:
            raise ValueError("matched histogram or distinct raster invariant failed")
    def pair(s):
        return s["horizontal_mismatches"], s["vertical_mismatches"]
    def edges(s):
        return tuple(v[0] for v in pair(s))
    if edges(stats["split"]) == edges(stats["bands-even"]):
        raise ValueError("boundary density contrast lost")
    if edges(stats["bands-even"]) != edges(stats["bands-uneven"]) or pair(stats["bands-even"]) == pair(stats["bands-uneven"]):
        raise ValueError("fixed-edge arrangement contrast lost")
    if edges(stats["checker-coarse"]) == edges(stats["checker-fine"]):
        raise ValueError("checker scale contrast lost")
    a, b = stats["homometric-a"], stats["homometric-b"]
    if pair(a) != pair(b) or a["triple_0_1_4_tiles"] == b["triple_0_1_4_tiles"]:
        raise ValueError("matched second-order contrast lost")


def schedule(seed, form):
    if form not in (0, 1):
        raise ValueError("form must be 0 or 1")
    rng = random.Random(seed)
    trials = []
    for palette, (partition, _, _) in PALETTES.items():
        for contrast, (a, b) in CONTRASTS.items():
            first = rng.getrandbits(1) ^ form
            orientations = [first, 1-first] if contrast == "arrangement-at-fixed-edges" else [first]
            for occurrence, flip in enumerate(orientations):
                left, right = (b, a) if flip else (a, b)
                trials.append({"trial_id": f"{palette}/{contrast}/{occurrence}",
                               "palette": palette, "partition": partition,
                               "contrast": contrast, "repeat": occurrence,
                               "left": f"{palette}/{left}.png", "right": f"{palette}/{right}.png",
                               "response": ""})
    rng.shuffle(trials)
    return trials


def generate(out, seed, form):
    out.mkdir(parents=True, exist_ok=True)
    if any(out.iterdir()):
        raise ValueError("output must be an empty directory")
    manifest = {"schema": "lab-colors-spatial-pilot-v1", "seed": seed, "form": form,
                "size_px": SIDE*SCALE, "lags_px": LAGS,
                "meaning": "Nominal sRGB8 stimuli; no human outcomes or calibration.",
                "palettes": {}, "contrasts": CONTRASTS}
    png_info = PngImagePlugin.PngInfo()
    png_info.add(b"sRGB", b"\x00")
    for palette, (partition, a, b) in PALETTES.items():
        folder = out/palette
        folder.mkdir()
        stats = {}
        for name, mask in masks().items():
            path = folder/f"{name}.png"
            image = render(mask, a, b)
            Image.fromarray(image, mode="RGB").save(path, pnginfo=png_info)
            with Image.open(path) as decoded:
                if decoded.info.get("srgb") != 0:
                    raise ValueError("missing sRGB declaration")
                raster = np.asarray(decoded.convert("RGB"))
                if not np.array_equal(image, raster):
                    raise ValueError("PNG changed pixels")
                stats[name] = rgb_stats(raster, a, b)
            stats[name]["file_sha256"] = hashlib.sha256(path.read_bytes()).hexdigest()
        assert_design(stats)
        manifest["palettes"][palette] = {"partition": partition, "rgb8": [a, b],
                                          "nominal_y": [nominal_y(a), nominal_y(b)], "stimuli": stats}
    trials = schedule(seed, form)
    manifest["schedule_sha256"] = hashlib.sha256(
        json.dumps(trials, sort_keys=True, separators=(",", ":")).encode()).hexdigest()
    (out/"manifest.json").write_text(json.dumps(manifest, indent=2)+"\n", encoding="utf-8")
    with (out/"trials.csv").open("w", encoding="utf-8", newline="") as stream:
        writer = csv.DictWriter(stream, fieldnames=list(trials[0]))
        writer.writeheader()
        writer.writerows(trials)
    return len(trials)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out", type=Path)
    parser.add_argument("--seed", type=int, required=True)
    parser.add_argument("--form", type=int, choices=(0, 1), required=True)
    args = parser.parse_args()
    count = generate(args.out, args.seed, args.form)
    print(f"{count} scheduled trials; no outcomes collected")


if __name__ == "__main__":
    main()
