"""Matched CPU-only timing windows on fit-only rows; never opens held-out receipts."""
import argparse,functools,gc,hashlib,json,math,os,platform,statistics,time,tracemalloc
from pathlib import Path
import compiled_replay as fast
from fixture import setup,load

def percentile(values,p):
    return sorted(values)[math.ceil(p*len(values))-1]

def stats(values):
    return dict(p50=statistics.median(values),p95=percentile(values,.95),minimum=min(values),maximum=max(values),samples=values)

def run(studies,n):
    r,k,args,pin=setup(studies)
    current=r._bank(k,args['current_pairs'],args['current_fit_ids'],False)
    previous=r._bank(k,args['replay_pairs'],args['replay_fit_ids'],True)
    prior=k._checked_model(args['prior_model'])[0]
    # Isolated cloned source, no shared-module patch or historical artifact edit:
    # execute exactly the old fit validator with only the internal kernel replaced.
    candidate=load("isolated_replay26_for_benchmark",r.__file__)
    candidate._train=functools.partial(fast.train,r)
    expected_models=pin['model_sha256']
    def check_kernel(result):
        models,sha=result
        assert sha==pin['schedule_sha256']
        assert {k:r.digest(v) for k,v in models.items()}==expected_models
    def check_full(result):
        models,audit=result
        assert audit==pin
        assert {k:r.digest(v) for k,v in models.items()}==expected_models
    def measure(arms,check):
        for f in arms.values():
            for _ in range(2):check(f())
        samples={name:dict(wall_ms=[],cpu_ms=[]) for name in arms}
        order=list(arms)
        for i in range(n):
            for name in (order if i%2==0 else order[::-1]):
                gc.collect()
                start_cpu=time.process_time_ns(); start=time.perf_counter_ns()
                result=arms[name]()
                finish=time.perf_counter_ns();finish_cpu=time.process_time_ns()
                check(result)
                samples[name]['wall_ms'].append((finish-start)/1e6)
                samples[name]['cpu_ms'].append((finish_cpu-start_cpu)/1e6)
        return {name:{metric:stats(v) for metric,v in row.items()} for name,row in samples.items()}
    kernel={'before':lambda:r._train(k,current,previous,prior),'after':lambda:fast.train(r,k,current,previous,prior)}
    full={'before':lambda:r.fit(k,**args),'after':lambda:candidate.fit(k,**args)}
    result=dict(python=platform.python_version(),platform=platform.platform(),samples_per_arm=n,
                affinity=sorted(os.sched_getaffinity(0)),timer='perf_counter_ns/process_time_ns, alternating AB/BA; nearest-rank p95',
                hashes=dict(replay_source=fast.REFERENCE_REPLAY_SHA,rank_source=fast.REFERENCE_RANK_SHA,optimized_source=hashlib.sha256(Path(fast.__file__).read_bytes()).hexdigest(),
                            current_fit_sha=r.digest(args['current_pairs']),prior_fit_sha=r.digest(args['replay_pairs']),
                            exact_models=expected_models,exact_schedule=pin['schedule_sha256'],prior=pin['prior_sha256'],bank=pin['buffer_numeric_sha256']),
                work=dict(current_rows=len(current[0]),replay_rows=len(previous[0]),updates_per_arm=pin['steps_each'],arms=4,
                          original_unpacks=4*pin['steps_each'],optimized_unpacks=len(current[0])+len(previous[0]),
                          numeric_bank_bytes=len(current[1])+len(previous[1])),
                kernel=measure(kernel,check_kernel),full_fit=measure(full,check_full))
    mem={}
    for name,f in kernel.items():
        gc.collect()
        tracemalloc.start()
        x=f()
        _,peak=tracemalloc.get_traced_memory()
        tracemalloc.stop()
        check_kernel(x)
        mem[name]=peak
    result['kernel_peak_traced_bytes']=mem
    return result

if __name__=="__main__":
    p=argparse.ArgumentParser()
    p.add_argument('--studies',type=Path,required=True)
    p.add_argument('--iterations',type=int,default=20)
    p.add_argument('--out',type=Path,required=True)
    a=p.parse_args()
    if hasattr(os,'sched_getaffinity'):
        os.sched_setaffinity(0,{max(os.sched_getaffinity(0))})
    report=run(a.studies,a.iterations)
    with a.out.open('x') as out: json.dump(report,out,sort_keys=True,indent=2,allow_nan=False)
    print(json.dumps({k:v if k not in ('kernel','full_fit') else {arm:{metric:{q:t for q,t in vals.items() if q!='samples'} for metric,vals in ms.items()} for arm,ms in v.items()} for k,v in report.items()},indent=2))
