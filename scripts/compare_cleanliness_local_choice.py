"""Retrospective, source-held-out choice among measured alternatives.
Run: python scripts/compare_cleanliness_local_choice.py [AGENTS_CONFIG] --output FILE
The public controls require NumPy and read two pinned upstream CSV files.
No new observations, author labels, population probabilities, or runtime release.
"""
import argparse
import csv
import io
from dataclasses import dataclass
from fractions import Fraction as Q
import hashlib
import json
import lzma
from pathlib import Path
import subprocess

import numpy as np

from compare_cleanliness_studies import JIANG_BLOBS, patches, shirts
from extract_human_ratings import JOIN_SHA256, SOURCE_SHA256

HISTORY = "ecb95bbddaa7cafe8e74c8b31e4406b5e89bcd94"
FANG = "acbaba5e5506242d6455866071f62b2bbd44f1f0"
RANK = "1d35ec9178118fe7fb209de34cb34a0334f0507d"
BASE = "plans/lab-colors/evidence/research/cleanliness/cleanliness-area-field-20261123/h6-resolution/"
LEARNER = "plans/lab-colors/reference/cleanliness-candidate/fang-field-learner-20260912/"
EDIT = "plans/lab-colors/evidence/research/cleanliness/vos-materialized-local-policy-20260924/"
RECIPES = ("linear_mean_D65", "linear_mean_D50", "encoded_mean_D65", "encoded_mean_D50")
BUDGETS = (10, 20, 40, None)
TRAIN_BUDGET = 20
PENALTY = 1.0
SCALE_FLOOR = 0.01
# Training features: ten additive moments from the archived field representation,
# two extrema relative to mean, six centered spatial products, nine region contrasts.
ADD = (0, 1, 2, 5, 6, 7, 8, 9, 10, 11)
DIM = len(ADD) + 17
TOL = 1e-12


class Archive:
    def __init__(self, path):
        self.path = Path(path)
        self.receipts = {}

    def bytes(self, commit, file):
        key = commit + ":" + file
        value = subprocess.check_output(["git", "-C", str(self.path), "show", key])
        self.receipts[key] = hashlib.sha256(value).hexdigest()
        return value

    def json(self, commit, file):
        raw = self.bytes(commit, file)
        return json.loads(lzma.decompress(raw) if file.endswith(".xz") else raw)


def nominal_features(cells):
    """4x4, top-down row-major; historical Fang/H6 normalization and features."""
    z = np.asarray(cells, dtype=float)
    if z.shape != (16, 3) or not np.isfinite(z).all() or not ((0 <= z[:, 0]) & (z[:, 0] <= 100)).all():
        raise ValueError("Invalid 16-cell nominal Lab field")
    z = z.reshape(4, 4, 3) / [100, 128, 128]
    l, a, b = z.reshape(16, 3).T
    return np.r_[l.mean(), (l*l).mean(), (l*l*l).mean(), l.min(), l.max(),
                 a.mean(), b.mean(), (a*a).mean(), (b*b).mean(),
                 (l*a).mean(), (l*b).mean(), (a*b).mean(),
                 (z[:, :-1]*z[:, 1:]).mean(axis=(0, 1)),
                 (z[:-1]*z[1:]).mean(axis=(0, 1)),
                 (z[1:3, 1:3].mean(axis=(0, 1))-z.reshape(16, 3).mean(axis=0))*4/3,
                 z[:2].mean(axis=(0, 1))-z[2:].mean(axis=(0, 1)),
                 z[:, :2].mean(axis=(0, 1))-z[:, 2:].mean(axis=(0, 1))]


def separated(f):
    """Composition-specific residual vanishes for a uniform field.
    No invented position or geometry for incomplete fields."""
    f = np.asarray(f, dtype=float)
    mu = f[[0, 5, 6]]
    return np.r_[f[list(ADD)], f[3:5]-f[0], f[12:15]-mu*mu,
                 f[15:18]-mu*mu, f[18:27]]


def ranks(values):
    """Within-source/group empirical midrank in [0,1], ties preserved."""
    a = np.asarray(values, dtype=float)
    if a.ndim != 1 or not len(a) or not np.isfinite(a).all():
        raise ValueError("Invalid outcome ranks")
    return ((a[:, None] > a[None, :]).sum(axis=1)
            + .5*(a[:, None] == a[None, :]).sum(axis=1)) / len(a)


@dataclass
class Catalog:
    name: str
    ids: tuple
    cells: np.ndarray
    raw: np.ndarray
    # A true entry means an observed alternative in this source's domain.
    allowed: np.ndarray
    outcomes: dict
    units: str
    scope: str

    def __post_init__(self):
        n = len(self.ids)
        if not n or len(set(self.ids)) != n or self.cells.shape != (n, 16, 3) or self.raw.shape != (n, 27):
            raise ValueError("Catalog roster or feature dimension")
        if not np.isfinite(self.cells).all() or not np.isfinite(self.raw).all():
            raise ValueError("Nonfinite field")
        if (self.allowed.shape != (n, n) or self.allowed.dtype != np.bool_
                or not self.allowed.diagonal().all() or not np.array_equal(self.allowed, self.allowed.T)):
            raise ValueError("Invalid alternative domain")
        if not self.outcomes or any(np.asarray(v).shape != (n,) or not np.isfinite(v).all() for v in self.outcomes.values()):
            raise ValueError("Outcome roster")

    def design(self):
        return np.array([separated(f) for f in self.raw])

    def distance(self):
        # RMS of Euclidean Lab displacement over 16 equal-area cells; neither
        # actual raster cost nor a calibrated JND or product identity bound.
        delta = self.cells[:, None]-self.cells[None, :]
        return np.sqrt(np.square(delta).sum(axis=-1).mean(axis=-1))

    def alternatives(self, budget):
        d = self.distance()
        ok = self.allowed.copy()
        if budget is not None:
            ok &= d <= budget
        return [np.flatnonzero(row) for row in ok]


def points(name, data, scope):
    coords, hist = data
    ids = tuple(sorted(coords))
    groups = sorted({g for g, _ in hist})
    values = {g: np.array([sum(v*n for v, n in hist[g, i].items()) /
                           hist[g, i].total() for i in ids]) for g in groups}
    if name == "Sato":
        values = {g: v/100 for g, v in values.items()}
    cells = np.array([np.tile(coords[i], (16, 1)) for i in ids])
    return Catalog(name, ids, cells, np.array([nominal_features(c) for c in cells]),
                   np.ones((len(ids), len(ids)), dtype=bool), values,
                   "clean-oriented points (Sato negative dirty 0..10; Jiang -3..3)", scope)


def scene_catalog(name, rows, outcomes, pairs, scope):
    ids = tuple(row["id"] for row in rows)
    # Use the midpoint of the exact archived Lab cell enclosures, not the
    # source's condition names or geometry inferred from ratings.
    mid = lambda bounds: float(sum(map(Q, bounds))/2)
    cells = np.array([[[mid(component) for component in cell]
                       for cell in row["row_major_lab"]] for row in rows])
    feature_bounds = np.array([[[float(Q(v)) for v in b] for b in row["features"]] for row in rows])
    raw = np.array([nominal_features(c) for c in cells])
    if not ((raw >= feature_bounds[:, :, 0]-TOL) & (raw <= feature_bounds[:, :, 1]+TOL)).all():
        raise ValueError("Historical feature enclosure mismatch")
    allowed = np.array([[a == b or (a, b) in pairs for b in ids] for a in ids], dtype=bool)
    return Catalog(name, ids, cells, raw, allowed,
                   {world: np.array([float(Q(v[i])) for i in ids]) for world, v in outcomes.items()},
                   "source printed mean", scope)


def load_catalogs(archive, point_sources):
    fields = archive.json(HISTORY, BASE+"FIELDS.json.xz")["fields"]["4"]
    vos = archive.json(HISTORY, BASE+"baseline/inputs/vos-results.json.xz")["means"]
    duyan_rows = archive.json(HISTORY, BASE+"baseline/inputs/duyan-observations.json")["conditions"]
    duyan = {w: {r["id"]: r[w] for r in duyan_rows} for w in ("table1", "figure10_and_11b")}
    proof = archive.json(FANG, EDIT+"EDIT-SOURCE-PROOF.json")
    pairs = {(r["before"], r["after"]) for r in proof["accepted"]
             if r["outside_changed_pixels"] == 0 and r["before_unchanged"]
             and r["applied_rgb_sha256"] == r["target_rgb_sha256"]}
    if len(pairs) != proof["accepted_directions"] or len(pairs) != 50:
        raise ValueError("Vos exterior evidence mismatch")
    dpairs = {(a["id"], b["id"]) for a in duyan_rows for b in duyan_rows
              if a["hue"] == b["hue"] and a["id"] != b["id"]}
    return {recipe: {**point_sources,
        "Vos": scene_catalog("Vos", fields["vos"]["inset0:"+recipe], vos, pairs,
                             "exact archived exterior-protected publication JPEG alternatives; proxy fields"),
        "Duyan": scene_catalog("Duyan", fields["duyan"]["inset0:"+recipe], duyan, dpairs,
                               "same hue, same published scene; not exact exterior-protected trial pixels")}
        for recipe in RECIPES}


def frozen_models(archive):
    models = {}
    for branch in ("primary", "secondary"):
        doc = archive.json(FANG, LEARNER+branch+"/MODEL.json")
        for family in ("L", "palette", "spatial"):
            models["Fang_"+branch+"_"+family] = doc["fitted"]["models"][family]
    models["Fang_RankSVM"] = archive.json(RANK, LEARNER+"ranking-result.json")["model"]
    return models


def frozen_score(model, raw):
    cols = model["columns"]
    if (model["kind"] != "robust-linear/1" or not len(cols) == len(model["beta"]) ==
            len(model["centers"]) == len(model["scales"]) or len(set(cols)) != len(cols)
            or any(i not in range(27) for i in cols)):
        raise ValueError("Invalid frozen model")
    beta, centers, scale = (np.array([float(Q(v)) for v in model[k]])
                             for k in ("beta", "centers", "scales"))
    if not (scale > 0).all():
        raise ValueError("Invalid frozen scale")
    score = ((raw[:, cols]-centers)/scale)@beta
    # Frozen historical nearest-even score quanta, evaluated in binary64 here.
    # This is a midpoint diagnostic, not the original exact arithmetic proof.
    return np.rint(score*1e10)/1e10


def local_features(before, after):
    """Antisymmetric direction of a local edit, relative to its own midpoint
    and average four-neighbor surround. No hue-angle singularity or absolute
    position. Uses the same 16 nominal cells, not guessed pixel masks.

    Normalize by total normalized Lab displacement so a small changed region
    is not treated as an equally small change in *local* color direction.
    Non-potential pair features are a research comparator, not an ordering
    or a repeatable application policy.
    """
    a, b = np.asarray(before)/[100, 128, 128], np.asarray(after)/[100, 128, 128]
    delta = b-a
    mass = np.linalg.norm(delta, axis=-1).sum(axis=-1, keepdims=True)
    mid = (a+b)/2
    operator = np.zeros((16, 16))
    for i in range(16):
        r, c = divmod(i, 4)
        adjacent = [4*y+x for y, x in ((r-1,c),(r+1,c),(r,c-1),(r,c+1))
                    if 0 <= y < 4 and 0 <= x < 4]
        operator[i, adjacent] = 1/len(adjacent)
        operator[i, i] = -1
    neighbors = operator@mid
    leading = delta.shape[:-2]
    values = np.concatenate((delta.sum(axis=-2),
                 (delta.swapaxes(-1,-2)@mid).reshape(*leading,9),
                 (delta.swapaxes(-1,-2)@neighbors).reshape(*leading,9)), axis=-1)
    return np.divide(values, mass, out=np.zeros_like(values), where=mass>0)


def local_design(catalog):
    x = local_features(catalog.cells[:, None], catalog.cells[None, :])
    return np.where(catalog.allowed[..., None], x, 0.)


def cases_for(catalogs, world, budget=TRAIN_BUDGET, local=False):
    """No held-out catalog is passed in. Balance source, group/world, start."""
    for name, c in sorted(catalogs.items()):
        x = local_design(c) if local else c.design()
        choices = c.alternatives(budget)
        keys = [world[name]] if name in world else sorted(c.outcomes)
        for k in keys:
            y = ranks(c.outcomes[k])
            w = 1 / (len(catalogs)*len(keys)*len(c.ids))
            for i, js in enumerate(choices):
                yield (x[i, js] if local else x[js]-x[i]), y[js]-y[i], w


def training_scale(cases, dim):
    # Per-case average avoids counting all pairs as independent observations.
    power = sum(w*np.square(x[:, :dim]).mean(axis=0) for x, _, w in cases)
    return np.maximum(np.sqrt(power), SCALE_FLOOR)


def ridge(cases, dim, scale):
    matrix = PENALTY*np.eye(dim)
    rhs = np.zeros(dim)
    for x, y, w in cases:
        d = x[:, :dim]/scale
        matrix += (w/len(y))*(d.T@d)
        rhs += (w/len(y))*(d.T@y)
    return np.linalg.solve(matrix, rhs)


def listwise(cases, dim, scale):
    """Smooth loss-augmented choice, full feasible set (including stay).
    Each source rank regret r_j=max(y)-y_j, and best ties get equal target mass.
    Convex objective: logsumexp(d beta + r) - mean_{best} d beta + L2/2.
    This is a chosen surrogate, not calibrated human probabilities or SPO+ itself.
    """
    rows = []
    for x, y, w in cases:
        d = x[:, :dim]/scale
        r = y.max()-y
        best = d[r == 0].mean(axis=0)
        rows.append((d, r, best, w))

    def objective(beta):
        value = PENALTY*np.dot(beta, beta)/2
        grad = PENALTY*beta
        hessian = PENALTY*np.eye(dim)
        for d, r, best, w in rows:
            z = d@beta+r
            m = z.max()
            e = np.exp(z-m)
            p = e/e.sum()
            mean = p@d
            value += w*(m+np.log(e.sum())-best@beta)
            grad += w*(mean-best)
            centered = d-mean
            hessian += w*((centered*p[:, None]).T@centered)
        return value, grad, hessian

    beta = np.zeros(dim)
    for iteration in range(50):
        value, grad, hessian = objective(beta)
        if np.max(np.abs(grad)) < 1e-9:
            return beta, iteration, float(value)
        step = np.linalg.solve(hessian, grad)
        alpha = 1.
        while objective(beta-alpha*step)[0] > value-1e-4*alpha*np.dot(grad, step)+TOL:
            alpha /= 2
            if alpha < 2**-30:
                raise ValueError("Listwise line search stalled")
        beta -= alpha*step
    raise ValueError("Listwise fit did not converge")


def fit_models(training, world):
    result = {}
    for kind, dim, local in (("additive", len(ADD), False), ("contextual", DIM, False),
                             ("direction", 12, True), ("surround", 21, True)):
        cases = list(cases_for(training, world, local=local))
        if abs(sum(w for _, _, w in cases)-1) > 1e-9:
            raise ValueError("Source weights")
        scale = training_scale(cases, dim)
        coeff = ridge(cases, dim, scale)/scale
        result[kind+"_ridge"] = {"weights": coeff.tolist(), "objective": "rank-difference ridge"}
        coeff, iterations, loss = listwise(cases, dim, scale)
        result[kind+"_choice"] = {"weights": (coeff/scale).tolist(),
                                   "objective": "loss-augmented listwise",
                                   "iterations": iterations, "loss": loss}
    return result


def choose(scores, alternatives, distance):
    scores = np.asarray(scores)
    n = len(alternatives)
    if scores.shape not in ((n,), (n, n)) or not np.isfinite(scores).all():
        raise ValueError("Invalid score roster")
    out = []
    for i, js in enumerate(alternatives):
        if i not in js or any(j < 0 or j >= n for j in js):
            raise ValueError("Missing stay or invalid alternative")
        row = scores[i] if scores.ndim == 2 else scores
        top = max(row[j] for j in js)
        if top <= row[i]+TOL:
            out.append(i)
        else:
            tied = [int(j) for j in js if abs(row[j]-top) <= TOL]
            out.append(min(tied, key=lambda j: (distance[i, j], j)))
    return np.array(out, dtype=int)


def cheapest_consensus(versions, alternatives, distance):
    """Minimum-cost strict improvement under every supplied input version."""
    n = len(alternatives)
    if not versions:
        raise ValueError("Missing prediction versions")
    deltas = []
    for scores in versions:
        s = np.asarray(scores)
        if s.shape == (n,):
            s = s[None, :] - s[:, None]
        elif s.shape == (n, n):
            s = s - s.diagonal()[:, None]
        else:
            raise ValueError("Invalid prediction roster")
        if not np.isfinite(s).all():
            raise ValueError("Nonfinite prediction")
        deltas.append(s)
    strict = np.logical_and.reduce([d > TOL for d in deltas])
    return np.array([min((j for j in js if strict[i, j]),
                        key=lambda j: (distance[i, j], j), default=i)
                     for i, js in enumerate(alternatives)], dtype=int)


def readout(catalog, choice, alternatives, distance=None):
    if distance is None:
        distance = catalog.distance()
    i = np.arange(len(choice))
    moved = choice != i
    if not all(j in js for j, js in zip(choice, alternatives)):
        raise ValueError("Action outside common domain")
    results = {}
    for g, y in catalog.outcomes.items():
        rank = ranks(y)
        delta = y[choice]-y
        rd = rank[choice]-rank
        best = np.array([rank[js].max() for js in alternatives])
        results[g] = {"gain": int(np.count_nonzero(moved & (delta > TOL))),
                      "harm": int(np.count_nonzero(moved & (delta < -TOL))),
                      "tie": int(np.count_nonzero(moved & (abs(delta) <= TOL))),
                      "mean_delta": float(delta.mean()), "rank_gain": float(rd.mean()),
                      "rank_regret": float((best-rank[choice]).mean())}
    return {"starts": len(i), "eligible_starts": sum(len(js)>1 for js in alternatives),
            "alternatives": sum(len(js)-1 for js in alternatives),
            "moves": int(moved.sum()), "mean_cost": float(distance[i, choice].mean()),
            "max_cost": float(distance[i, choice].max()),
            "choice": [catalog.ids[j] for j in choice], "outcomes": results}


def verify_frozen_predictions(archive, models):
    prefix = "plans/lab-colors/reference/cleanliness-candidate/screen-native-cleanliness-20260912/fang2018-input/"
    fields = {}
    files = ("A01-10", "A11-20", "A21-30", "A31-35", "C01-10", "C11-20", "C21-25")
    for filename in files:
        data = archive.bytes(FANG, prefix+filename+".csv").decode("utf-8-sig")
        for row in csv.DictReader(io.StringIO(data)):
            key = row["appendix"], int(row["stimulus_id"])
            cell = (int(row["row_from_top"])-1)*4+int(row["col_from_left"])-1
            field = fields.setdefault(key, {})
            if cell in field:
                raise ValueError("Duplicate historical field cell")
            field[cell] = [float(row[k]) for k in ("L_star", "a_star", "b_star")]
    if set(fields) != {(app, i) for app, n in (("A",35),("C",25)) for i in range(1,n+1)}:
        raise ValueError("Historical field roster")
    if any(set(f) != set(range(16)) for f in fields.values()):
        raise ValueError("Historical cell roster")
    features = {app: np.array([nominal_features([fields[k][j] for j in range(16)])
                               for k in sorted(fields) if k[0]==app]) for app in ("A","C")}
    count = 0
    for branch, (source, target) in {"primary":("A","C"),"secondary":("C","A")}.items():
        p = archive.json(FANG, LEARNER+branch+"/PREDICTIONS.json")
        if archive.receipts[FANG+":"+LEARNER+branch+"/MODEL.json"] != p["model_sha256"]:
            raise ValueError("Frozen model digest")
        for family in ("L","palette","spatial"):
            for key, app in (("source", source), ("target", target)):
                actual = np.rint(frozen_score(models["Fang_"+branch+"_"+family],features[app])*1e10)
                if not np.array_equal(actual, p[key][family]):
                    raise ValueError("Frozen field prediction mismatch")
                count += len(actual)
    return count


def point_sources():
    return {
        "Sato": points("Sato", patches(), "measured uniform patches; distance only, not author identity"),
        "Jiang": points("Jiang", shirts(), "uniform shirt colour coordinates; group means, no inferred respondent linkage"),
    }


def baseline_scores(catalog):
    return {"NoMove": np.zeros(len(catalog.ids)), "meanL": catalog.raw[:, 0],
            "tileChroma": catalog.raw[:, 7]+catalog.raw[:, 8]}


def public_controls():
    results = {}
    for name, catalog in point_sources().items():
        distance = catalog.distance()
        scores = baseline_scores(catalog)
        results[name] = {}
        for budget in BUDGETS:
            alternatives = catalog.alternatives(budget)
            results[name][str(budget)] = {
                "max_score": {key: readout(catalog, choose(s, alternatives, distance), alternatives, distance)
                              for key, s in scores.items()},
                "cheapest_consensus": {
                    key: readout(catalog, cheapest_consensus([s], alternatives, distance), alternatives, distance)
                    for key, s in scores.items()},
            }
    return {"scope": "Original Sato and Jiang point catalogs; untrained controls only",
            "source_receipts": {"sha256": {"original-sato-data.zip": SOURCE_SHA256,
                                           "STIMULUS-JOIN.json": JOIN_SHA256},
                                "git_blob_sha1": JIANG_BLOBS}, "results": results}


def run(archive):
    by_recipe = load_catalogs(archive, point_sources())
    frozen = frozen_models(archive)
    frozen_verified = verify_frozen_predictions(archive, frozen)
    results = {}
    versions = {}
    for recipe, catalogs in by_recipe.items():
        for hold, test in catalogs.items():
            train = {n: c for n, c in catalogs.items() if n != hold}
            d, x, local = test.distance(), test.design(), local_design(test)
            # Source-value conflicts: run each training world separately; for
            # held-out source, evaluate *every* published world, not a chosen one.
            worlds = [{}]
            for n in ("Vos", "Duyan"):
                if n in train:
                    worlds = [{**w, n: g} for w in worlds for g in sorted(train[n].outcomes)]
            for world in worlds:
                key = "|".join([recipe, hold]+[n+"="+g for n, g in sorted(world.items())])
                fitted = fit_models(train, world)
                score = baseline_scores(test)
                score.update({k: frozen_score(m, test.raw) for k, m in frozen.items()})
                for k, m in fitted.items():
                    xx = local if k.startswith(("direction_", "surround_")) else x
                    score[k] = xx[..., :len(m["weights"])]@m["weights"]
                entry = versions.setdefault(hold, {})
                for name, scores in score.items():
                    entry.setdefault(name, []).append(scores)
                results[key] = {"holdout": hold, "recipe": recipe, "train_world": world,
                                "ids": test.ids, "scope": test.scope, "units": test.units,
                                "models": fitted, "budgets": {}}
                for budget in BUDGETS:
                    allowed = test.alternatives(budget)
                    results[key]["budgets"][str(budget)] = {
                        k: readout(test, choose(s, allowed, d), allowed, d) for k, s in score.items()}
        print("Finished", recipe, flush=True)
    consensus = {}
    for hold, predictions in versions.items():
        catalogs = [by_recipe[r][hold] for r in RECIPES]
        test = catalogs[0]
        if any(c.ids != test.ids or not np.array_equal(c.allowed, test.allowed)
               for c in catalogs):
            raise ValueError("Recipe domain mismatch")
        distance = np.maximum.reduce([c.distance() for c in catalogs])
        consensus[hold] = {}
        for budget in BUDGETS:
            ok = test.allowed & (distance <= budget) if budget is not None else test.allowed
            allowed = [np.flatnonzero(row) for row in ok]
            consensus[hold][str(budget)] = {
                name: readout(test, cheapest_consensus(scores, allowed, distance), allowed, distance)
                for name, scores in predictions.items()}
    return {"development_only": True, "training_budget": TRAIN_BUDGET, "penalty": PENALTY,
            "frozen_predictions_verified": frozen_verified,
            "cheapest_consensus": consensus,
            "scale_floor": SCALE_FLOOR, "source_receipts": archive.receipts,
            "models": list(frozen), "results": results}


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("agents_config", type=Path, nargs="?", help="optional historical checkout for trained and field studies")
    p.add_argument("--output", type=Path, required=True)
    args = p.parse_args()
    result = public_controls() if args.agents_config is None else run(Archive(args.agents_config))
    with args.output.open("x", encoding="utf-8") as f:
        json.dump(result, f, ensure_ascii=False, indent=2, allow_nan=False)
        f.write("\n")
