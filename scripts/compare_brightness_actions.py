"""Predict Koo brightness from photometry, then evaluate frozen choices against Sato."""

import argparse
from collections import Counter
from hashlib import sha256
from itertools import combinations
import io
import json
from pathlib import Path
from zipfile import ZipFile

import colour
from colour.appearance import XYZ_to_ATD95
import numpy as np
import pymupdf

from compare_cleanliness_studies import JOIN
from extract_human_ratings import ARCHIVE, COHORTS, SOURCE_SHA256, load, require


KOO_SHA = "44bd74515079976d49b18cc207aeb1812bc75a1a6b55167e903b70e36c8ebb30"
METHODS = ("luminance", "chromaticity", "ATD95")
SATO_WHITE = (0.31, 0.32, 99.93)


def read_koo(path):
    """Read Table 7 and Appendix B only. Neither contains Clean–Dirty."""
    payload = path.read_bytes()
    require(sha256(payload).hexdigest() == KOO_SHA, "Use the cited Koo thesis PDF")
    physical, brightness = {}, {}
    with pymupdf.open(stream=payload, filetype="pdf") as doc:
        table = doc[58].get_text(sort=True)
        appendix = doc[124].get_text(sort=True)
    require("Table 7 Colorimetric values of 50 stimuli" in table and
            "Color Perception Data" in appendix, "Koo table locators")
    for line in table.splitlines():
        fields = line.split()
        if len(fields) == 8 and fields[0].isdigit() and fields[4].isdigit():
            for index in (0, 4):
                i, y_abs, x, y = fields[index:index + 4]
                require(int(i) not in physical, "Repeated Koo physical ID")
                physical[int(i)] = (float(x), float(y), float(y_abs))
    for line in appendix.splitlines():
        fields = line.split()
        if len(fields) == 7 and fields[0].isdigit() and fields[-1].endswith("%"):
            require(int(fields[0]) not in brightness, "Repeated Koo brightness ID")
            brightness[int(fields[0])] = float(fields[1])
    roster = range(1, 51)
    require(set(physical) == set(brightness) == set(roster), "Incomplete Koo inputs")
    return np.array([physical[i] for i in roster]), np.array([brightness[i] for i in roster])


def uv_offset(xyY):
    x, y, _ = xyY.T
    denominator = -2 * x + 12 * y + 3
    # E has x = y = 1/3. Its u' and v' are 4/19 and 9/19.
    return np.column_stack((4*x/denominator - 4/19, 9*y/denominator - 9/19))


def design(xyY, chromatic):
    cols = [np.ones(len(xyY)), np.log(xyY[:, 2])]
    if chromatic:
        uv = uv_offset(xyY)
        cols.extend([uv[:, 0], uv[:, 1], np.linalg.norm(uv, axis=1)])
    return np.column_stack(cols)


def atd(xyY):
    # Relative XYZ with Y=100 times absolute photopic Y/100 equals measured
    # absolute XYZ in Colour's retinal-illuminance conversion. k2=0 removes
    # the external white from adaptation; only the stimulus adapts itself.
    xyz = colour.xyY_to_XYZ(xyY)
    return XYZ_to_ATD95(100 * xyz / xyY[:, 2, None], (100, 100, 100),
                        xyY[:, 2], k_1=1, k_2=0).Q


def predict(train_xyY, train_b, test_xyY, modulus):
    result = {}
    for name in METHODS[:2]:
        chromatic = name == "chromaticity"
        X = design(train_xyY, chromatic)
        beta, _, rank, _ = np.linalg.lstsq(X, np.log(train_b), rcond=None)
        require(rank == X.shape[1], "Unidentifiable brightness regression")
        result[name] = np.exp(design(test_xyY, chromatic) @ beta)
        if not chromatic:
            require(beta[1] > 0, "Luminance ordering differs from fitted baseline")
    result["ATD95"] = 45 * atd(test_xyY) / atd(modulus[None, :])[0]
    require(all(np.isfinite(values).all() for values in result.values()), "Nonfinite brightness")
    return result


def held_sectors(xyY, brightness):
    uv = uv_offset(xyY)
    angles = np.degrees(np.arctan2(uv[:, 1], uv[:, 0]))
    report = []
    for rotation in (0, 30):
        sectors = np.floor(((angles + rotation) % 360) / 60).astype(int)
        for sector in range(6):
            held = sectors == sector
            actual = brightness[held]
            require(len(actual) >= 2, "Empty or singleton held sector")
            predicted = predict(xyY[~held], brightness[~held], xyY[held], xyY[12])
            metrics = {}
            for method, values in predicted.items():
                counts = Counter()
                for a, b in combinations(range(len(actual)), 2):
                    truth = np.sign(actual[b] - actual[a])
                    sign = np.sign(values[b] - values[a])
                    key = ("observed_tie" if not truth else "predicted_tie" if not sign
                           else "agree" if truth == sign else "opposite")
                    counts[key] += 1
                metrics[method] = {"sum_absolute_error": float(np.abs(actual-values).sum()),
                                   "directions": dict(counts)}
            report.append({"rotation_deg": rotation, "sector": sector,
                           "stimuli": (np.flatnonzero(held)+1).tolist(), "methods": metrics})
    return report


def sato_inputs():
    rows = sorted(json.loads(JOIN.read_text(encoding="utf-8"))["rows"],
                  key=lambda row: row["raw_stimulus_id"])
    require([row["raw_stimulus_id"] for row in rows] == list(range(32)), "Sato nominal roster")
    hues = [row["label"].split()[1] for row in rows]
    require(len(set(hues)) == 8 and set(Counter(hues).values()) == {4}, "Sato hue families")
    main = np.array([[float(row["xyY_decimal_tokens"][key]) for key in ("x", "y", "Y")]
                     for row in rows])
    archive = ARCHIVE.read_bytes()
    require(sha256(archive).hexdigest() == SOURCE_SHA256, "Sato archive identity")
    with ZipFile(io.BytesIO(archive)) as source:
        xyz = np.loadtxt(io.BytesIO(source.read("dataset_ver2/exp2_stimuli.txt")), skiprows=1)
    require(xyz.shape == (33, 3), "Sato positional XYZ table")
    return hues, {"table_s1": main, "positional_xyz_sensitivity": colour.XYZ_to_xyY(xyz[:32])}


def choose(scores, lab, hues, budgets=None):
    decisions = []
    for a, hue in enumerate(hues):
        better = [(float(np.linalg.norm(lab[a]-lab[b])), b) for b in range(len(hues))
                  if hues[b] == hue and scores[b] > scores[a]]
        if budgets is None:
            better.sort()
        else:
            # Retrospective cost control: maximize physical Y within this
            # specific method's actual per-anchor cost, breaking ties by cost.
            better = [pair for pair in better if pair[0] <= budgets[a]]
            better.sort(key=lambda pair: (-scores[pair[1]], pair[0]))
        # Leave equally cheap distinct changes unresolved.
        tied = (len(better) > 1 and better[0][0] == better[1][0]
                and (budgets is None or scores[better[0][1]] == scores[better[1][1]]))
        choice = better[0] if better and not tied else None
        decisions.append({"from": a, "to": choice[1] if choice else None,
                          "delta_e_ab": choice[0] if choice else None})
    return decisions


def freeze_choices(koo_xyY, brightness):
    hues, versions = sato_inputs()
    result, cost_controls = {}, {}
    for label, xyY in versions.items():
        predicted = predict(koo_xyY, brightness, xyY, koo_xyY[12])
        lab = colour.XYZ_to_Lab(colour.xyY_to_XYZ(xyY) / SATO_WHITE[2], SATO_WHITE[:2])
        result[label] = {method: choose(scores, lab, hues) for method, scores in predicted.items()}
        cost_controls[label] = {
            method: choose(xyY[:, 2], lab, hues, [r["delta_e_ab"] or 0 for r in choices])
            for method, choices in result[label].items()
        }
    return result, cost_controls


def evaluate_edges(frozen, controls):
    # No outcome is read until every choice on both coordinate interpretations exists.
    ratings = {(r.cohort, r.observer, r.session, r.stimulus): r.centipoints
               for r in load() if r.scale == "cleanliness"}
    edges = {(r["from"], r["to"]) for source in (frozen, controls) for methods in source.values()
             for choices in methods.values() for r in choices if r["to"] is not None}
    for version, methods in frozen.items():
        for method, choices in methods.items():
            for compare in (methods["luminance"], controls[version][method]):
                for a, b in zip(compare, choices, strict=True):
                    start = a["from"] if a["to"] is None else a["to"]
                    end = b["from"] if b["to"] is None else b["to"]
                    if start != end:
                        edges.add((start, end))
    results = []
    for a, b in sorted(edges):
        groups = {}
        for group, n in COHORTS.items():
            diffs = np.array([[ratings[group, p, s, a] - ratings[group, p, s, b] for s in (1, 2)]
                              for p in range(1, n+1)])
            cleaner = int((diffs > 0).all(axis=1).sum())
            dirtier = int((diffs < 0).all(axis=1).sum())
            groups[group] = {"cleaner_twice": cleaner, "dirtier_twice": dirtier,
                             "mixed_or_tied": n-cleaner-dirtier,
                             "session_median_gain_centipoints": np.median(diffs, axis=0).tolist()}
        results.append({"from": a, "to": b, "cohorts": groups})
    return results


def summarize_actions(choices, edges):
    chosen = [r for r in choices if r["to"] is not None]
    costs = [r["delta_e_ab"] for r in chosen]
    all_positive = any_negative = 0
    for r in chosen:
        medians = [m for g in edges[r["from"], r["to"]].values()
                   for m in g["session_median_gain_centipoints"]]
        all_positive += min(medians) > 0
        any_negative += min(medians) < 0
    return {"chosen": len(chosen), "abstained": len(choices)-len(chosen),
            "sum_delta_e_ab": sum(costs), "median_delta_e_ab": float(np.median(costs)) if costs else None,
            "all_cohort_session_medians_positive": all_positive,
            "any_cohort_session_median_negative": any_negative,
            "zero_without_negative": len(chosen)-all_positive-any_negative}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("koo_pdf", type=Path)
    parser.add_argument("--appearance-only", action="store_true", help="do not open the Clean ratings")
    args = parser.parse_args()
    xyY, brightness = read_koo(args.koo_pdf)
    frozen, controls = freeze_choices(xyY, brightness)
    digest = sha256(json.dumps(frozen, sort_keys=True).encode()).hexdigest()
    report = {"koo_pdf_sha256": KOO_SHA, "sato_archive_sha256": SOURCE_SHA256,
              "colour_version": colour.__version__, "held_sectors": held_sectors(xyY, brightness),
              "choices": frozen, "choices_sha256": digest, "retrospective_y_at_method_cost": controls}
    if not args.appearance_only:
        report["observed_edges"] = evaluate_edges(frozen, controls)
        edges = {(r["from"], r["to"]): r["cohorts"] for r in report["observed_edges"]}
        report["action_summaries"] = {
            name: {version: {method: summarize_actions(rows, edges) for method, rows in methods.items()}
                   for version, methods in selections.items()}
            for name, selections in (("frozen", frozen), ("retrospective_y_at_method_cost", controls))
        }
    print(json.dumps(report, ensure_ascii=False, allow_nan=False, indent=2))


if __name__ == "__main__":
    main()
