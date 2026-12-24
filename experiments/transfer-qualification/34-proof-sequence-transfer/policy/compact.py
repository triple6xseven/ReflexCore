"""Small projection of frozen choices; numeric heads reconstruct via policy.py."""
from pathlib import Path
import policy as p,sys
def run(d):
 freeze=p.get(d/"freeze.json");p.check(p.sha(d/"decisions.json")==freeze["decisions"],"decision hash mismatch")
 decision=p.get(d/"decisions.json");order=sorted(decision["file"][0]["choices"])
 p.put(d/"compact-schema.json",dict(fields=["id","budget","plan_indices_in_policy_order"],plan_order=p.PLANS,policy_order=order))
 for dom,rows in decision.items():
  out=[]
  for r in rows:
   p.check(set(r["choices"])==set(order),"policy schema mismatch")
   out.append([r["id"],r["budget"],[p.PLANS.index(r["choices"][k]) for k in order]])
  (d/f"compact-{dom}.jsonl").write_bytes(b"".join(p.enc(r) for r in out))
if __name__=="__main__":run(Path(sys.argv[1]))
