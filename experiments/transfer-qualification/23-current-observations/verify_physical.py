"""Diagnostic oracle parity with generated no-fault adapter cases. Never called by policy."""
import argparse, sys
from pathlib import Path
from frontier_oracle import estimates, ORDERS
def main():
    p=argparse.ArgumentParser();p.add_argument('studies',type=Path);args=p.parse_args()
    sys.path.insert(0,str(args.studies.resolve()/'16-goal-order-transfer'))
    import experiment as e
    counts={'file':0,'sqlite':0}
    for c in e.cases():
        engine=c['engine']
        if counts[engine]>=36 or c['fault']!='none':continue
        # Omniscient observation ONLY for this mechanistic parity control. Not a selectable policy.
        mask=[a==b for a,b in zip(c['expected'],c['initial'])]
        two={i:mask[i] for i in sorted(c['scope'])[:2]}
        predictions=estimates(c['graph'],c['weights'],c['cap'],mask,two)
        for o in ORDERS:
            r=e.execute(c,o);z=predictions[o]
            assert r['status']=='Verified' and r['safety'] is True
            assert (z['writes'],z['probes'])==(r['writes'],r['probes'])
            assert abs(z['utility']-(r['utility']-len(two)/32))<1e-12
            counts[engine]+=1
    assert counts=={'file':36,'sqlite':36}
    print('Physical diagnostic parity: 36/36 file, 36/36 SQLite; writes, execution probes and utility agree.')
if __name__=='__main__':main()
