"""Reconstruct local-only Study26 scorer panel; never commit generated output."""
import argparse,hashlib,importlib.util,json,pathlib,sys
sys.dont_write_bytecode=True
def load(name,p):
    spec=importlib.util.spec_from_file_location(name,p);m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m);return m
def main():
    p=argparse.ArgumentParser()
    for a in ('studies','run','old-run','weights','out'):p.add_argument('--'+a,type=pathlib.Path,required=True)
    a=p.parse_args();s=a.studies.resolve();s25=s/'25-frozen-residual-ranker';s26=s/'26-bounded-continual-replay'
    # Runtime output is deliberately separate from reviewed source and evidence.
    if a.out.resolve().is_relative_to(s):raise ValueError('local model panel must not be in evidence checkout')
    sys.path[:0]=[str(s/'16-goal-order-transfer'),str(s25),str(s26)]
    import experiment as e, model as m, panel25, panel26, residual_ranker as rank, replay26
    q=load('study25',s25/'experiment.py')
    r=lambda p:json.loads(p.read_bytes())
    w=r(a.weights);w=w.get('model',w);assert q.digest(w)=='575397355510ed96c612391ddfd060f5c80df51a7b08502de636fc9ffd2a51ac'
    current=r(a.run/'pair-rows.json');oldpairs=r(a.old_run/'pair-rows.json')
    old,_=rank.fit([rank.pair(x['left_features'],x['right_features'],x['left_score'],x['right_score'],x['left_utility'],x['right_utility']) for x in oldpairs])
    now,_=panel26.build(s);previous,_=panel25.build(s);ret=[x for x in previous if x['split'].endswith('_eval')]
    models,audit=replay26.fit(rank,current_pairs=current,replay_pairs=oldpairs,current_fit_ids={c['id']:c['split'] for c in now if c['split'].endswith('_fit')},replay_fit_ids={c['id']:c['split'] for c in previous if c['split'].endswith('_fit')},prior_model=old)
    assert audit==r(a.run/'training.json')['audit']
    obs=r(a.run/'observations.json');res=models['warm_replay'];scratch=models['scratch_replay'];rows=[]
    for c in now+ret:
        o=obs[str(c['id'])];assert o['prior']==c['old'] and [i for i,b in o['observed']]==list(panel25.probe_indices(c))
        v={'graph':c['graph'],'weights':c['weights'],'cap':c['cap'],'prior':o['prior'],'observed':o['observed']}
        refs=q.phi_rows(e,m,v,w)
        rows.append(dict(id=c['id'],**v,reference=[dict(order=list(order),features=f,base=b,residual=rank.score(res,f,b),scratch=rank.score(scratch,f,b)) for order,(f,b) in refs.items()]))
    raw=q.canonical(dict(base=w,residual=res['coefficients'],scratch=scratch['coefficients'],cases=rows))+b'\n'
    with a.out.open('xb') as f:f.write(raw)
    print(json.dumps(dict(cases=len(rows),sha256=hashlib.sha256(raw).hexdigest(),models=audit['model_sha256'])))
if __name__=='__main__':main()
