"""One-command compact independent check. Inputs are unchanged public Study 31 artifacts."""
import argparse,hashlib,json
from pathlib import Path
from audit import lines,load,paired,req
from fitted_check import run


def check(fr,fw,sd,sw,proof,raw=None):
    rows={}; out={}; freeze=json.loads((proof/'inputs.json').read_text())
    for d,r,w in [('file',fr,fw),('sql',sd,sw)]:
        req(hashlib.sha256(r.read_bytes()).hexdigest()==freeze[d])
        rows[d],out[d]=load(r,w,common=d=='file')
    dec=json.loads((proof/'decisions.json').read_text())
    report=json.loads((proof/'report.json').read_text())
    for d in rows:
        es=[r for r in rows[d] if r['split']=='eval']; ds={e['id']:e['choices'] for e in dec[d]}
        req(len(ds)==len(dec[d]) and set(ds)==set(r['id'] for r in es))
        choices=lambda k: [ds[r['id']][k] for r in es]
        vals={}
        for k,r in report[d]['conservative_warm_comparisons'].items():
            c=paired(es,choices('warm_conservative'),choices(k)); interval=[c['lower'],c['upper']]
            req(max(abs(a-b) for a,b in zip(interval,r['paired_identification_bounds']))<1e-12)
            vals[k]={'identification_interval':interval,'uncertain_disagreements':c['uncertain_disagreements']}
        out[d]['independent_comparisons']=vals
    if raw:
        source,rawout=load(raw,fw,common=False); out['file']['raw_gate_mismatches']={s:v['latest_gate_mismatches'] for s,v in rawout.items()}
        for s,c in zip(source,rows['file']):
            req(s['id']==c['id'] and s['features']==c['features'])
            if s['admissible']==c['admissible']:req(s==c)
            else:
                req(s['admissible'] and not c['admissible'] and c['refresh_cost']==s['baseline_cost']
                    and c['refresh_completed']==s['baseline_completed'])
    out['fit_and_decisions']=run(rows,proof)
    return out


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for k in ('common_file','file_witness','sql_cases','sql_receipts','policy_proof'):p.add_argument(k,type=Path)
    p.add_argument('--before-common-gate',type=Path)
    a=p.parse_args()
    print(json.dumps(check(a.common_file,a.file_witness,a.sql_cases,a.sql_receipts,a.policy_proof,a.before_common_gate),sort_keys=True,indent=2))
