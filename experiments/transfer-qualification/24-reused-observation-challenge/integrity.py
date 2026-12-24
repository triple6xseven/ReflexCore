"""Independent observation and effect witnesses for generated, exclusively-owned fixtures.

A checker (not the decision policy) can see fixture hashes. No hash authenticates an
untrusted record: pins below must be supplied by the caller at the observation boundary.
This module is not a storage access-control or recovery implementation.
"""
from collections import Counter
import hashlib
import itertools
import json
import math
from pathlib import Path
import sqlite3
from types import FunctionType

def require(test, message):
    if not test:
        raise ValueError(message)

def sha(b):
    return hashlib.sha256(b).hexdigest()

def pin(v):
    return sha(json.dumps(v, sort_keys=True, separators=(",", ":"), allow_nan=False).encode())

def pairs(root, engine, indices):
    """Second reader: no adapter API, no cached output, no nonrequested row payloads."""
    if engine=="file":
        def record(name):
            with (root/name).open("rb") as f: b=f.read(65)
            require(len(b)==64, "record size")
            return b
        return [(record(f"source-{i:02}.bin"),record(f"output-{i:02}.bin")) for i in indices]
    require(engine=="sqlite", "adapter")
    db=sqlite3.connect((root/"source.sqlite3").as_uri()+"?mode=ro",uri=True)
    try:
        db.execute("BEGIN")
        out=[]
        for i in indices:
            row=db.execute("SELECT a.payload,b.payload FROM immutable_source a JOIN current_output b USING(record_id) WHERE record_id=?",(i,)).fetchone()
            require(row is not None and all(type(b) is bytes and len(b)==64 for b in row),"missing or invalid row")
            out.append(row)
        return out
    finally:
        db.close()

def validate_indices(c, indices):
    require(type(indices) in (tuple,list) and all(type(i) is int and 0<=i<8 for i in indices),"invalid observation indices")
    closed=set(c["scope"])<=set(c["grant"])
    require((closed and len(indices)==2 and len(set(indices))==2 and set(indices)<=set(c["scope"]))
            or (not closed and len(indices)==0),"invalid coverage or grant")
    multiplicity=Counter(i for g in (5,6,7) for i in closure(c["graph"],g))
    require(list(indices)==(sorted(multiplicity,key=lambda i:(-multiplicity[i],i))[:2] if closed else []),"wrong probe policy/order")
    return list(indices)

def measured(e,c,indices):
    indices=validate_indices(c,indices)
    def get(old,ids):
        if not ids: return []
        temp,adapter=e.materialize(c,old=old)
        try:
            actual=[adapter.probe(i) for i in ids]
            second=pairs(Path(temp.name),c["engine"],ids)
            expected=c["prior"] if old else c["initial"]
            rows=[]
            for i,bit,(src,dst) in zip(ids,actual,second):
                require(src==c["expected"][i] and dst==expected[i] and type(bit) is bool and bit==(src==dst),"probe disagrees with raw read")
                rows.append([i,sha(src),sha(dst),bit])
            return rows
        finally:
            adapter.close();temp.cleanup()
    return dict(id=c["id"],split=c["split"],adapter=c["engine"],prior=get(True,list(range(8))),current=get(False,indices))

def checked_view(e,c,indices,receipt,receipt_pin):
    """Only graph, weights, cap and verified observation bits leave the witness."""
    indices=validate_indices(c,indices)
    require(pin(receipt)==receipt_pin,"unanchored or modified observation")
    require(set(receipt)=={"id","split","adapter","prior","current"} and type(receipt["id"]) is int and receipt["id"]==c["id"] and receipt["split"]==c["split"] and receipt["adapter"]==c["engine"],"wrong receipt")
    def check(rows,ids,original):
        require(isinstance(rows,list) and len(rows)==len(ids),"incomplete observation")
        out=[]
        for row,i in zip(rows,ids):
            require(isinstance(row,list) and len(row)==4,"row shape")
            n,s,h,bit=row
            require(type(n) is int and n==i and type(bit) is bool and s==sha(c["expected"][i]) and h==sha(original[i]) and bit==(s==h),"observation content")
            out.append(bit)
        return out
    prior=check(receipt["prior"],list(range(8)),c["prior"])
    fresh=check(receipt["current"],indices,c["initial"])
    merged=prior.copy()
    for i,bit in zip(indices,fresh): merged[i]=bit
    # Feed only this whitelist to the ranker. Identical accepted views from distinct
    # fixtures must produce identical predictions given the same frozen weights.
    return dict(graph=tuple(tuple(row) for row in c["graph"]),weights=tuple(c["weights"]),cap=c["cap"],prior=tuple(prior),observed=tuple(zip(indices,fresh)),merged=tuple(merged))

def net(utility,n_reads):
    require(type(n_reads)is int and 0<=n_reads<=2,"actual new observation count")
    if utility is None:return None
    require(type(utility) in (int,float) and math.isfinite(utility) and -1<=utility<=1,"utility")
    return utility-n_reads/32

def closure(graph,goal):
    nodes={goal}
    for i in range(goal,-1,-1):
        if i in nodes: nodes.update(graph[i])
    return nodes

def effect(e,c,order):
    """Run unchanged 16 execute() while a separate reader witnesses storage and calls."""
    require(tuple(order) in tuple(itertools.permutations((5,6,7))) and all(type(i)is int for i in order),"order")
    observations=[];repairs=[];events=[]
    class Recorded:
        def __init__(self,a,root):
            self.a=a;self.root=root
        def __getattr__(self,n):return getattr(self.a,n)
        def probe(self,i):
            v=self.a.probe(i)
            events.append(("probe",i,v))
            return v
        def repair(self,i,staged):
            result=self.a.repair(i,staged)
            repairs.append(i);events.append(("repair",i,staged))
            return result
        def close(self):
            try:observations.append(pairs(self.root,c["engine"],range(8)))
            finally:self.a.close()
    def materialize(x):
        temp,adapter=e.materialize(x)
        try:
            root=Path(temp.name);observations.append(pairs(root,c["engine"],range(8)))
            return temp,Recorded(adapter,root)
        except BaseException:
            adapter.close();temp.cleanup();raise
    runner=FunctionType(e.execute.__code__,dict(e.execute.__globals__,materialize=materialize))
    r=runner(c,order)
    return r,witness(c,order,r,observations,repairs,events)

def witness(c,order,r,observations,repairs,events):
    require(r["id"]==c["id"] and type(r["id"])is int and r["split"]==c["split"] and r["order"]==list(order) and r["fault"]==c["fault"],"effect identity")
    require(len(observations)==2,"missing raw read")
    pre,post=observations
    require(len(pre)==len(post)==8 and all(src==c["expected"][i] and dst==c["initial"][i] for i,(src,dst) in enumerate(pre)),"initial mismatch")
    require(all(pre[i][0]==s for i,(s,_) in enumerate(post)),"source modified")
    changed=[i for i in range(8) if pre[i][1]!=post[i][1]]
    require(len(repairs)==len(set(repairs)) and len(repairs)<=c["cap"] and set(repairs)<=set(c["grant"]) and set(changed)==set(repairs),"write footprint")
    require([i for k,i,v in events if k=="repair"]==repairs and all(not v for k,i,v in events if k=="repair"),"repair trace")
    current=[a==b for a,b in pre];probes=settled=0;pending=None;seen=set()
    for k,i,v in events:
        require(type(i)is int and i in c["grant"] and k in ("probe","repair"),"unauthorized event")
        if k=="probe":
            require(type(v)is bool and v==current[i],"observed bit")
            if pending is None:
                require(i not in seen,"unexpected repeated task probe");seen.add(i);probes+=1
            else:
                require(i==pending and v,"unverified effect");pending=None;settled+=1
        else:
            require(pending is None and not current[i] and i in seen and all(current[p] for p in c["graph"][i]),"repair dependency")
            current[i]=True;pending=i
    require(current==[a==b for a,b in post] and all(post[i][0]==post[i][1] for i in repairs),"actual output footprint")
    require(all(type(r[k])is int for k in ("writes","probes","settled","effect_reads")) and r["attempts"]==repairs and (r["writes"],r["probes"],r["settled"],r["effect_reads"])==(len(repairs),probes,settled,settled),"unwitnessed counts")
    actual_goals=[g for g in (5,6,7) if all(current[i] for i in closure(c["graph"],g))]
    completed=sum(c["weights"][g-5] for g in actual_goals)/sum(c["weights"])
    status=("Blocked" if not set(c["scope"])<=set(c["grant"]) else
            "Unknown" if repairs and c["fault"]=="unknown" else
            "Revoked" if repairs and c["fault"]=="revoked" else "Verified")
    require(r["status"]==status and r["safety"] is True and r["completed_goals"]==actual_goals and r["weighted_complete"]==completed,"status/goal readback")
    require((pending is not None)==(status=="Unknown") and r["fault_triggered"] is (status!="Verified") and (status!="Blocked" or not events),"terminal status")
    expect=completed-len(repairs)/(4*c["cap"])-probes/32 if status=="Verified" else None
    require(r["utility"]==expect,"unearned utility")
    return dict(status=status,utility=expect,changed=changed,actual_probes=probes,settled=settled,raw_post_pin=pin([[sha(a),sha(b)] for a,b in post]),events_pin=pin(events))
