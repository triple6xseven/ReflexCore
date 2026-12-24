"""Lossless compact tables and exact output hashes, no private paths or binary weights."""
from pathlib import Path
import argparse,hashlib,json
from experiment import save,digest
def main():
 p=argparse.ArgumentParser();p.add_argument('run',type=Path);p.add_argument('out',type=Path);a=p.parse_args()
 a.out.mkdir(exist_ok=True)
 filenames=['train-trials.json','holdout-rows.json','diagnostic-orders.json']
 for fn in filenames:
  rows=json.loads((a.run/fn).read_bytes());keys=sorted(set().union(*(set(r) for r in rows)))
  assert all(set(r)==set(keys) for r in rows)
  table={'columns':keys,'rows':[[r[k] for k in keys] for r in rows]}
  assert [dict(zip(keys,row)) for row in table['rows']]==rows
  save(a.out/('compact-'+fn),table)
 for fn in ['training.json','report.json','frozen-choices.json','observed-priors.json']:
  (a.out/fn).write_bytes((a.run/fn).read_bytes())
 save(a.out/'full-output-sha256.json',{f.name:hashlib.sha256(f.read_bytes()).hexdigest() for f in sorted(a.run.glob('*.json'))})
if __name__=='__main__':main()
