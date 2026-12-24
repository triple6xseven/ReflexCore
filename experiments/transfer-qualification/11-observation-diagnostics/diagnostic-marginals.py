#!/usr/bin/env python3
"""Read only existing labels and post-hoc diagnostics. No fit or new effects."""
import collections,json,pathlib,struct,sys
def f32(x):return struct.unpack('<f',struct.pack('<f',x))[0]
def utility(m):
    p,t,r,s=m
    return p-(t+r)/4-s
def mean(v):return sum(v)/len(v) if v else None
root=pathlib.Path(sys.argv[1])
prior=json.loads((root/'result-4'/'training-and-holdout-observations.json').read_text())
d=json.loads(pathlib.Path(sys.argv[2]).read_text())
training={}
for panel in ('source_train','target_adapt'):
    groups=collections.defaultdict(list)
    for f in prior['families']:
        for ep in f[panel]:groups[ep['chosen_id']].append(ep['witness'])
    stats={}
    for i,rs in sorted(groups.items()):
        m=[r['metrics']for r in rs if r['status']=='Verified']
        stats[str(i)]={'total':len(rs),'verified':len(m),'unknown':sum(r['status']=='Unknown' for r in rs),
                       'interrupted':sum(r['status']=='Interrupted' for r in rs),'mean_utility':mean([utility(x)for x in m]),
                       'mean_metrics':[mean([row[k]for row in m])for k in range(4)],
                       'verified_stopped':sum(x[3]==1 for x in m)}
    training[panel]=stats
obs={o['id']:o for f in prior['families']for o in f['target_test']}
def heuristic(c):
    _,_,_,fresh,eff,dem,cov,uncert=(f32(x)for x in c['features'])
    return cov+fresh-eff-dem-uncert
all_match=0
old_all_incomplete=0;id2_due_all_old_incomplete=0
selective_score_wins=0;strict_id4_vs2_on_stale_false_complete=0
examples=[]
for c in d['cases']:
    o=obs[c['id']]
    by_id={x['id']:x for x in o['candidates']}
    scores={i:heuristic(x)for i,x in by_id.items()}
    chosen=max(scores,key=lambda i:(scores[i],-i))
    assert chosen==c['frozen_choices']['heuristic']
    all_match+=1
    old_all_incomplete+=int(c['old_incomplete']==c['record_count'])
    id2_due_all_old_incomplete+=int(chosen==2 and c['old_incomplete']==c['record_count'])
    selective_score_wins+=int(scores[4]>scores[2])
    strict_id4_vs2_on_stale_false_complete+=int(c['all_six_verified'] and c['stale_false_complete']>0 and scores[4]>scores[2])
    if c['all_six_verified'] and c['stale_false_complete']>0:
        a=c['frozen_choices']['heuristic']
        examples.append({'id':c['id'],'age':c['age'],'record_count':c['record_count'],'old_incomplete':c['old_incomplete'],
                         'current_incomplete':c['current_incomplete'],'stale_false_complete':c['stale_false_complete'],
                         'heuristic_id':a,'features_id2':by_id[2]['features'],'features_id4':by_id[4]['features'],
                         'score_id2':scores[2],'score_id4':scores[4],
                         'actual_id2':c['receipts'][2]['witness']['metrics'],'actual_id4':c['receipts'][4]['witness']['metrics'],
                         'oracle_regret':c['oracle_utility']-c['utilities'][a]})
examples.sort(key=lambda c:(-c['oracle_regret'],c['id']))
print(json.dumps({'scope':'post-hoc existing labels and heuristic rank check; no new fit or outcomes',
                  'training_action_marginals':training,'heuristic_rank_check':{'matches':all_match,'old_all_incomplete':old_all_incomplete,
                  'id2_due_all_old_incomplete':id2_due_all_old_incomplete,'id4_score_gt_id2':selective_score_wins,
                  'id4_score_gt_id2_on_verified_stale_false_complete':strict_id4_vs2_on_stale_false_complete},
                  'highest_regret_examples':examples[:3]},sort_keys=True,indent=2))
