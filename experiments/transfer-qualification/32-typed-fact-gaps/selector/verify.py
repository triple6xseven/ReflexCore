"""Post-freeze check of receipts, independent semantic evaluator and work accounting."""
import hashlib, json
from pathlib import Path
import study

def fact(ids,e):
 vals=[e[i] for i in ids if i in e]
 if study.C in vals or (study.T in vals and study.F in vals):return study.C
 if len(vals)!=len(ids):return study.P
 if all(x==study.T for x in vals):return study.T
 if all(x==study.F for x in vals):return study.F
 return study.U
def independently_answer(view,obs):
 # Logical proof witnesses without numeric min/max or reading selector.
 st=[fact(ids,obs) for ids in view.facts]
 clauses=[[st[f] for f in cl] for cl in view.deps]
 if any(all(v==study.T for v in cl) for cl in clauses):return study.YES
 if all(study.F in cl for cl in clauses):return study.NO
 if all(any(v in (study.F,study.C,study.U) for v in cl) for cl in clauses) and     any(all(v in (study.T,study.C,study.U) for v in cl) for cl in clauses):return study.REFUSE
 return study.BUDGET

def check(path):
 rows=[json.loads(l) for l in path.read_text().splitlines()];assert [r['id'] for r in rows]==list(range(256,768))
 total=0;worst=0;improved=tied=0
 for row in rows:
  v,t=study.generate(row['id'])
  full=independently_answer(v,t);assert full==row['truth']
  qmap={q.id:q for q in v.queries}
  for slot,results in row["budgets"].items():
   for name,x in results.items():
    evidence={};work=seen=0;used=set()
    for qid in x['trace']:
     assert qid not in used
     used.add(qid);q=qmap[qid];seen+=len(q.scope);work+=q.cost
     for i in q.scope:evidence[i]=t[i]
    assert x["work"]==work<=row['limits'][slot]
    assert x["queries"]==len(used)
    assert x["records"]==seen
    assert x["unique_records"]==len(evidence)
    assert x["duplicate_records"]==seen-len(evidence)
    assert x["answer"]==independently_answer(v,evidence)
    assert x["answer"] in (full,study.BUDGET)
    total+=1
  a=row['budgets']['plan']['adaptive'];b=row['budgets']['plan']['fixed']
  assert a["answer"]==b["answer"]==full and a["work"]<=b["work"]
  saving=b['work']-a['work'];improved+=saving>0;tied+=saving==0;worst=max(worst,saving)
 return dict(checked_receipts=total,improved_cases=improved,equal_cost_cases=tied,max_saving=worst,
  source_sha=hashlib.sha256(path.read_bytes()).hexdigest())

if __name__=="__main__":
 print(json.dumps(check(Path(__import__('sys').argv[1])),sort_keys=True))
