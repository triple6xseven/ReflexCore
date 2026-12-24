"""Trace-only independent Study35 audit. Standard library; no adapter/model import."""
from __future__ import annotations

import argparse
from collections import Counter, defaultdict
from copy import deepcopy
from itertools import permutations
import json
import hashlib
import math
from pathlib import Path
import random
import statistics
import unittest

DOMAINS = ("file", "sql")
SPLITS = ("train", "adapt", "cal", "test")
DEV_SPLITS = SPLITS[:3]
FIT_SPLITS = SPLITS[:2]
EXPECTED_COUNTS = {"train": 96, "adapt": 40, "cal": 32, "test": 80}
ARMS = ("empirical", "warm", "scratch", "native", "blind_history", "conditional_guard", "no_read")
BUDGETS = (4, 7)
OUTCOMES = ("T", "F", "U")


class AuditError(ValueError):
    """A concrete trace or design invariant failed."""


def need(condition, message):
    if not condition:
        raise AuditError(message)


def in_int_range(x, low, high):
    return type(x) is int and low <= x <= high


def case_key(case):
    return json.dumps(case, sort_keys=True, separators=(",", ":"), allow_nan=False)


def case_registry(cases, *, strict=True):
    registry = {}
    seen_seeds = {}
    counts = Counter()
    route_families = defaultdict(Counter)
    for case in cases:
        cid = case["id"]
        need(isinstance(cid, str) and bool(cid) and cid not in registry, f"invalid/reused case ID {cid!r}")
        seed = case["seed"]
        need(type(seed) is int, f"{cid}: noninteger seed")
        domain = case["domain"]
        split = case["split"]
        need(domain in DOMAINS and split in SPLITS, f"{cid}: domain/split")
        # Study35 predeclares globally distinct deterministic seeds.
        need(seed not in seen_seeds, f"{cid}: seed reused")
        seen_seeds[seed] = split
        need(isinstance(case["routes"], list) and len(case["routes"]) == 2, f"{cid}: need two routes")
        for r, route in enumerate(case["routes"]):
            facts = route["facts"]
            need(in_int_range(route["hint"], 0, 2), f"{cid}/{r}: route hint")
            need(isinstance(facts, list) and len(facts) == (3 if split == "test" else 2),
                 f"{cid}/{r}: route family not the frozen pair-to-triplet shift")
            kinds = []
            for f, fact in enumerate(facts):
                need(in_int_range(fact["kind"], 0, 2) and in_int_range(fact["hint"], 0, 2)
                     and in_int_range(fact["cost"], 1, 2), f"{cid}/{r}/{f}: invalid fact")
                kinds.append(fact["kind"])
            need(len(set(kinds)) == len(facts), f"{cid}/{r}: repeated fact kind")
            route_families[(domain, split)][tuple(sorted(kinds))] += 1
        counts[domain, split] += 1
        registry[cid] = case
    if strict:
        for domain in DOMAINS:
            for split, expected in EXPECTED_COUNTS.items():
                need(counts[domain, split] == expected, f"{domain}/{split}: {counts[domain, split]} != {expected} cases")
            # All three kinds must occur during development; this is a route
            # composition shift, not new primitives masquerading as transfer.
            for split in DEV_SPLITS:
                need(set().union(*route_families[domain, split]) == {0, 1, 2},
                     f"{domain}/{split}: missing previously seen fact kind")
            need(set(route_families[domain, "test"]) == {(0, 1, 2)}, f"{domain}: wrong test family")
    return registry, {"counts": {f"{d}/{s}": n for (d, s), n in sorted(counts.items())},
                      "route_families": {f"{d}/{s}": {str(k): n for k,n in sorted(families.items())}
                                         for (d,s), families in sorted(route_families.items())}}


def order_ok(order, route, where):
    n = len(route["facts"])
    need(isinstance(order, list) and len(order) == n
         and all(type(f) is int for f in order) and set(order) == set(range(n)),
         f"{where}: not a complete permutation")


def sample_sig(row):
    outcome = row["outcome"]
    prior = row["prior"]
    need(outcome in OUTCOMES, f"invalid sample outcome {outcome!r}")
    need(isinstance(prior, list) and all(type(p) is int for p in prior), "prior must be ordered fact indices")
    need(type(row["route"]) is int and type(row["fact"]) is int, "sample indices must be integers")
    return row["case"]["id"], row["route"], row["fact"], tuple(prior), outcome


def audit_samples(registry, acquisition, samples, *, strict=True):
    """Reconstruct rows from actual query prefixes, retaining observed U only."""
    expected = Counter()
    covered = Counter()
    for trace in acquisition:
        cid = trace["case_id"]
        need(cid in registry, f"acquisition unknown case {cid}")
        case = registry[cid]
        need(case["split"] in FIT_SPLITS, f"non-fit acquisition leaked into fit: {cid}")
        route_idx = trace["route"]
        need(in_int_range(route_idx, 0, 1), f"{cid}: acquisition route out of range")
        order = trace["order"]
        order_ok(order, case["routes"][route_idx], cid)
        covered[cid, route_idx, tuple(order)] += 1
        steps = trace["steps"]
        need(0 < len(steps) <= len(order), f"{cid}: empty or overlong acquisition")
        prior = []
        for i, step in enumerate(steps):
            need(type(step["route"]) is int and type(step["fact"]) is int
                 and step["route"] == route_idx and step["fact"] == order[i],
                 f"{cid}: non-prefix/cross-route acquisition step {i}")
            outcome = step["outcome"]
            need(outcome in OUTCOMES, f"{cid}: invalid acquisition outcome")
            expected[cid, route_idx, step["fact"], tuple(prior), outcome] += 1
            if outcome != "T":
                need(i == len(steps)-1, f"{cid}: query continued after {outcome}")
            else:
                prior.append(step["fact"])
        need(len(steps) == len(order) or steps[-1]["outcome"] != "T", f"{cid}: unexplained truncation")
    if strict:
        want = Counter((cid, r, order)
                       for cid, c in registry.items() if c["split"] in FIT_SPLITS
                       for r in range(2) for order in permutations(range(len(c["routes"][r]["facts"]))))
        need(covered == want, f"acquisition schedule mismatch: missing={sum((want-covered).values())}; extra={sum((covered-want).values())}")
    actual = Counter()
    for row in samples:
        cid = row["case"]["id"]
        need(cid in registry and case_key(row["case"]) == case_key(registry[cid]), f"{cid}: sample case altered/not registered")
        need(registry[cid]["split"] in FIT_SPLITS, f"{cid}: calibration/test sample in learning table")
        actual[sample_sig(row)] += 1
    need(actual == expected,
         f"sample witness mismatch: missing={list((expected-actual).items())[:3]}, extra={list((actual-expected).items())[:3]}")
    return {"traces": len(acquisition), "samples": sum(actual.values()),
            "outcomes": dict(Counter({o: sum(n for k,n in actual.items() if k[-1] == o) for o in OUTCOMES}))}


def audit_exposure(fit_exposure, samples, *, strict=True):
    """Check exact declared full-batch source/target presentations per domain.
    
    The model learns three distinct outcomes (including witnessed U). Only
    observed rows are presented. Matched counts + source review/reconstruction,
    not an arbitrary exposure counter, are the relevant evidence.
    """
    counts = Counter((s["case"]["domain"],s["case"]["split"]) for s in samples)
    by_candidate = {}
    for item in fit_exposure:
        name, domain = item["candidate"], item["domain"]
        need(domain in DOMAINS and name in ("warm","native","scratch","blind_history"),
             f"unknown fit summary {domain}/{name}")
        key = domain,name
        need(key not in by_candidate, f"repeated fit summary for {domain}/{name}")
        count = item["target_presentations"]
        expected = 20 * counts[domain,"adapt"]
        need(type(count) is int and count == expected > 0, f"{domain}/{name}: target presentations {count} != {expected}")
        source = next(d for d in DOMAINS if d!=domain)
        pre = 0 if name=="scratch" else 40*counts[domain if name=="native" else source,"train"]
        need(item["pretrain_presentations"] == pre, f"{domain}/{name}: wrong declared pretrain count")
        refs = item.get("presentations")
        if refs is not None:
            want = [i for i,s in enumerate(samples) if s["case"]["domain"]==domain and s["case"]["split"]=="adapt"] * 20
            need(refs == want, f"{domain}/{name}: target exposure not the frozen complete adapt rows")
        by_candidate[key] = item
    if strict:
        want={(d,a) for d in DOMAINS for a in ("warm","native","scratch","blind_history")}
        need(set(by_candidate)==want,"fit summaries incomplete")
    return {"status": "COUNT_MATCH_FULL_BATCH_RECONSTRUCTION_NEEDED", 
            "presentations": {f"{d}/{a}":item["target_presentations"] for (d,a),item in by_candidate.items()},
            "source_presentations": {f"{d}/{a}":item["pretrain_presentations"] for (d,a),item in by_candidate.items()}}


def audit_execution(case, record):
    """Replay frozen complete-route plans against exact observed trace and budget."""
    cid = case["id"]
    arm = record["arm"]
    where = f"{cid}/{record['budget']}/{arm}"
    need(record["case_id"] == cid, f"{where}: case ID mismatch")
    need(type(record["budget"]) is int and record["budget"] >= 0, f"{where}: invalid budget")
    plan = record["plan"]
    need(isinstance(plan, list) and len(plan) <= 2, f"{where}: plan too long")
    used_routes = set()
    for entry in plan:
        need(isinstance(entry, list) and len(entry) == 2, f"{where}: invalid plan entry")
        r, order = entry
        need(in_int_range(r,0,1) and r not in used_routes, f"{where}: invalid/repeated route")
        used_routes.add(r)
        order_ok(order, case["routes"][r], where)
    steps = record["steps"]
    verdicts = record["verdicts"]
    if arm == "no_read":
        need(not plan and not steps and not verdicts, f"{where}: no_read actually read/planned")
    si = vi = spent = 0
    outcomes = []
    successful = False
    for route_idx, order in plan:
        facts = case["routes"][route_idx]["facts"]
        full_cost = sum(facts[i]["cost"] for i in order)
        if full_cost > record["budget"] - spent:
            # Contingent fallback may become unaffordable. Stop, never splice.
            break
        all_true = True
        for fact_idx in order:
            need(si < len(steps), f"{where}: missing planned query {route_idx}/{fact_idx}")
            step = steps[si]
            need(type(step["route"]) is int and type(step["fact"]) is int
                 and step["route"] == route_idx and step["fact"] == fact_idx,
                 f"{where}: query order/spliced route at step {si}")
            outcome = step["outcome"]
            need(outcome in OUTCOMES, f"{where}: bad query outcome")
            si += 1
            spent += facts[fact_idx]["cost"]
            outcomes.append(outcome)
            if outcome != "T":
                all_true = False
                break
        if all_true:
            need(vi < len(verdicts), f"{where}: complete route without verifier receipt")
            verdict = verdicts[vi]
            need(type(verdict["route"]) is int and verdict["route"] == route_idx,
                 f"{where}: verifier from wrong route")
            outcome = verdict["outcome"]
            need(outcome in OUTCOMES, f"{where}: bad verifier label")
            vi += 1
            outcomes.append(outcome)
            successful = outcome == "T"
            # All-T stops the proposal even when independent verification fails.
            break
    need(si == len(steps), f"{where}: {len(steps)-si} unexpected queries (after stop or without full reservation)")
    need(vi == len(verdicts), f"{where}: {len(verdicts)-vi} unearned verifier receipts")
    need(type(record["spent"]) is int and record["spent"] == spent <= record["budget"],
         f"{where}: spent mismatch: traced {spent}, recorded {record['spent']}")
    expected_terminal = "T" if successful else "U" if "U" in outcomes else "F"
    need(record["terminal"] == expected_terminal,
         f"{where}: terminal {record['terminal']} != {expected_terminal}")
    return spent


def audit_evaluations(registry, records, *, strict=True):
    by_key = {}
    for rec in records:
        cid, arm, budget = rec["case_id"], rec["arm"], rec["budget"]
        need(cid in registry and registry[cid]["split"] == "test", f"evaluation row outside held-out: {cid}")
        need(arm in ARMS and type(budget) is int and (not strict or budget in BUDGETS),
             f"{cid}: unknown arm or budget")
        key = cid, budget, arm
        need(key not in by_key, f"duplicate eval row {key}")
        audit_execution(registry[cid], rec)
        by_key[key] = rec
    if strict:
        wanted = {(cid, budget, arm) for cid, case in registry.items() if case["split"]=="test"
                  for budget in BUDGETS for arm in ARMS}
        need(set(by_key)==wanted, f"held-out panel incomplete: missing={len(wanted-set(by_key))}, extra={len(set(by_key)-wanted)}")
    return by_key


def quantile(values, q):
    ordered = sorted(values)
    i = (len(ordered)-1)*q
    a = int(i)
    b = min(a+1,len(ordered)-1)
    return ordered[a] + (ordered[b]-ordered[a])*(i-a)


def clustered_bootstrap(per_case, groups, *, draws=2000):
    """Paired case-cluster resampling within source domains, preserving both budgets."""
    need(draws>0 and bool(per_case), "bootstrap requires nonempty pairs/draw count")
    domains = defaultdict(list)
    for cid in per_case:
        domains[groups[cid]].append(cid)
    strata = [sorted(v) for _,v in sorted(domains.items())]
    rng = random.Random(0x35CAFE)
    means = []
    for _ in range(draws):
        sample = [per_case[rng.choice(cluster)] for cluster in strata for _ in cluster]
        means.append(statistics.mean(sample))
    return [quantile(means, .025), quantile(means, .975)]


def paired_metrics(registry, records, baseline, candidate, *, cost_weight=.05, draws=2000):
    """No dropping U cases. Point estimate denies unverified success; bounds allow U."""
    need(baseline in ARMS and candidate in ARMS and baseline != candidate, "invalid arm comparison")
    need(cost_weight >= 0, "negative cost weight")
    bkeys = {(cid,b) for cid,b,a in records if a==baseline}
    ckeys = {(cid,b) for cid,b,a in records if a==candidate}
    need(bkeys == ckeys and bkeys, "arm denominators differ/empty")
    cells = []
    for cid,b in sorted(bkeys):
        base, cand = records[cid,b,baseline], records[cid,b,candidate]
        bt, ct = base["terminal"], cand["terminal"]
        bs, cs = base["spent"], cand["spent"]
        p = int(ct=="T") - int(bt=="T")
        low = int(ct=="T") - int(bt!="F")
        high = int(ct!="F") - int(bt=="T")
        cost_delta = cs - bs
        cells.append({"id":cid,"domain":registry[cid]["domain"],"budget":b,
                      "base":bt,"candidate":ct,"p":p,"low":low,"high":high,
                      "cost_delta":cost_delta,"utility":p-cost_weight*cost_delta,
                      "utility_low":low-cost_weight*cost_delta,
                      "utility_high":high-cost_weight*cost_delta})
    def summarize(rows):
        if not rows:
            return None
        stats = {k: statistics.mean([r[k] for r in rows]) for k in
                 ("p","low","high","cost_delta","utility","utility_low","utility_high")}
        per_case = defaultdict(list)
        for r in rows:
            per_case[r["id"]].append(r)
        def ci(key):
            values = {cid: statistics.mean([r[key] for r in rs]) for cid,rs in per_case.items()}
            return clustered_bootstrap(values,{cid:rs[0]["domain"] for cid,rs in per_case.items()},draws=draws)
        stats.update({"pairs":len(rows),"cases":len(per_case),
                      "baseline_outcomes":dict(Counter(r["base"] for r in rows)),
                      "candidate_outcomes":dict(Counter(r["candidate"] for r in rows)),
                      "wins":sum(r["p"]>0 for r in rows),"harms":sum(r["p"]<0 for r in rows),
                      "ties_point_only":sum(r["p"]==0 for r in rows),
                      "any_unknown":sum("U" in (r["base"],r["candidate"]) for r in rows),
                      "p_ci95_case_bootstrap":ci("p"),"utility_ci95_case_bootstrap":ci("utility")})
        return stats
    results = {"all":summarize(cells)}
    for domain in DOMAINS:
        results[domain] = summarize([r for r in cells if r["domain"]==domain])
    for budget in sorted({r["budget"] for r in cells}):
        results[f"budget/{budget}"] = summarize([r for r in cells if r["budget"]==budget])
        for domain in DOMAINS:
            results[f"{domain}/{budget}"] = summarize([r for r in cells if r["domain"]==domain and r["budget"]==budget])
    return {"baseline":baseline,"candidate":candidate,"cost_weight":cost_weight,"bootstrap_draws":draws,"groups":results}


def audit(document, *, baseline="empirical", candidate="warm", strict=True, cost_weight=.05, draws=2000):
    registry, families = case_registry(document["cases"],strict=strict)
    acquisition = audit_samples(registry,document["acquisition"],document["samples"],strict=strict)
    exposure = audit_exposure(document.get("fit_exposure",[]),document["samples"],strict=strict)
    records = audit_evaluations(registry,document["evaluation"],strict=strict)
    metrics = paired_metrics(registry,records,baseline,candidate,cost_weight=cost_weight,draws=draws)
    return {"design":families,"acquisition":acquisition,"exposure":exposure,
            "evaluation_rows":len(records),"paired_metrics":metrics,
            "audit_limitations":[
                "Rows prove consistency with supplied traces only, not physical provenance or independent verifier implementation.",
                "No post-hoc digest proves when parameters or thresholds were frozen; check freeze chronology independently.",
                "Check predictor feature isolation and actual optimizer inputs from source; never expose id/seed/split or unread outcome.",
                "This establishes pair-to-triplet composition shift, not arbitrary new-domain skill transfer."]}


def independent_features(row, *, blind=False):
    """Independent feature expansion matching the published model schema."""
    route = row["case"]["routes"][row["route"]]
    q = route["facts"][row["fact"]]
    prior = [] if blind else [route["facts"][i] for i in row["prior"]]
    kind, hint, cost, rh = q["kind"], q["hint"], 2*q["cost"]-3, route["hint"]
    oh = lambda x: [int(x==i) for i in range(3)]
    hist = [[p["hint"]-1 for p in prior if p["kind"]==i] for i in range(3)]
    seen = [int(bool(h)) for h in hist]
    overall = sum(p["hint"]-1 for p in prior)/len(prior) if prior else 0.0
    return tuple([1]+oh(kind)+oh(hint)+[cost]+oh(rh)
                 +[a*b for a in oh(kind) for b in oh(hint)]
                 +[a*b for a in oh(rh) for b in oh(hint)]
                 +[a*cost for a in oh(kind)]+oh(min(len(prior),2))+seen
                 +[sum(h)/len(h) if h else 0.0 for h in hist]
                 +[a*b for a in oh(kind) for b in seen]
                 +[overall,overall*(hint-1),overall*(rh-1)])


def independent_fit(rows, epochs, *, initial=None, blind=False):
    """Reconstruct full-batch weighted softmax numerically, not call model.fit."""
    grouped = defaultdict(Counter)
    for row in rows:
        grouped[independent_features(row,blind=blind)][row["outcome"]] += 1
    need(bool(grouped),"empty independent fit")
    n = len(rows)
    dim = len(next(iter(grouped)))
    w = deepcopy(initial) if initial is not None else [[0.0]*dim for _ in OUTCOMES]
    vectors = [(tuple((i,x) for i,x in enumerate(v) if x),
                [grouped[v][o] for o in OUTCOMES]) for v in sorted(grouped)]
    for _ in range(epochs):
        grad = [[0.0]*dim for _ in OUTCOMES]
        for sparse, labels in vectors:
            scores = [sum(w[k][i]*x for i,x in sparse) for k in range(3)]
            exp = [math.exp(z-max(scores)) for z in scores]
            denom = sum(exp)
            for k, count in enumerate(labels):
                err = sum(labels)*(exp[k]/denom)-count
                for i,x in sparse:
                    grad[k][i] += err*x
        for k in range(3):
            for i in range(dim):
                w[k][i] = (1.0 if i==0 else 1.0-.45*.005)*w[k][i]-(.45/n)*grad[k][i]
    return w, len(grouped)


def verify_weights(samples, models):
    """Verify all 8 learned artifacts from dev rows only."""
    get=lambda d,s:[x for x in samples if x["case"]["domain"]==d and x["case"]["split"]==s]
    initial={}
    for domain in DOMAINS:
        train=get(domain,"train")
        for blind in (False,True):
            initial[domain,blind]=independent_fit(train,40,blind=blind)[0]
    result={}
    for domain in DOMAINS:
        source=next(d for d in DOMAINS if d!=domain)
        adapt=get(domain,"adapt")
        for arm, start, blind in (("warm",initial[source,False],False),("native",initial[domain,False],False),
                                  ("scratch",None,False),("blind_history",initial[source,True],True)):
            weights,groups=independent_fit(adapt,20,initial=start,blind=blind)
            artifact=models[domain][arm]
            meta=artifact["training"]
            need(meta["rows"]==len(adapt) and meta["distinct_feature_rows"]==groups
                 and meta["sample_presentations"]==len(adapt)*20 and meta["gradient_updates"]==20
                 and meta["warm_start"]==(start is not None),f"{domain}/{arm}: training metadata mismatch")
            observed=artifact["weights"]
            need(len(observed)==len(weights) and all(len(x)==len(y) for x,y in zip(observed,weights)),f"{domain}/{arm}: weight size mismatch")
            delta=max(abs(x-y) for a,b in zip(observed,weights) for x,y in zip(a,b))
            need(delta<1e-12,f"{domain}/{arm}: independent weights differ by {delta}")
            result[f"{domain}/{arm}"]={"parameters":sum(map(len,weights)),"max_absolute_weight_difference":delta,
                                        "exact_binary64":observed==weights,"rows":len(adapt),"groups":groups}
    return result


def repeat_consistency(acquisition, evals):
    """Fresh deterministic fixtures must agree on every repeated witnessed fact."""
    observed = {}
    repeats = 0
    for trace in [*acquisition,*evals]:
        for step in trace["steps"]:
            key=trace["case_id"],step["route"],step["fact"]
            y=step["outcome"]
            if key in observed:
                need(observed[key]==y,f"replayed fixture query disagreement: {key}")
                repeats+=1
            observed[key]=y
    verdict={}
    same_plan={}
    repeat_policies=0
    for trace in evals:
        plan_key=trace["case_id"],trace["budget"],json.dumps(trace["plan"],separators=(",",":"))
        receipt=(trace["steps"],trace["verdicts"],trace["terminal"],trace["spent"])
        if plan_key in same_plan:
            need(same_plan[plan_key]==receipt,f"replayed complete policy disagreement: {plan_key}")
            repeat_policies+=1
        same_plan[plan_key]=receipt
        for step in trace["verdicts"]:
            key=trace["case_id"],step["route"]
            y=step["outcome"]
            need(key not in verdict or verdict[key]==y,f"replayed verifier disagreement: {key}")
            verdict[key]=y
    return {"unique_observed_case_route_facts":len(observed),"consistent_repeat_queries":repeats,
            "unique_completed_case_routes":len(verdict),"unique_case_budget_plans":len(same_plan),
            "consistent_repeated_complete_policies":repeat_policies}


def verify_frozen_artifacts(folder, document, *, draws=2000):
    """Read immutable study inputs only after freeze, verify choices & learned weights."""
    folder=Path(folder)
    load=lambda f:json.loads((folder/f).read_bytes())
    h=lambda f:hashlib.sha256((folder/f).read_bytes()).hexdigest()
    freeze=load("freeze.json")
    required={"PROTOCOL.md","study.py","file_adapter.py","sql_adapter.py","model.py","planner.py",
              "cases.json","acquisition.json","models.json","fit-exposure.json","calibration.json","choices.json"}
    need(set(freeze)==required,"unexpected freeze manifest")
    need(all(h(f)==digest for f,digest in freeze.items()),"frozen file changed")
    a=load("acquisition.json")
    need(document["cases"]==load("cases.json") and document["samples"]==a["samples"]
         and document["acquisition"]==a["acquisition"] and document["fit_exposure"]==load("fit-exposure.json")
         and document["evaluation"]==load("evaluation.json"),"audit input differs from phase artifacts")
    registry,_=case_registry(document["cases"])
    formal={(c["id"],b,a) for c in registry.values() if c["split"]=="test" for b in BUDGETS for a in ARMS}
    choices=load("choices.json")
    plans={}
    for rec in choices:
        need(set(rec)=={"case_id","budget","arm","plan"},"choice file has nonproposal fields")
        key=rec["case_id"],rec["budget"],rec["arm"]
        need(key not in plans,"duplicate frozen plan")
        plans[key]=rec["plan"]
    need(set(plans)==formal,"frozen choice panel incomplete")
    for rec in document["evaluation"]:
        need(plans.get((rec["case_id"],rec["budget"],rec["arm"]))==rec["plan"],"evaluated plan not frozen")
    evaluated={(rec["case_id"],rec["budget"],rec["arm"]):rec for rec in document["evaluation"]}
    cal=load("calibration.json")
    cal_keys={}
    for r in cal["evaluation"]:
        key=r["case_id"],r["budget"],r["arm"]
        need(key not in cal_keys and registry[r["case_id"]]["split"]=="cal","duplicate or non-calibration row")
        audit_execution(registry[r["case_id"]],r)
        cal_keys[key]=r
    expected={(c["id"],b,a) for c in registry.values() if c["split"]=="cal" for b in BUDGETS
              for a in ARMS if a!="conditional_guard"}
    need(set(cal_keys)==expected,"calibration panel mismatch")
    cal_metrics=paired_metrics(registry,cal_keys,"empirical","warm",draws=draws)["groups"]
    for d in DOMAINS:
        group=cal_metrics[d]
        admit=group["utility_low"]>0 and group["harms"]==0
        guard=cal["guards"][d]
        need(guard["admit_warm"]==admit and abs(guard["calibration"]["lower"]-group["utility_low"])<1e-12
             and guard["calibration"]["losses"]==group["harms"],f"{d}: guard diverges from calibration rule")
        for cid,b,arm in plans:
            if registry[cid]["domain"]==d and arm=="conditional_guard":
                selected="warm" if admit else "empirical"
                need(plans[cid,b,arm]==plans[cid,b,selected],f"{cid}: guard didn't follow frozen choice")
                actual,control=evaluated[cid,b,arm],evaluated[cid,b,selected]
                need(all(actual[k]==control[k] for k in ("plan","steps","verdicts","terminal","spent")),
                     f"{cid}: guard and selected arm have different receipts")
    return {"freeze_sha256":h("freeze.json"),"frozen_file_count":len(freeze),"choices_matched":len(plans),
            "guard_selected_receipts_matched":len([k for k in plans if k[-1]=="conditional_guard"]),
            "calibration_rows":len(cal_keys),"guards":{d:cal["guards"][d]["admit_warm"] for d in DOMAINS},
            "consistency":repeat_consistency(document["acquisition"],cal["evaluation"]+document["evaluation"]),
            "independent_weight_reconstruction":verify_weights(document["samples"],load("models.json"))}


def make_case(cid="train0",split="train",seed=100,domain="file"):
    kinds = [0,1,2] if split=="test" else [0,1]
    return {"id":cid,"seed":seed,"domain":domain,"split":split,
            "routes":[{"hint":r,"facts":[{"kind":k,"hint":r,"cost":1} for k in kinds]} for r in range(2)]}


def q(r,f,o):
    return {"route":r,"fact":f,"outcome":o}


def acq(case, r=0, order=None, labels=("T","F")):
    order = [0,1] if order is None else order
    return {"case_id":case["id"],"route":r,"order":order,
            "steps":[q(r,f,o) for f,o in zip(order,labels)]}


def row(case,r,f,prior,o):
    return {"case":case,"route":r,"fact":f,"prior":prior,"outcome":o}


def record(case, *, budget=4, arm="warm", plan=None, steps=None,
           verdicts=None, terminal="T",spent=3):
    return {"case_id":case["id"],"budget":budget,"arm":arm,
            "plan":[[0,[0,1,2]]] if plan is None else plan,
            "steps":[q(0,0,"T"),q(0,1,"T"),q(0,2,"T")] if steps is None else steps,
            "verdicts":[{"route":0,"outcome":"T"}] if verdicts is None else verdicts,
            "terminal":terminal,"spent":spent}


class NegativeFixtureTests(unittest.TestCase):
    def setUp(self):
        self.dev = make_case()
        self.test = make_case("test0","test",101)
        self.registry = {c["id"]:c for c in (self.dev,self.test)}

    def samples(self, traces, rows):
        return audit_samples(self.registry,traces,rows,strict=False)

    def test_exact_witness_pass(self):
        self.assertEqual(self.samples([acq(self.dev)],[row(self.dev,0,0,[],"T"),row(self.dev,0,1,[0],"F")])["samples"],2)

    def test_skipped_not_false(self):
        t = acq(self.dev,labels=("F",))
        self.samples([t],[row(self.dev,0,0,[],"F")])
        with self.assertRaisesRegex(AuditError,"witness mismatch"):
            self.samples([t],[row(self.dev,0,0,[],"F"),row(self.dev,0,1,[0],"F")])

    def test_unknown_not_false(self):
        t = acq(self.dev,labels=("U",))
        self.samples([t],[row(self.dev,0,0,[],"U")])
        with self.assertRaisesRegex(AuditError,"witness mismatch"):
            self.samples([t],[row(self.dev,0,0,[],"F")])

    def test_prior_future_or_cross_route(self):
        t = acq(self.dev,labels=("T","T"))
        valid = [row(self.dev,0,0,[],"T"),row(self.dev,0,1,[0],"T")]
        self.samples([t],valid)
        for bad in (row(self.dev,0,0,[1],"T"),row(self.dev,1,0,[],"T"),row(self.dev,0,1,[],"T")):
            with self.assertRaises(AuditError):
                self.samples([t],[bad,valid[1]])

    def test_no_read_after_unknown(self):
        with self.assertRaisesRegex(AuditError,"continued"):
            self.samples([acq(self.dev,labels=("U","T"))],[])

    def test_no_test_acquisition(self):
        with self.assertRaisesRegex(AuditError,"non-fit acquisition"):
            self.samples([acq(self.test,order=[0,1,2],labels=("F",))],[])

    def test_embedded_case_mutation(self):
        tampered = deepcopy(self.dev)
        tampered["routes"][0]["hint"] = 2
        with self.assertRaisesRegex(AuditError,"altered"):
            self.samples([acq(self.dev,labels=("F",))],[row(tampered,0,0,[],"F")])

    def test_route_family_shift(self):
        case_registry([self.dev,self.test],strict=False)
        bad = deepcopy(self.test)
        bad["routes"][1]["facts"].pop()
        with self.assertRaisesRegex(AuditError,"route family"):
            case_registry([self.dev,bad],strict=False)

    def test_cross_split_seed_reuse(self):
        bad = deepcopy(self.test)
        bad["seed"] = self.dev["seed"]
        with self.assertRaisesRegex(AuditError,"seed reused"):
            case_registry([self.dev,bad],strict=False)

    def test_exposure_unknown_and_schedule(self):
        c = make_case("adapt0","adapt",103)
        samples = [row(c,0,0,[],"T"),row(c,0,1,[0],"F"),row(c,1,0,[],"U")]
        a = {"domain":"file","candidate":"warm","target_presentations":60,"pretrain_presentations":0,"presentations":[0,1,2]*20}
        b = dict(a,candidate="scratch")
        self.assertEqual(audit_exposure([a,b],samples,strict=False)["status"],"COUNT_MATCH_FULL_BATCH_RECONSTRUCTION_NEEDED")
        with self.assertRaisesRegex(AuditError,"frozen complete"):
            audit_exposure([a,dict(b,presentations=[1,0,2]*20)],samples,strict=False)
        with self.assertRaisesRegex(AuditError,"target presentations"):
            audit_exposure([a,dict(b,target_presentations=40,presentations=[0,1]*20)],samples,strict=False)

    def test_complete_route_requires_verifier(self):
        audit_execution(self.test,record(self.test))
        with self.assertRaisesRegex(AuditError,"without verifier"):
            audit_execution(self.test,record(self.test,verdicts=[]))

    def test_fallback_is_distinct_and_fully_reserved(self):
        rec = record(self.test,plan=[[0,[0,1,2]],[1,[0,1,2]]],
                     steps=[q(0,0,"F"),q(1,0,"T"),q(1,1,"T"),q(1,2,"T")],
                     verdicts=[{"route":1,"outcome":"T"}],spent=4)
        audit_execution(self.test,rec)
        with self.assertRaisesRegex(AuditError,"unexpected queries"):
            audit_execution(self.test,dict(rec,budget=3))
        with self.assertRaisesRegex(AuditError,"repeated route"):
            audit_execution(self.test,dict(rec,plan=[[0,[0,1,2]],[0,[0,1,2]]]))
        # Cheap prefix of unaffordable route is still forbidden.
        cheap_fail = record(self.test,budget=1,steps=[q(0,0,"F")],
                            verdicts=[],terminal="F",spent=1)
        with self.assertRaisesRegex(AuditError,"unexpected queries"):
            audit_execution(self.test,cheap_fail)

    def test_no_cross_route_splicing(self):
        rec = record(self.test,steps=[q(0,0,"T"),q(1,1,"T"),q(0,2,"T")])
        with self.assertRaisesRegex(AuditError,"spliced"):
            audit_execution(self.test,rec)

    def test_no_fallback_after_success(self):
        rec = record(self.test,plan=[[0,[0,1,2]],[1,[0,1,2]]],budget=7,
                     steps=[q(0,0,"T"),q(0,1,"T"),q(0,2,"T"),q(1,0,"F")],spent=4)
        with self.assertRaisesRegex(AuditError,"unexpected queries"):
            audit_execution(self.test,rec)

    def test_no_fallback_after_verifier_failure(self):
        rec = record(self.test,plan=[[0,[0,1,2]],[1,[0,1,2]]],budget=7,
                     steps=[q(0,0,"T"),q(0,1,"T"),q(0,2,"T"),q(1,0,"F")],
                     verdicts=[{"route":0,"outcome":"F"}],terminal="F",spent=4)
        with self.assertRaisesRegex(AuditError,"unexpected queries"):
            audit_execution(self.test,rec)

    def test_unknown_terminal_and_abstention(self):
        r = record(self.test,steps=[q(0,0,"U")],verdicts=[],terminal="U",spent=1)
        audit_execution(self.test,r)
        with self.assertRaisesRegex(AuditError,"terminal"):
            audit_execution(self.test,dict(r,terminal="F"))
        abstain = record(self.test,arm="no_read",plan=[],steps=[],verdicts=[],terminal="F",spent=0)
        audit_execution(self.test,abstain)
        with self.assertRaises(AuditError):
            audit_execution(self.test,dict(abstain,terminal="T"))

    def test_repeat_receipt_mismatch(self):
        with self.assertRaisesRegex(AuditError,"fixture query disagreement"):
            repeat_consistency([acq(self.dev,labels=("F",)),acq(self.dev,labels=("U",))],[])

    def test_paired_bounds_and_cluster(self):
        # A T vs U completion point is +1 but true gain could be 0.
        b = record(self.test,arm="empirical",steps=[q(0,0,"U")],verdicts=[],terminal="U",spent=1)
        c = record(self.test)
        records = audit_evaluations(self.registry,[b,c],strict=False)
        group = paired_metrics(self.registry,records,"empirical","warm",draws=20)["groups"]["all"]
        self.assertEqual((group["p"],group["low"],group["high"],group["cost_delta"]),(1,0,1,2))
        self.assertAlmostEqual(group["utility"],.9)
        self.assertEqual(group["p_ci95_case_bootstrap"],[1,1])
        with self.assertRaisesRegex(AuditError,"denominators"):
            paired_metrics(self.registry,{(self.test["id"],4,"warm"):c},"empirical","warm",draws=20)


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("input",nargs="?",type=Path)
    p.add_argument("--self-test",action="store_true")
    p.add_argument("--baseline",default="empirical",choices=ARMS)
    p.add_argument("--candidate",default="warm",choices=ARMS)
    p.add_argument("--cost-weight",default=.05,type=float)
    p.add_argument("--draws",default=2000,type=int)
    p.add_argument("--partial",action="store_true",help="fixture/debug only; relax panel and acquisition-count checks")
    p.add_argument("--frozen-dir",type=Path,help="also verify frozen files, actual plans and reconstruct all learned weights")
    args = p.parse_args()
    if args.self_test:
        unittest.main(argv=[__file__],verbosity=2)
    elif args.input:
        document=json.loads(args.input.read_text())
        result=audit(document,baseline=args.baseline,candidate=args.candidate,
                     strict=not args.partial,cost_weight=args.cost_weight,draws=args.draws)
        if args.frozen_dir:
            result["frozen_artifact_audit"]=verify_frozen_artifacts(args.frozen_dir,document,draws=args.draws)
        print(json.dumps(result,indent=2,sort_keys=True,allow_nan=False))
    else:
        p.error("provide a frozen trace JSON file or --self-test")
