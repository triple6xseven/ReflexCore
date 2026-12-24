"""Audit generated test traces, independently of the ranking/training/executor modules."""
import argparse,json,math
from collections import Counter,defaultdict
from pathlib import Path
from independent_session import ORDERS,canon,pin,require,verify,simulate,validate_control,effect_only
ARMS=('weight','frozen_stale','frozen_reuse','estimated_stale','estimated_reuse','marginal_reuse','warm_stale','scratch_stale','warm_reuse','scratch_reuse','reread_warm')
def mode_of(p):
    require(p in ARMS,'policy')
    return 'reread' if p=='reread_warm' else 'reuse' if p.endswith('_reuse') else 'stale'
def ledger(manifests,rows,expected):
    out={};effects=Counter()
    for x in rows:
        mode=x['mode'];r=x['receipt'];i=r['id'];o=tuple(r['order'])
        key=(i,mode,o)
        require(key in expected and key not in out,'unexpected/duplicate trial')
        a=verify(manifests[i],mode,r);check_audit(x,a)
        out[key]=r;effects[r['status']]+=1
    require(set(out)==expected,'incomplete six-order coverage')
    return out,dict(effects)
def check_audit(x,a):
    b=x.get('audit',x)
    require(b.get('mode',x['mode'])==x['mode'],'audit mode')
    require(b['planning_probes']==a['planning_probes'] and b['execution_probes']==a['execution_probes'],'read count')
    require(b['hits']==a['used_preobserved'] or type(b['hits']) is int and b['hits']==len(a['used_preobserved']),'cache hits')
    require(b['post_pin']==a['post_pin'] and b['events_pin']==a['events_pin'],'post/event witness pin')
    if 'pre_witness' in b:require(canon(b['pre_witness'])==canon(a['pre_witness']),'read witness')
    return True
def chosen_rows(manifests,rows,expected):
    out={};modes=Counter()
    for x in rows:
        p=x['policy'];m=x['mode'];r=x['receipt'];i=r['id'];key=(i,p)
        require(m==mode_of(p) and key in expected and key not in out,'unknown/duplicate selection')
        a=verify(manifests[i],m,r);check_audit(x,a);modes[m]+=1
        if p=='weight':
            w=manifests[i]['weights'];require(r['order']==sorted([5,6,7],key=lambda j:(-w[j-5],j)),'weight order')
        out[key]=r
    require(set(out)==expected,'missing selected measurement')
    return out,dict(modes)
def metrics(ids,chosen,arms=ARMS):
    stats={};comparison={}
    for p in arms:
        rs=[chosen[i,p] for i in ids];v=[r['utility'] for r in rs if r['status']=='Verified']
        stats[p]={'status':dict(Counter(r['status'] for r in rs)),'all_probes':sum(r['probes'] for r in rs),'verified_mean':math.fsum(v)/len(v) if v else None}
    for p,q in (('warm_reuse','weight'),('warm_reuse','scratch_reuse'),('warm_reuse','marginal_reuse'),('warm_reuse','estimated_reuse'),('warm_reuse','warm_stale'),('frozen_reuse','frozen_stale'),('estimated_reuse','estimated_stale'),('warm_reuse','reread_warm')):
        if p not in arms or q not in arms:continue
        ds=[];win=lose=tie=changed=0
        for i in ids:
            a,b=chosen[i,p],chosen[i,q];changed+=a['order']!=b['order']
            if a['status']!='Verified' or b['status']!='Verified':continue
            d=a['utility']-b['utility'];ds.append(d);win+=d>1e-12;lose+=d< -1e-12;tie+=abs(d)<=1e-12
        comparison[p+'/'+q]={'changed':changed,'paired':len(ds),'win':win,'loss':lose,'tie':tie,'unknown':len(ids)-len(ds),'paired_delta':math.fsum(ds)/len(ds) if ds else None}
    return {'policies':stats,'comparisons':comparison}
def upper(ids,manifests,chosen,order_ledger):
    common=[];spreads=[];weight_regret=[];learn_regret=[]
    for i in ids:
        rs=[order_ledger[i,'reuse',o] for o in ORDERS]
        if not all(r['status']=='Verified' for r in rs):continue
        hi=max(r['utility'] for r in rs);lo=min(r['utility'] for r in rs)
        common.append(i);spreads.append(hi-lo)
        weight_regret.append(hi-chosen[i,'weight']['utility']);learn_regret.append(hi-chosen[i,'warm_reuse']['utility'])
    return {'all_six':len(common),'sensitive_orders':sum(d>1e-12 for d in spreads),'weight_suboptimal':sum(d>1e-12 for d in weight_regret),'mean_ceiling_over_weight':math.fsum(weight_regret)/len(common) if common else None,'warm_suboptimal':sum(d>1e-12 for d in learn_regret),'mean_ceiling_over_warm':math.fsum(learn_regret)/len(common) if common else None}
def audit(d,expected_freeze):
    rd=lambda f:json.loads((d/f).read_bytes())
    all_c=rd('manifest.json');manifests={c['id']:c for c in all_c}
    require(len(manifests)==len(all_c)==384,'case panel size')
    ids=lambda lo,stage:{i for i,c in manifests.items() if (i>=50000)==lo and c['split'].endswith(stage)}
    fit,ev,ordinary=ids(True,'_fit'),ids(True,'_eval'),ids(False,'_eval')
    require(len(fit)==len(ev)==len(ordinary)==128 and fit|ev|ordinary==set(manifests),'split coverage')
    freeze,tr,report=rd('freeze.json'),rd('training.json'),rd('report.json')
    require(pin(freeze)==expected_freeze==report['freeze_sha256'] and pin(tr)==freeze['training_sha256'] and pin(all_c)==freeze['manifest_sha256'],'freeze mismatch')
    labs=rd('training-labels.json');require(pin(labs)==tr['labels_sha256'],'fit labels changed')
    methods={p:mode_of(p) for p in ARMS}
    require(canon(methods)==canon(freeze['methods']),'policy mapping')
    train,status_fit=ledger(manifests,rd('train-receipts.json'),{(i,'reuse',o) for i in fit for o in ORDERS})
    # Recompute every admitted label and thirteen pre-choice features, never using
    # withheld task outcomes or unobserved current state as policy features.
    expected_labels={'stale':[],'reuse':[]}
    for i in [c['id'] for c in all_c if c['id'] in fit]:
        c=manifests[i];graph=c['graph'];closures=[]
        for j,parents in enumerate(graph):closures.append({j}.union(*(closures[p] for p in parents)))
        _,view=simulate(c,ORDERS[0],'reuse');prior=view['prior'];fresh=prior.copy()
        for j,_,_,bit in view['pre_witness']:fresh[j]=bit
        for o in ORDERS:
            r=train[i,'reuse',o]
            if r['status']!='Verified':continue
            groups=[closures[j] for j in o]
            for k,mask in [('stale',prior),('reuse',fresh)]:
                w=c['weights'];vec=[c['cap']/8]+[w[j-5]/sum(w) for j in o]+[len(z)/8 for z in groups]+[sum(not mask[k] for k in z)/8 for z in groups]+[len(groups[x]&groups[y])/8 for x,y in [(0,1),(0,2),(1,2)]]
                expected_labels[k].append(dict(features=vec,label=r['utility']))
    require(canon(expected_labels)==canon(labs) and tr['labels']==len(labs['stale']) and tr['updates_each']==20*tr['labels'],'fitter load did not match exactly witnessed training rows')
    ref,status_eval=ledger(manifests,rd('eval-receipts.json'),{(i,m,o) for i in ev for m in ['reuse','stale'] for o in ORDERS})
    sel,m0=chosen_rows(manifests,rd('selected-receipts.json'),{(i,p) for i in ev for p in ARMS})
    retained=('weight','frozen_stale','frozen_reuse','warm_stale','warm_reuse','estimated_reuse','marginal_reuse')
    ordsel,m1=chosen_rows(manifests,rd('ordinary-receipts.json'),{(i,p) for i in ordinary for p in retained})
    obs=rd('observations.json')
    require(set(obs)==set(map(str,manifests)),'missing observations')
    for i,c in manifests.items():
        _,a=simulate(c,ORDERS[0],'reuse');require(canon(obs[str(i)])==canon(dict(prior=a['prior'],observed=[[j,b] for j,_,_,b in a['pre_witness']])),'observation mismatch')
    ctl=Counter()
    for i in ev:
        for p in ARMS:
            r=sel[i,p];m=mode_of(p)
            if m!='reread':require(canon(r)==canon(ref[i,m,tuple(r['order'])]),'live choice mismatch')
        r=sel[i,'reread_warm'];o=tuple(r['order']);s=ref[i,'stale',o];u=sel[i,'warm_reuse']
        ctrl=validate_control(manifests[i],s,u,r);ctl['saved_probes']+=ctrl['saved_vs_reread'];ctl['pre_read_unreached']+=ctrl['added_vs_stale_same_order']
    summaries={}
    for e in ('file','sqlite'):
        eval_ids=sorted(i for i in ev if manifests[i]['engine']==e)
        ordinary_ids=sorted(i for i in ordinary if manifests[i]['engine']==e)
        expected=report['summary'][e];out={}
        for name,cohort,cs,arms in [('challenge',eval_ids,sel,ARMS),('ordinary_retention',ordinary_ids,ordsel,retained)]:
            v=metrics(cohort,cs,arms);decl=expected[name];common=[i for i in cohort if all(cs[i,p]['status']=='Verified' for p in arms) and (name!='challenge' or all(ref[i,m,o]['status']=='Verified' for m in ('reuse','stale') for o in ORDERS))]
            require(decl['attempted']==len(cohort) and decl['common']==len(common),'common-panel denom')
            for p in arms:
                values=[cs[i,p]['utility'] for i in common];m=math.fsum(values)/len(values) if values else None
                declared=decl['means'][p];require(m==declared['common_mean'] and declared['statuses']==v['policies'][p]['status'] and declared['total_probes']==v['policies'][p]['all_probes'],'common utility/count mismatch')
            for key,stats in v['comparisons'].items():
                a,b=key.split('/');dc=decl['pairs'][a+'_vs_'+b]
                require([dc[k] for k in ('compared','changed_order','wins','harms','ties','unresolved','paired_delta')]==[stats[k] for k in ('paired','changed','win','loss','tie','unknown','paired_delta')],'pair comparison mismatch')
            if name=='challenge':v['upper_bound']=upper(cohort,manifests,cs,ref)
            out[name]=v
        summaries[e]=out
    return dict(pre_report_freeze=expected_freeze,counts={'fit':len(train),'all_order':len(ref),'live':len(sel),'ordinary':len(ordsel)},reread_control=dict(ctl),domains=summaries)
if __name__=='__main__':
    p=argparse.ArgumentParser();p.add_argument('run',type=Path);p.add_argument('--expected-freeze',required=True)
    a=p.parse_args();print(json.dumps(audit(a.run,a.expected_freeze),sort_keys=True,indent=2))
