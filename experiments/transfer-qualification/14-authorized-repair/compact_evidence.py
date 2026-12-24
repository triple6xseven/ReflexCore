"""Reproduce the compact (lossless row table) public evidence from full outputs."""
import argparse, hashlib, json
from pathlib import Path
from study import save,digest
def main():
 p=argparse.ArgumentParser();p.add_argument('run',type=Path);p.add_argument('output',type=Path);a=p.parse_args()
 a.output.mkdir(exist_ok=True)
 rows=json.loads((a.run/'verified-and-refused-rows.json').read_bytes())
 manifest=json.loads((a.run/'frozen-manifest.json').read_bytes())
 report=json.loads((a.run/'report.json').read_bytes())
 assert digest(rows)==report['rows_sha256']
 by_id={m['id']:digest(m) for m in manifest['cases']}
 assert all(by_id[r['id']]==r['case_sha256'] for r in rows)
 # Retain exact fields including null, false and every terminal row.
 keys=sorted(set().union(*(set(r) for r in rows)))
 assert all(set(r)==set(keys) for r in rows)
 table={'columns':keys,'rows':[[r[k] for k in keys] for r in rows]}
 assert [dict(zip(keys,row)) for row in table['rows']]==rows
 save(a.output/'rows-table.json',table)
 ev=report['evaluation']
 sub={}
 for name,groups in ev['subgroups'].items():
  values=list(groups.values()) if isinstance(groups,dict) else groups
  sub[name]=[{k:v for k,v in g.items() if k!='comparisons'} for g in values]
 selected={k:v for k,v in ev.items() if k not in ('subgroups','negative_outcomes')}
 selected['negative_outcome_count']=len(ev['negative_outcomes'])
 selected['negative_outcomes_note']='All terminal/negative rows retained in the lossless rows table; regenerate full evaluator report for redundant diagnostic list.'
 selected['subgroups']=sub
 save(a.output/'summary.json',{'commitment':report['commitment'],'full_rows_sha256':digest(rows),'full_report_sha256':digest(report),'evaluation':selected})
 save(a.output/'full-output-sha256.json',{f.name:hashlib.sha256(f.read_bytes()).hexdigest() for f in sorted(a.run.glob('*.json'))})
if __name__=='__main__':main()
