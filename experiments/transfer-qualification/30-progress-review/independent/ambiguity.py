"""Generated challenge only. No IO outside this directory, training or game inputs.

Each named family is an explicit pair of physical histories. Assessments evaluate
known acquisition/verification constraints, not a population frequency. See README.
"""
from collections import defaultdict, Counter
from hashlib import sha256
import json

def canonical(x):return json.dumps(x,sort_keys=True,separators=(',',':'),allow_nan=False)
def sig(x):return sha256(canonical(x).encode()).hexdigest()
CUTOFF=400
MEASURE='manifest_membership/v1'
def fr(i, value=1, **change):
    row=dict(seq=i, captured_ms=i*200, available_ms=i*200, run_id='r',session_id='s',generation=1,goal_id='g', metric=MEASURE,
             status='verified',completed=value,total=3,provenance='independent_readback')
    return dict(row,**change)
def prefix(): return [fr(i) for i in range(3)]
def known(rows,cutoff=CUTOFF):
    # No forward fill, sort-by-capture, deduplication, or time travel. Identity
    # values are for equality in this fixture, not model features or labels.
    return [dict(f) for f in rows if f['available_ms']<=cutoff and f['captured_ms']<=cutoff]
def norm(rows):
    seen={k:{} for k in ('run_id','session_id','generation','goal_id')}; out=[]
    for r in rows:
        f=dict(r)
        for k,m in seen.items():
            v=f[k]
            if v not in m:m[v]=len(m)
            f[k]=m[v]
        out.append(f)
    return out

def make():
    # Final authority/receipts are an evaluator-only field, never an input.
    # `success` and `failed` here are terminal readbacks on two constructed worlds,
    # not automatically an effect attributable to any one pending dispatch.
    result=[]
    def twins(name,a,b,w_a,w_b):
        for rows,terminal,reason in ((a,'success',w_a),(b,'failed',w_b)):
            result.append(dict(family=name,rows=rows,terminal=terminal,reason=reason))
    p=prefix()
    twins('pending-settlement',p+[fr(3,3)],p+[fr(3,1,status='failed')],
          'accepted copy settled after the decision','accepted copy failed after the decision')
    twins('invisible-between-samples',p,p,'target read back correct between samples, reset before next poll',
          'target never reached between polls; verified failure after timeout')
    delayed=[fr(0),fr(1,available_ms=430),fr(2)]
    twins('arrival-after-cutoff',[delayed[0],dict(delayed[1],completed=2),delayed[2]],delayed,
          'gain observation was delivered late; final success outside window','unchanged observation was delivered late; final timeout')
    missing=[fr(0),fr(1,None,status='unknown'),fr(2)]
    twins('partial-acquisition',missing,missing,'job settled during an unavailable sample; final readback later',
          'job did not settle during an unavailable sample; final readback later')
    sparse=[fr(0),fr(2)]
    twins('missing-sequence',sparse,sparse,'completion in unobserved span','no completion in unobserved span')
    mixed=[fr(0),fr(1),fr(2,session_id='other',generation=2)]
    twins('scope-changed',mixed,mixed,'originating job succeeded independently of replacement task',
          'originating job failed independently of replacement task')
    repeated=[fr(0),fr(1),dict(fr(1),available_ms=400)]
    twins('retransmitted-sample',repeated,repeated,'origin action settled after last fresh capture',
          'origin action failed after last fresh capture')
    twins('aggregation-alias',p,p,'named required member B replaced A at the same count; independent named predicate passed',
          'member A alone remained present; independent named predicate failed')
    twins('idempotent-no-change',p,p,'read-only check of existing exact bytes succeeded',
          'read-only check of same-size but incorrect bytes failed')
    stopped=p+[fr(3,3)]
    # Same disposition at cutoff even when separately evaluated eventual outcomes differ.
    twins('cancelled-unknown-effect',[dict(f,status='cancelled') if f['seq']==2 else f for f in stopped],
          [dict(f,status='cancelled') if f['seq']==2 else f for f in p],
          'a prior effect had already committed at cancellation','prior effect never committed')
    return result

def summary():
    rows=make(); grouped=defaultdict(list); byfamily=defaultdict(list)
    for c in rows:
        projected=norm(known(c['rows'])); grouped[sig(projected)].append(c['terminal']);byfamily[c['family']].append((projected,c['terminal']))
        assert norm(known([{**r,'session_id':'anonymous/'+r['session_id'],'run_id':'renamed/'+r['run_id']} for r in c['rows']]))==projected
    for name,pair in byfamily.items(): assert len(pair)==2 and pair[0][0]==pair[1][0] and pair[0][1]!=pair[1][1],name
    # Best possible deterministic (even memorized per-view) prediction on this
    # balanced construction, with unconditional decisions and 0/1 error.
    correct_bound=sum(max(Counter(labels).values()) for labels in grouped.values())
    assert correct_bound==len(rows)//2
    # A late-arriving discriminating frame and case names are brilliant, invalid predictors.
    late=[x for x in rows if x['family']=='arrival-after-cutoff']; assert len(late)==2
    assert known(late[0]['rows'])==known(late[1]['rows']) and late[0]['rows']!=late[1]['rows']
    controls=[fr(0),fr(1),fr(2)]; assert len(known(controls))==3
    controls[1]=dict(controls[1],captured_ms=401);assert len(known(controls))==2
    # Changing family names or postdecision history cannot manufacture a new predecision view.
    for c in rows:
        assert sig(norm(known(c['rows'])))==sig(norm(known(c['rows']+[fr(200,2,status='failed')])) )
    return dict(schema='generated-progress-ambiguity/v1',families=len(byfamily),worlds=len(rows),unique_predecision_views=len(grouped),
                forced_binary_correct_upper_bound=correct_bound,forced_binary_total=len(rows),
                claims=['information boundary on constructed balanced twins only','not a prevalence estimate, model or live UI/game result'],
                fixture_sha256=sig(rows))
if __name__=='__main__':print(json.dumps(summary(),indent=2))
