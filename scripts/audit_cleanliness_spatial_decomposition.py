"""Diagnose transfer of the frozen Fang field model without fitting new weights.

Requires NumPy, Pillow and PyMuPDF. The only external file is the pinned Vos
PDF already used by the historical experiments. Publication images are decoded
in memory, never saved. Group-level diagnostics, not a population test.
"""
import argparse
from collections import Counter
from fractions import Fraction
import hashlib
from itertools import combinations
import io
import json
import lzma
from pathlib import Path
import re
import subprocess

import numpy as np
from PIL import Image
import pymupdf

from compare_cleanliness_shapes import (
    AMBIGUOUS_PAIR_PAINTS, GROUPS, PDF_SHA256, STUDY_SHAPES,
    direction, read_observations,
)

ARCHIVE = "ecb95bbddaa7cafe8e74c8b31e4406b5e89bcd94"
FANG = "acbaba5e5506242d6455866071f62b2bbd44f1f0"
BASE = "plans/lab-colors/evidence/research/cleanliness/cleanliness-area-field-20261123/h6-resolution/"
LEARNER = "plans/lab-colors/reference/cleanliness-candidate/fang-field-learner-20260912/"
EDIT = "plans/lab-colors/evidence/research/cleanliness/vos-materialized-local-policy-20260924/"
VOS_PDF_SHA = "e5a5cd4fde935c65464d8490e00d9f8fa45d5eb2092ce1297db97108c9494d4d"
TOL = 1e-10


def require(ok, message):
    if not ok:
        raise ValueError(message)


def sha(data):
    return hashlib.sha256(data).hexdigest()


class Archive:
    def __init__(self, path):
        self.path = Path(path)
        self.receipts = {}

    def read(self, commit, file):
        key = commit + ":" + file
        raw = subprocess.check_output(["git", "-C", str(self.path), "show", key])
        self.receipts[key] = sha(raw)
        return json.loads(lzma.decompress(raw) if file.endswith(".xz") else raw)


def weights(model):
    require(model["kind"] == "robust-linear/1" and model["family"] == "spatial",
            "Frozen Spatial27 model")
    cols = model["columns"]
    require(len(cols) == len(set(cols)) == len(model["beta"]) == len(model["centers"])
            == len(model["scales"]) and all(0 <= c < 27 for c in cols), "Model shape")
    w = np.zeros(27)
    for i, b, s in zip(cols, model["beta"], model["scales"]):
        scale = Fraction(s)
        require(scale > 0, "Positive model scale")
        w[i] = float(Fraction(b)/scale)
    require(np.isfinite(w).all(), "Finite model weights")
    return w


def field_features(cells, k):
    """Same 27 source features at fixed quarter-field scale, row-major Lab."""
    z = np.asarray(cells, dtype=float)
    require(k in (4, 16) and z.shape == (k*k, 3) and np.isfinite(z).all(), "Field shape")
    z = z.reshape(k, k, 3)/[100, 128, 128]
    l, a, b = z.reshape(-1, 3).T
    d = k//4
    center = z[d:3*d, d:3*d].mean(axis=(0, 1))
    mean = z.mean(axis=(0, 1))
    return np.r_[l.mean(), (l*l).mean(), (l*l*l).mean(), l.min(), l.max(),
                 a.mean(), b.mean(), (a*a).mean(), (b*b).mean(),
                 (l*a).mean(), (l*b).mean(), (a*b).mean(),
                 (z[:, :-d]*z[:, d:]).mean(axis=(0, 1)),
                 (z[:-d]*z[d:]).mean(axis=(0, 1)),
                 (center-mean)*4/3,
                 z[:2*d].mean(axis=(0, 1))-z[2*d:].mean(axis=(0, 1)),
                 z[:, :2*d].mean(axis=(0, 1))-z[:, 2*d:].mean(axis=(0, 1))]


def ablate(f, n):
    """F original, P exact permutation average, U mean uniform-field score,
    D dihedral average, A=F-P. P and U are different counterfactuals.
    All are feature-space transformations of the *same* coefficients.
    """
    f = np.asarray(f, dtype=float)
    require(f.shape == (27,) and n >= 2, "Decomposition shape")
    mu, m2 = f[[0,5,6]], f[[1,7,8]]
    p = f.copy()
    p[12:15] = p[15:18] = (n*mu*mu-m2)/(n-1)
    p[18:] = 0
    u = f.copy()
    u[3:5] = mu[0]
    u[12:15] = u[15:18] = m2
    u[18:] = 0
    d = f.copy()
    d[12:15] = d[15:18] = (f[12:15]+f[15:18])/2
    d[21:] = 0
    return {"F": f, "P": p, "U": u, "D": d, "A": f-p}


def midpoint(value):
    return float(sum(map(Fraction, value))/2)


def read_fields(archive):
    doc = archive.read(ARCHIVE, BASE+"FIELDS.json.xz")
    result = {}
    for k, sources in doc["fields"].items():
        result[k] = {}
        for source, recipes in sources.items():
            result[k][source] = {}
            for recipe, rows in recipes.items():
                if not recipe.startswith("inset0:"):
                    continue
                entries = {}
                for row in rows:
                    cells = np.array([[midpoint(v) for v in cell] for cell in row["row_major_lab"]])
                    features = field_features(cells, int(k))
                    bounds = np.array([[float(Fraction(v)) for v in b] for b in row["features"]])
                    require(((features >= bounds[:,0]-1e-12) & (features <= bounds[:,1]+1e-12)).all(),
                            "H6 source feature enclosure")
                    require(row["id"] not in entries, "Duplicate stimulus")
                    entries[row["id"]] = {"cells": cells, "features": features}
                result[k][source][recipe.split(":")[1]] = entries
    return result


def read_catalogs(archive):
    proof = archive.read(FANG, EDIT+"EDIT-SOURCE-PROOF.json")
    pairs = {(r["before"], r["after"]) for r in proof["accepted"]
             if r["outside_changed_pixels"] == 0 and r["before_unchanged"]
             and r["applied_rgb_sha256"] == r["target_rgb_sha256"]}
    require(len(pairs) == proof["accepted_directions"] == 50
            and all((b,a) in pairs for a,b in pairs), "Vos exact protected exterior roster")
    vos = archive.read(ARCHIVE, BASE+"baseline/inputs/vos-results.json.xz")["means"]
    duyan_rows = archive.read(ARCHIVE, BASE+"baseline/inputs/duyan-observations.json")["conditions"]
    duyan = {w: {r["id"]:r[w] for r in duyan_rows} for w in ("table1", "figure10_and_11b")}
    dpairs = {(a["id"],b["id"]) for a in duyan_rows for b in duyan_rows
              if a["hue"] == b["hue"] and a["id"] != b["id"]}
    require(len(dpairs) == 36, "Duyan within-hue roster")
    worlds = {name:{w:{k:Fraction(v) for k,v in values.items()} for w,values in rows.items()}
              for name,rows in (("vos",vos),("duyan",duyan))}
    return {"vos":pairs,"duyan":dpairs}, worlds, proof


def chromatic_lightness(values):
    """Fairchild & Pirrotta (1991), Eq. reproduced in
    https://doi.org/10.1080/15980316.2022.2077849, Eq. (3)-(5).
    Object-colour appearance comparator, not a Cleanliness model.
    """
    l,a,b = np.asarray(values,dtype=float).T
    c = np.hypot(a,b)
    # |sin((h-90deg)/2)| = sqrt((1-sin(h))/2).
    # At zero chroma the whole correction is zero by construction.
    sin_h = np.divide(b,c,out=np.zeros_like(c),where=c>0)
    hue_factor = .116*np.sqrt(np.maximum(0,(1-np.clip(sin_h,-1,1))/2))+.085
    return l+(2.5-.025*l)*hue_factor*c


def scores_for(fields, k, models):
    result = {"meanL":{}, "tileChroma":{}, "tileHK":{}}
    for model in models:
        for name in ("F","P","U","D","A"):
            result[model+":"+name] = {}
    for key, row in fields.items():
        f = row["features"]
        result["meanL"][key] = float(f[0])
        result["tileChroma"][key] = float(f[7]+f[8])
        result["tileHK"][key] = float(chromatic_lightness(row["cells"]).mean()/100)
        forms = ablate(f, k*k)
        for model, w in models.items():
            for name, v in forms.items():
                # Center terms cancel in within-model comparison. Midpoint
                # computation, with explicit numerical tie handling.
                result[model+":"+name][key] = float(v@w)
    return result


def pairs_and_policy(scores, edges, cost, outcomes, cap=None):
    ids = sorted(scores)
    require(all(set(v)==set(ids) for v in outcomes.values()), "Outcome roster")
    eligible = {(a,b) for a,b in edges if cap is None or cost[a,b]<=cap}
    unordered = [(a,b) for a,b in sorted(eligible) if a<b]
    direction = []
    for a,b in unordered:
        d = scores[b]-scores[a]
        if abs(d)>TOL:
            direction.append((a,b) if d>0 else (b,a))
    selected = []
    nearest = []
    for a in ids:
        options = [b for x,b in eligible if x==a and scores[b]>scores[a]+TOL]
        if options:
            best = max(scores[b] for b in options)
            selected.append((a,min((b for b in options if best-scores[b]<=TOL),
                                   key=lambda b:(cost[a,b],b))))
            nearest.append((a,min(options,key=lambda b:(cost[a,b],b))))
    def readout(actions, n):
        out = {}
        for w, y in outcomes.items():
            gains = [y[b]-y[a] for a,b in actions]
            # Printed two-decimal means: +/-0.005 each; exact descriptive signs
            # and sign sensitivity are both retained, not sampling intervals.
            counts = Counter("gain" if d>0 else "harm" if d<0 else "tie" for d in gains)
            robust = Counter("gain" if d>Fraction(1,100) else "harm" if d < -Fraction(1,100)
                             else "printing_unresolved" for d in gains)
            # One uncertain value per condition, not independent pair errors.
            coefficients = Counter(b for a,b in actions)
            coefficients.subtract(a for a,b in actions)
            mean = sum(gains, Fraction(0))/n
            radius = Fraction(sum(abs(v) for v in coefficients.values()),200*n)
            out[w] = {"counts":dict(counts),"printing_counts":dict(robust),"mean":float(mean),
                      "printing_interval":[float(mean-radius),float(mean+radius)]}
        return {"actions":actions,"moves":len(actions),"denominator":n,
                "cost_sum":sum(cost[a,b] for a,b in actions),"worlds":out}
    return {"pair_direction":readout(direction,len(unordered)) if unordered else None,
            "max":readout(selected,len(ids)),"minimum":readout(nearest,len(ids))}


# Same sRGB→XYZ/D65 and Bradford constants as H6's interval_colour.py.
RGB_XYZ = np.array([[506752/1228815,87881/245763,12673/70218],
                    [87098/409605,175762/245763,12673/175545],
                    [7918/409605,87881/737289,1001167/1053270]])
D65 = np.array([3127/3290,1,3583/3290])
D50 = np.array([3457/3585,1,2958/3585])
BRADFORD = np.array([[.8951,.2664,-.1614],[-.7502,1.7135,.0367],[.0389,-.0685,1.0296]])


def lab(rgb, white="D65"):
    rgb = np.asarray(rgb, dtype=float)/255
    linear = np.where(rgb<=.04045, rgb/12.92, ((rgb+.055)/1.055)**2.4)
    xyz = linear@RGB_XYZ.T
    reference = D65
    if white == "D50":
        adapt = np.linalg.solve(BRADFORD, ((BRADFORD@D50)/(BRADFORD@D65))[:,None]*BRADFORD)
        xyz = xyz@adapt.T
        reference = D50
    q = xyz/reference
    f = np.where(q>(6/29)**3, np.cbrt(q), q*(29/6)**2/3+4/29)
    x,y,z = f.T
    return np.column_stack((116*y-16,500*(x-y),200*(y-z)))


def pixel_uniform_features(values):
    z = np.asarray(values, dtype=float)/[100,128,128]
    l,a,b = z.T
    mu = z.mean(axis=0)
    m2 = (z*z).mean(axis=0)
    return np.r_[mu[0],m2[0],(l*l*l).mean(),mu[0],mu[0],mu[1],mu[2],
                 m2[1],m2[2],(l*a).mean(),(l*b).mean(),(a*b).mean(),
                 m2,m2,np.zeros(9)]


def vos_companion(document, outcomes):
    # Table 6.3, printed page 155. Source PDF hash checked first.
    page = document[155].get_text(sort=True).split("Table 6.3",1)[1]
    result = {}
    for line in page.splitlines():
        m = re.search(r"\b((?:Light|Dark) (?:blue|green|brown|red|grey)|White)\s+"
                      r"(\d\.\d\d)\s+(\d\.\d\d)\s+(\d\.\d\d)\s+(\d\.\d\d)\s+(\d\.\d\d)\s+(\d\.\d\d)\s*$",line)
        if m:
            label = m[1].lower().replace(" ","_")
            require(label not in result, "Duplicate Table 6.3 row")
            values = list(map(Fraction,m.groups()[1:]))
            require(values[2]==outcomes["table"][label], "Cleanliness table join")
            result[label] = {"lightness":values[0],"pleasantness":values[4]}
    require(set(result)==set(outcomes["table"]), "Complete Table 6.3 join")
    return {k:{i:float(v[k]) for i,v in result.items()} for k in ("lightness","pleasantness")}


def pixel_readout(archive, pdf, pairs, outcomes, proof, models):
    raw = Path(pdf).read_bytes()
    require(len(raw)==16044936 and sha(raw)==VOS_PDF_SHA,"Pinned Vos primary PDF")
    source = archive.read(FANG, EDIT+"SOURCE.json")
    expected = {r["before"]:r["before_rgb_sha256"] for r in proof["accepted"]}
    images = {}
    with pymupdf.open(stream=raw,filetype="pdf") as doc:
        companion = vos_companion(doc,outcomes)
        for row in source["roster"]:
            key = row["id"]
            if key not in expected:
                continue
            page = doc[row["page"]-1]
            require(row["xref"] in {x[0] for x in page.get_images(full=True)}, "Source page / xref")
            data = doc.extract_image(row["xref"])["image"]
            require(sha(data)==row["jpeg_sha256"],"JPEG identity")
            with Image.open(io.BytesIO(data)) as decoded:
                arr = np.asarray(decoded.convert("RGB")).copy()
            require(arr.shape==(993,1477,3) and sha(arr.tobytes())==expected[key], "Decoded RGB identity")
            images[key] = arr
    require(set(images)==set(outcomes["table"]), "Primary image roster")
    mask = np.zeros((993,1477),dtype=bool)
    for x0,y0,x1,y1 in source["prior_boxes"]:
        require(0<=x0<=x1<1477 and 0<=y0<=y1<993, "Historical mask bounds")
        mask[y0:y1+1,x0:x1+1] = True
    cost = {}
    roi_lab = {}
    scores = {"human_lightness":companion["lightness"],"human_pleasantness":companion["pleasantness"]}
    for white in ("D65","D50"):
        for key, rgb in images.items():
            vals = lab(rgb[mask],white)
            if white=="D65":
                roi_lab[key] = vals
            f = pixel_uniform_features(vals)
            # Uniform projection of the mean perceived coordinate versus mean
            # of the nonlinear point potential, on the same ROI.
            mean = pixel_uniform_features(vals.mean(axis=0)[None])
            scores.setdefault(white+":ROI_meanL",{})[key] = float(f[0])
            scores.setdefault(white+":ROI_Chroma2",{})[key] = float(f[7]+f[8])
            scores.setdefault(white+":ROI_HK",{})[key] = float(chromatic_lightness(vals).mean()/100)
            for name,w in models.items():
                scores.setdefault(white+":"+name+":pixelU",{})[key] = float(f@w)
                scores.setdefault(white+":"+name+":meanU",{})[key] = float(mean@w)
    for a,b in sorted(pairs):
        require(np.array_equal(images[a][~mask],images[b][~mask]),"Exterior changed")
        delta = roi_lab[b]-roi_lab[a]
        # All-image RMS displacement, unchanged exterior contributes zero.
        cost[a,b] = float(np.sqrt(np.square(delta).sum()/mask.size))
    def correlation(a,b):
        aa,bb = (np.array([v[k] for k in sorted(images)],dtype=float) for v in (a,b))
        return float(np.corrcoef(aa,bb)[0,1])
    readouts = {k:pairs_and_policy(v,pairs,cost,outcomes,20) for k,v in scores.items()}
    return {"pdf_sha256":sha(raw),"mask_pixels":int(mask.sum()),"image_pixels":mask.size,
            "physical_cost":"actual decoded ROI per-pixel Lab D65 RMS / whole image",
            "paired_costs":[[a,b,cost[a,b]] for a,b in sorted(cost) if a<b],
            "scores":scores,"readouts":readouts,
            "lightness_diagnostics":{k:correlation(v,companion["lightness"]) for k,v in scores.items()},
            "outcome_correlations":{k:{w:correlation(v,y) for w,y in outcomes.items()} for k,v in scores.items()}}


def geometry_readout(rows, palettes, ratios, excluded):
    """Same printed area, same paint transition, two different outlines.

    The oracle is a lower bound on sign errors for a palette/area-only
    predictor that must choose a direction, not a learned policy.
    """
    retained = [p for p in palettes if not set(p)&excluded]
    edges = [(a,b) for a,b in combinations(retained,2)
             if sum(x!=y for x,y in zip(a,b))==1]
    shapes_by_ratio = {}
    for shape in STUDY_SHAPES:
        shapes_by_ratio.setdefault(ratios[shape],[]).append(shape)
    records, reversals = [], Counter()
    group_errors = shared_errors = shared_trials = 0
    for a,b in edges:
        for ratio, shapes in sorted(shapes_by_ratio.items()):
            # No access to target outcomes in a predictor is claimed here.
            pooled = []
            for group in GROUPS:
                gaps = {s:rows[s,group,b][1]-rows[s,group,a][1] for s in shapes}
                signs = {s:direction(v) for s,v in gaps.items()}
                pooled.extend(signs.values())
                group_errors += min(list(signs.values()).count(1),list(signs.values()).count(-1))
                for s,t in combinations(shapes,2):
                    x,y=signs[s],signs[t]
                    verdict = "reversal" if x*y<0 else "unresolved" if not x or not y else "same"
                    if verdict=="reversal":
                        reversals[(a,b)] += 1
                    records.append({"a":a,"b":b,"group":group,"ratio":ratio,
                                    "shapes":[s,t],"gaps_1e-4":[gaps[s],gaps[t]],"verdict":verdict})
            shared_trials += sum(v!=0 for v in pooled)
            shared_errors += min(pooled.count(1),pooled.count(-1))
    return {"palettes":len(retained),"edges":len(edges),"counts":dict(Counter(r["verdict"] for r in records)),
            "reversals_by_edge":[{"a":a,"b":b,"count":n} for (a,b),n in sorted(reversals.items())],
            "oracle_group_specific_min_errors":group_errors,
            "oracle_shared_min_errors":shared_errors,"resolved_group_shape_directions":shared_trials,
            "records":records}


def you_readout(pdf):
    raw = Path(pdf).read_bytes()
    require(sha(raw)==PDF_SHA256,"Pinned You primary PDF")
    with pymupdf.open(stream=raw,filetype="pdf") as doc:
        rows, palettes, ratios = read_observations(doc)
    variants = {"all_labels":set(),"strict":set(AMBIGUOUS_PAIR_PAINTS),
                "without_disputed_beige":set(AMBIGUOUS_PAIR_PAINTS)|{"5YR6/4","5YR9/2"}}
    return {"pdf_sha256":sha(raw),"printed_ratios":ratios,
            "variants":{name:geometry_readout(rows,palettes,ratios,excluded)
                        for name,excluded in variants.items()}}


def run(archive, vos_pdf, you_pdf):
    models = {b:weights(archive.read(FANG,LEARNER+b+"/MODEL.json")["fitted"]["models"]["spatial"])
              for b in ("primary","secondary")}
    pairs, worlds, proof = read_catalogs(archive)
    results = {}
    for k, sources in read_fields(archive).items():
        for source, recipes in sources.items():
            for recipe, fields in recipes.items():
                edges = pairs[source]
                cost = {(a,b):float(np.sqrt(np.square(fields[a]["cells"]-fields[b]["cells"]).sum(axis=1).mean()))
                        for a,b in edges}
                scores = scores_for(fields,int(k),models)
                results["|".join((k,source,recipe))] = {
                    "scores":scores,"paired_costs":[[a,b,cost[a,b]] for a,b in sorted(edges) if a<b],
                    "readouts":{b:{name:pairs_and_policy(v,edges,cost,worlds[source],None if b=="all" else 20)
                                   for name,v in scores.items()} for b in ("20","all")}}
    pixels = pixel_readout(archive,vos_pdf,pairs["vos"],worlds["vos"],proof,models)
    return {"scope":"retrospective, two existing publication scenes and You printed shapes; no new fit or human data",
            "source_receipts":archive.receipts,"fields":results,"vos_pixels":pixels,
            "you_geometry":you_readout(you_pdf)}


if __name__=="__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("agents_config",type=Path)
    p.add_argument("vos_pdf",type=Path)
    p.add_argument("you_pdf",type=Path)
    p.add_argument("--output",type=Path,required=True)
    args = p.parse_args()
    result = run(Archive(args.agents_config),args.vos_pdf,args.you_pdf)
    with args.output.open("x",encoding="utf-8") as f:
        json.dump(result,f,indent=2,allow_nan=False)
        f.write("\n")
