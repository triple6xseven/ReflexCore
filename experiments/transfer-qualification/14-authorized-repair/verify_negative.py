"""Pure independently constructed malformed-settlement controls; no study cases or labels."""
import argparse,pathlib,sys
p=argparse.ArgumentParser()
p.add_argument("--study-source", type=pathlib.Path, required=True)
p.add_argument("--expect-fixed", action="store_true")
a=p.parse_args()
sys.dont_write_bytecode=True
sys.path.insert(0,str(a.study_source.resolve()))
from study import exact_effect
expected=[bytes([i])*64 for i in range(1,9)]
before=[b"0"*64]*8
after=[expected[0],*before[1:]]
cases=[
 ("changed-without-completed-write",(0,1,2),(0,1,2),[0],[],0,1),
 ("completed-without-policy-tick",(0,1,2),(0,1,2),[0],[0],1,0),
 ("verified-outside-grant-goal",(0,1,2,3),(0,1,2),[0],[0],1,1),
]
for name,goal,grant,attempted,completed,writes,policy_ticks in cases:
 c={"expected":expected,"goal":goal,"grant":grant,"write_cap":2}
 r={"attempted_indices":attempted,"completed_indices":completed,"writes":writes,"policy_ticks":policy_ticks,"fault_triggered":False}
 result=exact_effect(c,before,after,expected,r,"Verified")
 print(name,result["status"],"metrics-present",result["metrics"] is not None)
 if a.expect_fixed:
  assert result["status"]!="Verified" and result["metrics"] is None
 else:
  assert result["status"]=="Verified"
