"""Audit fixed choices against generated-byte manifests and actual verified receipts.
Post-hoc best-order values are audit ceilings, not inputs to a decision.
"""
from pathlib import Path
from fractions import Fraction
import argparse, json, math
from collections import Counter
from independent_score import ORDERS, compare, check_receipts, prediction_fixture, require, pin, canonical, intv

ARMS={"weight","frozen_stale","frozen_fresh","estimated_stale","estimated_fresh","warm_stale","scratch_stale","warm_fresh","scratch_fresh"}
IDS_SHA="f13a7b293a26a54107d6f8774591eb14196ee315211c88b97166c58bfafdd2d6"

def measured(m, row):
    prior=[a==b for a,b in zip(m['prior_sha256'],m['expected_sha256'])]
    require(canonical(row['prior'])==canonical(prior),'prior mismatch')
    anc=[]
    for i,parents in enumerate(m['graph']):
        s={i}
        for j in parents:s|=anc[j]
        anc.append(s)
    scope=set.union(*anc[5:8])
    nodes=sorted(scope,key=lambda i:(-sum(i in a for a in anc[5:8]),i))[:2] if scope<=set(m['grant']) else []
    fresh=[[i,m['initial_sha256'][i]==m['expected_sha256'][i]] for i in nodes]
    require(canonical(fresh)==canonical(row['fresh']) and type(row['cost']) in (int,float) and row['cost']==len(nodes)/32, 'fresh selector, bit or charge mismatch')
    mixed=prior.copy()
    for i,v in fresh:mixed[i]=v
    return prior,mixed,len(nodes)

def det_order(m, mask):
    # Allowed projection only. Neither current truth nor fault may enter this imputed-state planner.
    md=dict(id=0,split='imputed',graph=m['graph'],weights=m['weights'],cap=m['cap'],grant=m['scope'],scope=m['scope'],fault='none',
        expected_sha256=['1'*64]*8,initial_sha256=['1'*64 if x else '2'*64 for x in mask])
    def score(order):
        r=prediction_fixture(md,order)
        return Fraction(sum(md['weights'][g-5] for g in r['completed_goals']),sum(md['weights']))-Fraction(r['writes'],4*md['cap'])-Fraction(r['probes'],32)
    return max(sorted(ORDERS),key=score)

def audit(d,choice_pin=None):
    read=lambda f:json.loads((d/f).read_bytes())
    manifests=read('manifest.json');observations=read('observations.json')
    require(pin([m['id'] for m in manifests])==IDS_SHA,'selected ID set')
    fit=[m for m in manifests if m['split'].endswith('_fit')]
    ev=[m for m in manifests if m['split'].endswith('_eval')]
    require(len(fit)==128 and len(ev)==128 and len(manifests)==256,'split size')
    obs={m['id']:measured(m,observations[str(m['id'])]) for m in manifests}
    fit_rows=check_receipts(fit,read('train-receipts.json'))
    rows=check_receipts(ev,read('eval-receipts.json'))
    frozen=read('choices.json')
    if choice_pin is not None:require(pin(frozen)==choice_pin,'pre-effect choice digest changed')
    choices={int(i):a for i,a in frozen.items()}
    require(set(choices)=={m['id'] for m in ev},'frozen panel')
    for m in ev:
        i=m['id'];p,mixed,_=obs[i];a=choices[i]
        require(set(a)==ARMS and all(tuple(o) in ORDERS for o in a.values()),'unknown/missing policy')
        require(a['weight']==sorted((5,6,7),key=lambda j:(-m['weights'][j-5],j)),'weight baseline')
        require(tuple(a['estimated_stale'])==det_order(m,p) and tuple(a['estimated_fresh'])==det_order(m,mixed),'deterministic bounded estimator')
    by_policy={}
    for ch in read('rechecks.json'):
        k=ch['policy'];r=ch['receipt'];i=r['id']
        require(i in choices and k in {'warm_fresh','estimated_fresh'} and (i,k) not in by_policy and r['order']==choices[i][k] and canonical(r)==canonical(rows[i,tuple(r['order'])]),'repeated action missing, altered or wrong arm')
        by_policy[i,k]=r
    require(len(by_policy)==len(ev)*2,'repeat coverage')
    report=read('report.json');declared=read('pre-evaluation-pin.json')
    require(report['pins']==declared,'reported pins')
    for k,obj in [('choices',frozen),('manifest',manifests),('training',read('training.json')),('observations',observations)]:
        require(declared[k+'_sha256']==pin(obj),'artifact changed '+k)
    require(report['all_safety'] is True,'fixture safety')
    audit={}
    def close(a,b):
        return (a is None and b is None) or (type(a) in (float,int) and type(b) in (float,int) and math.isclose(a,b,abs_tol=1e-12,rel_tol=0))
    for engine in ('file','sqlite'):
        ids=[m['id'] for m in ev if m['engine']==engine]
        require(len(ids)==64,'domain panel')
        def paid(i,k):return obs[i][-1] if k.endswith('_fresh') else 0
        comparisons={}
        for a,b in (('estimated_fresh','estimated_stale'),('frozen_fresh','frozen_stale'),('warm_fresh','warm_stale'),('warm_fresh','estimated_fresh'),('warm_fresh','scratch_fresh'),('estimated_stale','weight'),('warm_fresh','weight')):
            comparisons[a+'_vs_'+b]=compare(ids,rows,choices,a,b,paid)
        common=[i for i in ids if all(rows[i,o]['status']=='Verified' for o in ORDERS)]
        pub=report['summary'][engine]
        require(pub['complete_panel']==len(common) and pub['attempted']==len(ids),'denominator')
        for arm in sorted(ARMS):
            rm=pub['common_means'][arm]
            selected=[rows[i,tuple(choices[i][arm])] for i in ids]
            require(dict(Counter(r['status'] for r in selected))==rm['statuses'] and
                    close(rm['total_observation_cost'],sum(paid(i,arm)/32 for i in ids)),'statuses/cost')
            values=[rows[i,tuple(choices[i][arm])]['utility'] for i in common]
            n=len(common)
            require(close(rm['gross'],math.fsum(values)/n if n else None) and
                    close(rm['net'],math.fsum(v-paid(i,arm)/32 for i,v in zip(common,values))/n if n else None),'reported common means')
        for key,pair in pub['pairs'].items():
            a,b=key.split('_vs_')
            z=compare(ids,rows,choices,a,b,paid)
            c=z['counts']
            require(close(z['pair']['net'],pair['paired_net_delta']) and pair['compared']==z['pair']['n']
                    and pair['changed_order']==c['changed_order'] and pair['wins']==c.get('net_helped',0)
                    and pair['harms']==c.get('net_harmed',0) and pair['ties']==c.get('net_tied',0)
                    and pair['unresolved']==c.get('unresolved',0),'reported paired comparison')
        ceilings={}
        for base in ('weight','estimated_stale','warm_stale','frozen_stale'):
            regrets=[];margin=[]
            for i in common:
                top=max(rows[i,o]['utility'] for o in ORDERS)
                regret=top-rows[i,tuple(choices[i][base])]['utility']
                regrets.append(regret);margin.append(regret-obs[i][-1]/32)
            ceilings[base]={'n':len(common),'max_gross_gain':math.fsum(regrets)/len(common) if common else None,
                            'max_net_gain':math.fsum(margin)/len(common) if common else None,
                            'cases_can_pay_cost':sum(x>1e-12 for x in margin),'gross_oracle_ties':sum(abs(x)<=1e-12 for x in regrets)}
        audit[engine]={'comparisons':comparisons,'clairvoyant_panel_ceiling_vs':ceilings}
    return {'post_hoc_only':True,'choices_sha256':pin(frozen),'fit_execution_receipts_validated':len(fit_rows),'eval_execution_receipts_validated':len(rows),'rechecks_validated':len(by_policy),'domains':audit}

if __name__=='__main__':
    p=argparse.ArgumentParser();p.add_argument('run',type=Path);p.add_argument('--choice-pin');a=p.parse_args()
    print(json.dumps(audit(a.run,a.choice_pin),sort_keys=True,indent=2))
