"""Independent recomputation of admitted/refused and admitted classifications on BOTH real-effect fixture panels.
Usage: python -B recheck_reports.py owned-file-receipts.json sqlite-frames.jsonl cross_adapter.json
No repository changes. Does not verify provenance of arbitrary, non-fixture data.
"""
import collections,json,sys
from pathlib import Path

def observations(fr,domain):
    n=len(fr)
    stamps=[r['tick_ms'] for r in fr]; counts=[r.get('completed') for r in fr]
    seq=[r['seq'] for r in fr]
    window,gap=((400,500) if domain=='file' else (300,150))
    if n<3 or any(r['status']!='verified' or r['provenance']!='independent_readback' for r in fr) or seq!=list(range(seq[0],seq[0]+n)):
        return None
    if any(b<=a or b-a>gap for a,b in zip(stamps,stamps[1:])) or any(n is None or n<0 or n>r['total'] for n,r in zip(counts,fr)):return None
    if len({(r['run_id'],r['session_id'],r['goal_id'],r['generation'],r['total']) for r in fr})!=1:return None
    t0=stamps[0]; ever=False
    for i,(before,after) in enumerate(zip(counts,counts[1:]),start=1):
        if after<before:return 'regressed'
        if after>before:t0=stamps[i];ever=True
    if domain=='file' and any(a['member_mask']!=b['member_mask'] and a['completed']==b['completed'] for a,b in zip(fr,fr[1:])):return 'changed_without_gain'
    if counts[-1]==fr[-1]['total']:return 'complete_observed'
    if stamps[-1]-t0>=window:return 'observed_plateau'
    return 'advancing' if ever else 'short_or_unanchored'

def check(a,b,c):
    out=json.loads(Path(c).read_text()); files=json.loads(Path(a).read_text());sql=collections.defaultdict(list)
    for ln in Path(b).read_text().splitlines():
        r=json.loads(ln);sql[r['task']].append(r)
    assert len(files['rows'])==15 and len(sql)==96
    assert len({(r['scenario'],r['strategy']) for r in files['rows']})==15
    assert len(out['files'])==out['file_count']==15 and len(out['sql'])==out['sql_count']==96
    public_files={(r['scenario'],r['strategy']):r for r in out['files']}; public_sql={r['fixture_case']:r for r in out['sql']}
    ctr=collections.Counter()
    def one(dom,fr,row,key):
        want=observations(fr,dom); section=row[key]
        if 'refusal' in section: assert 'review' not in section; got=None
        else: got=section['review']['observation'];assert section['review']['kind']=='independent'
        assert got==want,(dom,key,want,got,section)
        ctr[dom,got or 'refused']+=1
    for r in files['rows']:
        fr=r['observations'];o=public_files[r['scenario'],r['strategy']];one('file',fr[:3],o,'first_three');one('file',fr,o,'final')
    for key,fr in sql.items():
        o=public_sql[key];one('sql',fr[:4],o,'first_four');one('sql',fr,o,'final')
    assert sum(ctr.values())==222
    return {f'{a}:{b}':v for (a,b),v in sorted(ctr.items())}
if __name__=='__main__':print(json.dumps(check(*sys.argv[1:]),sort_keys=True))
