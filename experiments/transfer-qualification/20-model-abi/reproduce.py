"""Rebuild old skill weights, local envelopes and unchanged pre-decision feature vectors."""
import argparse, hashlib, json, pathlib, sys
sys.dont_write_bytecode=True
HERE=pathlib.Path(__file__).resolve().parent
def read(p): return json.loads(p.read_bytes())
def canonical(x):return json.dumps(x,sort_keys=True,separators=(',',':'),allow_nan=False).encode()
def digest(x):return hashlib.sha256(canonical(x)).hexdigest()
def write(p,x):
    data=canonical(x)+b'\n';p.write_bytes(data);return hashlib.sha256(data).hexdigest()
SCHEMA=[
    ('write_budget','writes_over_8'),
    *[(f'goal_weight_{i}','weight_over_sum') for i in range(3)],
    *[(f'closure_size_{i}','nodes_over_8') for i in range(3)],
    *[(f'prior_missing_{i}','nodes_over_8') for i in range(3)],
    *[(f'closure_overlap_{i}{j}','nodes_over_8') for i,j in [(0,1),(0,2),(1,2)]]
]
DESCRIPTORS=[{'id':i,'unit':u,'semantic_revision':1} for i,u in SCHEMA]
def main():
    p=argparse.ArgumentParser();p.add_argument('--prior',type=pathlib.Path,default=HERE.parent/'16-goal-order-transfer');p.add_argument('--out',type=pathlib.Path,required=True);a=p.parse_args()
    prior=a.prior.resolve();sys.path.insert(0,str(prior))
    import experiment as e
    import model as m
    old_training=read(prior/'compact/training.json');rows=read(prior/'compact/compact-train-trials.json')
    old_priors=read(prior/'compact/observed-priors.json')
    cases=list(e.cases());by_id={c['id']:c for c in cases}
    assert e.digest([e.case_manifest(c) for c in cases])==old_training['manifest_sha256']
    trials=[dict(zip(rows['columns'],r)) for r in rows['rows']]
    assert [(r['id'],tuple(r['order'])) for r in trials]==[(c['id'],o) for c in cases if c['split'] in ('source_train','target_adapt') for o in e.ORDERS]
    training={}
    for split in ('source_train','target_adapt'):
        selected=[]
        for r in trials:
            if r['split']==split and r['status']=='Verified' and r['safety'] is True:
                c=by_id[r['id']]
                assert c['split']==split
                selected.append(dict(features=e.features(c,tuple(r['order']),old_priors[str(c['id'])]),label=r['utility']))
        training[split]=selected
    assert len(training['source_train'])==234 and len(training['target_adapt'])==78
    frozen=m.fit(training['source_train'],1703,epochs=40)
    adapted=m.fit(training['target_adapt'],9207,initial=frozen,epochs=20)
    models={'frozen':frozen,'adapt':adapted}
    assert all(e.digest(v)==old_training['model_sha256'][k] for k,v in models.items())
    a.out.mkdir(parents=True,exist_ok=False)
    hashes={}
    for k,model in models.items():
        artifact={'format':'goal-order-artifact-v1','skill':'owned-dependency-goal-order-v1','utility':'verified-weighted-goals-minus-write-and-probe-cost-v1','features':DESCRIPTORS,'model':model}
        hashes[k]=write(a.out/(k+'.json'),artifact)
    holdout=[]
    for c in cases:
        if c['split'] not in ('source_holdout','target_holdout'):continue
        for o in e.ORDERS:
            x=e.features(c,o,old_priors[str(c['id'])])
            holdout.append(dict(case=c['id'],split=c['split'],order=o,values=x,reference={k:m.predict(v,x) for k,v in models.items()}))
    assert len(holdout)==480
    input_sha=write(a.out/'holdout-inputs.json',holdout)
    history=read(prior/'compact/report.json')
    meta={'model_content_sha256':{k:e.digest(v) for k,v in models.items()},'artifact_sha256':hashes,'holdout_inputs_sha256':input_sha,'source_labels':234,'target_labels':78,'source_updates':9360,'target_updates':1560,'manifest_sha256':old_training['manifest_sha256'],'prior_report_sha256':hashlib.sha256((prior/'compact/report.json').read_bytes()).hexdigest(),'previous_qualification':'REVIEW_ONLY','seed_source':1703,'seed_target':9207}
    write(a.out/'manifest.json',meta)
    print(json.dumps(meta,sort_keys=True))
if __name__=='__main__':main()
