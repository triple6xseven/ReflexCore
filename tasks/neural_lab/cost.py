"""Evaluate per-profile warm latency prediction from historical paired Focused trials."""
import argparse
from collections import Counter
import hashlib
import json
from pathlib import Path
import numpy as np

def observations(path):
    with path.open(encoding="utf-8-sig") as src:
        for line in src:
            try: row=json.loads(line)
            except ValueError: continue
            if row.get("generation_requested") is True and row.get("resident_before"):
                yield row

def main():
    parser=argparse.ArgumentParser()
    parser.add_argument("logs",nargs=2,type=Path)
    args=parser.parse_args()
    pairs={}
    for path in args.logs:
        rows=list(observations(path))
        names=[r["case"] for r in rows]
        counter=Counter()
        for row in rows:
            name=row["case"]
            # Use frozen suite families as partitions. Do not select test data by score.
            rep=counter[name];counter[name]+=1
            pairs.setdefault((name,rep),[]).append(row)
    paired=[r for r in pairs.values() if len(r)==2 and r[0]["model_digest"]!=r[1]["model_digest"]]
    report={"paired":len(paired),"training_family":"hold","test_families":["check","final"],"profiles":[]}
    for i in [0,1]:
        train=[p[i] for p in paired if p[i]["case"].startswith("hold-")]
        test=[p[i] for p in paired if p[i]["case"].startswith(("check-","final-"))]
        if len(train)<3 or not test: raise RuntimeError("paired evidence missing")
        def feat(r):return [1,(r["request_bytes"]-1500)/100]
        x=np.array([feat(r) for r in train])
        y=np.array([r["wall_ms"] for r in train])
        coef=np.linalg.solve(x.T@x+np.diag([0.,1.]),x.T@y)
        true=np.array([r["wall_ms"] for r in test])
        preds=np.array([feat(r) for r in test])@coef
        private_y=np.array([r["sampled_tree_private_bytes"]/1024**2 for r in train])
        private_test=np.array([r["sampled_tree_private_bytes"]/1024**2 for r in test])
        private_coef=np.linalg.solve(x.T@x+np.diag([0.,1.]),x.T@private_y)
        private_preds=np.array([feat(r) for r in test])@private_coef
        report["profiles"].append(dict(digest=train[0]["model_digest"],n_train=len(train),n_test=len(test),
             fit=coef.tolist(),median_mae=float(np.mean(abs(np.median(y)-true))),
             learned_mae=float(np.mean(abs(preds-true))),semantic_correct=sum(r["semantic_ok"] for r in test),
             packet_range=[min(r["request_bytes"] for r in train),max(r["request_bytes"] for r in train)],
             client_tree_private_mib=dict(fit=private_coef.tolist(),median_mae=float(np.mean(abs(np.median(private_y)-private_test))),
                                          learned_mae=float(np.mean(abs(private_preds-private_test))))))
    report["limitations"]="Archived paired workload, unbalanced run order. No live dispatch or quality gate promotion."
    print(json.dumps(report))
if __name__=="__main__":main()
