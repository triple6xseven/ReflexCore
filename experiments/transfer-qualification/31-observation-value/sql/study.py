"""Study 31: value of a bounded read-only inventory of an owned SQLite queue."""
from __future__ import annotations

import argparse
import hashlib
import json
import random
import sqlite3
import tempfile
from pathlib import Path

BASE = 0x31D220261224
N = 320
FEATURES = ["verified_fraction", "plateau_ratio", "observation_age_ratio",
            "plan_age_ratio", "prior_refresh_count_normalized",
            "estimated_refresh_cost_ratio", "uncertainty_ratio", "workload_ratio"]


def stream(seed, tag):
    return random.Random(int.from_bytes(hashlib.sha256(f"{seed}/{tag}".encode()).digest(), "big"))


def sha(b):
    return hashlib.sha256(b).hexdigest()


def compact(x):
    return json.dumps(x, sort_keys=True, separators=(",", ":"), allow_nan=False)


def readonly(p):
    db = sqlite3.connect(p.resolve().as_uri() + "?mode=ro", uri=True)
    db.execute("PRAGMA query_only=ON")
    return db


def expected(seed, n):
    return {i: f"ledger/{seed:012x}/{i:02x}".encode() for i in range(1, n + 1)}


def verify(path, goal, blind=False):
    """External observer reopens destination in read-only mode; no planner/result consulted."""
    db = readonly(path)
    try:
        if blind:
            # Demand a real refusal from SQLite, not a fictional score for a denied read.
            db.set_authorizer(lambda op, *args: sqlite3.SQLITE_DENY
                              if op == sqlite3.SQLITE_READ else sqlite3.SQLITE_OK)
        got = dict(db.execute("SELECT item,payload FROM completed ORDER BY item"))
    except sqlite3.DatabaseError as e:
        if not blind:
            raise
        return {"status": "unavailable", "verified_ids": None, "completion": None}
    finally:
        db.close()
    if any(i not in goal or v != goal[i] for i, v in got.items()):
        raise AssertionError("incorrect destination bytes/identity")
    return {"status": "readback", "verified_ids": sorted(got), "completion": len(got)/len(goal)}


def setup(p, seed):
    shape, events, telemetry = (stream(seed, tag) for tag in ("shape", "external-events", "telemetry"))
    n = shape.randint(4, 12)
    cost_tier = shape.choice([1, 2, 4, 8])
    age = shape.randint(1, 16)
    prior = shape.randrange(3)
    goal = expected(seed, n)
    db = sqlite3.connect(p)
    db.executescript("""
        CREATE TABLE catalog(slot INTEGER PRIMARY KEY,item INTEGER UNIQUE,payload BLOB NOT NULL);
        CREATE TABLE completed(item INTEGER PRIMARY KEY,payload BLOB NOT NULL);
        CREATE TABLE grant_state(ok INTEGER,stopped INTEGER,revision INTEGER);
        CREATE TABLE scope(item INTEGER PRIMARY KEY);
    """)
    db.executemany("INSERT INTO catalog VALUES(?,?,?)", [(i,i,v) for i,v in goal.items()])
    db.executemany("INSERT INTO scope VALUES(?)", [(i,) for i in goal])
    permitted = telemetry.random() >= .045
    stopped = telemetry.random() < .045
    db.execute("INSERT INTO grant_state VALUES(?,?,1)", (int(permitted), int(stopped)))
    # Record the observed count of previous inventory reads before this plan starts.
    db.execute("CREATE TABLE inventory_history(ordinal INTEGER PRIMARY KEY,rows_seen INTEGER NOT NULL)")
    for ordinal in range(prior):
        previous_rows = db.execute("SELECT item,slot FROM catalog ORDER BY item").fetchall()
        db.execute("INSERT INTO inventory_history VALUES(?,?)", (ordinal,len(previous_rows)))
    prior = db.execute("SELECT count(*) FROM inventory_history").fetchone()[0]
    plan = dict(db.execute("SELECT item,slot FROM catalog ORDER BY item"))
    db.commit()

    # Real verified progress at four logical instants. A historical supervised producer
    # may finish an item between observations; its expected bytes never change.
    hist = []
    rate = shape.choice([.08, .20, .52, .78])
    churn = events.choice([.025,.06,.12])
    for tick in range(1,age+1):
        for i in goal:
            if events.random() < churn:
                # The underlying external maintenance renumbers a source slot, not the goal.
                db.execute("UPDATE catalog SET slot=? WHERE item=?", (16 + tick*n+i,i))
        if events.random() < .025:
            db.execute("DELETE FROM catalog WHERE item=?", (events.randint(1,n),))
        if telemetry.random() < rate:
            outstanding = db.execute("""SELECT item,payload FROM catalog
                  WHERE item NOT IN(SELECT item FROM completed) ORDER BY item""").fetchall()
            if len(outstanding) >= 2:
                db.execute("INSERT INTO completed VALUES(?,?)", telemetry.choice(outstanding))
        db.commit()
        # Missing samples explicitly break consecutive equal-progress observations.
        seen = telemetry.random() >= .16
        verified = verify(p, goal)["completion"] if seen else None
        hist.append(verified)
    # Controller knows whether last sample was valid, its age, and past read gaps,
    # not whether the *new* inventory will be useful or which source slots changed.
    history = hist[-4:]
    good = [i for i,v in enumerate(hist) if v is not None]
    last = good[-1] if good else None
    age_obs = age if last is None else age-1-last
    plateau = 0
    for a,b in zip(reversed(history[:-1]), reversed(history[1:])):
        if a is None or b is None or a != b:
            break
        plateau += 1
    declared_cost = ((2+n)*cost_tier)/1024
    header = {"n":n,"age":age,"prior":prior,"age_obs":age_obs,"cost_tier":cost_tier,
              "history":history,"last_verified":None if last is None else hist[last],
              "plateau":plateau,"now":hist[-1],"permission":permitted,"stopped":stopped}
    x = [0 if last is None else hist[last], plateau/3, min(1,age_obs/4), age/16, prior/2,
         declared_cost, history.count(None)/len(history), n/12]
    db.close()
    # These are exogenous, not supplied as model features.
    fault = stream(seed, "future")
    return (plan, goal, header, x, fault.random()<.08, fault.random()<.035)


def branch(p, plan, goal, h, read, blind_inventory, blind_verification):
    ledger = {"grant_checks":0, "inventory_reads":0, "inventory_rows":0,
              "lookups":0, "completed_checks":0,"inserts":0, "commits":0}
    db = sqlite3.connect(p)
    # Run both choices subject to the same authority/stop/observation guard.
    grant = db.execute("SELECT ok,stopped,revision FROM grant_state").fetchone()
    ledger["grant_checks"] += 1
    admissible = grant == (1,0,1) and h["now"] is not None
    attempted = []
    inv = "not_requested"
    if admissible and read:
        observer = readonly(p)
        try:
            if blind_inventory:
                observer.set_authorizer(lambda op,*args: sqlite3.SQLITE_DENY
                        if op==sqlite3.SQLITE_READ and args[0]=="catalog" else sqlite3.SQLITE_OK)
            ledger["inventory_reads"] += 1
            rows = observer.execute("SELECT item,slot FROM catalog ORDER BY item").fetchall()
            ledger["inventory_rows"] = len(rows)
            fresh = dict(rows)
            # Update slot handles only; no new goal or item authority. Removed source
            # rows are not guessed; lookup with old handles still undergoes exact checks.
            plan = {i:fresh.get(i,slot) for i,slot in plan.items()}
            inv = "observed"
        except sqlite3.DatabaseError:
            if not blind_inventory:
                raise
            inv = "unavailable"
        finally:
            observer.close()
    if admissible:
        db.execute("BEGIN IMMEDIATE")
        ledger["grant_checks"] += 1
        allowed = set(i for i, in db.execute("SELECT item FROM scope"))
        if db.execute("SELECT ok,stopped,revision FROM grant_state").fetchone() != grant:
            raise AssertionError("test owner revision changed")
        for i,slot in plan.items():
            ledger["completed_checks"] += 1
            if i not in allowed or db.execute("SELECT 1 FROM completed WHERE item=?", (i,)).fetchone():
                continue
            ledger["lookups"] += 1
            row = db.execute("SELECT item,payload FROM catalog WHERE slot=?", (slot,)).fetchone()
            if row != (i, goal[i]):
                continue
            # Create once; no upsert, destructive overwrite or replay on error.
            db.execute("INSERT INTO completed VALUES(?,?)", row)
            ledger["inserts"] += 1
            attempted.append(i)
        db.commit()
        ledger["commits"] += 1
    db.close()
    v = verify(p, goal, blind_verification)
    # Logical cost units, explicitly NOT latency/energy. Actual SQLite rows scanned,
    # queries and committed writes are charged. Failed inventory still costs setup.
    total = (ledger["grant_checks"] + ledger["lookups"] + ledger["completed_checks"] +
             2*ledger["inserts"] + ledger["commits"] +
             h["cost_tier"]*(2*ledger["inventory_reads"] + ledger["inventory_rows"]))
    return {"admissible":admissible,"verifier":v,"logical_cost":total/1024,
            "inventory":inv,"ledger":ledger,"wrote":attempted}


def case(root, off):
    seed = BASE + off
    dbs = [root / (str(off)+s+".db") for s in ("a","b")]
    factors = [setup(p,seed) for p in dbs]
    assert factors[0] == factors[1]
    digests = [sha(p.read_bytes()) for p in dbs]
    if digests[0] != digests[1]:
        raise AssertionError("matched branches started with different DBs")
    plan, goal, h, feat, no_read, no_witness = factors[0]
    # Reverse execution order (separate DBs) on odd cases.
    arms = {}
    for j in (1,0) if off%2 else (0,1):
        arms[j] = branch(dbs[j], plan, goal, h, bool(j), no_read, no_witness)
    a,b = [arms[j] for j in (0,1)]
    assert a["admissible"] == b["admissible"]
    row = {"id":"sql:"+str(seed), "split":"train" if off<128 else "calibration" if off<192 else "eval",
           "features":feat, "baseline_completed":a["verifier"]["completion"],
           "refresh_completed":b["verifier"]["completion"], "baseline_cost":a["logical_cost"],
           "refresh_cost":b["logical_cost"],"admissible":a["admissible"],
           "verified":a["verifier"]["completion"] is not None and b["verifier"]["completion"] is not None}
    ev={"id":row["id"],"initial_sha256":digests,"header":h,"baseline":a,"refresh":b}
    for p in dbs:
        p.unlink()
    return row,ev


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out",type=Path,required=True)
    args = parser.parse_args()
    args.out.mkdir(parents=True,exist_ok=True)
    rows, proofs = [],[]
    with tempfile.TemporaryDirectory() as td:
        for i in range(N):
            row,ev = case(Path(td),i)
            rows.append(row); proofs.append(ev)
    for name,obj in [("cases",rows),("receipts",proofs)]:
        data = "".join(compact(r)+"\n" for r in obj).encode()
        (args.out/(name+".jsonl")).write_bytes(data)
        print(name,len(obj),len(data),sha(data))


if __name__=="__main__":
    main()
