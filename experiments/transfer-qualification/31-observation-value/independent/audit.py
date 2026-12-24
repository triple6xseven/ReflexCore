"""Study 31 independent fixture+decision verifier; standard library only."""
import argparse, hashlib, json, math
from collections import Counter
from pathlib import Path


def req(expr):
    if not expr:
        raise ValueError('invariant failed')


def exact(a,b):
    req(abs(a-b)<1e-12)


def unique(a):
    s=set(a)
    req(len(a)==len(s))
    return s


def arms(row,w,common=False):
    n=w.get('items') or w['header']['n']
    if 'items' in w:
        h=w['history']; req(len(h)==5)
        req(list(t for t,x in h)==sorted({t for t,x in h}))
        known=[(t,x) for t,x in h if x is not None]
        for t,x in known: req(unique(x)<=set(range(n)))
        req(all(set(x)<=set(y) for (_,x),(_,y) in zip(known,known[1:])))
        streak=0
        if h[-1][1] is not None:
            for _,x in reversed(h[:-1]):
                if x!=h[-1][1]: break
                streak+=1
        features=[len(known[-1][1])/n if known else 0,streak/4,
                  -known[-1][0]/20 if known else 1,w['plan_age']/64,
                  w['prior_refresh_count']/3,w['pre_scan_estimate']/1024,1-len(known)/5,n/12]
        # An authorized inventory is not proof of a latest truthful progress sample.
        right=w['authority']=='admitted'
        proposed=right and h[-1][1] is not None
        req(not row['admissible'] or right)
        if 'review_denied' in w['events']: req(w['scan_io']==0)
        if not right: req(w['scan_io']==0 and w['baseline_io']==w['refresh_io'])
        initial=unique(w['pre_verified'])
        for arm in ['baseline','refresh']:
            appended=unique(w[arm+'_writes']); req(not initial & appended and appended|initial<=set(range(n)))
            if w['authority'] in ('stopped','wrong_generation'): req(not appended)
            if w[arm+'_after'] is not None: req(unique(w[arm+'_after'])==appended|initial)
        outcomes=[w[k+'_after'] for k in ('baseline','refresh')]
        costs=[w[k+'_io']/1024 for k in ('baseline','refresh')]
        req(0<=w['scan_io']<=w['refresh_io'])
        if common and not proposed: outcomes[1]=outcomes[0]; costs[1]=costs[0]
        req(row['admissible']==(proposed if common else right))
        latest_eligible_mismatch=(row['admissible']!=proposed)
    else:
        h=w['header']; req(len(w['initial_sha256'])==2 and len(set(w['initial_sha256']))==1)
        hist=h['history']; req(1<=len(hist)<=4 and h['now']==hist[-1])
        streak=0
        for a,b in reversed(list(zip(hist,hist[1:]))):
            if a is None or b is None or a!=b:break
            streak+=1
        req(h['plateau']==streak)
        if any(x is not None for x in hist): req(h['last_verified']==[x for x in hist if x is not None][-1])
        features=[h['last_verified'] or 0,streak/3,min(1,h['age_obs']/4),h['age']/16,
                  h['prior']/2,(2+n)*h['cost_tier']/1024,hist.count(None)/len(hist),n/12]
        proposed=h['permission'] and not h['stopped'] and h['now'] is not None
        latest_eligible_mismatch=(row['admissible']!=proposed)
        outcomes=[]; costs=[]; before=[]
        for k in ('baseline','refresh'):
            v=w[k]; l=v['ledger']; inserts=unique(v['wrote'])
            req(v['admissible']==proposed and len(inserts)==l['inserts'])
            req(l['inventory_reads']==int(k=='refresh' and proposed))
            req(proposed or not inserts)
            before_set=v['verifier']['verified_ids']
            req((v['verifier']['status']=='readback')==(before_set is not None))
            if before_set is not None:
                after=unique(before_set); req(inserts<=after<=set(range(1,n+1)))
                before.append(after-inserts)
                exact(v['verifier']['completion'],len(after)/n)
            else: req(v['verifier']['completion'] is None)
            outcomes.append(before_set)
            costs.append((l['grant_checks']+l['lookups']+l['completed_checks']+2*l['inserts']+
                          l['commits']+h['cost_tier']*(2*l['inventory_reads']+l['inventory_rows']))/1024)
        if len(before)==2: req(before[0]==before[1])
    req(all(math.isfinite(x) and 0<=x<=1 for x in row['features']) and len(row['features'])==len(features)==8)
    for x,y in zip(row['features'],features): exact(x,y)
    req(row['verified']==all(x is not None for x in outcomes))
    for k,out,cost in zip(('baseline','refresh'),outcomes,costs):
        if out is not None: exact(row[k+'_completed'],len(out)/n)
        else: req(row[k+'_completed'] is None)
        req(cost>=0);exact(row[k+'_cost'],cost)
    return latest_eligible_mismatch


def lines(p):return [json.loads(x) for x in Path(p).read_text().splitlines()]


def load(rows_path,receipts_path,common=False):
    rows,w=lines(rows_path),lines(receipts_path)
    req(len(rows)==len(w)==320)
    ids=unique([r['id'] for r in rows]); byid={r['id']:r for r in w};req(len(byid)==len(w) and ids==set(byid))
    counts=Counter(r['split'] for r in rows);req(counts==dict(train=128,calibration=64,eval=128))
    summary={}
    for i,r in enumerate(rows):
        expect='train' if i<128 else 'calibration' if i<192 else 'eval'
        req(r['split']==expect)
        domain,decimal=r['id'].split(':'); val=int(decimal)
        req(val==(i if domain=='file' else i+0x31D220261224) and domain in ('file','sql'))
        mismatch=arms(r,byid[r['id']],common)
        s=summary.setdefault(expect,Counter());s['checked']+=1;s['admissible']+=r['admissible']
        s['joint_unavailable']+=not r['verified'];s['latest_gate_mismatches']+=mismatch
    return rows, summary


def paired(rows, A, B, multiplier=1):
    """Finite worst-case bounds for completion differences; do not throw away unavailable cases."""
    req(len(A)==len(B)==len(rows)>0)
    lower=upper=point=0; eligible=agree=missing=0
    for r,a,b in zip(rows,A,B):
        req(type(a)==type(b)==bool)
        req(r['admissible'] or not (a or b))
        if a==b: agree+=1; continue
        pa,pb=[('refresh' if c else 'baseline') for c in (a,b)]
        dc=multiplier*(r[pa+'_cost']-r[pb+'_cost'])
        req(math.isfinite(dc))
        ca,cb=(r[arm+'_completed'] for arm in (pa,pb))
        lo=(0 if ca is None else ca)-(1 if cb is None else cb)-dc
        hi=(1 if ca is None else ca)-(0 if cb is None else cb)-dc
        if lo!=hi: missing+=1
        else:eligible+=1;point+=lo
        lower+=lo;upper+=hi
    n=len(rows)
    return dict(n=n,agreements=agree,known_disagreements=eligible,uncertain_disagreements=missing,
                lower=lower/n,upper=upper/n,known_sum=point)


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('file_rows');parser.add_argument('file_proofs')
    parser.add_argument('sql_rows');parser.add_argument('sql_proofs')
    parser.add_argument('--common-file',action='store_true',help='check predecision Unknown overlay with measured continue outcomes')
    parser.add_argument('--decisions',help='optional JSONL with id and decisions:{policy: bool}. Each eval id required.')
    opts=parser.parse_args(); res={}
    ds={x['id']:x['decisions'] for x in lines(opts.decisions)} if opts.decisions else {}
    ids=set()
    for d, (r,w) in {'file':(opts.file_rows,opts.file_proofs),'sql':(opts.sql_rows,opts.sql_proofs)}.items():
        rows,metrics=load(r,w,d=='file' and opts.common_file)
        rows=[x for x in rows if x['split']=='eval']; ids.update(x['id'] for x in rows)
        acts={'admissible_always':[x['admissible'] for x in rows],'never':[False]*len(rows)}
        if ds:
            for k in ds[rows[0]['id']]:
                acts[k]=[ds[r['id']][k] for r in rows]
        metrics['contrasts_at_1']={a+' vs '+b:paired(rows,A,B) for a,A in acts.items() for b,B in acts.items() if a>b}
        res[d]=metrics
    if ds: req(set(ds)==ids and len(lines(opts.decisions))==len(ids))
    print(json.dumps(res,indent=2,sort_keys=True))


if __name__=='__main__':main()
