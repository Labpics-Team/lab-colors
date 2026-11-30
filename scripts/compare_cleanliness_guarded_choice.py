"""Retrospective Sato continuation-117 on the original admissible domain.
Read immutable archive inputs; retain both physical catalogs and every budget.
No observer-cleanliness labels enter prediction or naming calibration.
"""
import argparse
from collections import Counter
from fractions import Fraction as Q
import hashlib
import json
import lzma
from pathlib import Path

ROOT = "plans/lab-colors/"
DATA = ROOT+"evidence/research/cleanliness/sato-category-constrained-recourse-20260924/"
PROJECTION = ROOT+"reference/cleanliness-candidate/fang-uniform-direct-transfer-20260912/PREDICTIONS.json"
EXPECTED = "bd39c21eba753659fee23ad35a0791e77d342beefb6692f761a5778025c77cca"


def uniform_ticks(model, color):
    l, a, b = [v/d for v,d in zip(color,(100,128,128))]
    values = [l,l*l,l**3,l,l,a,b,a*a,b*b,l*a,l*b,a*b,
              l*l,a*a,b*b,l*l,a*a,b*b]+[Q(0)]*9
    return round(10**10*sum(Q(beta)*(values[i]-Q(center))/Q(scale)
        for i,beta,center,scale in zip(model["columns"],model["beta"],model["centers"],model["scales"])))


def choice(scores, costs, guards, budget, mode):
    if mode not in ("recourse", "veto") or not 0 <= budget <= 1:
        raise ValueError("Invalid selector")
    out = []
    for i in range(32):
        options = [j for j in range((i//4)*4,(i//4)*4+4) if j != i
                   and all(v[j] > v[i] for v in scores.values())]
        allowed = lambda j: guards[tuple(sorted((i,j)))] <= budget
        if mode == "recourse":
            options = [j for j in options if allowed(j)]
        target = min(options, key=lambda j: (costs[i,j],j), default=i)
        if mode == "veto" and target != i and not allowed(target):
            target = i
        out.append(target)
    return out


def evaluate(targets, people):
    rows = []
    moves = [i for i,j in enumerate(targets) if i != j]
    for p in people:
        gain = [[v[i]-v[j] for i,j in enumerate(targets)] for v in p["dirty_centipoints"]]
        naming = [[v[i]!=v[j] for i,j in enumerate(targets)] for v in p["naming"]]
        rows.append((p["group"], gain, naming))
    result = {}
    for g in ("all", "CVD", "NTF", "NTM"):
        selected = [(v,n) for k,v,n in rows if g=="all" or k==g]
        if not selected:
            raise ValueError("Missing cohort")
        totals = [sum(map(sum,v)) for v,_ in selected]
        counts = Counter((v[i]>0)-(v[i]<0) for z,_ in selected for v in z for i in moves)
        result[g] = {"people":len(selected), "mean":str(Q(sum(totals),len(selected)*2*32*100)),
                     "gain":counts[1],"harm":counts[-1],"tie":counts[0],
                     "people_net_positive":sum(v>0 for v in totals),
                     "people_net_negative":sum(v<0 for v in totals),
                     "any_recorded_name_change":sum(any(any(r) for r in n) for _,n in selected)}
    return result


def distances(coords):
    return {(i,j):max(sum((x-y)**2 for x,y in zip(v[i],v[j])) for v in coords.values())
             for i in range(32) for j in range(32)}


def run(archive):
    from compare_cleanliness_local_choice import FANG, frozen_models
    old = archive.json(FANG, DATA+"POLICIES.json")
    projection = archive.json(FANG, PROJECTION)
    if old["cleanliness_used"] or old["evaluation_naming_used"] or projection["outcomes_used"] or not projection["no_fit"]:
        raise ValueError("Historical calibration boundary")
    coords = {k:[tuple(Q(float.fromhex(v)) for v in row) for row in rows]
              for k,rows in projection["catalogs"].items()}
    if set(coords) != {"archive_xyz","table_s1"} or any(len(v)!=32 for v in coords.values()):
        raise ValueError("Catalog roster")
    guards = {(r["before"],r["after"]):Q(r["max_person_fraction"]) for r in old["guards"]}
    if len(guards)!=48:
        raise ValueError("Guard domain")
    # Include exactly the historical measured category guard and distance.
    costs = distances(coords)
    models = frozen_models(archive)
    score = {"meanL":{k:projection["ticks"][k]["meanL"] for k in coords},
             "chroma2":{k:[a*a+b*b for _,a,b in v] for k,v in coords.items()}}
    for name,m in models.items():
        score[name] = {k:[uniform_ticks(m,c) for c in v] for k,v in coords.items()}
    for family in ("L","palette","spatial"):
        if score["Fang_primary_"+family] != {k:projection["ticks"][k][family] for k in coords}:
            raise ValueError("Exact historical model reproduction failed: "+family)
    old_models = {"spatial":"Fang_primary_spatial", "meanL":"meanL","chroma2":"chroma2"}
    for row in old["policies"]:
        if row["model"]=="NoMove":
            continue
        targets=choice(score[old_models[row["model"]]],costs,guards,Q(row["budget"]),row["mode"])
        if targets!=row["targets"] or sum(costs[i,j] for i,j in enumerate(targets))!=Q(row["total_cost_squared"]):
            raise ValueError("Historical policy mismatch: "+row["id"])
    predicted, sealed = predict(score, costs, guards, old["budgets"])
    raw=lzma.decompress(archive.bytes(FANG,DATA+"RESULT.json.xz"))
    if hashlib.sha256(raw).hexdigest()!=EXPECTED:
        raise ValueError("Evaluation identity")
    obs=json.loads(raw)
    people=obs["evaluation"]
    if len(people)!=19 or len({p["id"] for p in people})!=19:
        raise ValueError("Evaluation roster")
    return {"scope":"retrospective, original 117 domain and 19 held observers, not new independent evidence",
            "source_receipts":archive.receipts, "predictions_sha256":sealed, "original_policies_reproduced":60,
            **readouts(predicted, score, costs, guards, people)}


def predict(score, costs, guards, budgets):
    # Fix all predictions before reading the already-exposed evaluation panel.
    predicted = {}
    for name,sc in score.items():
        for budget in budgets:
            for mode in ("recourse","veto"):
                key=f"{name}:{budget}:{mode}"
                predicted[key]=choice(sc,costs,guards,Q(budget),mode)
    sealed=hashlib.sha256(json.dumps(predicted,sort_keys=True,separators=(",",":")).encode()).hexdigest()
    return predicted, sealed


def readouts(predicted, score, costs, guards, people):
    result={}
    for key,targets in predicted.items():
        result[key]={"targets":targets,"moves":sum(i!=j for i,j in enumerate(targets)),
                     "cost_squared":str(sum(costs[i,j] for i,j in enumerate(targets))),
                     "outcomes":evaluate(targets,people)}
    # Common undirected alternatives at q=0: force each model to choose a direction
    # or explicitly tie. This is a genuine equal-cost paired diagnostic, not the
    # full-choice primary. Every edge is counted once.
    common={}
    pairs=[p for p,v in guards.items() if v==0]
    for name,sc in score.items():
        counts=Counter()
        total=Q(0)
        changed=[]
        for i,j in pairs:
            directions=[(v[j]>v[i])-(v[j]<v[i]) for v in sc.values()]
            sign=directions[0] if directions and len(set(directions))==1 else 0
            if sign:
                a,b=(i,j) if sign>0 else (j,i)
                changed.append((a,b))
                for p in people:
                    for v in p["dirty_centipoints"]:
                        d=v[a]-v[b];counts[(d>0)-(d<0)]+=1;total+=d
        common[name]={"edges":len(pairs),"directed":len(changed),"actions":changed,
                      "cost_squared":str(sum(costs[a,b] for a,b in changed)),
                      "gain":counts[1],"harm":counts[-1],"tie":counts[0],
                      "mean_all_pairs":str(total/(len(pairs)*len(people)*2*100))}
    return {"policy_readouts": result, "q0_equal_pair_diagnostic": common}


def public_controls():
    from extract_human_ratings import JOIN_SHA256, SOURCE_SHA256, open_sato
    from sato_choice_inputs import guarded_coordinates, guards_for, held_observations, panels

    with open_sato() as source:
        coords = guarded_coordinates(source)
        calibration, evaluation = panels()
        guards = guards_for(source, calibration)
        budgets = sorted({Q(0), Q(1), *guards.values()})
        score = {"meanL": {key: [round(l / 100 * 10**10) for l, _, _ in rows] for key, rows in coords.items()},
                 "chroma2": {key: [a*a + b*b for _, a, b in rows] for key, rows in coords.items()}}
        costs = distances(coords)
        predicted, sealed = predict(score, costs, guards, budgets)
        people = held_observations(source, evaluation)
    return {"scope": "Sato, original 117 domain; public MeanL and Chroma² controls only",
            "source_receipts": {"original-sato-data.zip": SOURCE_SHA256, "STIMULUS-JOIN.json": JOIN_SHA256},
            "predictions_sha256": sealed, **readouts(predicted, score, costs, guards, people)}


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("agents_config",type=Path,nargs="?", help="optional historical checkout including Fang models")
    p.add_argument("--output",type=Path,required=True)
    args=p.parse_args()
    if args.agents_config is None:
        result = public_controls()
    else:
        from compare_cleanliness_local_choice import Archive
        result = run(Archive(args.agents_config))
    with args.output.open("x",encoding="utf-8") as f:
        json.dump(result,f,ensure_ascii=False,indent=2,allow_nan=False)
        f.write("\n")
