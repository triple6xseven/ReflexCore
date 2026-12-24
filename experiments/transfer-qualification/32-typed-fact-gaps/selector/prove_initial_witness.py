"""Post-freeze correctness hardening, not a new qualified holdout.
The original registered evaluator is untouched. Reproduce the tiny patch using an
in-memory module and compare the old/new on the previous same panel.
"""
import json,sys,types,hashlib
from pathlib import Path
import study as old
SOURCE=Path(old.__file__).read_text()
assert hashlib.sha256(SOURCE.encode()).hexdigest()=="3258300197001970309cbd061f8cd93ab64b0c439db8da55853b13cbafc5b56e"
fixed=types.ModuleType("fixed_study");sys.modules[fixed.__name__]=fixed
src=SOURCE.replace('  witness=None\n  while certificate','  witness=cover(view,all_goal_records(view)) if policy=="adaptive" else None\n  while certificate')
assert SOURCE!=src
exec(compile(src,"study.py+initial-witness.patch","exec"),fixed.__dict__)
def witness(mod):
 facts=tuple(frozenset({i}) for i in range(4))
 queries=tuple(mod.Query(f"point:{i:02}",facts[i],c) for i,c in enumerate([3,2,5,2]))+(mod.Query("group",frozenset({1,2,3}),4),mod.Query("full",frozenset({0,1,2,3}),13))
 # Alternative including f3 is strictly subsumed by the first alternative.
 v=mod.View(((0,1,2),(0,1,2,3)),facts,queries);truth={i:mod.T for i in range(4)}
 cap=mod.cost(mod.cover(v,mod.all_goal_records(v)))
 assert cap==7 and mod.cost(mod.cover(v,mod.relevant(v,mod.state(v,{}))))==9
 return mod.run(v,truth,cap,"adaptive")
a,b=witness(old),witness(fixed)
assert a["answer"]==old.BUDGET and a["work"]==5
assert b["answer"]==fixed.YES and b["work"]==7
cases,report=fixed.panel(256,768)
original=[json.loads(line) for line in Path("proof/cases.jsonl").read_text().splitlines()] if Path("proof/cases.jsonl").exists() else old.panel(256,768)[0]
assert len(cases)==len(original)==512
changes=[]
for x,y in zip(original,cases):
 for lim in x["budgets"]:
  xo=x["budgets"][lim]["adaptive"];yn=y["budgets"][lim]["adaptive"]
  if xo!=yn:changes.append((x["id"],lim,xo,yn))
print(json.dumps(dict(old=a,new=b,same_panel_changed_decisions=sum(x[2]["answer"]!=x[3]["answer"] for x in changes),
                      same_panel_changed_traces=len(changes),same_panel_changed_cost=sum(x[2]["work"]!=x[3]["work"] for x in changes),
                      patched_source_sha=hashlib.sha256(src.encode()).hexdigest(),
                      same_panel_recheck_report=report),sort_keys=True))
