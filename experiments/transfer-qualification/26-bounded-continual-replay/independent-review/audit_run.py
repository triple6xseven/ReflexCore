"""Recompute 26 decisions, model digests, calibration, physical receipts and paired results offline."""
import argparse,hashlib,math,sys
from collections import Counter
import check26 as c
from model_audit import reconstruct
from pathlib import Path
from check26 import require,read
PIN='995a308f0410db06f78f1b87dbdf069fea7aa9d041996b34bf145a733d4f8a45'
def audit(s,old,run,w,source,pin=PIN):
    v=c.library(s);out={};r=lambda f:read(run/(f+'.json'))
    am=r('manifest');cases={x['id']:x for x in am}
    require(len(am)==len(cases)==512,'manifest size')
    ids=lambda suff:[i for i in cases if i>=70000 and cases[i]['split'].endswith(suff)]
    fit,cal,ev=(ids('_'+k) for k in ('fit','cal','eval'));ret=[i for i in cases if 60000<=i<70000 and cases[i]['split'].endswith('_eval')]
    require(len(set(fit+cal+ev+ret))==len(cases) and all(Counter(cases[i]['engine'] for i in q)=={'file':64,'sqlite':64} for q in (fit,cal,ev,ret)),'split allocation')
    prev,oldpairs,prior_meta=c.prior(v,old,w);out['prior']=prior_meta
    old_man=read(old/'manifest.json')
    oldfit={x['id']:x['split'] for x in old_man if x['split'].endswith('_fit')}
    require(set(ret)=={x['id'] for x in old_man if x['id']>=60000 and x['split'].endswith('_eval')},'retention ids')
    for x in old_man:
        if x['id'] in ret:require(x==cases[x['id']],'retention sample drift')
    obs={str(i):c.observation(v,z) for i,z in cases.items()}
    f=r('freeze');tr=r('training');gf=r('gate');obs_p=v.pin
    require(obs_p(f)==pin and f['qualification']=='REVIEW_ONLY','independent freeze identity')
    for name,value in [('training_sha',tr),('manifest_sha',am),('gate_sha',gf),('cal_rows_sha',r('cal-rows'))]:require(f[name]==obs_p(value),'freeze artifact '+name)
    for name,h in f['source_sha'].items():
        require(Path(name).name==name and hashlib.sha256((source/name).read_bytes()).hexdigest()==h,'frozen source drift')
    all6=lambda ids:{(i,o) for i in ids for o in v.ORDERS}
    train,ts=c.aggregate(v,r('train-receipts'),all6(fit),cases)
    pairs=r('pair-rows')
    n=v.pair_check(cases,fit,train,obs,pairs,w)
    require(fit and n==tr['current_pairs'] and v.pin(pairs)==tr['current_pairs_sha'],'current fit sample digest')
    models,matched=reconstruct(v,prev,pairs,oldpairs,{i:cases[i]['split'] for i in fit},oldfit)
    for k,val in matched.items():require(tr['audit'][k]==val,'SGD schedule/weights '+k)
    require(tr['models_sha']==matched['model_sha256'] and v.pin(oldpairs)==tr['replay_pairs_sha'] and v.pin(w)==tr['prior_base_sha'] and v.pin(prev)==tr['old_residual_sha'],'model lineage')
    full_models={'prior':prev,**models}
    modelsha=v.pin({'base':v.pin(w),'residual':models['warm_replay']})
    def choice(i):
        choices,margins=c.score(v,w,full_models,cases[i],obs[str(i)]);return choices,margins['warm_replay']
    def sat(grows,ledger):
        for row in grows:
            i=row['id'];p,mg=choice(i)
            require(row['adapter']==cases[i]['engine'] and tuple(row['candidate'])==p['warm_replay'] and tuple(row['baseline'])==p['marginal'] and abs(mg-row['margin'])<1e-14,'candidate/baseline/margin binding')
            for k,arm in [('candidate_u','warm_replay'),('baseline_u','marginal')]:
                require(ledger[i,p[arm]]['receipt']['utility']==row[k],'gate did not use independent selected receipt utility')
    cald,cs=c.aggregate(v,r('cal-receipts'),all6(cal),cases);rows=r('cal-rows');sat(rows,cald)
    th=c.gate(v,rows,cal,ev,gf,modelsha)
    out.update(dict(pre_eval_pin=pin,new_pairs=n,training_status=ts,models=matched,thresholds=th,cal_status=cs))
    if not (run/'report.json').exists():return out
    require(r('observations')==obs,'observation ledger mismatch')
    ref,es=c.aggregate(v,r('eval-receipts'),all6(ev),cases)
    sat(r('eval-rows'),ref);require({x['id'] for x in r('eval-rows')}==set(ev) and len(r('eval-rows'))==len(ev),'eval panel')
    arms=f['policies'];require(set(arms)==(set(full_models)|{'marginal','frozen','gated'}),'unexpected policy')
    selected,ss=c.aggregate(v,r('selected-receipts'),{(i,k) for k in arms for i in ev},cases)
    kept,ks=c.aggregate(v,r('retention-receipts'),{(i,k) for k in arms for i in ret},cases)
    for i in ev+ret:
        pp,mg=choice(i);t=th[cases[i]['engine']]
        pp['gated']=pp['warm_replay'] if i in ev and t is not None and mg>t else pp['marginal']
        for k,o in pp.items():
            entry=(selected if i in ev else kept)[i,k]
            require(tuple(entry['receipt']['order'])==o,'live choice '+' '.join(map(str,[i,k,o])))
            if i in ev:
                require(entry['receipt']==ref[i,o]['receipt'] and entry['audit']==ref[i,o]['audit'],'reference/physical selected mismatch')
    report=r('report')
    require(report['freeze_sha']==pin and report['training']==tr and report['gate']==gf and report['qualification']=='REVIEW_ONLY','report binding')
    counts={k:len(z) for k,z in [('fit',train),('cal',cald),('all_eval',ref),('selected',selected),('retention',kept)]}
    counts['physical_total']=sum(counts.values())
    for name in ('execution_probes','planning_probes'):
        counts[name]=sum(x['audit'][name] for z in (train,cald,ref,selected,kept) for x in z.values())
    require(counts==report['counts'],'reported physical counts')
    summary={}
    for eng in ('file','sqlite'):
        summary[eng]={}
        for key,seq,ld,refs in [('new',ev,selected,ref),('retention',ret,kept,None)]:
            vals=v.measure([i for i in seq if cases[i]['engine']==eng],ld,refs)
            v.check_report_subset(vals,report['summary'][eng][key])
            summary[eng][key]={p:vals['pairs']['warm_replay_vs_'+p] for p in ('prior','warm_current','marginal','scratch_replay','reset_replay')}
    # No gate was admitted for this exact freeze. Missing absolute utilities are
    # not filled in, although the *contrast* between identical orders is zero.
    require(all(t is None for t in th.values()),'this frozen study had abstention only')
    for eng in ('file','sqlite'):
        er=[x for x in r('eval-rows') if x['adapter']==eng]
        bu=[x['baseline_u'] for x in er if x['baseline_u'] is not None]
        gstats=dict(attempts=len(er),disagreements=sum(x['baseline']!=x['candidate'] for x in er),
                    overrides=0,verified_overrides=0,unresolved_overrides=0,wins=0,ties=0,harms=0,
                    paired=len(bu),unresolved_pairs=len(er)-len(bu),paired_gate_mean=math.fsum(bu)/len(bu),
                    paired_baseline_mean=math.fsum(bu)/len(bu),gain_per_attempt=0.,gain_bounds=[0.,0.])
        require(gstats==report['gate_evaluation'][eng],'gate abstention denominator or false absolute success')
    out.update(counts=counts,eval_status=es,selected_status=ss,retention_status=ks,summary=summary)
    return out
if __name__=='__main__':
    import json
    p=argparse.ArgumentParser()
    for arg in ('studies','old','run','weights','source'):p.add_argument('--'+arg,type=Path,required=True)
    p.add_argument('--freeze',default=PIN);a=p.parse_args();w=read(a.weights);w=w.get('model',w)
    print(json.dumps(audit(a.studies,a.old,a.run,w,a.source,a.freeze),indent=2,sort_keys=True,allow_nan=False))
