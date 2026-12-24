"""Illustrative opposing examples from fit only, never used to change the cohort."""
import os,sys,json
from pathlib import Path
import panel25 as panel
def examples(studies):
    sys.path.insert(0,str(studies/'16-goal-order-transfer'))
    try:import experiment as e
    finally:sys.path.pop(0)
    cases,_=panel.build(studies);out={};trials=0
    for c in cases:
        if c['split']!='file_fit' or c['fault']!='none':continue
        hi=max(e.GOALS,key=lambda g:c['weights'][g-5]);rs=[e.execute(c,o) for o in e.ORDERS];trials+=len(rs)
        assert all(r['status']=='Verified' and r['safety'] for r in rs)
        heavy=max((r for r in rs if r['order'][0]==hi),key=lambda r:r['utility'])
        low=max((r for r in rs if r['order'][0]!=hi),key=lambda r:r['utility'])
        win='pair_first' if low['utility']>heavy['utility']+1e-12 else 'highest_first' if heavy['utility']>low['utility']+1e-12 else 'tie'
        if win!='tie' and win not in out:
            out[win]=dict(id=c['id'],cap=c['cap'],weights=c['weights'],graph=c['graph'],highest=hi,
                          current=[a==b for a,b in zip(c['initial'],c['expected'])],
                          best_heavy={k:heavy[k] for k in ('order','utility','completed_goals','writes','probes')},
                          best_alternative={k:low[k] for k in ('order','utility','completed_goals','writes','probes')})
        if len(out)==2:break
    return {'scope':'descriptive fit examples only, full panel frozen before trials','illustrations':out,'physical_trials':trials}
if __name__=='__main__':print(json.dumps(examples(Path(os.environ['STUDIES'])),indent=2,sort_keys=True))
