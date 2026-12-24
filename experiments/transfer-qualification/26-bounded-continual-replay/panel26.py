"""Fresh input-only panel for sequential learning on owned file and SQLite fixtures.

Fit uses a fork with two private leaf prerequisites; calibration and evaluation
draw from the same unseen fork/join distribution. Goal weights are independent
of branch identity. Selection can reject only input-orbit collisions.
"""
from collections import Counter
import hashlib
import importlib.util
import itertools
import json
from pathlib import Path
import random

BASE = 0xDE54202612240000
ROLES = tuple(f"{a}_{b}" for a in ("file", "sqlite") for b in ("fit", "cal", "eval"))
GOALS = (5, 6, 7)
ORDERS = tuple(itertools.permutations(GOALS))

def stable(x):
    return hashlib.sha256(json.dumps(x, sort_keys=True, separators=(",", ":"), allow_nan=False).encode()).hexdigest()

def load(name, file):
    spec = importlib.util.spec_from_file_location(name, file)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module

def candidate(role, ordinal):
    if role not in ROLES or type(ordinal) is not int or not 0 <= ordinal < 1000:
        raise ValueError("invalid study 26 case")
    rid = ROLES.index(role)
    seed = BASE + 0x10000 * rid + ordinal
    rng = random.Random(seed)
    engine, phase = role.split("_")
    left, middle, right = rng.sample(GOALS, 3)
    graph = [()] * 8
    if phase == "fit":
        # r -> (a,b); private x,y have no dependencies.
        r, a, b = sorted(rng.sample(range(5), 3))
        if rng.randrange(2): a,b = b,a
        x,y = rng.sample(sorted(set(range(5)) - {r,a,b}), 2)
        graph[a] = graph[b] = (r,)
        graph[left], graph[middle], graph[right] = (a,x), (a,b), (b,y)
    else:
        # Draw a random linear extension of r -> (a,b), (a,b) -> x, b -> y.
        # The same structural distribution is used for calibration and eval.
        r = 0
        a,b,x,y = rng.choice([(a,b,x,y) for a,b,x,y in itertools.permutations(range(1,5))
                                if max(a,b)<x and b<y])
        graph[a] = graph[b] = (r,)
        graph[x],graph[y] = (a,b), (b,)
        graph[left], graph[middle], graph[right] = (a,y), (x,), (y,)
    graph = [tuple(sorted(edges)) for edges in graph]
    weights = rng.sample(range(7,46), 3)
    cap = rng.choice((2,3,4,5))
    # Input generation only. Some roots are fresh, some stale. Readiness is
    # not selected on cost, physical success, or superiority of any planner.
    readiness = rng.choice((0.2,0.5,0.8))
    current = [rng.random() < readiness for _ in range(5)] + [rng.randrange(4)==0 for _ in GOALS]
    old = current.copy()
    for i in rng.sample(range(8),rng.randint(1,2) if engine=="file" else rng.randint(3,5)):
        old[i] = not old[i]
    expected = []
    for i,parents in enumerate(graph):
        expected.append(hashlib.sha512(f"interlocking-work-v1/{seed}/{i}:".encode()
                                    + b"".join(expected[n] for n in parents)).digest())
    def content(bits, tag):
        return [v if bit else hashlib.sha512(f"{tag}/{seed}/{i}".encode()).digest()
                for i,(v,bit) in enumerate(zip(expected,bits))]
    fault = {0:"unknown",5:"revoked",9:"blocked"}.get(ordinal%16,"none")
    scope = list(range(8))
    return dict(id=70000+1000*rid+ordinal,split=role,engine=engine,ordinal=ordinal,graph=graph,
                weights=weights,cap=cap,expected=expected,initial=content(current,"current"),
                prior=content(old,"old"),old=old,scope=scope,grant=[i for i in scope if fault!="blocked" or i!=5],fault=fault)

def historical(studies):
    p25 = load("panel26_p25", Path(studies)/"25-frozen-residual-ranker"/"panel25.py")
    engine,single,double = p25.historical(studies)
    latest,_ = p25.build(studies)
    return p25,engine,single,double+latest

def build(studies):
    p25,engine,single,double = historical(studies)
    def orbit(c,mask):
        return stable(sorted(engine.features(c,o,mask) for o in ORDERS))
    used = {orbit(c,c["old"]) for c in single}
    used.update(orbit(c,v) for c in double for v in p25.pre_effect_views(c))
    old_n = len(used)
    if (len(single),len(double),old_n) != (752,768,1923):
        raise ValueError("historical corpus changed")
    payloads = {v for c in single+double for v in c["expected"]}
    rows,keys,dropped,panels = [],[],[],{}
    for role in ROLES:
        selected = []
        for ordinal in range(1000):
            c = candidate(role,ordinal)
            ks = [orbit(c,v) for v in p25.pre_effect_views(c)]
            if used.intersection(ks):
                dropped.append(c["id"])
                continue
            if len(set(c["expected"]))!=8 or payloads.intersection(c["expected"]):
                raise ValueError("payload collision")
            used.update(ks)
            payloads.update(c["expected"])
            keys.append(ks)
            rows.append(c)
            selected.append(c)
            if len(selected)==64:
                break
        if len(selected)!=64:
            raise ValueError("disjoint pool exhausted")
        panels[role] = dict(ids=[c["id"] for c in selected], faults=dict(Counter(c["fault"] for c in selected)))
    return rows, dict(new_cases=len(rows),historical_cases=len(single)+len(double),historical_decision_orbits=old_n,
                      unique_new_orbits=len(used)-old_n,cross_case_overlap=0,distinct_expected_payloads=len(payloads),
                      selected_ids_sha256=stable([c["id"] for c in rows]),view_pairs_sha256=stable(keys),rejected_ids=dropped,panels=panels)

if __name__=="__main__":
    import sys
    print(json.dumps(build(sys.argv[1])[1],sort_keys=True,indent=2))
