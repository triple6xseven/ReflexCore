"""Secondary point comparison and gate accounting; no weights or choices are changed."""
import policy as p
from pathlib import Path
import sys
def run(d):
 freeze=p.get(d/"freeze.json");p.check(all(p.sha(d/(f+".json"))==h for f,h in freeze.items()),"changed frozen inputs")
 lab=p.get(d/"sealed.json");dc=p.get(d/"decisions.json");bv=p.get(d/"blind.json");models=p.get(d/"models.json");out={}
 for dom in p.DOMS:
  out[dom]={}
  for b in p.BUDGETS:
   idx=lambda x:{(r["id"],r["budget"]):r for r in x}
   lu,dv=idx(lab[dom]),idx(dc[dom]);rows=[{**r,**lu[(r["id"],b)],**dv[(r["id"],b)]} for r in bv[dom] if r["budget"]==b]
   bo=p.boot(len(rows));w=models[dom]["warm"];gate=w["gates"][str(b)];w=p.weights(w)
   point_disagreements=sum(r["choices"]["warm_point"]!=r["choices"]["rule"] for r in rows)
   gap_exceeds=sum(p.value(w,r,r["choices"]["warm_point"])-p.value(w,r,r["choices"]["rule"])>gate["residual"] for r in rows if r["choices"]["warm_point"]!=r["choices"]["rule"])
   out[dom][str(b)]=dict(gate=gate,point_disagreements=point_disagreements,point_exceeds_residual=gap_exceeds,
     comparisons={n:p.compare(rows,"warm_point",n,bo) for n in ("rule","cheapest","scratch_point","shuffled_point","native_point")},
     sensitivity={str(l):{n:p.compare(rows,"warm_point",n,bo,l) for n in ("rule","scratch_point","shuffled_point")} for l in (.25,4)})
 return out
if __name__=="__main__":
 d=Path(sys.argv[1]);p.put(d/"diagnostics.json",run(d))
