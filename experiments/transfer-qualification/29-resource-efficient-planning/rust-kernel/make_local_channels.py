"""Reconstruct local-only five-channel references from study26 fit receipts.
Never commit output (contains actual trained coefficients).
"""
import argparse,hashlib,importlib.util,json,pathlib,sys
sys.dont_write_bytecode=True
def module(name,p):
    spec=importlib.util.spec_from_file_location(name,p);m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m);return m
def main():
    p=argparse.ArgumentParser()
    for a in ('studies','run','old-run','panel','out'):p.add_argument('--'+a,type=pathlib.Path,required=True)
    a=p.parse_args();s=a.studies.resolve();s25=s/'25-frozen-residual-ranker';s26=s/'26-bounded-continual-replay'
    if a.out.resolve().is_relative_to(s):raise ValueError('local coefficient panel must be outside evidence checkout')
    sys.path[:0]=[str(s/'16-goal-order-transfer'),str(s25),str(s26)]
    import panel25,panel26,residual_ranker as rank,replay26
    q=module('previous25',s25/'experiment.py')
    r=lambda p:json.loads(p.read_bytes())
    raw=a.panel.read_bytes();panel_sha=hashlib.sha256(raw).hexdigest();panel=json.loads(raw)
    assert panel_sha=='73a9f2de1d1cedc7fa7e0472f5ff28951b89a68e0f92f0c13ae0f200c00181cc'
    assert q.digest(panel['base'])=='575397355510ed96c612391ddfd060f5c80df51a7b08502de636fc9ffd2a51ac'
    current=r(a.run/'pair-rows.json');oldpairs=r(a.old_run/'pair-rows.json')
    old,_=rank.fit([rank.pair(x['left_features'],x['right_features'],x['left_score'],x['right_score'],x['left_utility'],x['right_utility']) for x in oldpairs])
    prior,_=panel25.build(s);now,_=panel26.build(s)
    models,audit=replay26.fit(rank,current_pairs=current,replay_pairs=oldpairs,
         current_fit_ids={c['id']:c['split'] for c in now if c['split'].endswith('_fit')},
         replay_fit_ids={c['id']:c['split'] for c in prior if c['split'].endswith('_fit')},prior_model=old)
    assert audit==r(a.run/'training.json')['audit']
    assert panel['residual']==models['warm_replay']['coefficients']
    assert panel['scratch']==models['scratch_replay']['coefficients']
    names=('prior','warm_current','warm_replay','reset_replay','scratch_replay')
    models['prior']=old
    coefficients=[dict(name=n,mode=models[n]['mode'],weights=models[n]['coefficients']) for n in names]
    references=[dict(id=c['id'],scores=[[rank.score(models[n],o['features'],o['base']) for n in names] for o in c['reference']]) for c in panel['cases']]
    out=q.canonical(dict(panel_sha256=panel_sha,channels=coefficients,references=references))+b'\n'
    with a.out.open('xb') as f:f.write(out)
    print(json.dumps(dict(cases=len(references),sha256=hashlib.sha256(out).hexdigest(),models={n:q.digest(models[n]) for n in names})))
if __name__=='__main__':main()
