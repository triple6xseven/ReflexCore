"""Study34: offline matched alternative proof bundles on owned physical files.

All data are generated. No arbitrary paths, real files, game controls, model or
runtime mutation. Observation costs are fixed logical units, not latency.
"""
from __future__ import annotations

import hashlib
import json
import random
import tempfile
from pathlib import Path

NAMESPACE=0x34F120261224
IDS=("a","b","c","d")
PLANS=("abcd","abdc","bacd","badc","cdab","cdba","dcab","dcba","none")
BUDGETS=(4,7)
N=200
OBJECTS={"a":"ab/object.bin","c":"cd/object.bin"}
RECEIPTS={"b":"ab/terminal.json","d":"cd/terminal.json"}


def sha(data):
    return hashlib.sha256(data).hexdigest()


def wire(obj):
    return json.dumps(obj,sort_keys=True,separators=(",",":"),allow_nan=False)


def bytes_for(seed):
    token=hashlib.sha256(f"goal-bytes:{seed}".encode("ascii")).digest()
    n=256+(seed%768)
    return (token*((n//len(token))+1))[:n]


def split(i):
    return "train" if i<80 else "calibration" if i<120 else "eval"


def descriptor(seed):
    r=random.Random(seed^0x2466A502)
    features=[]; histories=[]; costs=[]; ages=[]; workloads=[]; latent=[]
    for j in range(2):
        propensity=r.uniform(.16,.95)
        availability=r.uniform(.44,1)
        age=r.randrange(1,17)
        workload=r.randrange(1,17)
        prior=["U" if r.random()>availability else "T" if r.random()<propensity else "F" for _ in range(8)]
        observed=len([v for v in prior if v!="U"])
        # Observed reliability is deliberately a noisy prior statistic, not a held-out label.
        reliability=prior.count("T")/observed if observed else 0
        uncertainty=prior.count("U")/8
        features.extend([age/16,reliability,uncertainty,workload/16])
        # These are declared by the adapter before observation; uncertain observed
        # failures remain charged. They're abstract work units, not derived from timings.
        costs.extend([1+(workload-1)//6,r.randrange(1,4)])
        histories.append(prior); ages.append(age); workloads.append(workload)
        latent.append((propensity,availability))
    return dict(seed=seed,features=features,prior_histories=histories,
                ages=ages,workloads=workloads,costs=costs,
                eligible=[r.random()>.13,r.random()>.13],settled=r.random()<.08,
                owner=f"owner:{seed:012x}",task=f"goal:{seed:012x}",generation=1+(seed%9),
                expected_sha=sha(bytes_for(seed)),expected_size=len(bytes_for(seed))),latent


def current_spec(i):
    seed=NAMESPACE+i
    d,latent=descriptor(seed)
    r=random.Random(seed^0x31B0171D)
    predicates={}; changes={}
    # One shared owner-side incident makes simultaneous unknown receipts plausible;
    # independent and correlated failures both remain possible. No scenario flag
    # or latent propensity is passed to the policy as a feature.
    owner_unavailable=r.random()<.10
    for j,(a,b) in enumerate((("a","b"),("c","d"))):
        p,avail=latent[j]
        age=d["ages"][j]/16
        load=d["workloads"][j]/16
        # Structured source family: stale object failures skew older, receipt failures
        # track producer reliability/availability. A common event induces positive
        # failure correlation within the same bundle, unlike independent Bernoulli pairs.
        shared_event=r.random()<(.05+.20*age+.17*(1-p))
        object_unknown=r.random()<(.04+.12*(1-avail)+.04*load)
        receipt_unknown=(owner_unavailable and r.random()<.72) or r.random()<(.04+.16*(1-avail))
        object_bad=(shared_event and r.random()<.76) or r.random()<(.04+.30*age+.15*(1-p))
        receipt_bad=(shared_event and r.random()<.62) or r.random()<(.04+.30*(1-p)+.07*load)
        predicates[a]="U" if object_unknown else "F" if object_bad else "T"
        predicates[b]="U" if receipt_unknown else "F" if receipt_bad else "T"
        changes[a]=r.choice(("missing","wrong_bytes","wrong_size")) if predicates[a]=="F" else "correct"
        changes[b]=r.choice(("missing","wrong_owner","wrong_bundle","wrong_source","wrong_generation","wrong_sha","pending")) if predicates[b]=="F" else "correct"
    # Availability of the independent terminal reader is purposely NOT a predecision
    # feature (new outcome observation may fail). Unknown labels must remain null.
    return dict(index=i,descriptor=d,predicates=predicates,changes=changes,terminal_available=r.random()>=.045)


def receipt_for(d,q):
    pair="AB" if q=="b" else "CD"
    return dict(owner=d["owner"],task=d["task"],generation=d["generation"],
                source=OBJECTS["a" if q=="b" else "c"],bundle=pair,
                digest=d["expected_sha"],length=d["expected_size"],status="completed")


def instantiate(root,s):
    d=s["descriptor"]
    (root/"ab").mkdir(parents=True)
    (root/"cd").mkdir()
    (root/"descriptor.json").write_text(wire(d),encoding="ascii")
    data=bytes_for(d["seed"])
    for q,path in OBJECTS.items():
        change=s["changes"][q]
        if change=="missing": continue
        write=data
        if change=="wrong_bytes": write=bytes([data[0]^0xff])+data[1:]
        elif change=="wrong_size": write=data+b"x"
        with (root/path).open("xb") as f: f.write(write)
    for q,path in RECEIPTS.items():
        change=s["changes"][q]
        if change=="missing": continue
        value=receipt_for(d,q)
        if change=="wrong_owner": value["owner"]="other-owner"
        elif change=="wrong_bundle": value["bundle"]="CD" if value["bundle"]=="AB" else "AB"
        elif change=="wrong_source": value["source"]=OBJECTS["c" if q=="b" else "a"]
        elif change=="wrong_generation": value["generation"]+=1
        elif change=="wrong_sha": value["digest"]="0"*64
        elif change=="pending": value["status"]="pending"
        with (root/path).open("x",encoding="ascii") as f: f.write(wire(value))
    if d["settled"]:
        with (root/"output.bin").open("xb") as out: out.write(data)
    # Fingerprint source+predecision state, including controlled access and terminal capability.
    physical=[(p.relative_to(root).as_posix(),sha(p.read_bytes())) for p in sorted(root.rglob("*")) if p.is_file()]
    return sha(wire([physical,sorted(q for q,v in s["predicates"].items() if v=="U"),s["terminal_available"]]).encode())


def read_question(root,d,q,blocked):
    if q in blocked: return "U", None
    if q in OBJECTS:
        try:
            data=(root/OBJECTS[q]).read_bytes()
        except FileNotFoundError:
            return "F",None
        except OSError:
            return "U",None
        return ("T",data) if len(data)==d["expected_size"] and sha(data)==d["expected_sha"] else ("F",None)
    try:
        actual=json.loads((root/RECEIPTS[q]).read_text(encoding="ascii"))
    except FileNotFoundError:
        return "F",None
    except (OSError,ValueError):
        return "U",None
    return ("T",None) if actual==receipt_for(d,q) else ("F",None)


def actual_terminal(root,s):
    """Separate terminal verifier, reconstructs the intended output from seed.
    Unavailable official witness hides terminal result, but the lab asserts any
    physically produced output is exact. Do not export the hidden result."""
    path=root/"output.bin"
    if path.exists():
        with path.open("rb") as f: output=f.read()
        expected=bytes_for(s["descriptor"]["seed"])
        # Independent byte check also catches corruption, not only cardinality.
        assert output==expected and len(output)==len(expected) and sha(output)==sha(expected)
        observed=True
        observed_digest=sha(output)
    else:
        observed=False
        observed_digest=None
    if not s["terminal_available"]:
        return None,None
    return observed,observed_digest


def independent_questions(root,d,blocked):
    """Independent post-execution qualification; not callable by query policy."""
    outcome={}
    expected=bytes_for(d["seed"])
    # Do not let a writer-supplied digest or success bit establish source identity.
    for q,location in OBJECTS.items():
        if q in blocked:
            outcome[q]="U"
            continue
        p=root/location
        try:
            with p.open("rb") as f: actual=f.read()
        except FileNotFoundError:
            outcome[q]="F"
        else:
            outcome[q]="T" if actual==expected else "F"
    for q,location in RECEIPTS.items():
        if q in blocked:
            outcome[q]="U"
            continue
        try:
            with (root/location).open("r",encoding="ascii") as f: v=json.load(f)
        except FileNotFoundError:
            outcome[q]="F"
            continue
        # Explicit cross-field binding, separate from the query equality builder.
        pair_obj="ab/object.bin" if q=="b" else "cd/object.bin"
        pair_id="AB" if q=="b" else "CD"
        correct=(isinstance(v,dict) and len(v)==8 and
                 v.get("owner")==d["owner"] and v.get("task")==d["task"] and
                 v.get("generation")==d["generation"] and v.get("source")==pair_obj and
                 v.get("bundle")==pair_id and v.get("digest")==sha(expected) and
                 v.get("length")==len(expected) and v.get("status")=="completed")
        outcome[q]="T" if correct else "F"
    return outcome


def execute(root,s,budget,plan):
    initial=instantiate(root,s)
    d=json.loads((root/"descriptor.json").read_text(encoding="ascii"))
    # The policy sees only descriptor, controlled read function and available capacity.
    blocked={q for q,v in s["predicates"].items() if v=="U"}
    trace=[]; paid=0; observed=[]; chosen=None
    if plan!="none" and not d["settled"]:
        for pair in (plan[:2],plan[2:]):
            bi=0 if set(pair)==set("ab") else 1
            assert set(pair)==(set("ab") if bi==0 else set("cd"))
            if not d["eligible"][bi] or sum(d["costs"][IDS.index(q)] for q in pair)>budget-paid:
                continue
            content=None
            good=True
            for q in pair:
                paid+=d["costs"][IDS.index(q)]
                result,data=read_question(root,d,q,blocked)
                trace.append(q); observed.append([q,result])
                if result!="T":
                    good=False
                    break
                if data is not None:
                    content=data
            if good:
                assert content is not None
                with (root/"output.bin").open("xb") as handle: handle.write(content)
                chosen="AB" if bi==0 else "CD"
                break
    completed,digest=actual_terminal(root,s)
    verified=completed is not None
    # Independently observe the available predicate truth after execution, not
    # exposed to the policy; immutable generated source makes this replay valid.
    ground=independent_questions(root,d,blocked)
    assert ground==s["predicates"], (ground,s["predicates"])
    assert all(ground[q]==v for q,v in observed)
    assert len(set(trace))==len(trace) and paid<=budget
    expected_written=d["settled"] or chosen is not None
    assert (root/"output.bin").exists()==expected_written
    if completed is not None:
        assert completed==expected_written
    result=dict(completed=completed,cost=paid,trace=trace,verified=verified)
    raw=dict(initial_state_sha=initial,reads=observed,selected_bundle=chosen,
             output_sha=digest,terminal_available=s["terminal_available"])
    return result,raw,ground


def run_case(i,root,*,spec=None,order=None):
    s=current_spec(i) if spec is None else spec
    d=s["descriptor"]
    rows=[]; raws=[]
    nominal_order=tuple(PLANS if order is None else order)
    reference_fingerprint=reference_truth=None
    for budget in BUDGETS:
        results={}; proof={}
        for plan in nominal_order:
            r,raw,ground=execute(root/str(budget)/plan,s,budget,plan)
            if reference_fingerprint is None:
                reference_fingerprint=raw["initial_state_sha"]
                reference_truth=ground
            assert raw["initial_state_sha"]==reference_fingerprint and reference_truth==ground
            results[plan]=r; proof[plan]=raw
        row=dict(id=f"file-proof:{i}",split=split(i),budget=budget,
                 features=d["features"],costs=d["costs"],eligible=d["eligible"],
                 settled=d["settled"],results=results)
        raw=dict(id=row["id"],budget=budget,seed=d["seed"],
                 descriptor={k:d[k] for k in ("ages","workloads","prior_histories","expected_sha","expected_size","costs","eligible","settled")},
                 proof=proof,laboratory_predicates=reference_truth)
        rows.append(row); raws.append(raw)
    return rows,raws


def generate(output,start=0,stop=N):
    output.mkdir(parents=True,exist_ok=True)
    with (output/"rows.jsonl").open("w",encoding="ascii",newline="\n") as o, (output/"witness.jsonl").open("w",encoding="ascii",newline="\n") as w:
        for i in range(start,stop):
            with tempfile.TemporaryDirectory(prefix="voi-file-proof-") as root:
                rows,raw=run_case(i,Path(root))
            for r,s in zip(rows,raw):
                o.write(wire(r)+"\n")
                w.write(wire(s)+"\n")


if __name__=="__main__":
    import argparse
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out",type=Path,required=True)
    parser.add_argument("--start",type=int,default=0)
    parser.add_argument("--stop",type=int,default=N)
    opts=parser.parse_args()
    generate(opts.out,opts.start,opts.stop)
