"""Reproduce the retrospective gray-surround swatch comparison, not a UI validation.

Default: open Sato supplements already in the repository, using the original
117 evaluation observer split. An optional local agents-config archive adds
the two frozen Fang controls. Print only aggregate results, never readout rows.
"""
import argparse
import json
import math
from collections import Counter
from pathlib import Path

from extract_human_ratings import open_sato
from sato_choice_inputs import guarded_coordinates, held_observations, panels


def comparable(a, b):
    l, x, y = map(float, a)
    ll, xx, yy = map(float, b)
    ca, cb = math.hypot(x, y), math.hypot(xx, yy)
    return (30 <= min(l, ll) <= max(l, ll) <= 92
            and 24 <= min(ca, cb) <= max(ca, cb) <= 85
            and 10 <= math.dist(a, b) <= 40
            and x * xx + y * yy >= math.cos(math.radians(15)) * ca * cb)


def replay(archive=None):
    with open_sato() as sato:
        versions = tuple(guarded_coordinates(sato).values())
        observers = held_observations(sato, panels()[1])
    n = len(versions[0])
    edges = [(i, j) for i in range(n) for j in range(i // 4 * 4, i // 4 * 4 + 4)
             if i != j and all(comparable(colors[i], colors[j]) for colors in versions)]
    distance = {e: max(math.dist(v[e[0]], v[e[1]]) for v in versions) for e in edges}

    def lighter(i, j):
        return all(v[j][0] - v[i][0] >= 1 for v in versions)

    def more_chromatic(i, j):
        return all(math.hypot(*v[j][1:]) - math.hypot(*v[i][1:]) >= 1 for v in versions)

    def pick(direction, costs=None):
        return [min(options, key=lambda e: (distance[e], e[1])) for i in range(n)
                if (options := [e for e in edges if e[0] == i and direction(*e)
                                and (costs is None or distance[e] <= costs.get(i, 0))])]

    selected = pick(lambda i, j: lighter(i, j) and more_chromatic(i, j))
    caps = {i: distance[i, j] for i, j in selected}
    equal_budget_lightness = [max((e for e in edges if e[0] == i and distance[e] <= caps[i]
                                   and lighter(*e)), key=lambda e: min(v[e[1]][0]-v[i][0] for v in versions))
                              for i in caps]
    picks = {"NoMove": [], "L_and_C": selected, "L_only": pick(lighter),
             "L_only_same_budget": equal_budget_lightness, "C_only": pick(more_chromatic)}
    if archive is not None:
        from compare_cleanliness_guarded_choice import uniform_ticks
        from compare_cleanliness_local_choice import Archive, frozen_models

        models = frozen_models(Archive(archive))
        for name in ("Fang_primary_spatial", "Fang_RankSVM"):
            scores = [[uniform_ticks(models[name], color) for color in v] for v in versions]

            def direction(i, j):
                return all(row[j] > row[i] for row in scores)

            picks[name] = pick(direction)
            picks[name + "_same_budget"] = pick(direction, caps)

    def readout(choices, people):
        deltas = [ratings[i] - ratings[j] for person in people for ratings in person["dirty_centipoints"]
                  for i, j in choices]
        signs = Counter((d > 0) - (d < 0) for d in deltas)
        return {"better": signs[1], "worse": signs[-1], "tie": signs[0],
                "mean_gain_0_to_10": sum(deltas) / (len(people) * 2 * n * 100)}

    cohorts = sorted({p["group"] for p in observers})
    return {"evaluated_observers": len(observers), "repeats": 2, "starts": n, "pairs": len(edges) // 2,
            "different_at_same_L_budget": len(set(selected) - set(equal_budget_lightness)),
            "policies": {name: {"changes": len(choices), "no_move": n - len(choices),
                                "sum_delta_e_ab": sum(distance[e] for e in choices),
                                **readout(choices, observers),
                                "cohorts": {g: readout(choices, [p for p in observers if p["group"] == g])
                                            for g in cohorts}}
                         for name, choices in picks.items()}}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("agents_config", nargs="?", type=Path, help="local archive of the historical Fang controls")
    print(json.dumps(replay(parser.parse_args().agents_config), indent=2, allow_nan=False))
