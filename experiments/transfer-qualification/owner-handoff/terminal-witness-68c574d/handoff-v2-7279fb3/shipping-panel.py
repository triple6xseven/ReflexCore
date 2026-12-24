"""Independent matcher: cases generated separately for exact-source control and reference.
Pin oracle: physical byte reopen; no receipt/plan used to compute expected answers."""
import os, json, subprocess, tempfile,sys
from pathlib import Path
C='Find exact duplicates. If none are found, show the largest files.'
M='Find empty files and exact duplicates.'
T='Find empty files and exact duplicates and largest files.'
D='find_duplicate_content'; E='find_empty'; L='find_largest'
# expected tuple = accepted, sessions attempted, model requests submitted, completed selections (including superseded)
cases=[]
def case(name,goal,distinct,opts,base,ref): cases.append((name,goal,distinct,opts,base,ref))
case('equal',C,False,{},(1,1,1,1),(1,0,0,1))
case('same_size_unequal',C,True,{},(1,1,2,2),(1,0,0,2))
case('equal_model_unavailable',C,False,{'UNAVAILABLE':'1'},(0,1,0,0),(1,0,0,1))
case('fallback_model_unavailable',C,True,{'UNAVAILABLE':'1'},(0,1,0,0),(1,0,0,2))
for preferred in (D,E):
    case('mixed_'+preferred,M,False,{'PREFERRED':preferred},(1,1,2,2),(1,1,1,2))
case('mixed_model_unavailable',M,False,{'UNAVAILABLE':'1'},(0,1,0,0),(0,1,0,0))
case('pre_dispatch_inventory_change',C,False,{'MUTATE':'1'},(1,1,3,3),(1,0,0,3))
case('second_change_aborts',C,False,{'MUTATE':'1,2'},(0,1,2,2),(0,0,0,2))
case('replan_after_verified',M,False,{'MUTATE':'2'},(1,1,4,4),(1,1,2,4))
case('over_budget_three_tools',T,False,{'MUTATE':'3'},(0,1,5,5),(0,1,4,5))
case('illegal_multitool_choice',M,False,{'BAD_CHOICE':'1'},(0,1,1,1),(0,1,1,1))
for phase in ('enter','selected','refresh','inspect','final_check','final_inventory_return'):
    is_start=phase=='enter'
    # Minimal known control fault: late stop at return from final snapshot leaks success.
    case('stop_'+phase,C,False,{'STOP_AT':phase+':1'},
       (int(phase=='final_inventory_return'),1,int(not is_start),int(not is_start)),
       (0,0,0,int(not is_start)))
case('stop_before_model_submission',M,False,{'STOP_AT':'model_submit:1'},(0,1,0,0),(0,1,0,0))
case('stop_on_model_completion',M,False,{'STOP_AT':'model_reply:1'},(0,1,1,0),(0,1,1,0))
case('stop_inside_byte_verification',C,False,{'STOP_AT':'byte_verify:1'},(0,1,1,1),(0,0,0,1))
case('stop_after_inspection_before_resample',C,False,{'STOP_AT':'post_observe:1'},(0,1,1,1),(0,0,0,1))
# Independent verifier (full bytes and sizes). Sort names/groups to ignore traversal order.
def expected(folder,goal):
    rows={p.name:p.read_bytes() for p in folder.iterdir()}
    dups=sorted(sorted(n for n,v in rows.items() if v==value) for value in set(rows.values()) if value and list(rows.values()).count(value)>1)
    largest=[[n] for n,v in sorted(rows.items()) if len(v)==max(map(len,rows.values()))]
    empty=[[n] for n,v in sorted(rows.items()) if not len(v)]
    if goal==C:return {D:dups} if dups else {D:dups,L:largest}
    return ({E:empty,D:dups} if goal==M else {E:empty,D:dups,L:largest})
def run(target,n,goal,distinct,opt,exp):
    with tempfile.TemporaryDirectory() as home:
        p=Path(home)
        for f,b in [('a.bin',b'first!'),('b.bin',b'second' if distinct else b'first!'),('large.bin',b'largest bytes'),('tied.bin',b'other content'),('empty.bin',b'')]: (p/f).write_bytes(b)
        proc=subprocess.run([target],capture_output=True,text=True,timeout=10,env={**os.environ,'FIXTURE':home,'BRIEF':goal,'CASE':n,**opt})
        out=proc.stdout
        logged=proc.stderr.splitlines()
        observed=(int(proc.returncode==0),logged.count('SESSION'),logged.count('MODEL_CALL'),sum(x.startswith('HOOK:selected:') for x in logged))
        assert tuple(exp)==observed,(n,str(target),exp,observed,out,proc.stderr)
        if not observed[0]:
            assert out=='',(n,out)
            if 'over_budget' in n: assert 'incomplete folder inspection' in proc.stderr
            if 'second_change' in n:assert 'changed again' in proc.stderr
            if 'illegal' in n:assert 'inapplicable' in proc.stderr
            return dict(observed=observed,verified=False)
        receipt=json.loads(out)
        if target.name=="shipping":
            assert receipt['schema']=="reflexcore.folder.inspection.v2"
            decisions=receipt['decision_count'];calls=receipt['model_call_count']
            source='deterministic' if calls==0 else ('local_model' if calls==decisions else 'mixed')
            assert receipt['decision_source']==source and calls==observed[2]
            assert receipt['model']==('fixture-only' if calls else None)
            assert receipt['verification']=='pinned_inventory'
            trace=receipt['decision_trace']
            assert [v['ordinal'] for v in trace]==list(range(1,1+decisions))
            assert sum(v['source']=='local_model' for v in trace)==calls
            for v in trace:
                assert v['source']==('deterministic' if len(v['eligible_tools'])==1 else 'local_model')
                if v['outcome']=='verified':
                    assert v['tool'] in v['eligible_tools']
                else:
                    assert v['outcome']=='superseded' and not ({'tool','skill','result_groups'} & v.keys())
            raw=Path(os.environ['RAW_RECEIPTS']); raw.mkdir(exist_ok=True,parents=True); (raw/(n+'.json')).write_text(out)
        assert observed[2]==len(receipt['model_requests']) and observed[3]==receipt['decision_count']
        groups={f['tool']:sorted(sorted(g) for g in f['groups']) for f in receipt['results']}
        assert groups==expected(p,goal),(n,groups,expected(p,goal))
        trace=receipt['decision_trace']
        assert len(trace)==observed[3] and sum(t['outcome']=='verified' for t in trace)>=len(groups)
        if n.startswith('mixed_'): assert receipt['results'][0]['tool']==opt['PREFERRED']
        if n=='pre_dispatch_inventory_change':
            assert trace[0]['outcome']=='superseded' and not trace[0].get('skill')
            assert [x['generation'] for x in trace]==[1,2,2]
        if n=='replan_after_verified':
            assert [(x['generation'],x['outcome']) for x in trace]==[(1,'verified'),(1,'superseded'),(2,'verified'),(2,'verified')]
            assert trace[2]['observations_used']==0
        return dict(observed=observed,verified=True,groups={k:len(v) for k,v in groups.items()})
res={}
exes=[Path(x).resolve() for x in sys.argv[1:]]
assert len(exes)==2
for name,goal,distinct,opt,control,candidate in cases:
    res[name]=dict(zip(('original','shipping'),[run(tgt,name,goal,distinct,opt,exp) for tgt,exp in zip(exes,(control,candidate))]))
print(json.dumps({'matched_inputs':len(cases),'runs':len(cases)*2,'scope':'host POSIX files, scripted model, actual v2 candidate source with test probes, not native runtime/UI', 'cases':res},indent=2))
