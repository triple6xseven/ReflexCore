"""Study34: approved, complementary proof bundles in independent owned SQLite branches."""
from __future__ import annotations

import argparse
import hashlib
import json
import random
import sqlite3
import tempfile
from pathlib import Path

BASE=0x34D220261224
N=200
PLANS=("abcd","abdc","bacd","badc","cdab","cdba","dcab","dcba","none")
BUDGETS=(4,7)
KEYS="abcd"

def sha(blob):
    return hashlib.sha256(blob).hexdigest()


def rng(seed,tag):
    return random.Random(int.from_bytes(hashlib.sha256(f"{seed}/{tag}".encode()).digest(),"big"))


def dumps(x):
    return json.dumps(x,sort_keys=True,separators=(",",":"),allow_nan=False)


def bundle(q):
    return 0 if q in "ab" else 1


def expected_id(seed):
    return f"document:{seed:012x}"


def scenario(seed):
    """Fixed random family, no held-out outcomes fed back into construction."""
    meta_rng=rng(seed,"known")
    history_rng=rng(seed,"history")
    fault_rng=rng(seed,"faults")
    payload=hashlib.sha256(f"immutable-owned-content:{seed}".encode()).digest()*4
    goal=expected_id(seed)
    owner=f"fixture-owner:{seed&0xfff:03x}"
    generation=meta_rng.randrange(1,1000)
    # Concealed quality is sampled once per bundle; historical outcomes are noisy
    # observations, not the current read or labels. Shared latent variables create
    # correlated row/receipt failures, with asymmetric hazards for each fact.
    quality=[meta_rng.choice([.25,.48,.72,.92]) for _ in range(2)]
    ages=[meta_rng.randint(0,20) for _ in range(2)]
    workloads=[meta_rng.randint(1,24) for _ in range(2)]
    eligible=[meta_rng.random()>.13 for _ in range(2)]
    settled=meta_rng.random()<.09
    costs=[meta_rng.randint(1,3) for _ in KEYS]
    hist=[]
    for i in range(2):
        sample=[]
        for _ in range(8):
            # Unknown measurements remain separate from confirmed unsuccessful reads.
            u=.06+.18*(1-quality[i])
            roll=history_rng.random()
            if roll<u: value="U"
            else: value="T" if history_rng.random()<quality[i] else "F"
            sample.append(value)
        hist.append(sample)
    failures=[]
    global_outage=fault_rng.random()<.035
    for i in range(2):
        q,age,work=quality[i],ages[i]/20,workloads[i]/24
        shared=fault_rng.random()<(.015+.13*(1-q)+.11*age)
        unknown_row=.03+.06*age+.07*(1-q)
        unknown_receipt=.02+.12*work+.08*(1-q)
        pair=[]
        for j in range(2):
            if global_outage or fault_rng.random() < [unknown_row,unknown_receipt][j]:
                status="denied"
            elif shared:
                status="stale"
            elif fault_rng.random() < ([.04+.48*(1-q)+.19*age,.05+.39*(1-q)+.16*work][j]):
                status=fault_rng.choice(("stale","missing","wrong_identity","wrong_content","duplicate","null"))
            else:
                status="valid"
            pair.append(status)
        failures.append(pair)
    witness_denied=fault_rng.random()<.06
    # Existing destination is never overwritten. Some settled hints are stale and
    # some non-settled cases have an unexpected conflicting destination.
    existing="valid" if settled else "none"
    if settled and fault_rng.random()<.12: existing="invalid"
    if not settled and fault_rng.random()<.025: existing="invalid"
    return dict(seed=seed,goal=goal,owner=owner,generation=generation,payload=payload,
                ages=ages,workloads=workloads,eligible=eligible,settled=settled,costs=costs,
                history=hist,failures=failures,witness_denied=witness_denied,existing=existing)


def initialize(path,s):
    db=sqlite3.connect(path)
    try:
        db.executescript("""
        PRAGMA journal_mode=DELETE;
        CREATE TABLE goal(id TEXT PRIMARY KEY, owner TEXT NOT NULL, generation INTEGER NOT NULL,
            expected_sha TEXT NOT NULL, settled_hint INTEGER NOT NULL,
            allowed_ab INTEGER NOT NULL, allowed_cd INTEGER NOT NULL);
        CREATE TABLE bundle_meta(bundle INTEGER PRIMARY KEY, observed_tick INTEGER NOT NULL);
        CREATE TABLE history(bundle INTEGER,ordinal INTEGER, status TEXT NOT NULL, PRIMARY KEY(bundle,ordinal));
        CREATE TABLE workload(bundle INTEGER,ordinal INTEGER,PRIMARY KEY(bundle,ordinal));
        CREATE TABLE question_cost(question TEXT PRIMARY KEY, units INTEGER NOT NULL);
        CREATE TABLE source_rows(bundle INTEGER, identity TEXT, owner TEXT, generation INTEGER,
                                  kind TEXT,payload BLOB);
        CREATE INDEX source_lookup ON source_rows(bundle);
        CREATE TABLE receipts(bundle INTEGER, identity TEXT,owner TEXT,generation INTEGER,
                              expected_sha TEXT,terminal TEXT);
        CREATE INDEX receipt_lookup ON receipts(bundle);
        CREATE TABLE output(goal TEXT PRIMARY KEY,owner TEXT,generation INTEGER,
                            payload BLOB, source_bundle INTEGER);
        """)
        db.execute("INSERT INTO goal VALUES(?,?,?,?,?,?,?)",
                   (s["goal"],s["owner"],s["generation"],sha(s["payload"]),int(s["settled"]),*map(int,s["eligible"])))
        for i in range(2):
            db.execute("INSERT INTO bundle_meta VALUES(?,?)",(i,20-s["ages"][i]))
            db.executemany("INSERT INTO history VALUES(?,?,?)",
                           [(i,j,v) for j,v in enumerate(s["history"][i])])
            db.executemany("INSERT INTO workload VALUES(?,?)",[(i,j) for j in range(s["workloads"][i])])
            fact=(i,s["goal"],s["owner"],s["generation"],"bytes",s["payload"])
            receipt=(i,s["goal"],s["owner"],s["generation"],sha(s["payload"]),"complete")
            for j,row,table in [(0,fact,"source_rows"),(1,receipt,"receipts")]:
                mode=s["failures"][i][j]
                if mode=="missing": continue
                mutable=list(row)
                if mode=="stale": mutable[3]-=1
                elif mode=="wrong_identity": mutable[2]+=":other"
                elif mode=="wrong_content": mutable[5]=b"wrong" if j==0 else "running"
                elif mode=="null": mutable[5]=None
                # A denied read still has a physical row, but branch access is refused.
                db.execute(f"INSERT INTO {table} VALUES(?,?,?,?,?,?)",mutable)
                if mode=="duplicate":
                    mutable[2]+=":shadow"
                    db.execute(f"INSERT INTO {table} VALUES(?,?,?,?,?,?)",mutable)
        db.executemany("INSERT INTO question_cost VALUES(?,?)",zip(KEYS,s["costs"]))
        if s["existing"]!="none":
            value=s["payload"] if s["existing"]=="valid" else b"invalid-conflicting-destination"
            db.execute("INSERT INTO output VALUES(?,?,?,?,?)",(s["goal"],s["owner"],s["generation"],value,-1))
        db.commit()
    finally: db.close()


def predecision(db):
    goal,owner,generation,digest,settled,a,c=db.execute("SELECT id,owner,generation,expected_sha,settled_hint,allowed_ab,allowed_cd FROM goal").fetchone()
    features=[]
    for i in range(2):
        age=20-db.execute("SELECT observed_tick FROM bundle_meta WHERE bundle=?",(i,)).fetchone()[0]
        hist=[x for x, in db.execute("SELECT status FROM history WHERE bundle=? ORDER BY ordinal",(i,))]
        work=db.execute("SELECT count(*) FROM workload WHERE bundle=?",(i,)).fetchone()[0]
        known=sum(x!="U" for x in hist)
        features.extend([age/20,hist.count("T")/max(1,known),hist.count("U")/8,work/24])
    charges=dict(db.execute("SELECT question,units FROM question_cost"))
    return (goal,owner,generation,digest),bool(settled),[bool(a),bool(c)],features,[charges[key] for key in KEYS]


def ask(db,q,header,failure):
    """Read exactly one question; T evidence binds same physical bundle/owner/doc/gen."""
    goal,owner,generation,digest=header
    b=bundle(q)
    is_content=q in "ac"
    table="source_rows" if is_content else "receipts"
    if failure=="denied":
        # A real authorizer denial keeps the unknown independent of stored row content.
        db.set_authorizer(lambda op,table_name,*rest: sqlite3.SQLITE_DENY
                          if op==sqlite3.SQLITE_READ and table_name==table else sqlite3.SQLITE_OK)
    try:
        if is_content:
            rows=db.execute("SELECT identity,owner,generation,kind,payload FROM source_rows WHERE bundle=?",(b,)).fetchall()
        else:
            rows=db.execute("SELECT identity,owner,generation,expected_sha,terminal FROM receipts WHERE bundle=?",(b,)).fetchall()
    except sqlite3.DatabaseError:
        if failure!="denied": raise
        return "U","read_denied",None
    finally:
        if failure=="denied": db.set_authorizer(None)
    if len(rows)>1: return "U","ambiguous",None
    if not rows: return "F","missing",None
    identity,actual_owner,actual_generation,kind,value=rows[0]
    if value is None: return "U","null",None
    if (identity,actual_owner,actual_generation)!=(goal,owner,generation): return "F","identity_generation",None
    if is_content:
        if kind!="bytes" or type(value) is not bytes or sha(value)!=digest:
            return "F","typed_content",None
        return "T","observed",value
    if kind!=digest or value!="complete": return "F","receipt_content",None
    return "T","observed",None


def terminal_verify(path,s):
    """Independent verifier: inspect physical final destination, compare original expected bytes."""
    db=sqlite3.connect(path.resolve().as_uri()+"?mode=ro",uri=True)
    try:
        db.execute("PRAGMA query_only=ON")
        if s["witness_denied"]:
            db.set_authorizer(lambda op,table,*rest: sqlite3.SQLITE_DENY
                              if op==sqlite3.SQLITE_READ and table=="output" else sqlite3.SQLITE_OK)
        try:
            rows=db.execute("SELECT goal,owner,generation,payload,source_bundle FROM output").fetchall()
        except sqlite3.DatabaseError:
            if not s["witness_denied"]: raise
            return {"completed":None,"verified":False,"terminal":"unavailable","rows":None}
        # Proof from original declared bytes, not ask() result, planner state or INSERT count.
        witness=[(row[0],row[1],row[2],sha(row[3]) if isinstance(row[3],bytes) else None,row[4]) for row in rows]
        ok=len(rows)==1 and rows[0][:4]==(s["goal"],s["owner"],s["generation"],s["payload"])
        return {"completed":ok,"verified":True,"terminal":"observed","rows":witness}
    finally: db.close()


def run_arm(path,s,plan,budget):
    db=sqlite3.connect(path)
    trace=[]; cost=0; observed=[]; refused=[]; produced=None
    stop="no_probe"
    try:
        # Keep all proof reads and exclusive output inside one snapshot/transaction.
        db.execute("BEGIN IMMEDIATE")
        header,settled,eligible,features,costs=predecision(db)
        charges=dict(zip(KEYS,costs))
        if not settled and plan!="none":
            stop="exhausted"
            for pair in (plan[:2],plan[2:]):
                index=bundle(pair[0])
                assert len(pair)==2 and bundle(pair[1])==index
                if not eligible[index]:
                    refused.append({"bundle":index,"reason":"not_allowed"})
                    continue
                if sum(charges[q] for q in pair)>budget-cost:
                    refused.append({"bundle":index,"reason":"pair_does_not_fit"})
                    continue
                values={}; all_true=True
                for q in pair:
                    cost+=charges[q];trace.append(q)
                    j=0 if q in "ac" else 1
                    status,reason,value=ask(db,q,header,s["failures"][index][j])
                    observed.append({"q":q,"status":status,"reason":reason,
                                     "charged":charges[q],"payload_sha":sha(value) if value is not None else None})
                    if status!="T":
                        all_true=False; break
                    values[q]=value
                if not all_true: continue
                content=values["a" if index==0 else "c"]
                # Revalidate immutable owner guard immediately before create; no overwrite/retry.
                latest=db.execute("SELECT id,owner,generation,expected_sha,settled_hint,allowed_ab,allowed_cd FROM goal").fetchone()
                if latest[:4]!=header or latest[4]!=0 or latest[5+index]!=1:
                    stop="owner_refused";break
                try:
                    db.execute("INSERT INTO output VALUES(?,?,?,?,?)",(*header[:3],content,index))
                except sqlite3.IntegrityError:
                    stop="destination_occupied";break
                produced=index
                stop="created";break
        elif settled:
            stop="settled_hint_verify"
        db.commit()
    finally: db.close()
    terminal=terminal_verify(path,s)
    result={k:terminal[k] for k in ("completed","verified")}
    result.update(cost=cost,trace=trace)
    evidence={"observed":observed,"refused":refused,"stop":stop,"produced":produced,"terminal":terminal}
    return result,evidence,(features,costs,eligible,settled)


def case(directory,off):
    seed=BASE+off
    s=scenario(seed)
    origin=directory/"initial.sqlite"
    initialize(origin,s)
    initial=origin.read_bytes()
    origin.unlink()
    image_hash=sha(initial)
    split="train" if off<80 else "calibration" if off<120 else "eval"
    rows=[];receipts=[]
    for budget in BUDGETS:
        results={}; proof={}; declared=None
        orders=PLANS if (off+budget)%2==0 else tuple(reversed(PLANS))
        for plan in orders:
            path=directory/"arm.sqlite"
            with path.open("xb") as writer: writer.write(initial)
            assert sha(path.read_bytes())==image_hash
            result,receipt,meta=run_arm(path,s,plan,budget)
            if declared is None: declared=meta
            else: assert declared==meta
            assert result["cost"]<=budget
            results[plan]=result; proof[plan]=receipt
            path.unlink()
        features,costs,eligible,settled=declared
        row={"id":"sql:"+str(seed),"split":split,"budget":budget,"features":features,
             "costs":costs,"eligible":eligible,"settled":settled,"results":results}
        evidence={"id":row["id"],"budget":budget,"initial_file_sha256":image_hash,
                  "fixture_goal":s["goal"],"fixture_owner":s["owner"],"generation":s["generation"],
                  "expected_sha":sha(s["payload"]),"existing":s["existing"],"declared_history":s["history"],
                  "ages":s["ages"],"workloads":s["workloads"],"faults":s["failures"],
                  "terminal_denied":s["witness_denied"],"plans":proof}
        rows.append(row);receipts.append(evidence)
    return rows,receipts


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out",type=Path,required=True)
    args=parser.parse_args()
    args.out.mkdir(parents=True,exist_ok=True)
    cases=[];receipts=[]
    with tempfile.TemporaryDirectory() as d:
        for i in range(N):
            a,b=case(Path(d),i);cases.extend(a);receipts.extend(b)
    for name,obj in [("cases",cases),("receipts",receipts)]:
        raw="".join(dumps(r)+"\n" for r in obj).encode()
        (args.out/(name+".jsonl")).write_bytes(raw)
        print(name,len(obj),len(raw),sha(raw))

if __name__=="__main__":
    main()
