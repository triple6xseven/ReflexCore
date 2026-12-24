"""Fresh physical controls for the checker, independent of study-23 qualification."""
import argparse,sys,json
from collections import Counter
from pathlib import Path
import integrity as q
def run(e,cases,prior_receipts=None):
    counts=Counter();states=Counter();pins=[];obs=[];writes=0
    for c in cases:
        cl=[q.closure(c['graph'],g) for g in (5,6,7)]
        ids=sorted(c['scope'],key=lambda i:(-sum(i in v for v in cl),i))[:2] if set(c['scope'])<=set(c['grant']) else []
        r=q.measured(e,c,ids)
        q.checked_view(e,c,ids,r,q.pin(r))
        obs.append(q.pin(r))
        for o in e.ORDERS:
            got,w=q.effect(e,c,o)
            reference=prior_receipts[c['id'],tuple(o)] if prior_receipts is not None else e.execute(c,o)
            q.require(got==reference,'ordinary run receipt differs from witnessed run')
            counts[c['engine']]+=1;states[w['status']]+=1;writes+=len(w['changed'])
            pins.append(q.pin({'id':c['id'],'order':o,'receipt':got,'certificate':w}))
    return dict(cases=len(obs),witnessed=dict(counts),status=dict(states),changed_records=writes,
                observation_sequence_sha256=q.pin(obs),evidence_sequence_sha256=q.pin(pins))
if __name__=='__main__':
    p=argparse.ArgumentParser();p.add_argument('studies',type=Path);a=p.parse_args()
    sys.path.insert(0,str(a.studies/'16-goal-order-transfer'));import experiment as e
    print(json.dumps(run(e,[c for c in e.cases() if c['split'] in ('source_train','target_adapt') and c['ordinal']<16]),sort_keys=True,indent=2))
