"""Published Sato stimuli, naming guard, and evaluation panel for local choice."""

import csv
from decimal import Decimal, localcontext
from fractions import Fraction
from hashlib import sha256
from io import StringIO
from itertools import combinations

from extract_human_ratings import COHORTS, parse_responses, stimulus_join


def xyz(x, y, luminance):
    return x * luminance / y, luminance, (1 - x - y) * luminance / y


# White point measured on the display in Sato and Inoue, Methods.
WHITE = xyz(0.31, 0.32, 99.93)


def lab(coordinates, cube_root):
    delta = 6 / 29

    def component(value):
        return cube_root(value) if value > delta**3 else value / (3 * delta**2) + 4 / 29

    x, y, z = (component(value / white) for value, white in zip(coordinates, WHITE))
    return 116 * y - 16, 500 * (x - y), 200 * (y - z)


def table_xyz():
    rows = sorted(stimulus_join(), key=lambda row: row["raw_stimulus_id"])
    if [row["raw_stimulus_id"] for row in rows] != list(range(32)):
        raise ValueError("Sato stimulus roster")
    return [xyz(*(float(row["xyY_decimal_tokens"][key]) for key in ("x", "y", "Y")))
            for row in rows]


def guarded_coordinates(source):
    lines = source.read("dataset_ver2/exp2_stimuli.txt").decode("utf-8-sig").splitlines()
    reader = csv.DictReader(lines, delimiter="\t")
    archive = [tuple(float(row[key]) for key in ("s_X", "s_Y", "s_Z")) for row in reader]
    if len(archive) != 33:
        raise ValueError("Expected 32 positional stimuli and one background")
    catalogs = {"archive_xyz": archive[:32], "table_s1": table_xyz()}
    # Costs are rational numbers of archived binary64 Lab coordinates. Platform
    # cube roots can differ by one ulp, which survives conversion to a fraction.
    with localcontext() as context:
        context.prec = 70
        exponent = Decimal(1) / 3

        def cube_root(value):
            return float(Decimal.from_float(value) ** exponent)

        return {name: [tuple(map(Fraction, lab(row, cube_root))) for row in rows]
                for name, rows in catalogs.items()}


def panels():
    calibration, evaluation = [], []
    for group, size in COHORTS.items():
        def split_key(index):
            return sha256(f"cln117-participant:{group}:{index:03d}".encode()).digest()

        ordered = sorted(range(1, size + 1), key=split_key)
        calibration.extend((group, i) for i in ordered[:size // 2])
        evaluation.extend((group, i) for i in ordered[size // 2:])
    return calibration, evaluation


def naming(source, group, person):
    sessions = []
    for session in (1, 2):
        name = f"dataset_ver2/naming/{group}/{group}subject{person:03d}_{session}_colornaming.txt"
        records = csv.reader(StringIO(source.read(name).decode("utf-8-sig")), delimiter="\t")
        pairs = [(int(row[0]), int(row[3])) for row in records if row]
        if sorted(i for i, _ in pairs) != list(range(32)) or any(code not in range(11) for _, code in pairs):
            raise ValueError("Sato naming roster")
        sessions.append([code for _, code in sorted(pairs)])
    return sessions


def guards_for(source, calibration):
    by_group = {group: [] for group in COHORTS}
    for group, person in calibration:
        by_group[group].append(naming(source, group, person))
    guards = {}
    for family in range(0, 32, 4):
        for i, j in combinations(range(family, family + 4), 2):
            # One participant counts once if either session distinguishes the pair.
            fractions = [Fraction(sum(any(s[i] != s[j] for s in person)
                                      for person in group), len(group))
                         for group in by_group.values()]
            guards[i, j] = max(fractions)
    return guards


def held_observations(source, evaluation):
    people = []
    for group, person in evaluation:
        responses = []
        for session in (1, 2):
            name = f"dataset_ver2/affective/cleanliness/{group}/{group}subject{person:03d}_{session}_cleanness.txt"
            records, _ = parse_responses(source.read(name))
            responses.append([records[i] for i in range(32)])
        people.append({"group": group, "naming": naming(source, group, person), "dirty_centipoints": responses})
    return people
