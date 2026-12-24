"""Offline bounded replay on generated, owned file and SQLite tasks."""
import argparse,collections,hashlib,itertools,json,math,pathlib,sys,time
sys.dont_write_bytecode=True
import panel26, replay26, replay_gate
HERE=pathlib.Path(__file__).resolve().parent
PIN='575397355510ed96c612391ddfd060f5c80df51a7b08502de636fc9ffd2a51ac'
OLD='f3b46698fb7a1b6eda4ad0d249a289ccc54134f242ac1a3eba50c77c0b0b4dc3'
BASE='d3d55df1daa354382b0588237f1b29afb360080b'
POLICIES=('frozen','prior','marginal','warm_current','warm_replay','reset_replay','scratch_replay','gated')
def main():
    pa=argparse.ArgumentParser()
    for arg in ('studies','weights','out'):pa.add_argument('--'+arg,type=pathlib.Path,required=True)
    pa.add_argument('--wait-for',type=pathlib.Path)
    a=pa.parse_args();a.out.mkdir();s=a.studies.resolve()
    p25=s/'25-frozen-residual-ranker';p24=s/'24-reused-observation-challenge';p16=s/'16-goal-order-transfer'
    sys.path[:0]=[str(p16),str(p25),str(p24)]
    import experiment as e, model as m, residual_ranker as rank
    import panel25
    q=panel25.load('study25',p25/'experiment.py')
    session=q.module('session',p24/'session24.py');integrity=q.module('integrity',p24/'integrity.py');oracle=q.module('marginal',p24/'marginal_order.py');prev=q.module('study21',s/'21-continual-replay'/'experiment.py')
    codec=q.module('codec',p24/'evidence_codec.py')
    save=lambda p,v:q.save(a.out/p,v)
    w=json.loads(a.weights.read_bytes());w=w.get('model',w);assert q.digest(w)==PIN
    # Reconstruct prior using public verified fit-only records; check against frozen digest.
    # Read only the explicitly indexed fit-pair artifact, not prior heldout receipts.
    import base64,gzip
    compact=p25/'compact';idx=json.loads((compact/'index.json').read_bytes())['pair-rows.json']
    enc=b''.join(base64.b64decode((compact/f).read_bytes().strip(),validate=True) for f in idx['parts'])
    assert hashlib.sha256(enc).hexdigest()==idx['compressed_sha256']
    raw=gzip.decompress(enc);assert len(raw)==idx['bytes'] and hashlib.sha256(raw).hexdigest()==idx['sha256']
    replay=json.loads(raw);old_cases,_=panel25.build(s);replay_ids={c['id']:c['split'] for c in old_cases if c['split'].endswith('_fit')}
    assert all(r['id'] in replay_ids for r in replay)
    def pair(r):return rank.pair(r['left_features'],r['right_features'],r['left_score'],r['right_score'],r['left_utility'],r['right_utility'])
    old,_=rank.fit([pair(r) for r in replay]);assert q.digest(old)==OLD
    cases,proof=panel26.build(s);retention=[c for c in old_cases if c['split'].endswith('_eval')]
    assert not {c['id'] for c in cases}&{c['id'] for c in old_cases}
    all_cases=cases+retention;manifest=[e.case_manifest(c) for c in all_cases];save('manifest.json',manifest);save('split-proof.json',proof)
    priors={c['id']:e.observed_prior(c) for c in all_cases};assert all(priors[c['id']]==c['old'] for c in all_cases)
    observations={i:{'prior':p,'observed':None} for i,p in priors.items()}
    def trial(c,decide,policy=None):
        i=c['id'];seen=[]
        def checked(v):
            assert list(v['prior'])==priors[i];seen.append(v);return decide(v)
        r,b=session.run(e,integrity,c,priors[i],checked,mode='reuse')
        assert len(seen)==1 and r['safety'] is True and r['probes']==b['planning_probes']+b['execution_probes']
        v=seen[0];obs=[list(x) for x in v['observed']]
        assert [x[0] for x in obs]==list(panel25.probe_indices(c)) and all(bit==(c['expected'][j]==c['initial'][j]) for j,bit in obs)
        if observations[i]['observed'] is None:observations[i]['observed']=obs
        else:assert observations[i]['observed']==obs
        prev.verified_utility(c,r['order'],r,e)
        b['events_pin']=q.digest(b.pop('events'))
        x={'mode':'reuse','receipt':r,'audit':b}
        if policy is not None:x['policy']=policy
        return x,v
    fit=[c for c in cases if c['split'].endswith('_fit')];cal=[c for c in cases if c['split'].endswith('_cal')];ev=[c for c in cases if c['split'].endswith('_eval')]
    def all_orders(c):
        out={};features=None;view=None
        for o in e.ORDERS:
            x,v=trial(c,lambda _:o);out[o]=x;f=q.phi_rows(e,m,v,w)
            if features is None:features=f;view=v
            else:assert features==f and view==v
        return out,features,view
    train=[];pairs=[]
    for c in fit:
        rows,features,_=all_orders(c);train.extend(rows.values())
        pairs.extend(q.admit_pairs(c,{o:x['receipt'] for o,x in rows.items()},features))
    fit_ids={c['id']:c['split'] for c in fit}
    models,audit=replay26.fit(rank,current_pairs=pairs,replay_pairs=replay,current_fit_ids=fit_ids,replay_fit_ids=replay_ids,prior_model=old)
    assert q.digest(old)==OLD and q.digest(w)==PIN
    model_sha=q.digest({'base':PIN,'residual':models['warm_replay']})
    training={'prior_base_sha':PIN,'old_residual_sha':OLD,'current_pairs_sha':q.digest(pairs),'replay_pairs_sha':q.digest(replay),'current_pairs':len(pairs),'replay_pairs':len(replay),'models_sha':{k:q.digest(v) for k,v in models.items()},'audit':audit}
    save('train-receipts.json',train);save('pair-rows.json',pairs);save('training.json',training)
    def prediction(v):
        rows=q.phi_rows(e,m,v,w);g,weights,cap,p,obs=(v[k] for k in ('graph','weights','cap','prior','observed'))
        baseline=oracle.pick_order(g,weights,cap,p,obs)
        cand=rank.pick_order(models['warm_replay'],rows)
        margin=rank.score(models['warm_replay'],*rows[cand])-rank.score(models['warm_replay'],*rows[baseline])
        assert margin>=0
        return rows,baseline,cand,margin
    def gate_row(c,v,ref):
        _,baseline,cand,margin=prediction(v)
        return {'id':c['id'],'adapter':c['engine'],'margin':margin,'candidate':list(cand),'baseline':list(baseline),'candidate_u':q.val(ref[cand]['receipt']),'baseline_u':q.val(ref[baseline]['receipt'])}
    cal_receipts=[];cal_rows=[]
    for c in cal:
        ref,_,v=all_orders(c);cal_receipts.extend(ref.values());cal_rows.append(gate_row(c,v,ref))
    gate=replay_gate.calibrate(cal_rows,model_sha=model_sha,calibration_ids=[c['id'] for c in cal],evaluation_ids=[c['id'] for c in ev])
    save('cal-receipts.json',cal_receipts);save('cal-rows.json',cal_rows);save('gate.json',gate)
    freeze={'manifest_sha':q.digest(manifest),'training_sha':q.digest(training),'gate_sha':q.digest(gate),'cal_rows_sha':q.digest(cal_rows),'policies':POLICIES,'qualification':'REVIEW_ONLY','source_sha':{n:hashlib.sha256((HERE/n).read_bytes()).hexdigest() for n in ('experiment26.py','panel26.py','replay26.py','replay_gate.py')}}
    save('freeze.json',freeze);print('FROZEN',q.digest(freeze),flush=True)
    if a.wait_for:
        for tick in range(3000):
            if a.wait_for.exists():break
            time.sleep(.2)
        else:raise TimeoutError('independent freeze check not released')
    def pick(c,v,k):
        rows,baseline,cand,margin=prediction(v)
        if k=='marginal':return baseline
        if k=='frozen':return max(e.ORDERS,key=lambda o:rows[o][1])
        if k=='prior':return rank.pick_order(old,rows)
        if k=='gated':
            # Retention is diagnostic, not part of fresh evaluation gate.
            if c['id'] in replay_ids or c['id']<70000:return baseline
            return replay_gate.choose(gate,id=c['id'],adapter=c['engine'],margin=margin,candidate=cand,baseline=baseline,model_sha=model_sha)
        return rank.pick_order(models[k],rows)
    full=[];chosen=[];ret=[];eval_rows=[];by={};ref_by={};old_by={}
    for c in ev+retention:
        fresh=c['id']>=70000;i=c['id'];table={};decision_view=None
        for k in POLICIES:
            x,v=trial(c,lambda v,k=k:pick(c,v,k),k);table[k]=x;(chosen if fresh else ret).append(x)
            if decision_view is None:decision_view=v
            else:assert decision_view==v
        if fresh:
            ref,_,v=all_orders(c);assert v==decision_view;full.extend(ref.values());eval_rows.append(gate_row(c,v,ref));by[i]=table;ref_by[i]=ref
            for x in table.values():
                r=ref[tuple(x['receipt']['order'])];assert r['receipt']==x['receipt'] and r['audit']==x['audit']
        else:old_by[i]=table
    assert q.digest(w)==PIN and q.digest(old)==OLD and q.digest(json.loads((a.out/'freeze.json').read_bytes()))==q.digest(freeze)
    save('eval-receipts.json',full);save('selected-receipts.json',chosen);save('retention-receipts.json',ret);save('eval-rows.json',eval_rows);save('observations.json',observations)
    q.POLICIES=POLICIES;q.PAIRS=tuple((a,b) for a,b in [('warm_replay','prior'),('warm_replay','warm_current'),('warm_replay','reset_replay'),('warm_replay','scratch_replay'),('warm_replay','marginal'),('gated','marginal'),('prior','frozen')])
    summary={}
    for eng in ('file','sqlite'):
        ids=[c['id'] for c in ev if c['engine']==eng];oids=[c['id'] for c in retention if c['engine']==eng]
        # All arms reuse existing observations. Compute common and pairs without weight-only oracle field.
        def summarize(ids,table,ref=None):
            relevant={i:table[i] for i in ids}
            if ref:
                # The inherited summarizer's explicit weight optimal field uses weight arm.
                for i in ids: relevant[i]=dict(relevant[i],weight=relevant[i]['marginal'])
                result=q.summarize(ids,relevant,{i:ref[i] for i in ids});result['marginal_optimal']=result.pop('weight_optimal')
                return result
            return q.summarize(ids,relevant)
        summary[eng]={'new':summarize(ids,by,ref_by),'retention':summarize(oids,old_by)}
    all_rows=train+cal_receipts+full+chosen+ret
    report={'base':BASE,'qualification':'REVIEW_ONLY','freeze_sha':q.digest(freeze),'training':training,'gate':gate,'gate_evaluation':replay_gate.measure(eval_rows,gate,model_sha=model_sha),'counts':{'fit':len(train),'cal':len(cal_receipts),'all_eval':len(full),'selected':len(chosen),'retention':len(ret),'physical_total':len(all_rows),'planning_probes':sum(x['audit']['planning_probes'] for x in all_rows),'execution_probes':sum(x['audit']['execution_probes'] for x in all_rows)},'summary':summary}
    save('report.json',report);print(json.dumps(report,indent=2))
if __name__=='__main__':main()
