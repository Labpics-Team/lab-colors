"""Issue and validate offline observer packets for the matched-raster pilot.

The issued roster is private, frozen and authoritative for import. No network,
personal identifiers or simulated observations in study mode.
"""
import argparse
import base64
import hashlib
import json
import math
import re
import secrets
import tempfile
from collections import Counter, defaultdict
from functools import lru_cache
from pathlib import Path

from generate_cleanliness_spatial_pilot import (
    CONTRASTS, PALETTES, SCALE, SIDE, generate, masks, render, schedule,
)

VERSION = "lab-colors-observer-pilot-v1"
PIXELS = SIDE * SCALE
GAP = 64
TEMPLATE = Path(__file__).with_name("cleanliness_observer_pilot.html")
ANSWERS = {"left", "right", "tie", "missing"}
MODES = {"observer", "fixture"}
MAX_BYTES = 64 * 1024
MIN_REPEAT_SEPARATION = 5


def canonical(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=True).encode()


def digest(value):
    return hashlib.sha256(value).hexdigest()


def integer(value, low, high):
    return type(value) is int and low <= value <= high


def code_valid(value):
    return isinstance(value, str) and re.fullmatch(r"[a-f0-9]{32}", value) is not None


def strict_load(raw):
    def pairs(values):
        d = {}
        for k, v in values:
            if k in d:
                raise ValueError("duplicate JSON field")
            d[k] = v
        return d
    def constant(value):
        raise ValueError("nonfinite JSON value")
    return json.loads(raw, object_pairs_hook=pairs, parse_constant=constant)


def planned_trials(seed, form):
    trials = schedule(seed, form)
    # First exposure is always primary; independently randomized mirrored repeat block.
    return sorted(trials, key=lambda t: t["repeat"])


def repeat_separation(seed):
    trials = planned_trials(seed, 0)
    positions = defaultdict(list)
    for i, t in enumerate(trials):
        if t["contrast"] == "arrangement-at-fixed-edges":
            positions[t["palette"]].append(i)
    return min(b-a for a,b in positions.values())


def first_seed(start):
    # Outcome-free selection by schedule geometry, before any observer answers.
    for seed in range(start, min(start+100_000, 2**32)):
        if repeat_separation(seed) >= MIN_REPEAT_SEPARATION:
            return seed
    raise ValueError("no sufficiently separated schedule")


@lru_cache(maxsize=8)
def pixel_hashes():
    return {
        f"{palette}/{name}.png": digest(render(mask, a, b).tobytes())
        for palette, (_, a, b) in PALETTES.items() for name, mask in masks().items()
    }


def design(seed, form, mode, participant):
    if (not integer(seed, 0, 2**32-1) or not integer(form, 0, 1)
            or mode not in MODES or not code_valid(participant)):
        raise ValueError("invalid study assignment")
    if repeat_separation(seed) < MIN_REPEAT_SEPARATION:
        raise ValueError("repeat too close to primary")
    spec = {"schema": VERSION, "seed": seed, "form": form, "mode": mode,
            "participant_id": participant,
            "template_sha256": digest(TEMPLATE.read_text(encoding="utf-8").encode()),
            "size_px": PIXELS, "gap_px": GAP, "language": "ru",
            "background_rgb8": [128, 128, 128],
            "pixel_hashes": pixel_hashes(), "trials": planned_trials(seed, form),
            "contrasts": CONTRASTS, "palettes": {p: part for p,(part,_,_) in PALETTES.items()}}
    return {**spec, "packet_id": digest(canonical(spec))}


def verified_images(seed, form):
    with tempfile.TemporaryDirectory() as tmp:
        folder = Path(tmp)
        generate(folder, seed, form)
        manifest = strict_load((folder/"manifest.json").read_bytes())
        images = {}
        for path, expected in pixel_hashes().items():
            palette, name = path.split("/")
            actual = manifest["palettes"][palette]["stimuli"][Path(name).stem]
            raw = (folder/path).read_bytes()
            if actual["pixel_sha256"] != expected or actual["file_sha256"] != digest(raw):
                raise ValueError("generator mismatch")
            images[path] = "data:image/png;base64," + base64.b64encode(raw).decode("ascii")
        return images


def build_html(out, spec, images):
    if set(images) != set(spec["pixel_hashes"]):
        raise ValueError("incomplete image roster")
    payload = json.dumps({**spec, "images": images}, separators=(",", ":"), ensure_ascii=True)
    template = TEMPLATE.read_text(encoding="utf-8")
    if digest(template.encode()) != spec["template_sha256"] or template.count("__PILOT_PAYLOAD__") != 1:
        raise ValueError("template identity mismatch")
    with out.open("x", encoding="utf-8", newline="\n") as f:
        f.write(template.replace("__PILOT_PAYLOAD__", payload))
    return digest(out.read_bytes())


def issue(out, count, seed, mode="observer"):
    if not integer(count, 2, 200) or count % 2:
        raise ValueError("issue an even number of 2–200 invitations")
    if not integer(seed, 0, 2**32-1) or mode not in MODES:
        raise ValueError("invalid seed or mode")
    if repeat_separation(seed) < MIN_REPEAT_SEPARATION:
        raise ValueError(f"choose a separated seed (e.g. {first_seed(seed)})")
    out.mkdir(parents=True, exist_ok=True)
    if any(out.iterdir()):
        raise ValueError("issue into an empty directory")
    images = verified_images(seed, 0)
    issued = {}
    for i in range(count):
        participant = secrets.token_hex(16)
        while participant in issued:
            participant = secrets.token_hex(16)
        spec = design(seed, i % 2, mode, participant)
        filename = f"pilot-{i+1:03}.html"
        issued[participant] = {"design": spec, "file": filename,
                               "html_sha256": build_html(out/filename, spec, images)}
    roster = {"schema": VERSION, "mode": mode, "issued": issued}
    (out/"PRIVATE-roster.json").write_bytes(canonical(roster)+b"\n")
    return roster


def number(value, low, high):
    return type(value) in (int, float) and math.isfinite(value) and low <= value <= high


def exact_keys(obj, keys):
    if not isinstance(obj, dict) or set(obj) != set(keys):
        raise ValueError("unexpected record fields")


def read_roster(path, mode):
    roster = strict_load(path.read_bytes())
    exact_keys(roster, ("schema", "mode", "issued"))
    if roster["schema"] != VERSION or roster["mode"] != mode or not isinstance(roster["issued"], dict):
        raise ValueError("wrong roster protocol or mode")
    issued = roster["issued"]
    if not issued:
        raise ValueError("empty roster")
    files = set()
    for participant, entry in issued.items():
        exact_keys(entry, ("design", "file", "html_sha256"))
        s = entry["design"]
        if not code_valid(participant) or s["participant_id"] != participant or s["mode"] != mode or s["schema"] != VERSION:
            raise ValueError("bad roster assignment")
        if s["packet_id"] != digest(canonical({k:v for k,v in s.items() if k != "packet_id"})):
            raise ValueError("roster design hash mismatch")
        if not re.fullmatch(r"pilot-[0-9]{3}\.html", entry["file"]) or entry["file"] in files:
            raise ValueError("bad or duplicate packet filename")
        files.add(entry["file"])
        if not isinstance(entry["html_sha256"], str) or not re.fullmatch(r"[a-f0-9]{64}", entry["html_sha256"]):
            raise ValueError("bad HTML hash")
    return roster


def verify_issued(path, mode):
    roster = read_roster(path, mode)
    for entry in roster["issued"].values():
        file = path.parent/entry["file"]
        if digest(file.read_bytes()) != entry["html_sha256"]:
            raise ValueError(f"changed packet: {file.name}")
    return len(roster["issued"])


def validate_record(record, roster, mode="observer"):
    exact_keys(record, ("schema", "packet_id", "seed", "form", "mode", "participant_id",
                        "consent", "conditions", "responses"))
    if record["schema"] != VERSION or record["mode"] != mode or record["consent"] is not True:
        raise ValueError("wrong protocol, study mode or missing consent")
    participant = record["participant_id"]
    if not code_valid(participant) or participant not in roster["issued"]:
        raise ValueError("unissued participant code")
    spec = roster["issued"][participant]["design"]
    if (record["packet_id"] != spec["packet_id"] or record["seed"] != spec["seed"]
            or record["form"] != spec["form"] or spec["mode"] != mode
            or not integer(record["seed"],0,2**32-1) or not integer(record["form"],0,1)):
        raise ValueError("packet assignment mismatch")
    c = record["conditions"]
    exact_keys(c, ("dpr", "viewport_width", "viewport_height", "width_mm", "distance_cm",
                   "display_settings_confirmed", "interruptions", "canvas_verified"))
    if (not number(c["dpr"], .5, 8) or not integer(c["viewport_width"], 760, 32768)
            or not integer(c["viewport_height"], 520, 32768)
            or c["viewport_width"]*c["dpr"] < 2*spec["size_px"]+spec["gap_px"]+32):
        raise ValueError("invalid display geometry")
    if c["canvas_verified"] is not True or c["display_settings_confirmed"] is not True:
        raise ValueError("missing display preparation or canvas verification")
    if not integer(c["interruptions"], 0, 100000):
        raise ValueError("invalid interruption count")
    width, distance = c["width_mm"], c["distance_cm"]
    if (width is None) != (distance is None) or (width is not None and
            (not number(width, 10, 500) or not number(distance, 15, 200))):
        raise ValueError("invalid measured viewing geometry")
    responses = record["responses"]
    if not isinstance(responses, list) or len(responses) != len(spec["trials"]):
        raise ValueError("incomplete or duplicated trial roster")
    for row, trial in zip(responses, spec["trials"]):
        exact_keys(row, ("trial_id", "response"))
        if row["trial_id"] != trial["trial_id"] or not isinstance(row["response"], str) or row["response"] not in ANSWERS:
            raise ValueError("unexpected trial identity, order or response")
    return spec


def load_records(paths, roster, mode):
    participants = set()
    for path in paths:
        raw = path.read_bytes()
        if len(raw) > MAX_BYTES:
            raise ValueError(f"{path.name}: oversized response file")
        record = strict_load(raw)
        spec = validate_record(record, roster, mode)
        participant = record["participant_id"]
        if participant in participants:
            raise ValueError("duplicate participant/session ID; remove duplicate exports")
        participants.add(participant)
        yield record, spec


def canonical_response(trial, answer, contrasts):
    """First named pattern = -1, second = +1; tie and missing stay distinct."""
    if answer == "missing":
        return None
    if answer == "tie":
        return 0
    selected = trial[answer].split("/")[-1].removesuffix(".png")
    first, second = contrasts[trial["contrast"]]
    if selected == first:
        return -1
    if selected == second:
        return 1
    raise ValueError("unexpected stimulus")


def summarize(records, roster, partition, mode="observer"):
    if partition not in {"development", "holdout"}:
        raise ValueError("choose a single partition explicitly")
    specs = [v["design"] for v in roster["issued"].values()]
    first = specs[0]
    # Do not silently pool changes of instruction, stimuli or partition.
    invariants = ("template_sha256", "pixel_hashes", "contrasts", "palettes", "language",
                  "size_px", "gap_px", "background_rgb8")
    if any(any(s[k] != first[k] for k in invariants) for s in specs):
        raise ValueError("mixed protocol versions")
    contrasts = first["contrasts"]
    palettes = [p for p, part in first["palettes"].items() if part == partition]
    cells = defaultdict(Counter)
    repeated = Counter()
    by_observer = defaultdict(list)
    assignments = Counter()
    n = measured = any_interruptions = 0
    labels = {-1:"first", 1:"second", 0:"tie", None:"missing"}
    for record, spec in records:
        n += 1
        assignments[(record["seed"], record["form"])] += 1
        measured += record["conditions"]["width_mm"] is not None
        any_interruptions += record["conditions"]["interruptions"] > 0
        values = {}
        for t, r in zip(spec["trials"], record["responses"]):
            if t["partition"] == partition:
                values[t["palette"],t["contrast"],t["repeat"]] = canonical_response(t,r["response"],contrasts)
        for p in palettes:
            for contrast in contrasts:
                cells[p,contrast][labels[values[p,contrast,0]]] += 1
            a,b = [values[p,"arrangement-at-fixed-edges",i] for i in (0,1)]
            repeated["missing" if None in (a,b) else "agree" if a == b else "disagree"] += 1
        for contrast in contrasts:
            v = [values[p,contrast,0] for p in palettes]
            if None not in v:
                by_observer[contrast].append(sum(v)/len(v))
    return {"schema": VERSION, "mode": mode, "partition": partition,
            "issued_count":len(specs), "session_count":n, "measured_geometry_sessions":measured,
            "sessions_with_interruptions":any_interruptions,
            "assignments":[{"seed":s,"form":f,"sessions":c} for (s,f),c in sorted(assignments.items())],
            "cells":[{"palette":p,"contrast":k,"first_pattern":contrasts[k][0],
                      "second_pattern":contrasts[k][1],
                      "counts":{label:cells[p,k][label] for label in ("first","second","tie","missing")}}
                     for p in palettes for k in contrasts],
            "observer_level":{k:{"complete_sessions":len(by_observer[k]),
                                  "incomplete_sessions":n-len(by_observer[k]),
                                  "mean_signed_choice":(sum(by_observer[k])/len(by_observer[k])
                                                        if by_observer[k] else None)}
                              for k in contrasts},
            "repeat_consistency":{k:repeated[k] for k in ("agree","disagree","missing")},
            "limitations":["Self-report with issued codes; not proof of distinct humans.",
                           "Descriptive pilot, not independent population inference or NotDirtier.",
                           "Canvas readback is not emitted-light or physical display calibration."]}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="action",required=True)
    build = sub.add_parser("issue")
    build.add_argument("out",type=Path)
    build.add_argument("--count",type=int,required=True)
    build.add_argument("--seed",type=int,required=True)
    build.add_argument("--fixture",action="store_true")
    verify = sub.add_parser("verify")
    verify.add_argument("roster",type=Path)
    verify.add_argument("--fixtures",action="store_true")
    analysis = sub.add_parser("analyze")
    analysis.add_argument("roster",type=Path)
    analysis.add_argument("responses",type=Path,nargs="+")
    analysis.add_argument("--partition",choices=("development","holdout"),required=True)
    analysis.add_argument("--fixtures",action="store_true")
    args = parser.parse_args()
    if args.action == "issue":
        mode = "fixture" if args.fixture else "observer"
        roster = issue(args.out,args.count,args.seed,mode)
        print(f"Issued {len(roster['issued'])} invitations; no responses collected")
    else:
        mode = "fixture" if args.fixtures else "observer"
        if args.action == "verify":
            print(f"Verified {verify_issued(args.roster,mode)} frozen HTML packets")
        else:
            roster = read_roster(args.roster,mode)
            print(json.dumps(summarize(load_records(args.responses,roster,mode),roster,args.partition,mode),indent=2))


if __name__ == "__main__":
    main()
