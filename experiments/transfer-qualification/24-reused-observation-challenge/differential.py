"""Portable differential on old synthetic fixtures; not a new held-out panel."""
import collections,json,sys
from test_session24 import e,q,x,Instrument
def main():
    old=list(e.cases());cases=[c for engine in ('file','sqlite') for c in [r for r in old if r['engine']==engine][:16]]
    # Diagnostic scope: all 6 orders, stale/reuse/reread + original baseline.
    summary=collections.Counter();cost_deltas=collections.Counter();first=None
    for c in cases:
        prior=e.observed_prior(c)
        for o in e.ORDERS:
            old_r=e.execute(c,o)
            receipts={};audits={}
            for mode in ('stale','reuse','reread'):
                ins=Instrument()
                r,a=x.run(ins,q,c,prior,lambda _:o,mode)
                assert [("repair" if k=='write' else 'read',i) for k,i,v in a['events']]==ins.calls
                assert len(ins.calls)==r['probes']+r['effect_reads']+r['writes'] and (ins.opened,ins.closes)==(1,1)
                receipts[mode]=r;audits[mode]=a
            original=receipts['stale'];reuse=receipts['reuse'];repeat=receipts['reread']
            assert original==old_r
            same_keys=set(old_r)-{'probes','utility'}
            assert all(old_r[k]==reuse[k]==repeat[k] for k in same_keys)
            a=audits['reuse'];n=a['planning_probes'];h=len(a['hits'])
            assert reuse['probes']-old_r['probes']==n-h and repeat['probes']-reuse['probes']==h
            summary[old_r['status']]+=1
            cost_deltas[str(n-h)]+=1
            if reuse['utility'] is not None:
                assert old_r['utility']==reuse['utility'] and n==h
                assert abs(old_r['utility']-repeat['utility']-n/32)<1e-12
            elif n>h and (first is None or old_r['probes']<first['baseline_probes']):
                first=dict(id=c['id'],order=o,adapter=c['engine'],status=reuse['status'],baseline_probes=old_r['probes'],
                    reused_probes=reuse['probes'],pre=[row[0] for row in a['pre_witness']],consumed_pre=a['hits'],
                    separately_counted_effect_reads=reuse['effect_reads'])
    print(json.dumps(dict(old_cases=len(cases),physical_task_trials=len(cases)*6*4,order_pairs=len(cases)*6,
                   unchanged_statuses=dict(summary),reuse_extra_probes_vs_original=dict(cost_deltas),
                   early_stop_counterexample=first),indent=2,sort_keys=True))
if __name__=='__main__':main()
