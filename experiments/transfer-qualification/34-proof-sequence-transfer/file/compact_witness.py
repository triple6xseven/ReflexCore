"""Lossless compact witness transport; never a model input.

Store each physical shared-state seal and laboratory predicate table once per
episode, plus hashes of both raw budget witness records. Recover each exact
canonical raw line using measured question traces and independent truth.
"""
import argparse
import hashlib
import json
from pathlib import Path


def wire(value):
    return json.dumps(value,sort_keys=True,separators=(",",":"),allow_nan=False)


def sha_line(value):
    return hashlib.sha256((wire(value)+"\n").encode("ascii")).hexdigest()


def read(path):
    return [json.loads(k) for k in Path(path).read_text().splitlines()]


def build(rows_path,raw_path,out_path):
    rows=read(rows_path); raw=read(raw_path); cases={}
    assert len(rows)==len(raw)==400
    for r,w in zip(rows,raw):
        assert r["id"]==w["id"] and r["budget"]==w["budget"]
        states={x["initial_state_sha"] for x in w["proof"].values()}
        visibility={x["terminal_available"] for x in w["proof"].values()}
        assert len(states)==len(visibility)==1
        props=dict(id=w["id"],seed=w["seed"],descriptor=w["descriptor"],
                   laboratory_predicates=w["laboratory_predicates"],
                   initial_state_sha=next(iter(states)),terminal_available=next(iter(visibility)))
        case=cases.setdefault(r["id"],props|dict(raw_line_sha={}))
        assert all(case[k]==v for k,v in props.items())
        case["raw_line_sha"][str(r["budget"])]=sha_line(w)
    assert len(cases)==200
    with Path(out_path).open("w",encoding="ascii",newline="\n") as out:
        for c in cases.values(): out.write(wire(c)+"\n")


def reconstruct(rows_path,compact_path,out_path):
    rows=read(rows_path); lookup={c["id"]:c for c in read(compact_path)}
    assert len(rows)==400 and len(lookup)==200
    with Path(out_path).open("w",encoding="ascii",newline="\n") as w:
        for row in rows:
            c=lookup[row["id"]]
            proof={}
            p=c["laboratory_predicates"]
            available=c["terminal_available"]
            for plan,r in row["results"].items():
                assert r["verified"]==available
                trace=r["trace"]
                pairs=[set(trace[k:k+2]) for k in range(len(trace)-1)]
                complete_pairs=[s for s in pairs if s in (set("ab"),set("cd")) and all(p[q]=="T" for q in s)]
                assert len(complete_pairs)<=1
                chosen=("AB" if complete_pairs[0]==set("ab") else "CD") if complete_pairs else None
                if available:
                    assert r["completed"]==(row["settled"] or chosen is not None)
                else:
                    assert r["completed"] is None
                proof[plan]=dict(initial_state_sha=c["initial_state_sha"],reads=[[q,p[q]] for q in trace],
                                 selected_bundle=chosen,output_sha=c["descriptor"]["expected_sha"] if r["completed"] is True else None,
                                 terminal_available=available)
            witness=dict(id=row["id"],budget=row["budget"],seed=c["seed"],descriptor=c["descriptor"],
                         laboratory_predicates=p,proof=proof)
            assert sha_line(witness)==c["raw_line_sha"][str(row["budget"])]
            w.write(wire(witness)+"\n")


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("verb",choices=("build","restore"))
    p.add_argument("--rows",required=True)
    p.add_argument("--raw",required=True)
    p.add_argument("--compact",required=True)
    a=p.parse_args()
    if a.verb=="build": build(a.rows,a.raw,a.compact)
    else: reconstruct(a.rows,a.compact,a.raw)
