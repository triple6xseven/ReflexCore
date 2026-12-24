"""Diagnostic only: retrospective accounting on old study 21, never calibrate a threshold here."""
import argparse, hashlib, json
from pathlib import Path
from selection_audit import check, hash_data
def main():
    p=argparse.ArgumentParser();p.add_argument('compact',type=Path);args=p.parse_args()
    d=args.compact; meta=json.loads((d/'full-output-sha256.json').read_bytes())
    def pin(name,raw):
        if hashlib.sha256(raw).hexdigest()!=meta[name]:raise ValueError(name)
    raw=(d/'frozen-choices.json').read_bytes();pin('frozen-choices.json',raw);choices=json.loads(raw)
    tab=json.loads((d/'compact-holdout-receipts.json').read_bytes())
    rows=[dict(zip(tab['columns'],r,strict=True)) for r in tab['rows']]
    pin('holdout-receipts.json',(json.dumps(rows,sort_keys=True,separators=(',',':'))+'\n').encode())
    expected={i:('file' if i<22000 else 'sqlite') for i in [*range(21000,21024),*range(23000,23024)]}
    if set(expected)!=set(map(int,choices)):raise ValueError('incomplete panel')
    rs=[dict(id=r['id'],adapter={'source_holdout':'file','target_holdout':'sqlite'}[r['split']],order=r['order'],status=r['status'],safe=r['safety'],value=r['utility']) for r in rows]
    print(json.dumps({arm:account(choices,rs,expected,arm) for arm in ['all-model','all-baseline']},indent=2,sort_keys=True))
def account(choices,rs,expected,arm):
    # Constant diagnostic gates; do not imply observed network confidence.
    frozen={'threshold':.5 if arm=='all-model' else None,'cases':[]}
    for i,adapter in expected.items():
        p=choices[str(i)];b,m=p['weight'],p['warm_replay_equal']
        frozen['cases'].append(dict(id=i,adapter=adapter,baseline=b,model=m,advantage=1,chosen=m if arm=='all-model' else b))
    return check(frozen,hash_data(frozen),expected,rs)
if __name__=='__main__':main()
