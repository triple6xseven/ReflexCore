"""One-row ambiguity witness; not a new held-out evaluation or model input."""
import json
import sqlite3
import tempfile
from pathlib import Path
from study import branch, verify

def witness():
    ans=[]
    with tempfile.TemporaryDirectory() as d:
        for label in ("cached_slot_valid","cached_slot_changed"):
            arms=[]
            for read in (False,True):
                p=Path(d)/f"{label}-{int(read)}.db"
                db=sqlite3.connect(p)
                db.executescript("""
                    CREATE TABLE grant_state(ok,stopped,revision);
                    INSERT INTO grant_state VALUES(1,0,1);
                    CREATE TABLE scope(item INTEGER PRIMARY KEY);
                    INSERT INTO scope VALUES(1);
                    CREATE TABLE completed(item INTEGER PRIMARY KEY,payload BLOB NOT NULL);
                    CREATE TABLE catalog(slot INTEGER PRIMARY KEY,item INTEGER UNIQUE,payload BLOB NOT NULL);
                """)
                goal={1:b"one"}
                db.execute("INSERT INTO catalog VALUES(1,1,?)",(goal[1],));db.commit()
                plan=dict(db.execute("SELECT item,slot FROM catalog"))
                # The cost and current progress observation are available before the choice.
                first=verify(p,goal)["completion"]; second=verify(p,goal)["completion"]
                header={"n":1,"cost_tier":2,"now":second,"history":[first,second]}
                if label=="cached_slot_changed":
                    db.execute("UPDATE catalog SET slot=8 WHERE item=1"); db.commit()
                db.close()
                arms.append(branch(p,plan,goal,header,read,False,False))
            u=[a["verifier"]["completion"]-a["logical_cost"] for a in arms]
            ans.append({"world":label,"owner_observation":header,"delta":u[1]-u[0],"arms":arms})
    assert ans[0]["owner_observation"]==ans[1]["owner_observation"]
    assert ans[0]["delta"] < 0 < ans[1]["delta"]
    return ans

if __name__=="__main__":
    print(json.dumps(witness(),sort_keys=True,indent=2))
