"""Diagnostic upper ceiling over the physically executed fixed plans; not a model.
Do not run before frozen choices. Per-domain budget and declared work units only.
"""
import argparse,json,math
from pathlib import Path
PLANS=('abcd','abdc','bacd','badc','cdab','cdba','dcab','dcba','none')
def bound(r,cost_weight=1):
    if not r['verified'] or r['completed'] is None:
        return (-cost_weight*r['cost']/8,1-cost_weight*r['cost']/8)
    u=bool(r['completed'])-cost_weight*r['cost']/8
    return (u,u)
def allowed(x,p):
    return p=='none' or (not x['settled'] and x['eligible'][0 if p[0] in 'ab' else 1]
          and sum(x['costs'][ord(k)-ord('a')] for k in p[:2])<=x['budget'])
def analyze(rows):
    by={}
    for x in rows:
        k=x['id'],x['budget']
        assert k not in by and set(x['results'])==set(PLANS)
        assert all(0<=r['cost']<=x['budget'] for r in x['results'].values())
        by[k]=x
    out={}
    for budget in sorted({x['budget'] for x in rows}):
        rr=[x for x in rows if x['budget']==budget and x['split']=='eval']
        total=len(rr)
        assert len({x['id'] for x in rr})==total
        for w in (.25,1,4):
            scores=[]
            for x in rr:
                bounds=[bound(r,w) for p,r in x['results'].items() if allowed(x,p)]
                scores.append((max(a for a,b in bounds),max(b for a,b in bounds)))
            fixed={p:[sum(bound(x['results'][p if allowed(x,p) else 'none'],w)[i] for x in rr)/total for i in range(2)] for p in PLANS}
            lo=sum(a for a,b in scores)/total;hi=sum(b for a,b in scores)/total
            bestlo=max(v[0] for v in fixed.values());besthi=max(v[1] for v in fixed.values())
            out[f'{budget}/{w}']={'episodes':total,'hindsight_best_interval':[lo,hi],'best_fixed_hindsight_interval':[bestlo,besthi],
                'headroom_interval':[max(0,lo-besthi),max(0,hi-bestlo)],'unknown_any':sum(any(not r['verified'] for r in x['results'].values()) for x in rr)}
    return out
if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('file',type=Path);p.add_argument('sql',type=Path);a=p.parse_args()
    print(json.dumps({name:analyze([json.loads(l) for l in path.read_text().splitlines()]) for name,path in [('file',a.file),('sql',a.sql)]},sort_keys=True,indent=2))
