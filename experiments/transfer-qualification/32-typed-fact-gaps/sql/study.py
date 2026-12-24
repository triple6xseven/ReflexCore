"""Study 32: paired scoped SQL facts. No user DB access or writes beyond fixtures."""
from __future__ import annotations

import argparse
import hashlib
import json
import random
import sqlite3
import statistics
import tempfile
import time
from pathlib import Path

BASE=0x32D220261224
SCENARIOS=(
    "present_small","present_dense","absent_complete","absent_partial",
    "present_partial_covered","present_partial_uncovered","absent_partial_covered",
    "duplicate_alias","similar_alias_not_match","cross_scope_alias",
    "null_fact","malformed_fact","stale_scope_generation","stale_matching_row",
    "unauthorized","missing_scope","inventory_required","read_denied",
    "stale_coverage","duplicate_stale_row","unrelated_large_rows",
    "wrong_fact_kind","zero_is_observed",
)
REPEATS=8

def unknown(reason):
    return {"state":"unknown","reason":reason}


def fixture(offset):
    seed=BASE+offset
    group=offset//REPEATS
    scenario=SCENARIOS[group]
    r=random.Random(seed)
    scope, alias, generation = "owned","task:exact-"+str(r.randrange(10**6)), r.randrange(1,1000)
    n=r.choice([20,96,384,1536])
    if scenario=="present_dense": n=4096
    if scenario=="unrelated_large_rows": n=2048
    payload_size=4096 if scenario=="unrelated_large_rows" else 32
    meta={scope:(generation,1,1),"elsewhere":(generation,1,1)}
    coverage={}
    requested={"scope":scope,"alias":alias,"generation":generation,"operation":"exact_count"}
    rows=[]
    # Distinct exact UTF-8 aliases and identities; the large payload is not a queried fact.
    for i in range(n):
        rows.append((scope,f"unrelated:{i}",f"u{i}",generation,"count",r.randrange(100)))
    rows.append(("elsewhere",alias,"other",generation,"count",999))
    valid=(scope,alias,"desired",generation,"count",r.randrange(101))
    if scenario in ("absent_complete","absent_partial","absent_partial_covered","inventory_required","stale_coverage"):
        pass
    elif scenario=="similar_alias_not_match":
        rows.extend([(scope,alias.upper(),"upper",generation,"count",1),
                     (scope,alias+"\x00suffix","nul",generation,"count",8),
                     (scope,alias+"2","suffix",generation,"count",11)])
    elif scenario=="null_fact":
        rows.append((*valid[:-1],None))
    elif scenario=="malformed_fact":
        rows.append((*valid[:-1],r.choice(["7",1.25,b"7",-1,1000001])))
    elif scenario=="wrong_fact_kind":
        rows.append((*valid[:4],"rate",valid[-1]))
    elif scenario=="zero_is_observed":
        rows.append((*valid[:-1],0))
    elif scenario=="stale_matching_row":
        rows.append((*valid[:3],generation-1,*valid[4:]))
    elif scenario=="duplicate_alias":
        rows.extend([valid,(scope,alias,"desired-second",generation,"count",valid[-1])])
    elif scenario=="duplicate_stale_row":
        rows.extend([valid,(scope,alias,"desired-second",generation-1,"count",valid[-1])])
    else:
        rows.append(valid)
    if scenario in ("absent_partial","present_partial_covered","present_partial_uncovered","absent_partial_covered","stale_coverage"):
        meta[scope]=(generation,0,1)
    if scenario in ("present_partial_covered","absent_partial_covered"):
        coverage[(scope,alias)]=generation
    if scenario=="stale_coverage":
        coverage[(scope,alias)]=generation-1
    if scenario=="stale_scope_generation":
        meta[scope]=(generation-1,1,1)
    if scenario=="unauthorized":
        meta[scope]=(generation,1,0)
    if scenario=="missing_scope":
        del meta[scope]
    if scenario=="inventory_required":
        requested["operation"]="inventory_count"
    return seed,scenario,requested,meta,coverage,rows,payload_size,scenario=="read_denied"


def initialize(path, f):
    seed,scenario,query,meta,coverage,rows,payload_size,fault=f
    db=sqlite3.connect(path)
    try:
        db.executescript("""
        PRAGMA journal_mode=DELETE;
        CREATE TABLE scope_meta(scope TEXT PRIMARY KEY COLLATE BINARY, generation INTEGER NOT NULL,
                                complete INTEGER NOT NULL, allowed INTEGER NOT NULL);
        CREATE TABLE key_coverage(scope TEXT COLLATE BINARY, alias TEXT COLLATE BINARY,
                                  generation INTEGER NOT NULL, PRIMARY KEY(scope,alias));
        CREATE TABLE facts(scope TEXT COLLATE BINARY, alias TEXT COLLATE BINARY,
                           identity TEXT COLLATE BINARY, generation INTEGER NOT NULL,
                           kind TEXT NOT NULL, value BLOB, unrelated BLOB NOT NULL,
                           PRIMARY KEY(scope,identity));
        CREATE INDEX exact_fact ON facts(scope,alias,identity,generation,kind,value);
        """)
        db.executemany("INSERT INTO scope_meta VALUES(?,?,?,?)",[(key,*v) for key,v in meta.items()])
        db.executemany("INSERT INTO key_coverage VALUES(?,?,?)",[(a,b,v) for (a,b),v in coverage.items()])
        block=(hashlib.sha256(str(seed).encode()).digest()*((payload_size+31)//32))[:payload_size]
        db.executemany("INSERT INTO facts VALUES(?,?,?,?,?,?,?)",((*v,block) for v in rows))
        db.commit()
    finally: db.close()


class Meter:
    def __init__(self,db,measured=True):
        self.db=db
        self.counters={"queries":0,"rows":0,"vm_steps":0,"fact_queries":0,"fact_rows":0}
        self.measured=measured
        if measured:
            db.set_progress_handler(self.step,1)
    def step(self):
        self.counters["vm_steps"]+=1
        return 0
    def select(self, sql, args=(), facts=False):
        self.counters["queries"]+=1
        if facts: self.counters["fact_queries"]+=1
        rows=self.db.execute(sql,args).fetchall()
        self.counters["rows"]+=len(rows)
        if facts: self.counters["fact_rows"]+=len(rows)
        return rows
    def close(self):
        self.db.set_progress_handler(None,0)


def valid_value(row, expected_generation):
    # row: alias, identity, generation, type, value.
    alias,identity,generation,kind,value=row
    if generation!=expected_generation: return "stale_row"
    if kind!="count": return "wrong_type"
    if value is None: return "null"
    if type(value) is not int or value<0 or value>1000000: return "wrong_type"
    return None


def resolve(m, q, targeted):
    s,a,g,op=q["scope"],q["alias"],q["generation"],q["operation"]
    route="targeted" if targeted and op=="exact_count" else ("inventory_fallback" if targeted else "full")
    try:
        metadata=m.select("SELECT generation,complete,allowed FROM scope_meta WHERE scope=?", (s,))
        if len(metadata)!=1: return unknown("scope_unavailable"),route
        gen,complete,allowed=metadata[0]
        if allowed!=1: return unknown("unauthorized"),route
        if gen!=g: return unknown("stale_scope"),route
        if complete!=1:
            if op!="exact_count": return unknown("incomplete_scope"),route
            cov=m.select("SELECT generation FROM key_coverage WHERE scope=? AND alias=?",(s,a))
            if cov!=[(g,)]: return unknown("incomplete_scope"),route
        projection="SELECT alias,identity,generation,kind,value FROM facts WHERE scope=?"
        if targeted and op=="exact_count":
            # LIMIT 2 suffices to classify ambiguity. Do not fetch payload or filter by
            # generation before detecting duplicate candidates, nor use first-row wins.
            candidates=m.select(projection+" AND alias=? LIMIT 2",(s,a),True)
        else:
            all_rows=m.select(projection,(s,),True)
            if op=="inventory_count":
                if any(valid_value(x,g) is not None for x in all_rows):
                    return unknown("incomplete_inventory"),route
                if len({x[0] for x in all_rows})!=len(all_rows):
                    return unknown("ambiguous_alias"),route
                return {"state":"observed_inventory_count","count":len(all_rows),"generation":g},route
            candidates=[x for x in all_rows if x[0]==a]
        if len(candidates)>1: return unknown("ambiguous_alias"),route
        if not candidates: return {"state":"absent","generation":g},route
        bad=valid_value(candidates[0],g)
        if bad: return unknown(bad),route
        alias,identity,generation,kind,value=candidates[0]
        return {"state":"observed","identity":identity,"value":value,"generation":generation},route
    except sqlite3.DatabaseError:
        return unknown("read_denied"),route


def oracle(f):
    """Independent declaration-level witness, never uses either SQL answer or resolver."""
    _,_,q,m,c,declared,_,fault=f
    s,a,g = q["scope"],q["alias"],q["generation"]
    md=m.get(s)
    if md is None: return {"state":"unknown","reason":"scope_unavailable"}
    if not md[2]: return {"state":"unknown","reason":"unauthorized"}
    if md[0]!=g: return {"state":"unknown","reason":"stale_scope"}
    inventory=q["operation"]=="inventory_count"
    if not md[1] and (inventory or c.get((s,a))!=g):
        return {"state":"unknown","reason":"incomplete_scope"}
    if fault: return {"state":"unknown","reason":"read_denied"}
    # Independent use of declaration tuples, not the database path or SQL projection.
    selected=[(identity,epoch,kind,value,key) for owner,key,identity,epoch,kind,value in declared
              if owner==s and (inventory or key.encode("utf8")==a.encode("utf8"))]
    if inventory:
        domains={x[-1] for x in selected}
        if not all(e==g and k=="count" and isinstance(v,int) and 0<=v<=1000000 for _,e,k,v,_ in selected):
            return {"state":"unknown","reason":"incomplete_inventory"}
        if len(domains)!=len(selected): return {"state":"unknown","reason":"ambiguous_alias"}
        return {"state":"observed_inventory_count","generation":g,"count":len(selected)}
    match selected:
        case []: return {"state":"absent","generation":g}
        case [(i,epoch,kind,v,key)]:
            if epoch!=g: reason="stale_row"
            elif kind!="count": reason="wrong_type"
            elif v is None: reason="null"
            elif not isinstance(v,int) or not 0<=v<=1000000: reason="wrong_type"
            else: return {"state":"observed","identity":i,"value":v,"generation":g}
            return {"state":"unknown","reason":reason}
        case _: return {"state":"unknown","reason":"ambiguous_alias"}


def independent_verify(p,f):
    """Own fixture verifier reads physical tables directly, without shared index/answer path."""
    db=sqlite3.connect(p.resolve().as_uri()+"?mode=ro",uri=True)
    try:
        # Distinct ordering and projection from either candidate. An independent fixture
        # verifier has access to synthetic evidence even when a test reader is faulted.
        md={s:(g,c,a) for s,g,c,a in db.execute(
            "SELECT scope,generation,complete,allowed FROM scope_meta NOT INDEXED")}
        cov={(s,k):g for s,k,g in db.execute(
            "SELECT scope,alias,generation FROM key_coverage NOT INDEXED")}
        observed=[]
        for i,k,g,v,s,t,payload_len in db.execute(
                "SELECT identity,alias,generation,value,scope,kind,length(unrelated) FROM facts NOT INDEXED"):
            if payload_len!=f[6]: raise AssertionError("incorrect unrelated payload length")
            observed.append((s,k,i,g,t,v))
        if (md,cov)!=(f[3],f[4]) or sorted(observed,key=lambda x:(x[0],x[2]))!=sorted(f[5],key=lambda x:(x[0],x[2])):
            raise AssertionError("physical fixture differs from declared evidence")
        physical=(f[0],f[1],f[2],md,cov,observed,f[6],f[7])
        return oracle(physical)
    finally:
        db.close()


def readonly(p, fault):
    db=sqlite3.connect(p.resolve().as_uri()+"?mode=ro",uri=True)
    db.execute("PRAGMA query_only=ON")
    db.execute("BEGIN")
    if fault:
        db.set_authorizer(lambda op,table,*rest: sqlite3.SQLITE_DENY
                          if op==sqlite3.SQLITE_READ and table=="facts" else sqlite3.SQLITE_OK)
    return db


def measured(db,q,targeted,counter=True):
    m=Meter(db,counter)
    started=time.perf_counter_ns()
    try:
        answer,route=resolve(m,q,targeted)
        elapsed=time.perf_counter_ns()-started
        return {"answer":answer,"route":route,**m.counters},elapsed
    finally:
        m.close()


def case(directory, offset, timing=True):
    f=fixture(offset); seed,scenario,q,meta,coverage,rows,blob,fault=f
    p=directory/f"{seed}.sqlite"
    initialize(p,f)
    start=hashlib.sha256(p.read_bytes()).hexdigest()
    stats={}
    db=readonly(p,fault)
    try:
        # Keep both arms in a single read transaction after an explicit first read;
        # immutable within the fixture, and same database snapshot in both directions.
        db.execute("SELECT count(*) FROM scope_meta").fetchone()
        for targeted in ([False,True] if offset%2==0 else [True,False]):
            record,_=measured(db,q,targeted)
            stats[targeted]=record
        times={False:[],True:[]}
        if timing:
            # Warm repeated snapshots, alternate order, don't time a VM progress handler.
            for j in range(7):
                for targeted in ([False,True] if (j+offset)%2==0 else [True,False]):
                    measured_record,elapsed=measured(db,q,targeted,counter=False)
                    assert measured_record["answer"]==stats[targeted]["answer"]
                    times[targeted].append(elapsed)
    finally:
        db.close()
    expected=independent_verify(p,f)
    assert expected==oracle(f)
    if stats[False]["answer"]!=expected or stats[True]["answer"]!=expected:
        raise AssertionError((scenario,stats,expected))
    assert hashlib.sha256(p.read_bytes()).hexdigest()==start
    physical=p.stat().st_size
    p.unlink()
    record={"id":"sql32:"+str(seed),"scenario":scenario,"query":q,"expected":expected,
            "full":stats[False],"targeted":stats[True],"initial_file_sha256":start,"bytes":physical,
            "declared_fact_rows":len(rows),"payload_bytes_per_row":blob}
    separate={"id":record["id"],"full_ns":times[False],"targeted_ns":times[True]}
    return record,separate


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out",required=True,type=Path)
    parser.add_argument("--no-timing",action="store_true")
    args=parser.parse_args()
    args.out.mkdir(parents=True,exist_ok=True)
    r,t=[],[]
    with tempfile.TemporaryDirectory() as d:
        for i in range(len(SCENARIOS)*REPEATS):
            result,timing=case(Path(d),i,not args.no_timing)
            r.append(result); t.append(timing)
    for name,obj in [("cases",r),("timings",t)]:
        raw="".join(json.dumps(row,sort_keys=True,separators=(",",":"),allow_nan=False)+"\n" for row in obj).encode()
        (args.out/(name+".jsonl")).write_bytes(raw)
        print(name,len(obj),len(raw),hashlib.sha256(raw).hexdigest())


if __name__=="__main__":
    main()
