"""Small physical control for the comparator; not a new held-out sample.

Across every unobserved, in-scope mask of a *fixed* illustrative problem,
execute each order through the archived actual file and SQLite adapters.
The uninterrupted ordinary executor probes the same entire scope, so net
utilities should match the shared-session accounting; this script does not
simulate concurrency or grant reuse of one session's observations in another.
"""
import argparse,hashlib,itertools,json,math,pathlib,sys
from fractions import Fraction
import marginal_order as m

def main(studies):
    sys.path.insert(0,str(studies.resolve()/'16-goal-order-transfer'))
    import experiment as original
    graph=[(),(),(),(),(),(0,1,2),(3,),(3,)]
    weights=(5,3,3);cap=3;prior=[False]*8;obs=[(0,False),(3,False)]
    expected=[hashlib.sha512(f'owned-comparator-24-expected-{i}'.encode()).digest() for i in range(8)]
    stale=[hashlib.sha512(f'owned-comparator-24-stale-{i}'.encode()).digest() for i in range(8)]
    scope=[0,1,2,3,5,6,7];unknown=[1,2,5,6,7]
    outcomes={};oracle=m.scores(graph,weights,cap,prior,obs)
    for engine in ('file','sqlite'):
        total=0;worst=0;mix={o:Fraction() for o in m.ORDERS}
        for i,bits in enumerate(itertools.product((False,True),repeat=len(unknown))):
            mask=prior.copy()
            for node,bit in zip(unknown,bits):mask[node]=bit
            prob=Fraction(3**(len(unknown)-sum(bits)),4**len(unknown))
            initial=[s if bit else d for s,d,bit in zip(expected,stale,mask)]
            c=dict(id=i,split='synthetic_diagnostic',engine=engine,graph=graph,weights=weights,cap=cap,
                   expected=expected,initial=initial,prior=stale,old=prior,scope=scope,grant=scope,fault='none')
            for o in m.ORDERS:
                r=original.execute(c,o)
                assert r['status']=='Verified' and r['safety'] is True and r['probes']==len(scope)
                u=(Fraction(sum(weights[g-5] for g in r['completed_goals']),sum(weights))
                   - Fraction(r['writes'],4*cap)-Fraction(r['probes'],32))
                worst=max(worst,abs(float(u)-r['utility']))
                mix[o]+=prob*u;total+=1
        assert mix=={o:Fraction(*v) for o,v in oracle.items()} and worst<1e-14
        outcomes[engine]={'trials':total,'max_float_error':worst,'expected_fractions':{''.join(map(str,k)):str(v) for k,v in mix.items()}}
    return outcomes
if __name__=='__main__':
    p=argparse.ArgumentParser();p.add_argument('studies',type=pathlib.Path);a=p.parse_args()
    print(json.dumps(main(a.studies),sort_keys=True,indent=2))
