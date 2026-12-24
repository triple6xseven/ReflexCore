"""Diagnostic upper bounds; never a routing feature or a prescriptive threshold."""
import argparse, itertools, json, math
from pathlib import Path
ORDERS=set(itertools.permutations((5,6,7)))
def bounds(rows,choices,baseline='weight'):
    by={}
    for r in rows:
        k=(r['split'],r['id']);o=tuple(r['order'])
        if o not in ORDERS or o in by.setdefault(k,{}):raise ValueError('bad or duplicate order')
        by[k][o]=r
    if not by or any(set(rs)!=ORDERS for rs in by.values()):raise ValueError('incomplete panel')
    if set(choices)!={str(i) for _,i in by}:raise ValueError('choices outside panel')
    gains={}
    for (split,i),rs in by.items():
        g=gains.setdefault(split,[])
        if not all(r['safety'] is True and r['status']=='Verified' for r in rs.values()):continue
        vs=[r['utility'] for r in rs.values()]
        if any(type(x) not in (int,float) or not math.isfinite(x) for x in vs):raise ValueError('missing utility')
        b=tuple(choices[str(i)][baseline]);g.append(max(vs)-rs[b]['utility'])
    price=2/32
    return {s:{'complete':len(g),'max_free_information_gross_gain':math.fsum(g)/len(g) if g else None,
               'always_probe_net_gain_ceiling':math.fsum(x-price for x in g)/len(g) if g else None,
               'clairvoyant_selective_net_gain_ceiling':math.fsum(max(0,x-price) for x in g)/len(g) if g else None,
               'could_pay_for_two_probes':sum(x>price+1e-12 for x in g),
               'any_order_change_can_help':sum(x>1e-12 for x in g)} for s,g in gains.items()}
if __name__=='__main__':
    p=argparse.ArgumentParser();p.add_argument('run',type=Path);a=p.parse_args()
    rd=lambda f:json.loads((a.run/f).read_bytes())
    print(json.dumps(bounds(rd('eval-receipts.json'),rd('choices.json')),indent=2,sort_keys=True))
