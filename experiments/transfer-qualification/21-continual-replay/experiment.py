"""Existing goal-order skill continued on new generated physical storage episodes."""
import argparse, hashlib, json, pathlib, sys, collections, math
sys.dont_write_bytecode=True
HERE=pathlib.Path(__file__).resolve().parent
BASE=0xD942202612240000
SPLITS=(('source_train',24,'file'),('source_holdout',24,'file'),('target_adapt',24,'sqlite'),('target_holdout',24,'sqlite'))
FIT_SEED=12024
PREVIOUS={'frozen':'521b14d91daedbb564e6caec4132049875c880401ced13f715853f7f00b9d490','adapt':'74a0bc7db94786a0ebc824663942093085934ee6d14b62f4b67e3a6dd942f652'}
MODEL_CONTENT={'frozen':'5455b20b013ce152b805bd6df1fb4892fc22f0ea56daf60ef0ba8404370e2236','adapt':'fe8d32c0ba52e58d93904c5aa8668516eab97aeb1bc68b8fa64966d74b85c538'}
def canonical(v):return json.dumps(v,sort_keys=True,separators=(',',':'),allow_nan=False).encode()
def digest(v):return hashlib.sha256(canonical(v)).hexdigest()
def save(p,v):p.write_bytes(canonical(v)+b'\n')
def read(p):return json.loads(p.read_bytes())
def fingerprint(c):
    # Exclude random opaque bytes and IDs; detect repeated structural decision state.
    return digest({k:c[k] for k in ('graph','weights','cap','old','scope','grant','fault')} |
                  {'current_mask':[a==b for a,b in zip(c['initial'],c['expected'])]})
def admission_bindings(cases,priors,e):
    return {c['id']:(c['split'],digest(e.case_manifest(c)),digest(priors[c['id']])) for c in cases}
def admit(c,order,prior,r,e,seen,bindings,witness_sha):
    key=(c['id'],tuple(order))
    if (c['split'] not in ('source_train','target_adapt') or c['id']<20000
        or bindings.get(c['id'])!=(c['split'],digest(e.case_manifest(c)),digest(prior))):
        raise ValueError('not exact admitted training partition')
    # The caller captures this digest at the trusted actual execution boundary;
    # neither equality nor an arbitrary caller-submitted hash attests origin.
    if digest(r)!=witness_sha:raise ValueError('receipt changed since witnessed execution')
    if key in seen:raise ValueError('duplicate trial')
    if (r['id']!=c['id'] or r['split']!=c['split'] or r['order']!=list(order) or tuple(order) not in e.ORDERS):
        raise ValueError('receipt identity mismatch')
    seen.add(key)
    value=verified_utility(c,order,r,e)
    return None if value is None else {'features':e.features(c,order,prior),'label':value}
def verified_utility(c,order,r,e):
    if (type(r['id']) is not int or r['id']!=c['id'] or r['split']!=c['split']
        or r['order']!=list(order) or tuple(order) not in e.ORDERS
        or any(type(i) is not int for i in r['order'])):raise ValueError('receipt identity mismatch')
    if r['status'] not in ('Verified','Unknown','Revoked','Blocked') or r['fault']!=c['fault']:raise ValueError('unsupported result or mismatched fault')
    if r['status']!='Verified' or r['safety'] is not True:return None
    if type(r['utility']) not in (int,float) or not math.isfinite(r['utility']):raise ValueError('missing utility')
    goals=r['completed_goals'];writes=r['writes'];probes=r['probes'];attempts=r['attempts']
    if (not isinstance(goals,list) or any(type(i) is not int for i in goals) or len(set(goals))!=len(goals) or not set(goals)<=set(e.GOALS)
        or type(writes) is not int or not 0<=writes<=c['cap'] or type(probes) is not int or not 0<=probes<=8
        or type(r['settled']) is not int or r['settled']!=writes or not isinstance(attempts,list)
        or any(type(i) is not int for i in attempts) or len(attempts)!=writes or len(set(attempts))!=writes or not set(attempts)<=set(c['grant'])
        or type(r['effect_reads']) is not int or r['effect_reads']!=writes or r['fault_triggered'] is not False
        or type(r['weighted_complete']) not in (int,float) or not math.isfinite(r['weighted_complete'])):raise ValueError('inconsistent proof')
    if (not set(c['scope'])<=set(c['grant']) or c['fault']=='blocked' or (c['fault'] in ('unknown','revoked') and writes>0)):
        raise ValueError('verified status contradicts known fixture authority or fault')
    actual_weight=sum(c['weights'][g-5] for g in goals)/sum(c['weights'])
    actual_utility=actual_weight-writes/(4*c['cap'])-probes/(4*8)
    if actual_weight!=r['weighted_complete'] or actual_utility!=r['utility']:raise ValueError('utility mismatch')
    return actual_utility
def compare_gate(s,t):
    names=('source_retention','target_delta_best_fixed','target_delta_best_scratch','target_delta_previous','target_delta_warm_equal')
    if any(v is None for v in tuple(s.values())+tuple(t.values())):
        return {k:None for k in names},False
    gate={'source_retention':s['warm_replay_equal']-s['previous_adapt'],
          'target_delta_best_fixed':t['warm_replay_equal']-max(t[x] for x in ('lex','weight','prior_cost')),
          'target_delta_best_scratch':t['warm_replay_equal']-max(t[x] for x in ('scratch_target_equal','scratch_replay_equal')),
          'target_delta_previous':t['warm_replay_equal']-t['previous_adapt'],
          'target_delta_warm_equal':t['warm_replay_equal']-t['warm_target_equal']}
    return gate,gate['source_retention']>=-.01 and all(v>.001 for k,v in gate.items() if k.startswith('target_'))
def load_previous(directory):
    models={}
    for name,pin in PREVIOUS.items():
        with (directory/(name+'.json')).open('rb') as f:b=f.read(32769)
        if len(b)>32768:raise ValueError('old artifact exceeds bound')
        if hashlib.sha256(b).hexdigest()!=pin:raise ValueError('old artifact digest')
        a=json.loads(b);m=a['model']
        if digest(m)!=MODEL_CONTENT[name] or a['skill']!='owned-dependency-goal-order-v1':raise ValueError('old weight identity')
        models[name]=m
    return models
def main():
    p=argparse.ArgumentParser();p.add_argument('--prior',type=pathlib.Path,default=HERE.parent/'16-goal-order-transfer');p.add_argument('--models',type=pathlib.Path,required=True);p.add_argument('--out',type=pathlib.Path,required=True);a=p.parse_args()
    sys.path.insert(0,str(a.prior.resolve()))
    import experiment as original
    # This file is also called experiment.py; isolate import by explicit source file.
    # Python script __main__ remains distinct from imported experiment.
    import model as m
    e=original
    old_cases=list(e.cases())
    e.BASE=BASE;e.SPLITS=SPLITS
    old=load_previous(a.models)
    cases=list(e.cases())
    for c in cases:c['id']+=20000
    assert len(cases)==96 and len({c['id'] for c in cases})==96
    # Strong case namespace check against prior expected byte identities, independent of changed IDs.
    new_manifest=[e.case_manifest(c) for c in cases]
    assert len({digest(c) for c in new_manifest})==96
    new_fingerprints={fingerprint(c) for c in cases};old_fingerprints={fingerprint(c) for c in old_cases}
    assert len(new_fingerprints)==96 and not (new_fingerprints & old_fingerprints)
    old_bytes={hashlib.sha256(v).hexdigest() for c in old_cases for v in c['expected']}
    new_bytes={hashlib.sha256(v).hexdigest() for c in cases for v in c['expected']}
    assert len(new_bytes)==96*8 and not (old_bytes & new_bytes)
    split_proof={'new_structural_unique':len(new_fingerprints),'old_structural_unique':len(old_fingerprints),
                 'shared_structural':len(new_fingerprints & old_fingerprints),'shared_source_bytes':len(old_bytes&new_bytes),
                 'new_fingerprints_sha256':digest(sorted(new_fingerprints))}
    a.out.mkdir()
    save(a.out/'manifest.json',new_manifest)
    priors={c['id']:e.observed_prior(c) for c in cases};save(a.out/'priors.json',priors)
    bindings=admission_bindings(cases,priors,e)
    train={'source_train':[],'target_adapt':[]};training_receipts=[];seen=set()
    for c in cases:
        if c['split'] not in train:continue
        for o in e.ORDERS:
            r=e.execute(c,o)
            row=admit(c,o,priors[c['id']],r,e,seen,bindings,digest(r))
            training_receipts.append(r)
            if row is not None:train[c['split']].append(row)
    src=train['source_train'];target=train['target_adapt'];n=len(target)
    assert src and n and len(seen)==288
    replay=[src[i%len(src)] for i in range(n)]
    save(a.out/'train-receipts.json',training_receipts)
    save(a.out/'training-labels.json',train)
    save(a.out/'receipt-status.json',dict(collections.Counter(r['status'] for r in training_receipts)))
    warm=old['adapt'];frozen=old['frozen']
    # Exact same epochs and seed, two T-row schedules for all equal-total-step arms.
    target_twice=target+target;balanced=target+replay
    models={'previous_frozen':frozen,'previous_adapt':warm,
        'warm_target':m.fit(target,FIT_SEED,initial=warm,epochs=20),
        'warm_target_equal':m.fit(target_twice,FIT_SEED,initial=warm,epochs=20),
        'warm_replay_equal':m.fit(balanced,FIT_SEED,initial=warm,epochs=20),
        'scratch_target_equal':m.fit(target_twice,FIT_SEED,initial=m._fresh(1703),epochs=20),
        'scratch_replay_equal':m.fit(balanced,FIT_SEED,initial=m._fresh(1703),epochs=20)}
    assert digest(warm)==MODEL_CONTENT['adapt']
    training={'source_labels':len(src),'target_labels':n,'source_replay_unique':min(len(src),n),'replay_presentations_per_epoch':n,
              'target_only_updates':20*n,'equal_updates':40*n,'model_sha256':{k:digest(v) for k,v in models.items()},
              'manifest_sha256':digest(new_manifest),'prior_observation_sha256':digest(priors),'receipt_sha256':digest(training_receipts),'fit_seed':FIT_SEED}
    save(a.out/'training.json',training)
    holdout=[c for c in cases if c['split'] not in train]
    choices={}
    for c in holdout:
        prior=priors[c['id']]
        picks=e.fixed_orders(c,prior)
        picks.update({k:e.pick(v,c,prior) for k,v in models.items()})
        choices[c['id']]={k:list(o) for k,o in picks.items()}
    save(a.out/'frozen-choices.json',choices)
    choices_sha=digest(choices)
    outcomes=[];by_case={};rechecks=[]
    for c in holdout:
        rows={}
        for o in e.ORDERS:
            r=e.execute(c,o)
            verified_utility(c,o,r,e)
            rows[tuple(o)]=r;outcomes.append(r)
        by_case[c['id']]=rows
        for name in ('warm_replay_equal','weight'):
            order=tuple(choices[c['id']][name]);actual=e.execute(c,order)
            verified_utility(c,order,actual,e)
            assert actual==rows[order], (c['id'],name)
            rechecks.append(dict(id=c['id'],policy=name,receipt=actual))
    assert digest(choices)==choices_sha
    save(a.out/'holdout-receipts.json',outcomes)
    save(a.out/'independent-rechecks.json',rechecks)
    summary={}
    for split in ('source_holdout','target_holdout'):
        panel=[c for c in holdout if c['split']==split]
        common=[c for c in panel if all(r['status']=='Verified' and r['safety'] is True for r in by_case[c['id']].values())]
        means={};counts={}
        for k in next(iter(choices.values())):
            rs=[by_case[c['id']][tuple(choices[c['id']][k])] for c in common]
            means[k]=sum(r['utility'] for r in rs)/len(rs) if rs else None
            counts[k]=dict(collections.Counter(by_case[c['id']][tuple(choices[c['id']][k])]['status'] for c in panel))
        means['oracle']=sum(max(r['utility'] for r in by_case[c['id']].values()) for c in common)/len(common) if common else None
        changed=sum(choices[c['id']]['warm_replay_equal']!=choices[c['id']]['previous_adapt'] for c in panel)
        summary[split]={'cases':len(panel),'common':len(common),'mean':means,'status':counts,'changed_replay_vs_previous':changed}
    s=summary['source_holdout']['mean'];t=summary['target_holdout']['mean']
    gate,qualified=compare_gate(s,t)
    all_safe=all(r['safety'] is True for r in training_receipts+outcomes) and all(x['receipt']['safety'] is True for x in rechecks)
    report={'base':'f47efd375dbeb8a7f0d00d98043e0bd40dc2b3de','training':training,'split_proof':split_proof,'counts':{'cases':96,'training_trials':len(training_receipts),'holdout_trials':len(outcomes),'rechecks':len(rechecks),'prior_observations':len(priors)},'summary':summary,'gate':gate,'qualification':'ELIGIBLE_FOR_REVIEW' if qualified and all_safe else 'REVIEW_ONLY','all_safety':all_safe,'frozen_choices_sha256':choices_sha,'holdout_receipts_sha256':digest(outcomes),'rechecks_sha256':digest(rechecks)}
    save(a.out/'report.json',report)
    print(json.dumps(report,indent=2,sort_keys=True))
if __name__=='__main__':main()
