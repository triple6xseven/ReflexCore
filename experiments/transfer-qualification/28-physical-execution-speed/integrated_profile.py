"""Matched actual owned-session latency, with decision and independent read phases.

No device/desktop input, model activation, or changes to original study sources.
All trials materialize new owned generated file or SQLite workspaces.
"""
import argparse,collections,hashlib,importlib.util,json,math,pathlib,statistics,sys,time,types,tempfile
sys.dont_write_bytecode=True
def load(name,p):
    spec=importlib.util.spec_from_file_location(name,p);m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m);return m
def metrics(v):
    return {'samples':len(v),'p50_ms':statistics.median(v)/1e6,'p95_ms':sorted(v)[math.ceil(.95*len(v))-1]/1e6}
def main():
    a=argparse.ArgumentParser()
    for k in ('studies','run','panel','out'):a.add_argument('--'+k,type=pathlib.Path,required=True)
    for k in ('file','sqlite','integrity'):a.add_argument('--'+k,type=pathlib.Path)
    a.add_argument('--rounds',type=int,default=5);a=a.parse_args();assert 1<=a.rounds<=31
    s=a.studies.resolve();s16=s/'16-goal-order-transfer';s24=s/'24-reused-observation-challenge';s25=s/'25-frozen-residual-ranker';s26=s/'26-bounded-continual-replay';s27=s/'27-speed-qualification'
    sys.path[:0]=[str(s16),str(s25),str(s26),str(s27)]
    import experiment as e, model as m, residual_ranker as rank, panel26, replay_gate as gate, marginal_fast as fast
    from prepared_gate import PreparedGate
    q=load('study25',s25/'experiment.py');session=load('session24',s24/'session24.py');integrity=load('integrity24',s24/'integrity.py');original=load('original_marginal',s24/'marginal_order.py')
    r=lambda p:json.loads(p.read_bytes());panel=r(a.panel);f=r(a.run/'gate.json');training=r(a.run/'training.json')
    residual=dict(schema=rank.SCHEMA,mode='residual',coefficients=panel['residual'],steps=training['audit']['steps_each']);w=panel['base'];ms=q.digest({'base':q.digest(w),'residual':residual})
    assert ms==f['model_sha'];p=PreparedGate.prepare(f,model_sha=ms,expected_pin=f['sha256'])
    rows={x['id']:x for x in r(a.run/'eval-rows.json')};cases=[c for c in panel26.build(s)[0] if c['id'] in rows];assert len(cases)==len(rows)==128
    # Fresh read from prior fixture for each case, not an outcome label.
    priors={c['id']:e.observed_prior(c) for c in cases}
    obs=r(a.run/'observations.json')
    for c in cases:assert priors[c['id']]==obs[str(c['id'])]['prior']
    source_sha={k:hashlib.sha256(v.read_bytes()).hexdigest() for k,v in [('file',a.file),('sqlite',a.sqlite),('integrity',a.integrity)] if v}
    fmod=load('candidate_file',a.file) if a.file else None
    candidate_file=getattr(fmod,'PreparedLayoutFileAdapter',getattr(fmod,'FastFileAdapter',fmod.FileAdapter)) if fmod else e.FileAdapter
    candidate_sqlite=load('candidate_sqlite',a.sqlite).SQLiteAdapter if a.sqlite else e.SQLiteAdapter
    candidate_integrity=load('candidate_integrity',a.integrity) if a.integrity else None
    candidate_pairs=(candidate_integrity.bind(integrity) if hasattr(candidate_integrity,'bind') else candidate_integrity.pairs) if candidate_integrity else integrity.pairs
    arms=['baseline','compute']
    if a.file or a.sqlite:arms.append('adapter_only')
    if a.integrity:arms.append('combined')
    def scored(v,base):
        fs=q.phi_rows(e,m,v,w);cand=rank.pick_order(residual,fs)
        margin=rank.score(residual,*fs[cand])-rank.score(residual,*fs[base])
        return cand,margin
    def trial(c,arm):
        phases=collections.defaultdict(lambda:[0,0,0])
        def measured(name,fn,*args,**kwargs):
            t=time.perf_counter_ns();cp=time.process_time_ns()
            try:return fn(*args,**kwargs)
            finally:
                phase=phases[name];phase[0]+=time.perf_counter_ns()-t;phase[1]+=time.process_time_ns()-cp;phase[2]+=1
        class Adapter:
            def __init__(self,a):self.a=a
            def probe(self,i):return measured('adapter_probe',self.a.probe,i)
            def repair(self,i,staged):return measured('adapter_repair',self.a.repair,i,staged)
            def close(self):return measured('adapter_close',self.a.close)
        class Temp:
            def __init__(self,t):self.t=t;self.name=t.name
            def cleanup(self):return measured('fixture_cleanup',self.t.cleanup)
        def materialize(x):
            def make():
                t=tempfile.TemporaryDirectory(prefix='study28-owned-')
                try:
                    cls=(candidate_file if x['engine']=='file' else candidate_sqlite) if arm in ('adapter_only','combined') else (e.FileAdapter if x['engine']=='file' else e.SQLiteAdapter)
                    return Temp(t),Adapter(cls(pathlib.Path(t.name),list(x['expected']),list(x['initial'])))
                except BaseException:t.cleanup();raise
            return measured('fixture_create',make)
        # Separate independent witness reader with no shared adapter state.
        def pairs(root,engine,indices):
            return measured('independent_reads',candidate_pairs if arm=='combined' else integrity.pairs,root,engine,indices)
        es=types.SimpleNamespace(materialize=materialize,closure=e.closure)
        witness=types.SimpleNamespace(pairs=pairs,sha=integrity.sha,pin=integrity.pin)
        def decide(v):
            def decide_inner():
                assert [list(x) for x in v['observed']]==obs[str(c['id'])]['observed']
                b=(original if arm=='baseline' else fast).pick_order(v['graph'],v['weights'],v['cap'],v['prior'],v['observed'])
                if arm=='baseline':
                    cand,margin=scored(v,b)
                    return gate.choose(f,id=c['id'],adapter=c['engine'],margin=margin,candidate=cand,baseline=b,model_sha=ms)
                return p.choose_lazy(id=c['id'],adapter=c['engine'],baseline=b,model_sha=ms,candidate_scores=lambda:scored(v,b))
            return measured('decision',decide_inner)
        t=time.perf_counter_ns();cpu=time.process_time_ns();rec,audit=session.run(es,witness,c,priors[c['id']],decide,mode='reuse');whole=(time.perf_counter_ns()-t,time.process_time_ns()-cpu)
        assert tuple(rec['order'])==tuple(rows[c['id']]['baseline']) and rec['safety'] is True
        audit['events_pin']=q.digest(audit.pop('events'))
        return {'receipt':rec,'audit':audit}, {'whole':[whole[0],whole[1],1],**phases}
    # Study26 fresh all gated receipts are a separate pinned physical reference.
    ref={x['receipt']['id']:{'receipt':x['receipt'],'audit':x['audit']} for x in r(a.run/'selected-receipts.json') if x['policy']=='gated'}
    assert set(ref)==set(rows)
    counts=collections.Counter();samples={k:collections.defaultdict(lambda:collections.defaultdict(list)) for k in arms}
    refs={}
    # Untimed warmup uses all arms on both adapters, and then 5 alternating
    # rounds over all cases, each fresh materialization and real output read.
    for c in (cases[0],cases[-1]):
        for arm in arms:
            rec,_=trial(c,arm);assert rec==ref[c['id']]
    for round in range(a.rounds):
        order=cases[round:]+cases[:round]
        for c in order:
            seq=arms[round%len(arms):]+arms[:round%len(arms)]
            if (round+c['id'])%2:seq=seq[::-1]
            for arm in seq:
                result,phases=trial(c,arm)
                assert result==ref[c['id']],(c['id'],arm)
                refs[c['id']]=result;counts[arm]+=1
                for n,(wall,cpu,calls) in phases.items():
                    samples[arm][c['engine']][n].append((wall,cpu,calls))
                # Every absent repair phase is a zero, not a missing selected sample.
                if 'adapter_repair' not in phases:samples[arm][c['engine']]['adapter_repair'].append((0,0,0))
    def summarize(rows):
        return {name:{'wall':metrics([x[0] for x in v]),'cpu':metrics([x[1] for x in v]),'calls':sum(x[2] for x in v)} for name,v in sorted(rows.items())}
    assert source_sha=={k:hashlib.sha256(v.read_bytes()).hexdigest() for k,v in [('file',a.file),('sqlite',a.sqlite),('integrity',a.integrity)] if v},'candidate source changed during run'
    report={'qualification':'REVIEW_ONLY','cases':len(cases),'rounds':a.rounds,'timed_trials':dict(counts),'all_exact':True,'reference_sha':q.digest(refs),
            'models_sha':ms,'candidate_source_sha':source_sha,'arms':{arm:{eng:summarize(v) for eng,v in val.items()} for arm,val in samples.items()},
            'scope':'fresh physical generated OS files and SQLite incl creation, probes, repair, independent raw readback, cleanup; prior fixture measurement and model loading excluded; cloud CPU/wall, not Windows end-to-end'}
    a.out.write_text(json.dumps(report,indent=2,sort_keys=True)+'\n');print(json.dumps(report,indent=2,sort_keys=True))
if __name__=='__main__':main()
