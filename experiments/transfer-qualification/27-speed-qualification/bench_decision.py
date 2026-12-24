"""Matched decision-only pipeline with verified immutable gate; no action dispatch."""
import argparse, importlib.util,json,math,pathlib,statistics,sys,time
sys.dont_write_bytecode=True
from prepared_gate import PreparedGate
from bench_prepared_gate import metrics
import replay_gate as gate
import marginal_fast as fast
def load(name,p):
    spec=importlib.util.spec_from_file_location(name,p);m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m);return m
def main():
    a=argparse.ArgumentParser()
    for k in ('studies','run','panel','out'):a.add_argument('--'+k,type=pathlib.Path,required=True)
    a=a.parse_args();s=a.studies.resolve();s25=s/'25-frozen-residual-ranker'
    sys.path[:0]=[str(s/'16-goal-order-transfer'),str(s25)]
    import experiment as e, model as m, residual_ranker as rank
    q=load('study25',s25/'experiment.py');original=load('marginal24',s/'24-reused-observation-challenge'/'marginal_order.py')
    r=lambda p:json.loads(p.read_bytes());panel=r(a.panel);f=r(a.run/'gate.json');training=r(a.run/'training.json')
    residual=dict(schema=rank.SCHEMA,mode='residual',coefficients=panel['residual'],steps=training['audit']['steps_each']);w=panel['base'];ms=q.digest({'base':q.digest(w),'residual':residual})
    assert ms==f['model_sha'];p=PreparedGate.prepare(f,model_sha=ms,expected_pin=f['sha256'])
    rows={x['id']:x for x in r(a.run/'eval-rows.json')};cases=[c for c in panel['cases'] if c['id'] in rows];assert len(cases)==len(rows)==128
    def fields(c):return {k:c[k] for k in ('graph','weights','cap','prior','observed')}
    def scored(v,base):
        fs=q.phi_rows(e,m,v,w);cand=rank.pick_order(residual,fs)
        margin=rank.score(residual,*fs[cand])-rank.score(residual,*fs[base])
        return cand,margin
    def indep(c):
        v=fields(c);b=original.pick_order(v['graph'],v['weights'],v['cap'],v['prior'],v['observed'])
        cand,margin=scored(v,b)
        return gate.choose(f,id=c['id'],adapter=rows[c['id']]['adapter'],margin=margin,candidate=cand,baseline=b,model_sha=ms)
    def optimized(c):
        v=fields(c);b=fast.pick_order(v['graph'],v['weights'],v['cap'],v['prior'],v['observed'])
        return p.choose_lazy(id=c['id'],adapter=rows[c['id']]['adapter'],baseline=b,model_sha=ms,candidate_scores=lambda:scored(v,b))
    reference=[indep(c) for c in cases];assert reference==[optimized(c) for c in cases]
    assert reference==[tuple(rows[c['id']]['baseline']) for c in cases]
    def run(fn):
        t=time.perf_counter_ns();cpu=time.process_time_ns();out=[fn(c) for c in cases];return (time.process_time_ns()-cpu)/len(cases),(time.perf_counter_ns()-t)/len(cases),out
    for _ in range(3):run(indep);run(optimized)
    results={'baseline':[[],[]],'prepared':[[],[]]}
    for i in range(31):
        for k,fn in (('baseline',indep),('prepared',optimized)) if i%2==0 else (('prepared',optimized),('baseline',indep)):
            cpu,wall,v=run(fn);assert reference==v;results[k][0].append(cpu);results[k][1].append(wall)
    out={k:{'cpu':metrics(c),'wall':metrics(w)} for k,(c,w) in results.items()}
    out.update(cases=len(cases),rounds=31,baseline_candidate_scores=128*6,prepared_candidate_scores=0,thresholds=f['thresholds'],exact_choices=len(cases),scope="decision-only: marginal + learned six-order scorer + gate; ready observations; no probes, file I/O, model loading or execution; research fallback remains unmodified")
    a.out.write_text(json.dumps(out,sort_keys=True,indent=2)+'\n');print(json.dumps(out,indent=2))
if __name__=='__main__':main()
