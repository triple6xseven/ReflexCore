"""Run extracted Rust control on independently generated physical files."""
from pathlib import Path
import tempfile, subprocess, os, json, sys
exe=Path(sys.argv[1]).resolve(); outputs=[]
for case in ['duplicates','fallback','replan','double','after_verified','invalid']:
    with tempfile.TemporaryDirectory(prefix='reflex-handoff-control-') as name:
        p=Path(name)
        (p/'a.bin').write_bytes(b'first!')
        (p/'b.bin').write_bytes(b'second' if case=='fallback' else b'first!')
        (p/'largest.bin').write_bytes(b'longer payload for independently verified largest file')
        if case=='after_verified': (p/'empty.bin').write_bytes(b'')
        r=subprocess.run([exe],env={**os.environ,'FIXTURE':name,'CASE':case},capture_output=True,text=True,timeout=10)
        if case in ['double','invalid']:
            assert r.returncode!=0 and not r.stdout
            assert ('folder changed again' if case=='double' else 'model selected an inapplicable') in r.stderr
            outputs.append({'case':case,'terminal':'refused','published':False});continue
        assert r.returncode==0,(case,r.stderr)
        receipt=json.loads(r.stdout)
        # Reopen all fixture bytes independently, not using planner result or metadata.
        data={x.name:x.read_bytes() for x in p.iterdir()}
        expected_groups=sorted([sorted([n for n,bytes_ in data.items() if bytes_==value]) for value in set(data.values()) if value and sum(b==value for b in data.values())>1])
        results={f['tool']:f['groups'] for f in receipt['results']}
        assert results['find_duplicate_content']==expected_groups,(case,results,expected_groups)
        if case in ('fallback','replan'):
            expected_largest=[[n] for n in sorted(data) if len(data[n])==max(map(len,data.values()))]
            assert results['find_largest']==expected_largest and not expected_groups
        elif case=='after_verified':
            assert results['find_empty']==[[n] for n in sorted(data) if not data[n]]
            assert 'find_largest' not in results
        else: assert 'find_largest' not in results and expected_groups
        trace=receipt['decision_trace']
        if case=='replan':
            assert trace[0]=={'files':3,'generation':1,'outcome':'superseded'}
            assert [x['generation'] for x in trace[1:]]==[2,2]
        if case=='after_verified':
            assert [x['outcome'] for x in trace]==['verified','superseded','verified','verified']
            assert [x['generation'] for x in trace]==[1,1,2,2]
            assert trace[2]['observations_used']==0
        if case!='after_verified': assert all(m['eligible_count']==1 for m in receipt['model_requests'])
        outputs.append({'case':case,'terminal':'verified_fixture','independent_reopen':True,
            'trace':trace,'eligible_counts':[m['eligible_count'] for m in receipt['model_requests']],
            'results':[{'tool':f['tool'],'group_count':len(f['groups'])} for f in receipt['results']]})
print(json.dumps({'scope':'exact_source_extraction_posix_pins_scripted_model','native_windows':False,'learned_choice':False,'cases':outputs},indent=2))
