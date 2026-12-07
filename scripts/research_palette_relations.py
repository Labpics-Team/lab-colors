#!/usr/bin/env python3
"""Research-only joint palette experiment. No production model or role semantics.

Input: SDK frames and the published UW full-colour naming model (OKLab bins).
Output: finite-grid joint witnesses, independent evidence axes, full RGB8
category/contrast feasibility for opaque shared backgrounds.
"""
import argparse
from collections import Counter
from dataclasses import dataclass
import heapq
import hashlib
import itertools
import json
from pathlib import Path
import time
import numpy as np

MODEL_SHA256 = "9a9c7d89c257aa0922687bef838c413845d9f3101bcd2adf6092ad97b9532ee3"
MIN_OBSERVATIONS = 20  # research sensitivity parameter, not a normative threshold
BIN_SIZE = .05
M1 = np.array([[.4122214708,.5363325363,.0514459929],
               [.2119034982,.6806995451,.1073969566],
               [.0883024619,.2817188376,.6299787005]])
M2 = np.array([[.2104542553,.7936177850,-.0040720468],
               [1.9779984951,-2.4285922050,.4505937099],
               [.0259040371,.7827717662,-.8086757660]])
Y_WEIGHTS = np.array([.2126,.7152,.0722])
DIM = 17
KEYS = 21 * DIM * DIM

def linear(values):
    rgb = np.asarray(values, dtype=np.float64) / 255
    return np.where(rgb <= .04045, rgb / 12.92, ((rgb + .055) / 1.055) ** 2.4)

def lab(rgb):
    return np.cbrt(linear(rgb) @ M1.T) @ M2.T

def luminance(rgb):
    return linear(rgb) @ Y_WEIGHTS

def keys(coords):
    b = np.floor(np.asarray(coords) / BIN_SIZE + .5).astype(np.int32)
    assert np.all((b[..., 0] >= 0) & (b[..., 0] <= 20))
    assert np.all((b[..., 1:] >= -8) & (b[..., 1:] <= 8))
    return (b[..., 0] * DIM + b[..., 1] + 8) * DIM + b[..., 2] + 8

def mix(source, ground, alpha):
    b = np.asarray(ground, dtype=float)
    return np.floor(b + alpha * (np.asarray(source, dtype=float) - b) + .5).astype(np.uint8)

def strength(y, b):
    return np.log((np.maximum(y, b) + .05) / (np.minimum(y, b) + .05))

def character(source_lab, reference_lab):
    return np.linalg.norm(np.asarray(source_lab)[..., 1:] - reference_lab[1:], axis=-1)

@dataclass
class Naming:
    terms: list
    counts: np.ndarray
    sqrt_p: np.ndarray
    majority: np.ndarray

    @classmethod
    def from_rows(cls, rows, lang, min_n):
        rows = [r for r in rows if r["langAbv"] == lang]
        terms = sorted({r["term"] for r in rows})
        index = {x:i for i,x in enumerate(terms)}
        count = np.zeros((KEYS, len(terms)), dtype=np.int64)
        for r in rows:
            k = (r["binL"] * DIM + r["binA"] + 8) * DIM + r["binB"] + 8
            count[k, index[r["term"]]] += r["cnt"]
        totals = count.sum(axis=1)
        p = np.divide(count, totals[:, None], out=np.zeros_like(count, dtype=float),
                      where=totals[:, None] != 0)
        strongest = np.argmax(count, axis=1)
        majority = np.where((totals >= min_n) &
                            (count[np.arange(KEYS), strongest] * 2 > totals), strongest, -1)
        return cls(terms, totals, np.sqrt(p), majority)

    def distances(self, ref_key, min_n):
        if self.counts[ref_key] < min_n:
            return np.full(KEYS, np.nan)
        similarity = np.clip(self.sqrt_p @ self.sqrt_p[ref_key], 0, 1)
        result = np.sqrt(1 - similarity)
        result[self.counts < min_n] = np.nan
        result[ref_key] = 0.0
        return result

    def term(self, key):
        i = self.majority[key]
        return self.terms[i] if i >= 0 else None

    def status(self, ref_key, current_key):
        a,b = self.majority[ref_key], self.majority[current_key]
        if a < 0: return "reference-unresolved"
        if b < 0: return "result-unresolved"
        return "match" if a == b else "different"

def rgb_grid(step):
    axis = np.unique(np.r_[np.arange(0,256,step),255]).astype(np.uint8)
    return np.stack(np.meshgrid(axis,axis,axis,indexing="ij"),axis=-1).reshape(-1,3)

def identity(candidate_lab, anchor_lab):
    # A strict subset of the default source geometry, not a reimplementation of
    # Core's quantization-equivalence tolerance. SDK baseline points are admitted
    # separately because the production runtime already verified them.
    ab = anchor_lab[1:]
    c = np.linalg.norm(candidate_lab[:,1:],axis=1)
    ca = np.linalg.norm(ab)
    return ((c >= .1 * ca) & (c <= ca) &
            ((candidate_lab[:,1:] @ ab) >= np.cos(np.deg2rad(18)) * c * ca))

def metrics(row, colors, model, min_n, support=None):
    support = row.get("support",row["ground"]) if support is None else support
    a = np.asarray(row["anchors"], dtype=np.uint8)
    p = np.asarray(colors,dtype=np.uint8)
    v0 = mix(a,row["reference"],row["alpha"])
    v = mix(p,support,row["alpha"])
    q0 = strength(luminance(v0),luminance(row["reference"]))
    q = strength(luminance(v),luminance(support))
    delta = q-q0
    k0,k = keys(lab(v0)),keys(lab(v))
    d = [model.distances(x,min_n)[y] for x,y in zip(k0,k)]
    c = np.linalg.norm(lab(p)[:,1:]-lab(a)[:,1:],axis=1)
    def finite(x): return float(x) if np.isfinite(x) else None
    return {"span":float(np.ptp(delta)), "max_abs_shift":float(np.max(np.abs(delta))),
            "losses":[float(x) for x in c], "name_distances":[finite(x) for x in d],
            "categories":[model.status(x,y) for x,y in zip(k0,k)],
            "reference_terms":[model.term(x) for x in k0],
            "terms":[model.term(y) for y in k],
            "contrast":[float(np.exp(x)) for x in q],
            "one_polarity":bool(np.all(luminance(v)<luminance(support)) or
                                np.all(luminance(v)>luminance(support)))}

def smallest_range(lists):
    """Exact minimum spread over nonempty ordered scalar lists (not pair constraints).
    Returns index tuple. Secondary keys break ties among the visited witnesses.
    """
    if any(len(x)==0 for x in lists): return None
    idx = [0]*len(lists)
    h = [(float(x[0]),i) for i,x in enumerate(lists)]
    heapq.heapify(h)
    high = max(x[0] for x in h)
    best = None
    chosen = None
    while True:
        low,i = h[0]
        key = (high-low,max(abs(high),abs(low)))
        if best is None or key<best:
            best,chosen=key,tuple(idx)
        heapq.heappop(h)
        idx[i]+=1
        if idx[i]>=len(lists[i]):break
        v=float(lists[i][idx[i]])
        high=max(high,v)
        heapq.heappush(h,(v,i))
    return chosen

def first_true(predicate, high=255):
    """First feasible index of a monotone predicate, or None."""
    if not predicate(high):
        return None
    low=0
    while low<high:
        mid=(low+high)//2
        if predicate(mid):high=mid
        else:low=mid+1
    return low


def separation_ok(row, candidate, support=None):
    support = row.get("support",row["ground"]) if support is None else support
    old=lab(mix(row["paints"],row.get("support",row["ground"]),row["alpha"]))
    ref=lab(mix(row["anchors"],row["reference"],row["alpha"]))
    new=lab(mix(candidate,support,row["alpha"]))
    for i,j in itertools.combinations(range(len(old)),2):
        floor=min(np.linalg.norm(old[i]-old[j]),np.linalg.norm(ref[i]-ref[j]))
        if np.linalg.norm(new[i]-new[j])+1e-12<floor:return False
    return True

def choose(row, grid, grid_lab, model, min_n, physical, candidates_cache):
    anchors=np.asarray(row["anchors"],dtype=np.uint8)
    old=np.asarray(row["paints"],dtype=np.uint8)
    a_lab,p_lab=lab(anchors),lab(old)
    ref_v=mix(anchors,row["reference"],row["alpha"])
    old_v=mix(old,row["ground"],row["alpha"])
    ref_keys,old_keys=keys(lab(ref_v)),keys(lab(old_v))
    ybg=luminance(row["ground"])
    oldq=strength(luminance(old_v),ybg)
    refq=strength(luminance(ref_v),luminance(row["reference"]))
    oldd=oldq-refq
    (vis_y, vis_keys) = physical
    lists = []
    for i in range(len(anchors)):
        a=tuple(anchors[i])
        if a not in candidates_cache:
            mask=identity(grid_lab,a_lab[i])
            candidates_cache[a]=np.flatnonzero(mask)
        indices=candidates_cache[a]
        paint=grid[indices]
        clab=grid_lab[indices]
        y=vis_y[indices]
        k=vis_keys[indices]
        # Include the exact old and authored paints, even off the finite grid.
        extra=np.stack([old[i],anchors[i]])
        ex_v=mix(extra,row["ground"],row["alpha"])
        paint=np.concatenate([paint,extra])
        clab=np.concatenate([clab,lab(extra)])
        y=np.concatenate([y,luminance(ex_v)])
        k=np.concatenate([k,keys(lab(ex_v))])
        loss=character(clab,a_lab[i])
        q=strength(y,ybg)
        delta=q-refq[i]
        n=model.distances(ref_keys[i],min_n)
        # Compare only measured naming bins. Where the source is unmeasured,
        # the empirical naming axis is inactive, not set to a fictitious zero.
        valid=(q>=np.log(row["ratio"])+1e-12)&(loss<=character(p_lab[i],a_lab[i])+1e-12)
        # Do not buy synchrony with arbitrarily more contrast change.
        valid&=np.abs(delta)<=abs(oldd[i])+1e-12
        if model.counts[ref_keys[i]]>=min_n:
            valid &= np.isfinite(n[k])
            if np.isfinite(n[old_keys[i]]):
                valid &= n[k]<=n[old_keys[i]]+1e-12
        ref_term=model.majority[ref_keys[i]]
        if ref_term>=0: valid &= model.majority[k]==ref_term
        # The exact SDK baseline is usable when it passes these same research
        # guards (including equality at the WCAG threshold).
        old_candidate=(loss[-2]<=character(p_lab[i],a_lab[i])+1e-12 and
                      (not np.isfinite(n[ref_keys[i]]) or np.isfinite(n[k[-2]])) and
                      (ref_term<0 or model.majority[k[-2]]==ref_term))
        if old_candidate:valid[-2]=True
        lists.append((paint[valid],delta[valid],y[valid],loss[valid]))
    if any(len(x[0])==0 for x in lists):return None,"no-local-witness"
    best=None
    for lighter in [False,True]:
        sub=[]
        for paint,d,y,loss in lists:
            mask=y>ybg if lighter else y<ybg
            p,d,loss=paint[mask],d[mask],loss[mask]
            order=np.lexsort((loss,d))
            sub.append((p[order],d[order]))
        choice=smallest_range([x[1] for x in sub])
        if choice is None:continue
        p=np.stack([x[0][j] for x,j in zip(sub,choice)])
        d=np.array([x[1][j] for x,j in zip(sub,choice)])
        score=(float(np.ptp(d)),float(np.max(np.abs(d))))
        if score[0]>np.ptp(oldd)+1e-12:continue
        if not separation_ok(row,p):continue
        if best is None or score<best[0]:best=(score,p)
    if best is None:return None,"joint-guard-or-no-common-polarity"
    return best[1].astype(int).tolist(),"witness"

def coupled_support(row, grid, grid_lab, model, min_n, candidates_cache):
    """Opaque shared gray support: factorize feasibility and relation search.

    For a common contrast polarity the support contributes the same additive
    log term to all members. The spread of relative log-contrast deviations
    is therefore independent of the support while the paints are fixed.
    The admitted local lists expand monotonically in the permissive direction.
    The nearest support for the relaxed finite-grid predicate is found exactly
    by binary search. Pair separation is checked on the actual witness; a
    rejected witness is not a proof of joint infeasibility.
    """
    assert row["alpha"]==1 and len(set(row["ground"]))==1
    anchors=np.asarray(row["anchors"],dtype=np.uint8)
    old=np.asarray(row["paints"],dtype=np.uint8)
    a_lab,p_lab=lab(anchors),lab(old)
    ref_keys,old_keys=keys(a_lab),keys(p_lab)
    refq=strength(luminance(anchors),luminance(row["reference"]))
    oldq=strength(luminance(old),luminance(row["support"]))
    spread=float(np.ptp(oldq-refq))
    ygrid=luminance(grid)
    locals_=[]
    for i in range(len(anchors)):
        a=tuple(anchors[i])
        if a not in candidates_cache:
            candidates_cache[a]=np.flatnonzero(identity(grid_lab,a_lab[i]))
        indices=candidates_cache[a]
        paint=np.concatenate([grid[indices],np.stack([old[i],anchors[i]])])
        clab=np.concatenate([grid_lab[indices],np.stack([p_lab[i],a_lab[i]])])
        ys=np.concatenate([ygrid[indices],luminance(np.stack([old[i],anchors[i]]))])
        k=keys(clab)
        loss=character(clab,a_lab[i])
        valid=loss<=character(p_lab[i],a_lab[i])+1e-12
        nd=model.distances(ref_keys[i],min_n)
        if model.counts[ref_keys[i]]>=min_n:
            valid &= np.isfinite(nd[k])
            if np.isfinite(nd[old_keys[i]]):
                valid &= nd[k]<=nd[old_keys[i]]+1e-12
        if model.majority[ref_keys[i]]>=0:
            valid &= model.majority[k]==model.majority[ref_keys[i]]
        if not np.any(valid):return None,"no-local-category-character-witness"
        locals_.append((paint[valid],ys[valid],loss[valid]))
    grays=np.arange(256)
    grayrgb=np.repeat(grays[:,None],3,axis=1)
    gy=luminance(grayrgb)
    desired=row["ground"][0]
    best=None
    relaxed=[]
    count=0
    for lighter in [False,True]:
        sign=1 if lighter else -1
        ranked=[]
        for i,(p,y,loss) in enumerate(locals_):
            d=sign*np.log(y+.05)-refq[i]
            order=np.lexsort((loss,d))
            ranked.append((p[order],y[order],d[order]))
        def witness(gray):
            nonlocal count
            count+=1
            background=gy[gray]
            bound=(background+.05)*row["ratio"]-.05 if lighter else (background+.05)/row["ratio"]-.05
            chosen=[]
            for p,y,d in ranked:
                mask=y>bound+1e-12 if lighter else y<bound-1e-12
                chosen.append((p[mask],d[mask]))
            indices=smallest_range([d for _,d in chosen])
            if indices is None:return None
            delta=np.array([d[j] for (_,d),j in zip(chosen,indices)])
            if np.ptp(delta)>spread+1e-12:return None
            return np.stack([p[j] for (p,_),j in zip(chosen,indices)])
        # k increases towards the permissive endpoint for either polarity.
        gray_at=lambda k: 255-k if lighter else k
        low=first_true(lambda k:witness(gray_at(k)) is not None)
        if low is None:continue
        gray=gray_at(max(low,255-desired if lighter else desired))
        chosen=witness(gray)
        relaxed.append(gray)
        assert chosen is not None
        support=[gray]*3
        if not separation_ok(row,chosen,support):continue
        measured=metrics(row,chosen,model,min_n,support)
        if measured["span"]>spread+1e-10:raise AssertionError("support factorization")
        # Prefer nearest authored support; the relative profile decides ties.
        score=(abs(lab(support)[0]-lab(row["ground"])[0]),measured["span"],
               measured["max_abs_shift"])
        if best is None or score<best[0]:best=(score,support,chosen,measured)
    if best is None:return None,"relaxed-witness-fails-pair-guard" if relaxed else "no-shared-support-witness"
    _,support,paints,measured=best
    return {"support":support,"paints":paints.astype(int).tolist(),"measurements":measured,
            "region_probes":count,"relaxed_nearest_grays":relaxed}, "witness"


def exact_category_extrema(model, wanted):
    """Exhaust every encoded RGB8. Category only (a superset of source identity).
    Independent per-term luminance endpoints suffice for common-background
    contrast feasibility with one shared polarity. No empirical uniformity claim.
    """
    indices={model.terms.index(term):term for term in wanted}
    result={name:[float("inf"),-1,None,None] for name in wanted}
    for lo in range(0,1<<24,1<<18):
        raw=np.arange(lo,min(lo+(1<<18),1<<24),dtype=np.uint32)
        rgb=np.stack([raw>>16,(raw>>8)&255,raw&255],axis=1).astype(np.uint8)
        lin=linear(rgb)
        y=lin@Y_WEIGHTS
        cats=model.majority[keys(np.cbrt(lin@M1.T)@M2.T)]
        for idx,name in indices.items():
            pos=np.flatnonzero(cats==idx)
            if not len(pos):continue
            local=y[pos]
            low,high=pos[np.argmin(local)],pos[np.argmax(local)]
            r=result[name]
            if y[low]<r[0]:r[0],r[2]=float(y[low]),rgb[low].tolist()
            if y[high]>r[1]:r[1],r[3]=float(y[high]),rgb[high].tolist()
    return result

def support_oracle(row, model, extrema):
    # Opaque only: name lookup is on the same bytes independent of the backdrop.
    if row["alpha"]!=1:return None
    terms=[model.term(k) for k in keys(lab(row["anchors"]))]
    if not any(t is not None for t in terms):return None
    ys=[extrema[t] if t else [0.,1.,[0,0,0],[255,255,255]] for t in terms]
    if any(e[2] is None for e in ys):return {"terms":terms,"feasible":False,"nearest_gray":None}
    r=row["ratio"]
    lower=max(r*(v[0]+.05)-.05 for v in ys)
    upper=min((v[1]+.05)/r-.05 for v in ys)
    y=float(luminance(row["ground"]))
    local=(y>=lower or y<=upper)
    impossible_members=sum(y<r*(v[0]+.05)-.05 and y>(v[1]+.05)/r-.05 for v in ys)
    neutral=len(set(row["ground"]))==1
    nearest=None
    witness=None
    if neutral:
        grays=np.arange(256)
        grayrgb=np.repeat(grays[:,None],3,axis=1)
        gy=luminance(grayrgb)
        valid=grays[(gy>=lower)|(gy<=upper)]
        if len(valid):
            nearest=int(min(valid,key=lambda s:abs(int(s)-row["ground"][0])))
            selected_y=float(luminance([nearest]*3))
            witness=[v[2] if selected_y>=lower else v[3] for v in ys]
    return {"terms":terms,"feasible":bool(local),"impossible_members":int(impossible_members),
            "dark_support_min_y":lower,"light_support_max_y":upper,
            "nearest_gray":nearest,"extreme_witness":witness}

def self_test():
    rng=np.random.default_rng(42)
    for _ in range(1000):
        xs=[np.sort(rng.integers(-10,10,size=int(rng.integers(1,6)))) for _ in range(4)]
        ans=smallest_range(xs)
        value=np.ptp([x[i] for x,i in zip(xs,ans)])
        assert value==min(np.ptp(t) for t in itertools.product(*xs))
    assert smallest_range([[],[1]]) is None
    # Small exact oracle for a support relaxation: each paint has a minimum
    # support index. The union of feasible tuples expands monotonically.
    for _ in range(200):
        lists=[[(int(d),int(k)) for d,k in rng.integers(0,16,size=(4,2))]
               for _ in range(4)]
        cap=int(rng.integers(0,8))
        def feasible(k):
            ds=[np.sort([d for d,required in a if required<=k]) for a in lists]
            w=smallest_range(ds)
            return w is not None and np.ptp([a[j] for a,j in zip(ds,w)])<=cap
        exact=min((max(t[1] for t in x) for x in itertools.product(*lists)
                   if np.ptp([t[0] for t in x])<=cap),default=None)
        assert first_true(feasible,15)==exact

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("frames",type=Path)
    parser.add_argument("names",type=Path)
    parser.add_argument("out",type=Path)
    parser.add_argument("--step",type=int,default=4)
    parser.add_argument("--min-observations",type=int,default=MIN_OBSERVATIONS)
    parser.add_argument("--exact",action="store_true")
    parser.add_argument("--coupled",action="store_true")
    args=parser.parse_args()
    if not 1<=args.step<=255 or args.min_observations<1:
        parser.error("step must be in [1,255] and min-observations positive")
    if args.exact and args.coupled:
        parser.error("the exact category oracle uses fixed opaque supports")
    self_test()
    data=args.names.read_bytes()
    if hashlib.sha256(data).hexdigest()!=MODEL_SHA256:raise ValueError("unrecognized naming model")
    raw=json.loads(data)
    frame_data=args.frames.read_bytes()
    # Windows PowerShell 5 redirection uses UTF-16LE with a BOM.
    encoding="utf-16" if frame_data.startswith((b"\xff\xfe",b"\xfe\xff")) else "utf-8-sig"
    rows=json.loads(frame_data.decode(encoding))
    min_n=args.min_observations
    models={l:Naming.from_rows(raw,l,min_n) for l in ["en","ko","de","ru"]}
    model=models["en"]
    grid=rgb_grid(args.step)
    g_lab=lab(grid)
    candidates_cache={}
    physical_cache={}
    result=[]
    start=time.perf_counter()
    for row in rows:
        record={k:row[k] for k in ("id","anchors","reference","ground","alpha","ratio","state")}
        if row["state"]!="ready":
            result.append(record)
            continue
        record["baseline"]=row["paints"]
        record["support"]=row.get("support",row["ground"])
        record["before"]=metrics(row,row["paints"],model,min_n)
        if args.coupled:
            record["coupled"],record["status"]=coupled_support(row,grid,g_lab,model,min_n,candidates_cache)
            if record["coupled"]:
                c=record["coupled"]
                record["heldout"]={l:{"before":metrics(row,row["paints"],m,min_n)["categories"],
                                     "after":metrics(row,c["paints"],m,min_n,c["support"])["categories"]}
                                   for l,m in models.items() if l!="en"}
            result.append(record)
            continue
        key=(*row["ground"],row["alpha"])
        if key not in physical_cache:
            visible=mix(grid,row["ground"],row["alpha"])
            physical_cache[key]=(luminance(visible),keys(lab(visible)))
        candidate,status=choose(row,grid,g_lab,model,min_n,physical_cache[key],candidates_cache)
        record["candidate"]=candidate
        record["status"]=status
        if candidate is not None:
            record["after"]=metrics(row,candidate,model,min_n)
            record["heldout"]={l:{"before":metrics(row,row["paints"],m,min_n)["categories"],
                                 "after":metrics(row,candidate,m,min_n)["categories"]}
                               for l,m in models.items() if l!="en"}
        result.append(record)
    elapsed=time.perf_counter()-start
    print("grid",len(grid),"frames",len(rows),"candidate",Counter(r.get("status",r["state"]) for r in result),
          "seconds",round(elapsed,2),flush=True)
    if args.exact:
        wanted={model.term(k) for r in rows if r["alpha"]==1 for k in keys(lab(r["anchors"]))}-{None}
        t=time.perf_counter()
        extrema=exact_category_extrema(model,wanted)
        for r in result:r["support_oracle"]=support_oracle(r,model,extrema)
        print("extrema",json.dumps(extrema,ensure_ascii=True),"seconds",round(time.perf_counter()-t,2),flush=True)
        args.out.with_suffix(".extrema.json").write_text(json.dumps(extrema,indent=2),encoding="utf-8")
    args.out.write_text(json.dumps(result,ensure_ascii=False,indent=2),encoding="utf-8")

if __name__=="__main__":
    main()
