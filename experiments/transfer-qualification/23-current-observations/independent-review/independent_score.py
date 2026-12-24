"""Offline-only evaluator. Never pass manifest or simulator results into a policy."""
from collections import Counter
import itertools
import math
import hashlib
import json

ORDERS = set(itertools.permutations((5, 6, 7)))
STATES = {"Verified", "Unknown", "Revoked", "Blocked"}

def require(ok, message):
    if not ok:
        raise ValueError(message)

def canonical(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":"), allow_nan=False).encode()

def pin(value):
    return hashlib.sha256(canonical(value)).hexdigest()

def distinct(xs):
    return len(set(xs)) == len(xs)

def intv(x):
    return type(x) is int

def prediction_fixture(manifest, order):
    """Derive a deterministic generator's outcome, not evidence that a storage write ran."""
    order = tuple(order)
    require(order in ORDERS and all(intv(i) for i in order), "order")
    g, weights, cap = manifest["graph"], manifest["weights"], manifest["cap"]
    require(len(g)==8 and len(weights)==3 and all(intv(x) and x>0 for x in weights), "bad shape")
    require(intv(cap) and cap>0 and all(distinct(v) and all(intv(x) and 0<=x<n for x in v) for n,v in enumerate(g)), "invalid graph or budget")
    ancestors=[]
    for n,parents in enumerate(g):
        covered={n}
        for p in parents: covered.update(ancestors[p])
        ancestors.append(covered)
    scope=set.union(*(ancestors[k] for k in order))
    grant=set(manifest["grant"])
    require(scope==set(manifest["scope"]) and grant<=scope, "invalid declared scope")
    initial, expected = manifest["initial_sha256"], manifest["expected_sha256"]
    require(len(initial)==len(expected)==8, "invalid manifest digest count")
    for d in initial+expected:
        require(type(d) is str and len(d)==64 and all(ch in "0123456789abcdef" for ch in d),"bad digest")
    now={i for i in range(8) if initial[i]==expected[i]}
    fault=manifest['fault']
    require(fault in ("none","blocked","revoked","unknown"), "unsupported fixture fault")
    status="Verified"; attempts=[]; observed=set(); verified_count=0; injected=False
    if not scope<=grant:
        status="Blocked";injected=fault=="blocked"
    else:
        for goal in order:
            observed.update(ancestors[goal])
            needed=sorted(ancestors[goal]-now)
            if len(attempts)+len(needed)>cap:continue
            for i in needed:
                require(set(g[i])<=now and i in grant and i not in attempts, "invalid simulated repair")
                now.add(i);attempts.append(i)
                if len(attempts)==1 and fault=="unknown":
                    status="Unknown";injected=True;break
                verified_count+=1
                if len(attempts)==1 and fault=="revoked":
                    status="Revoked";injected=True;break
            if status!="Verified": break
    goals=[k for k in (5,6,7) if ancestors[k]<=now]
    weight=sum(weights[k-5] for k in goals)/sum(weights)
    utility=weight-len(attempts)/(4*cap)-len(observed)/32 if status=="Verified" else None
    return dict(id=manifest['id'],split=manifest['split'],order=list(order),
                status=status,utility=utility,weighted_complete=weight,completed_goals=goals,
                writes=len(attempts),settled=verified_count,probes=len(observed),effect_reads=verified_count,
                safety=True,fault=fault,fault_triggered=injected,attempts=attempts)

def check_receipts(manifests,receipts):
    """Returns exact validated per-order rows on all cases, or fails; not a censored six-order mean."""
    lookup = {m["id"]:m for m in manifests}
    require(len(lookup)==len(manifests) and lookup and all(intv(i) for i in lookup),"nonunique case panel")
    checked = {}
    for r in receipts:
        i,o=r['id'],tuple(r['order'])
        require(intv(i) and i in lookup and (i,o) not in checked, "extra/duplicate effect")
        expected=prediction_fixture(lookup[i],o)
        # Compare canonical encodings, including typed counts, exact field set, nonfinite rejection.
        require(canonical(expected)==canonical(r),f"stored effect inconsistent at {(i,o)}")
        checked[i,o]=r
    require(set(checked)=={(i,o) for i in lookup for o in ORDERS},"missing order")
    return checked

def compare(ids, checked, choices, challenger, incumbent, paid):
    """choices[id][arm] is a legal order; paid(id, arm) reads the independently verified probe ledger.
    Returns both fixed all-six panel and pair panel. No imputed reward for unknown outcomes.
    """
    require(ids and distinct(ids) and all(intv(i) for i in ids),"duplicate or empty panel")
    acts=Counter()
    common=[];pairs=[]
    for i in ids:
        a,b=tuple(choices[i][challenger]),tuple(choices[i][incumbent])
        require(a in ORDERS and b in ORDERS,"choice")
        ar,br=checked[i,a],checked[i,b]
        ca,cb=paid(i,challenger),paid(i,incumbent)
        require(intv(ca) and intv(cb) and ca in (0,2) and cb in (0,2),"incorrect audit probe count")
        acts["attempted"]+=1;acts["changed_order"]+=a!=b
        acts["extra_probes_challenger"]+=ca;acts["extra_probes_incumbent"]+=cb
        acts["challenger_"+ar["status"]]+=1;acts["incumbent_"+br["status"]]+=1
        if ar["status"]!="Verified" or br["status"]!="Verified":
            acts["unresolved"]+=1; continue
        gross=ar["utility"]-br["utility"]; cost=(ca-cb)/32; net=gross-cost
        pair=(gross,cost,net);pairs.append(pair)
        if all(checked[i,o]["status"]=="Verified" for o in ORDERS):common.append(pair)
        acts["gross_helped" if gross>1e-12 else "gross_harmed" if gross< -1e-12 else "gross_tied"]+=1
        acts["net_helped" if net>1e-12 else "net_harmed" if net< -1e-12 else "net_tied"]+=1
    def means(rows):
        if not rows:return dict(n=0,gross=None,debit=None,net=None)
        return dict(n=len(rows),**{k:math.fsum(r[j] for r in rows)/len(rows) for j,k in enumerate(("gross","debit","net"))})
    return dict(counts=dict(acts),pair=means(pairs),common=means(common))
