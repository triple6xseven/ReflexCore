"""Pairwise residual ranking of six declared goal orders, offline only.

Features are the existing 13-input schema using the prior mask corrected at
the observed bits, followed by three observed counts, three observed-missing
counts, and three measured-vs-prior disagreement counts (all /8, positions
specified by the candidate order). Hidden current bytes and receipt fields do
not enter this module. The caller owns fitting split and verified pair admission.

For each verified unordered same-case pair, orient it once (e.g. lexicographic
left < right). Let x=phi(left)-phi(right), b=frozen(left)-frozen(right), and
y=utility(left)-utility(right). Optimize (b+w·x-y)^2 + .001||w||² for the
residual; scratch uses b=0 on the exact same rows and permutation schedule.
No bias: a case-local common offset cancels. No fitted normalization, epoch
selection, activation decision or holdout exposure in this code.
"""
from collections.abc import Mapping
from itertools import permutations
import math
import random

INPUTS=22
BASE_INPUTS=13
EPOCHS=20
SEED=25024
LR=0.02
L2=0.001
MAX_PAIRS=64*64*15
ORDERS=tuple(permutations((5,6,7)))
SCHEMA="goal-order-pairwise-linear-22-v1"

def _finite(v):
    try:
        return type(v) in (int,float) and math.isfinite(v)
    except OverflowError:
        return False

def _vec(v, length, lo=None, hi=None):
    if (not isinstance(v,(list,tuple)) or len(v)!=length
            or any(not _finite(t) or (lo is not None and t<lo)
                   or (hi is not None and t>hi) for t in v)):
        raise ValueError("invalid bounded normalized vector")
    return tuple(float(t) for t in v)

def features(graph,weights,cap,prior,observations,order):
    """Pure function: matches the original first thirteen feature values."""
    if len(graph)!=8 or type(cap) is not int or not 1<=cap<=8:
        raise ValueError("invalid dependency view or cap")
    if len(weights)!=3 or any(type(w) is not int or w<=0 for w in weights):
        raise ValueError("invalid positive goal weights")
    if len(prior)!=8 or any(type(v) is not bool for v in prior):
        raise ValueError("invalid prior bits")
    if (not isinstance(order,(tuple,list)) or any(type(i) is not int for i in order)
            or tuple(order) not in ORDERS):
        raise ValueError("invalid order")
    closure=[]
    for i,parents in enumerate(graph):
        if (not isinstance(parents,(tuple,list)) or any(type(p) is not int or not 0<=p<i for p in parents)
                or len(parents)!=len(set(parents))):
            raise ValueError("invalid graph: prerequisites must be earlier and distinct")
        closure.append({i}.union(*(closure[p] for p in parents)))
    cls=[closure[i] for i in order]
    scope=set().union(*(closure[g] for g in (5,6,7)))
    obs=list(observations.items() if isinstance(observations,Mapping) else observations)
    if len(obs) not in (0,2):
        raise ValueError("expected no observations or two verified current bits")
    seen={}
    mixed=list(prior)
    for i,bit in obs:
        if type(i) is not int or i not in scope or i in seen or type(bit) is not bool:
            raise ValueError("invalid, duplicate or unscoped observation")
        seen[i]=bit
        mixed[i]=bit
    ws=[weights[n-5] for n in order]
    v=([cap/8]+[w/sum(ws) for w in ws]+[len(c)/8 for c in cls]
       +[sum(not mixed[i] for i in c)/8 for c in cls]
       +[len(cls[i]&cls[j])/8 for i,j in ((0,1),(0,2),(1,2))]
       +[sum(i in seen for i in c)/8 for c in cls]
       +[sum(i in seen and not seen[i] for i in c)/8 for c in cls]
       +[sum(i in seen and seen[i]!=prior[i] for i in c)/8 for c in cls])
    return _vec(v,INPUTS,0,1)

def pair(left_features,right_features,left_score,right_score,left_utility,right_utility):
    """Immutable tuple (dx, frozen_diff, utility_diff) for one admitted pair."""
    x,z=_vec(left_features,INPUTS,0,1),_vec(right_features,INPUTS,0,1)
    if not all(_finite(t) for t in (left_score,right_score,left_utility,right_utility)):
        raise ValueError("expected finite predictions and verified numeric labels")
    if not all(-1<=t<=1 for t in (left_utility,right_utility)):
        raise ValueError("expected bounded utility")
    result=(tuple(a-b for a,b in zip(x,z)),float(left_score-right_score),float(left_utility-right_utility))
    if not _finite(result[1]):
        raise ValueError("nonfinite pairwise base difference")
    return result

def _sample(row):
    if not isinstance(row,(tuple,list)) or len(row)!=3:
        raise ValueError("invalid pair row")
    dx,b,y=row
    if not _finite(b) or not _finite(y) or not -2<=y<=2:
        raise ValueError("nonfinite or unbounded pair label")
    return _vec(dx,INPUTS,-1,1),float(b),float(y)

def _step(w,x,b,y):
    # All coefficient updates use the same pre-update pair error.
    d=2*(b+math.fsum(a*t for a,t in zip(w,x))-y)
    out=[a-LR*(d*t+2*L2*a) for a,t in zip(w,x)]
    if not all(_finite(t) for t in out):
        raise ValueError("nonfinite pair update")
    return out

def fit(rows):
    """Return residual and scratch models trained with exactly one shared RNG."""
    if not isinstance(rows,(list,tuple)) or not 1<=len(rows)<=MAX_PAIRS:
        raise ValueError("invalid bounded pair set")
    samples=tuple(_sample(row) for row in rows)
    a=[0.0]*INPUTS;b=[0.0]*INPUTS
    rng=random.Random(SEED)
    for _ in range(EPOCHS):
        order=list(range(len(samples)));rng.shuffle(order)
        for i in order:
            x,offset,y=samples[i]
            a=_step(a,x,offset,y)
            b=_step(b,x,0.0,y)
    def model(mode,w):
        return dict(schema=SCHEMA,mode=mode,coefficients=w,steps=EPOCHS*len(samples))
    return model("residual",a),model("scratch",b)

def _checked_model(model):
    if (not isinstance(model,dict) or set(model)!={"schema","mode","coefficients","steps"}
            or model["schema"]!=SCHEMA or model["mode"] not in ("residual","scratch")
            or type(model["steps"]) is not int or not EPOCHS<=model["steps"]<=EPOCHS*MAX_PAIRS
            or model["steps"]%EPOCHS):
        raise ValueError("invalid ranker")
    return _vec(model["coefficients"],INPUTS),model["mode"]

def score(model, phi, frozen_score):
    w,mode=_checked_model(model)
    if not _finite(frozen_score):
        raise ValueError("invalid base score")
    x=_vec(phi,INPUTS,0,1)
    ans=math.fsum(a*t for a,t in zip(w,x))+(float(frozen_score) if mode=="residual" else 0.0)
    if not _finite(ans):
        raise ValueError("nonfinite ranker score")
    return ans

def pick_order(model,rows):
    """rows is a complete mapping of six tuple orders to (phi, frozen score)."""
    if not isinstance(rows,Mapping) or set(rows)!=set(ORDERS):
        raise ValueError("expected exactly six unique candidate orders")
    return max(ORDERS,key=lambda o:score(model,*rows[o]))
