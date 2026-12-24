"""Rebuild generated physical file trees; own independent hashes, coverage and charge reconstruction."""
import argparse,sys,importlib.util,tempfile,json,hashlib,collections
from pathlib import Path
sys.dont_write_bytecode=True
ROOTS=('work','archive','side')
CACHED='work/expected.bin'


def module_from(p):
    spec=importlib.util.spec_from_file_location('public_file_shapes_only',p);m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m);return m


def wire(obj):return json.dumps(obj,sort_keys=True,separators=(',',':'),allow_nan=False)
def sha(b):return hashlib.sha256(b).hexdigest()


def read_all(path,s):
    for k in ROOTS:(path/k).mkdir(parents=True)
    for name,payload in s['files'].items():(path/name).write_bytes(payload)
    live={}
    for d in ROOTS:
        for p in (path/d).iterdir():
            data=p.read_bytes()
            live[f'{d}/{p.name}']=(p.stat().st_size,sha(data))
    return live


def expected(live,s):
    candidates={k for k,(n,h) in live.items() if n==s['size'] and h==s['expected_sha']}
    known={CACHED}
    for d in ROOTS:
        if d not in s['denied_dirs']:
            p=sorted(k for k in live if k.split('/')[0]==d); known.update(p[:s['partial'].get(d,len(p))])
    known-=s['denied_entries']
    accessible=candidates & known
    def answer(mode,present,closed,unknown_exact=False):
        if mode=='exact_path':
            if unknown_exact:status='unknown'
            elif CACHED in present:status='match'
            elif CACHED in live:status='mismatch'
            else:status='missing_at_path'
            return {'status':status,'path':CACHED}
        if mode=='identity_exists' and present:return {'status':'present'}
        if mode=='unique_path' and len(present)>1:return {'status':'ambiguous'}
        if not closed:return {'status':'unknown'}
        if present:return {'status':'unique','path':next(iter(present))}
        return {'status':'absent'}
    closed=not any(s[x] for x in ('denied_dirs','denied_entries','partial'))
    exact=s['mode']=='exact_path'
    return {'state_sha':sha(wire([[k,v[1]] for k,v in sorted(live.items())]).encode()),
            'answer':answer(s['mode'],accessible,closed,CACHED in s['denied_entries']),
            'truth':answer(s['mode'],candidates,True),
            'visible_matches':sorted(accessible & {CACHED} if exact else accessible)}


def reconstruct_cost(live,s,variant):
    seen=set(); matches=set(); totals={k:0 for k in (
      'bytes_read','entries_examined','entries_returned','list_attempts','list_failures','list_incomplete',
      'open_attempts','open_failed','stat_attempts','stat_failed')}
    mode=s['mode']
    def inspect(k):
        if k in seen:return
        seen.add(k);totals['stat_attempts']+=1
        if k in s['denied_entries'] or k not in live:
            totals['stat_failed']+=1;return
        n,h=live[k]
        if n!=s['size']:return
        totals['open_attempts']+=1;totals['bytes_read']+=n
        if h==s['expected_sha']:matches.add(k)
    def decisive():
        return mode=='identity_exists' and len(matches)>0 or mode=='unique_path' and len(matches)>1
    def paths(d):
        totals['list_attempts']+=1
        if d in s['denied_dirs']:
            totals['list_failures']+=1;return []
        allnames=sorted(k for k in live if k.startswith(d+'/'))
        totals['entries_examined']+=len(allnames)
        if d in s['partial']:
            totals['list_incomplete']+=1;allnames=allnames[:s['partial'][d]]
        totals['entries_returned']+=len(allnames);return allnames
    if mode=='exact_path':
        if variant=='full':
            for d in ROOTS:paths(d)
        inspect(CACHED)
    else:
        if variant=='targeted':inspect(CACHED)
        if not (variant=='targeted' and decisive()):
            done=False
            for d in ROOTS:
                if done:break
                for p in paths(d):
                    inspect(p)
                    if variant!='full' and decisive():
                        done=True;break
            if not done:inspect(CACHED)
    return dict(counters=totals,witnesses=sorted(matches))


def run(module,raw,fair):
    source=module_from(module)
    rows=[json.loads(line) for line in raw.read_text().splitlines()]
    fairness={x['id']:x for x in (json.loads(l) for l in fair.read_text().splitlines())}
    assert len(rows)==len(fairness)==288
    out={'cases':0,'facts':collections.Counter(),'semantic_differences_old_cache':0,
         'false_conclusion_old_cache':0,'old_unknown_claims':0,'by_mode':{},'ids':set()}
    for i,r in enumerate(rows):
        s=source.spec_for(i)
        assert r['id']==f'file-query:{i}' and r['id'] not in out['ids'] and r['seed']==s['seed']
        out['ids'].add(r['id'])
        assert r['mode']==s['mode'] and r['expected_size']==s['size'] and r['scenario']==s['scenario']
        with tempfile.TemporaryDirectory(prefix='voi32-file-check-') as td:
            physical=read_all(Path(td),s)
            exp=expected(physical,s)
            assert exp==r['expected']==fairness[r['id']]['expected'],(i,r['expected'],exp)
            variant={'full':r['full'],'targeted':r['targeted'],'scan_first':fairness[r['id']]['scan_first']}
            mode=out['by_mode'].setdefault(s['mode'],dict((v,collections.Counter()) for v in variant))
            for v,receipt in variant.items():
                answer=receipt['answer'];assert answer==exp['answer']
                c=reconstruct_cost(physical,s,v)
                assert all(receipt[k]==value for k,value in c.items()),(i,v,c,receipt)
                mode[v].update(c['counters'])
            old=r['no_read_answer'];out['semantic_differences_old_cache']+=old!=exp['answer']
            out['false_conclusion_old_cache']+=old!=exp['truth']
            out['old_unknown_claims']+=old['status']!='unknown' and exp['answer']['status']=='unknown'
            out['facts'][exp['answer']['status']]+=1;out['cases']+=1
    out.pop('ids');return out


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('fixture',type=Path);p.add_argument('raw',type=Path);p.add_argument('fair',type=Path);a=p.parse_args()
    print(json.dumps(run(a.fixture,a.raw,a.fair),sort_keys=True,indent=2))
