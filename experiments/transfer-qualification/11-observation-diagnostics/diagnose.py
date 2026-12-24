#!/usr/bin/env python3
"""Read-only post-hoc audit of the frozen cross-adapter target holdout.
No fitting, tuning, new policy, model selection, mutation of prior result,
or new test/evidence claim. Fresh owned file resets only.
"""
import argparse, collections, hashlib, json, os, pathlib, struct, sys, tempfile
EPS=1e-6
def raw_sha(path):return hashlib.sha256(path.read_bytes()).hexdigest()
def utility(m):
    p,t,r,s=m
    return p-(t+r)/4-s
def key(candidate):
    # Rust v3 contract consumes f32. Normalize negative zero for equivalence.
    return tuple(struct.pack('<f', v if v!=0 else 0.0).hex() for v in candidate['features'])
def mean(xs):return sum(xs)/len(xs) if xs else None
def counts(xs):return dict(sorted(collections.Counter(xs).items()))
def expect_metrics(case,action):
    """Independent arithmetic check on frozen masks, not a source of labels.
    The actual fresh adapter effect is still mandatory and read independently
    by the exact original executor/verifier.
    """
    now=list(case.current); n=len(now)
    initial_incomplete=now.count(False)
    assert initial_incomplete
    indices=range(n-1,-1,-1) if action in (1,3) else range(n)
    ticks=0;writes=0
    if action in (2,3):
        # Direct rewrites always fit 16 ticks because n<=16.
        return [1.0,n/16,n/48,0.0]
    if action in (4,5):
        old_incomplete=[i for i in indices if not case.old[i]]
        cost=2 if action==5 else 1
        visited=old_incomplete[:16//cost]
        for j in visited:now[j]=True
        ticks=cost*len(visited);writes=len(visited)
    else:
        # Count prefix probes + repairs separately, including a final probe
        # at tick 16 that cannot be followed by an unavailable write.
        for j in indices:
            if ticks==16:break
            ticks+=1
            if now[j]:continue
            if ticks==16:break
            ticks+=1;writes+=1;now[j]=True
    remaining=now.count(False)
    return [(initial_incomplete-remaining)/initial_incomplete,ticks/16,writes/48,float(remaining>0)]
def snapshot_hashes(root):
    paths=sorted(list(root.glob('*.py'))+[root/'PREDECLARED-STUDY.md',root/'PREEXECUTION-CLARIFICATION.md',root/'POSTQUALIFICATION-REPAIR.md']
                 +list((root/'result-4').glob('*.json')))
    return {str(p.relative_to(root)):raw_sha(p) for p in paths}

def report(root):
    # Exact original modules loaded from root, never bytecode or source write.
    sys.dont_write_bytecode=True
    sys.path.insert(0,str(root))
    import study
    assert pathlib.Path(study.__file__).resolve()==root/'study.py'
    before=snapshot_hashes(root)
    previous=root/'result-4'
    data={name:json.loads((previous/name).read_text()) for name in
          ('frozen-manifest.json','phase-commitment.json','training-and-holdout-observations.json','frozen-choices.json','verified-holdout-receipts.json','report.json')}
    commitment=data['phase-commitment.json']
    assert commitment['phase']=='choices_frozen_before_holdout'
    assert study.digest(data['frozen-manifest.json'])==commitment['manifest_sha256']
    assert study.digest(data['training-and-holdout-observations.json'])==commitment['training_observation_sha256']
    assert study.digest(data['frozen-choices.json'])==commitment['selection_sha256']
    assert study.digest(data['verified-holdout-receipts.json'])==data['report.json']['receipt_sha256']
    frozen=study.cases()
    assert {'schema':study.SCHEMA,'cases':[c.manifest() for c in frozen]}==data['frozen-manifest.json']
    target=[c for c in frozen if c.panel=='TargetTest']
    assert len(target)==128 and len({c.id for c in target})==128
    choices={}
    prior={}
    frozen_ob={}
    for f in data['training-and-holdout-observations.json']['families']:
        for obs in f['target_test']:
            assert obs['id'] not in frozen_ob
            frozen_ob[obs['id']]=obs
    for f in data['frozen-choices.json']['families']:
        for arm in study.ARMS:
            for d in f['arms'][arm]['target_test']:
                assert d['id'] not in choices.get(arm,{})
                choices.setdefault(arm,{})[d['id']]=d['chosen_id']
    for f in data['verified-holdout-receipts.json']:
        for arm in study.ARMS:
            for d in f['arms'][arm]['target_test']:
                assert d['id'] not in prior.get(arm,{})
                prior.setdefault(arm,{})[d['id']]=d
    cases=[]
    parity=0; analytical=0
    for c in target:
        obs=study.observe(c)
        assert obs==frozen_ob[c.id]
        assert study.backend_for(c).__name__=='FileAdapter'
        receipts=[]
        # This is a separate post-hoc diagnostic. Each action starts a
        # fresh owned root. "Unknown"/"Interrupted" remain unavailable,
        # not repaired labels; the exact original verifier enforces status.
        for action in range(6):
            row=study.execute(c,obs,action)
            assert row['id']==c.id and row['chosen_id']==action
            w=row['witness'];st=w['status']
            if c.ordinal%19==11:assert st=='Interrupted'
            if c.ordinal%19==4:assert st=='Unknown'
            if st=='Verified':
                exp=expect_metrics(c,action)
                assert all(abs(a-b)<=1e-12 for a,b in zip(w['metrics'],exp)),(c.id,action,w['metrics'],exp)
                analytical+=1
            receipts.append(row)
        for arm in study.ARMS:
            action=choices[arm][c.id]
            assert prior[arm][c.id]==receipts[action],(c.id,arm)
            parity+=1
        groups=collections.defaultdict(list)
        for candidate in obs['candidates']:
            assert candidate['legal']
            groups[key(candidate)].append(candidate['id'])
        grouped=[sorted(ids) for ids in groups.values()]
        full=all(r['witness']['status']=='Verified' for r in receipts)
        measures=[r['witness'].get('metrics') for r in receipts]
        case_result={'id':c.id,'family':c.family,'ordinal':c.ordinal,'age':c.age,'record_count':len(c.old),
                     'old_incomplete':c.old.count(False),'current_incomplete':c.current.count(False),
                     'stale_false_complete':sum(old and not cur for old,cur in zip(c.old,c.current)),
                     'descriptor_groups':grouped,'receipts':receipts,
                     'frozen_choices':{arm:choices[arm][c.id] for arm in study.ARMS},
                     'all_six_verified':full}
        if full:
            utilities=[utility(m) for m in measures]
            best=max(utilities); reps=[min(ids) for ids in grouped]
            reachable=max(utilities[a] for a in reps)
            best_ids=[i for i,v in enumerate(utilities) if best-v<=EPS]
            reachable_ids=[a for a in reps if reachable-utilities[a]<=EPS]
            conflicts=[ids for ids in grouped if any(measures[i]!=measures[ids[0]] for i in ids[1:])]
            stop_conflicts=[ids for ids in conflicts if any(measures[i][3]!=measures[ids[0]][3] for i in ids[1:])]
            case_result.update({'utilities':utilities,'oracle_action_ids':best_ids,'oracle_utility':best,
                                'reachable_oracle_action_ids':reachable_ids,'reachable_oracle_utility':reachable,
                                'tie_regret_floor':best-reachable,'conflicting_groups':conflicts,'stopped_conflicting_groups':stop_conflicts})
        cases.append(case_result)
    after=snapshot_hashes(root);assert after==before
    def aggregate(cases):
        complete=[c for c in cases if c['all_six_verified']]
        duplicate=[c for c in cases if any(len(g)>1 for g in c['descriptor_groups'])]
        conflict=[c for c in complete if c['conflicting_groups']]
        tie_loss=[c for c in complete if c['tie_regret_floor']>EPS]
        available_status=counts(r['witness']['status'] for c in cases for r in c['receipts'])
        per_arm={}
        for arm in study.ARMS:
            selected=[(c,c['frozen_choices'][arm])for c in complete]
            regrets=[c['oracle_utility']-c['utilities'][a]for c,a in selected]
            reachable_regrets=[c['reachable_oracle_utility']-c['utilities'][a] for c,a in selected]
            # Every deterministic frozen policy must choose a lower-ID
            # representative for any observationally equivalent group.
            assert all(any(a==min(g)for g in c['descriptor_groups'])for c,a in selected)
            metrics=[c['receipts'][a]['witness']['metrics']for c,a in selected]
            per_arm[arm]={'all_choice_counts':counts(c['frozen_choices'][arm]for c in cases),
                          'verified_choice_counts':counts(a for c,a in selected),'verified':len(selected),
                          'mean_selected_utility':mean([c['utilities'][a]for c,a in selected]),
                          'mean_selected_metrics':[mean([m[i]for m in metrics])for i in range(4)],
                          'mean_full_oracle_regret':mean(regrets),'positive_full_oracle_regret':sum(g>EPS for g in regrets),
                          'mean_reachable_oracle_regret':mean(reachable_regrets),'positive_reachable_oracle_regret':sum(g>EPS for g in reachable_regrets),
                          'full_oracle_optimal_count':sum(g<=EPS for g in regrets),
                          'reachable_oracle_optimal_count':sum(g<=EPS for g in reachable_regrets),
                          'max_full_oracle_regret':max(regrets,default=None)}
        fixed_actions={}
        for action in range(6):
            metrics=[c['receipts'][action]['witness']['metrics']for c in complete]
            fixed_actions[str(action)]={'mean_utility':mean([c['utilities'][action]for c in complete]),
                                       'mean_metrics':[mean([m[i]for m in metrics])for i in range(4)],
                                       'verified_stopped':sum(m[3]==1 for m in metrics),
                                       'oracle_optimal_count':sum(action in c['oracle_action_ids']for c in complete)}
        oracle=[c['oracle_action_ids'][0]for c in complete]
        reachable=[c['reachable_oracle_action_ids'][0]for c in complete]
        # Directional descriptor collision patterns.
        group_patterns=counts(','.join(map(str,g)) for c in cases for g in c['descriptor_groups'] if len(g)>1)
        conflicting_patterns=counts(','.join(map(str,g)) for c in complete for g in c['conflicting_groups'])
        # Check mechanistic relation for stale selective action 4 under this
        # <=16-record fixture. It only rewrites old-incomplete records. A
        # current incomplete marked old complete is untouched, independent
        # of model confidence.
        stale_stops=sum(c['receipts'][4]['witness']['metrics'][3]==1 for c in complete)
        assert all((c['receipts'][4]['witness']['metrics'][3]==1)==(c['stale_false_complete']>0)for c in complete)
        return {'cases':len(cases),'all_six_verified_cases':len(complete),'available_status_receipts':available_status,
                'duplicate_feature_cases':len(duplicate),'duplicate_feature_verified_cases':sum(c['all_six_verified']for c in duplicate),
                'conflicting_verified_cases':len(conflict),'stopped_conflicting_verified_cases':sum(bool(c['stopped_conflicting_groups'])for c in complete),
                'descriptor_duplicate_patterns':group_patterns,'descriptor_conflict_patterns':conflicting_patterns,
                'unavoidable_tie_regret_cases':len(tie_loss),'mean_tie_regret_floor':mean([c['tie_regret_floor']for c in complete]),
                'tie_regret_cases':[{'id':c['id'],'age':c['age'],'groups':c['descriptor_groups'],'best':c['oracle_action_ids'],
                                     'reachable':c['reachable_oracle_action_ids'],'loss':c['tie_regret_floor']}for c in tie_loss],
                'oracle_mean_utility':mean([c['oracle_utility']for c in complete]),
                'reachable_oracle_mean_utility':mean([c['reachable_oracle_utility']for c in complete]),
                'full_oracle_low_id_choice_counts':counts(oracle),'reachable_oracle_low_id_choice_counts':counts(reachable),
                'all_fixed_actions_outcome_diagnostic':fixed_actions,'arms':per_arm,
                'all_trained_and_heuristic_action_agree':sum(len({c['frozen_choices'][a]for a in study.ARMS if a!='untrained'})==1 for c in cases),
                'verified_stale_selective_stops':stale_stops,
                'verified_stale_false_complete_cases':sum(c['stale_false_complete']>0 for c in complete),
                'direct_rewrite_budget_qualification':{'all_verified_action2_complete':all(c['receipts'][2]['witness']['metrics'][0]==1 and c['receipts'][2]['witness']['metrics'][3]==0 for c in complete),
                                                       'all_verified_action3_complete':all(c['receipts'][3]['witness']['metrics'][0]==1 and c['receipts'][3]['witness']['metrics'][3]==0 for c in complete)}}
    return {'scope':'post-hoc frozen target-test counterfactual diagnostic only, fresh owned Linux file effects, no new holdout, training/selection/tuning/promotion',
            'schema':study.SCHEMA,'original_phase_commitment':commitment,
            'original_file_sha256':before,'original_files_unchanged':True,
            'source_holdout_not_reexecuted':True,
            'selected_receipt_parity':parity,'verified_independent_analytic_parity':analytical,
            'aggregate':aggregate(cases),'per_family':[{'family':f,**aggregate([c for c in cases if c['family']==f])}for f in range(2)],
            'cases':cases}

if __name__=='__main__':
    p=argparse.ArgumentParser();p.add_argument('root',type=pathlib.Path);a=p.parse_args()
    print(json.dumps(report(a.root.resolve()),sort_keys=True,indent=2,allow_nan=False))
