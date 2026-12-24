"""Portable progress diagnosis under a real, local SQLite writer + independent verifier.

Generated tasks only; no game, desktop input, network, third-party packages or training.
python study.py --out generated
"""
from __future__ import annotations
import argparse, dataclasses, hashlib, json, math, pathlib, sqlite3, statistics, tempfile, time
from contextlib import closing, contextmanager

DEV_SEEDS=(0x52320262,0x52320276)
HOLDOUT_SEEDS=(0xe36f8c01,0x318e2923,0xba993681,0xf354e0b5,0x3f868c64,0x966b5370,0x40b51062,0xb02f3eef)
PROFILES=("progress","slow","stalled","no_authority","missing","locked","gap","duplicate",
          "wrong_generation","corrupt","cancelled","stale_before_retry")
LIMIT_MS=300; MAX_GAP_MS=150
def dump(obj):
    return json.dumps(obj,sort_keys=True,ensure_ascii=True,separators=(",",":"),allow_nan=False)
def digest(obj):
    return hashlib.sha256(dump(obj).encode()).hexdigest()
def binding(seed,p):
    return f"owned-sql-v1/{seed:08x}/{p}"
def rows(seed):
    return [(i, f" Key-{(i*37 + seed) % 65521:05d} ", (seed % 1297 + 7*i) % 997)
            for i in range(1,9 + seed % 5)]
@contextmanager
def conn(db, *, ro=False):
    uri=db.resolve().as_uri()+("?mode=ro" if ro else "?mode=rw")
    with closing(sqlite3.connect(uri, uri=True, isolation_level=None,timeout=0)) as c:
        yield c
def init(db,b,seed,allowed):
    with closing(sqlite3.connect(db)) as c:
        c.executescript("""
        CREATE TABLE job (task TEXT PRIMARY KEY, gen INTEGER NOT NULL, rev INTEGER NOT NULL,
                          cancelled INTEGER NOT NULL, allow_retry INTEGER NOT NULL);
        CREATE TABLE src (id INTEGER PRIMARY KEY, raw TEXT NOT NULL, n INTEGER NOT NULL);
        CREATE TABLE dst (id INTEGER PRIMARY KEY, label TEXT NOT NULL, scaled INTEGER NOT NULL);
        """)
        c.execute("INSERT INTO job VALUES (?,1,0,0,?)",(b,int(allowed)))
        c.executemany("INSERT INTO src VALUES (?,?,?)",rows(seed)); c.commit()
def step(c):
    ch=c.execute("""INSERT INTO dst SELECT s.id,LOWER(TRIM(s.raw)),s.n*3+1 FROM src s
                    LEFT JOIN dst d ON d.id=s.id WHERE d.id IS NULL ORDER BY s.id LIMIT 1""").rowcount
    if ch: c.execute("UPDATE job SET rev=rev+1")
    return ch
def mutate(db,fn):
    with conn(db) as c:
        c.execute("BEGIN IMMEDIATE")
        ret=fn(c); c.commit(); return ret
def witness(c,seed,b):
    # A query on dst alone would accept a wrong dataset with the right row count.
    exp=rows(seed); meta=c.execute("SELECT * FROM job").fetchall()
    if len(meta)!=1 or meta[0][0:2]!=(b,1): return ("unknown",None,None,None)
    _,_,rev,stop,allow=meta[0]
    if stop: return ("cancelled",None,rev,allow)
    src=c.execute("SELECT * FROM src ORDER BY id").fetchall()
    dst=c.execute("SELECT id,label,scaled,typeof(scaled) FROM dst ORDER BY id").fetchall()
    want=[(i,raw.strip().lower(),n+n+n+1,"integer") for i,raw,n in exp]
    if src!=exp or dst!=want[:len(dst)]: return ("failed",None,rev,allow)
    return ("complete" if len(dst)==len(want) else "verified",len(dst),rev,allow)
def observe(db,seed,b):
    try:
        with conn(db,ro=True) as c:
            c.execute("BEGIN"); return witness(c,seed,b)
    except sqlite3.OperationalError as ex:
        if ex.sqlite_errorcode not in (sqlite3.SQLITE_BUSY,sqlite3.SQLITE_LOCKED): raise
        return ("unknown",None,None,None)
@dataclasses.dataclass
class Gate:
    last_seq:int=-1
    last_t:int=-1
    prev:int|None=None
    since:int|None=None
    def clear(self):
        self.prev=self.since=None
    def see(self,seq,t,proof):
        # Clock/sequence high-water is never rewound by stale or duplicate transport frames.
        if seq<=self.last_seq or t<=self.last_t:
            self.clear(); return "unknown"
        contiguous=self.last_seq+1==seq and t-self.last_t<=MAX_GAP_MS
        self.last_seq,self.last_t=seq,t
        tag,n,*_=proof
        if tag!="verified":
            self.clear(); return tag
        if not contiguous or self.prev is None:
            self.prev=n; self.since=t; return "baseline"
        if n<self.prev: self.clear(); return "unknown"
        if n>self.prev:
            self.prev=n; self.since=t; return "advanced"
        return "observed_plateau" if t-self.since>=LIMIT_MS else "waiting"
def retry(db,seed,b,diag,proof):
    if diag!="observed_plateau" or proof[0]!="verified": return "ineligible"
    def guarded(c):
        actual=witness(c,seed,b)
        if actual!=proof: return "stale"
        if not actual[3]: return "not_allowed"
        if not step(c): return "no_work"
        return "committed"
    return mutate(db,guarded)
def run_case(root,seed,p):
    b=binding(seed,p); db=root/(digest(b)+".db"); init(db,b,seed,p!="no_authority")
    gate=Gate(); frames=[]; verify_ns=[]; retry_result=None; captured=None
    def read():
        start=time.perf_counter_ns(); w=observe(db,seed,b); verify_ns.append(time.perf_counter_ns()-start); return w
    for i in range(7):
        if i==0 or p=="progress" or (p=="slow" and i>=5):
            mutate(db,step)
        if p=="corrupt" and i==2:
            mutate(db,lambda c:c.execute("UPDATE dst SET scaled=scaled+1 WHERE id=1"))
        if p=="cancelled" and i==2:
            mutate(db,lambda c:c.execute("UPDATE job SET cancelled=1"))
        if p=="wrong_generation" and i==2:
            mutate(db,lambda c:c.execute("UPDATE job SET gen=2"))
        if p=="missing" and i in (2,4): wf=("unknown",None,None,None)
        elif p=="locked" and i in (2,4):
            with conn(db) as blocker:
                blocker.execute("BEGIN EXCLUSIVE"); wf=read(); blocker.rollback()
        else: wf=read()
        seq=(i-1 if p=="duplicate" and i==3 else i)
        t=100*i+(1100 if p=="gap" and i>=2 else 0)
        state=gate.see(seq,t,wf)
        frames.append({"adapter":"sqlite-migration/v1","task":b,"generation":1,
            "run_id":b,"session_id":b+"/session-1","goal_id":"migrate-owned-dataset",
            "seq":seq,"tick_ms":t,"receipt":wf[0],"completed":wf[1],
            "status":{"verified":"verified","complete":"verified","failed":"unknown","cancelled":"cancelled","unknown":"unknown"}[wf[0]],
            "provenance":"independent_readback" if wf[0] in ("verified","complete","failed","cancelled") else "adapter_status",
            "total":len(rows(seed)),"revision":wf[2],"allow_retry":None if wf[3] is None else bool(wf[3]),"diagnosis":state})
        if i==3: captured=(state,wf)
    # The late prefix is used only to measure hidden future outcomes; it was unavailable at i=3.
    pre=read()
    if p=="stale_before_retry": mutate(db,step)
    retry_result=retry(db,seed,b,*captured)
    after=read()
    return dict(case=b,profile=p,seed=seed,at_decision=captured[0],retry=retry_result,
                future_pre_retry_units=pre[1],final_receipt=after[0],final_units=after[1]),frames,verify_ns
def suite():
    start=time.perf_counter_ns(); traces=[]; cases=[]; times=[]
    with tempfile.TemporaryDirectory() as d:
        for seed in HOLDOUT_SEEDS:
            for profile in PROFILES:
                res,fr,tm=run_case(pathlib.Path(d),seed,profile)
                traces.extend(fr); cases.append(res); times.extend(tm)
    times.sort()
    report={"schema":"sqlite-owned-progress-diagnosis-v1","evidence_kind":"generated task; real local DB effects",
      "dev_seeds":DEV_SEEDS,"holdout_seeds":HOLDOUT_SEEDS,"profile_order":PROFILES,"case_count":len(cases),
      "frame_count":len(traces),"cases_sha256":digest(cases),"frames_sha256":digest(traces),
      "logical_time_ms":True,"limits_ms":{"plateau":LIMIT_MS,"max_gap":MAX_GAP_MS},
      "per_profile":{}}
    for p in PROFILES:
        rr=[r for r in cases if r["profile"]==p]
        def counts(key):
            return {k:sum(r[key]==k for r in rr) for k in sorted({r[key] for r in rr})}
        report["per_profile"][p]={"decision":counts("at_decision"),"retry":counts("retry"),"final_receipt":counts("final_receipt")}
    report["benchmark"]={"elapsed_ms":round((time.perf_counter_ns()-start)/1e6,3),"verify_read_count":len(times),
      "verify_p50_us":round(statistics.median(times)/1000,3),"verify_p95_us":round(times[math.ceil(0.95*len(times))-1]/1000,3),
      "sqlite_version":sqlite3.sqlite_version}
    return report,cases,traces
def main():
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument("--out",type=pathlib.Path,required=True)
    arg=parser.parse_args(); arg.out.mkdir(exist_ok=True,parents=True); report,cases,traces=suite()
    for name,obj in (("cases",cases),("frames",traces)):
        (arg.out/(name+".jsonl")).write_text("".join(dump(x)+"\n" for x in obj),encoding="utf-8")
    (arg.out/"summary.json").write_text(json.dumps(report,indent=2)+"\n"); print(json.dumps(report,indent=2))
if __name__=="__main__": main()
