"""Fit-only paired resource benchmark, original vs compiled27 vs compact29."""
import argparse,functools,gc,hashlib,itertools,json,math,os,platform,statistics,sys,time,tracemalloc
from pathlib import Path
from fixture import setup,load
import compact_replay as fast

def stat(xs):
    return {'samples':xs,'p50_ms':statistics.median(xs),'p95_ms':sorted(xs)[math.ceil(.95*len(xs))-1],
            'min_ms':min(xs),'max_ms':max(xs)}

def recursive_size(obj,seen=None):
    if seen is None:seen=set()
    if id(obj) in seen:return 0
    seen.add(id(obj))
    return sys.getsizeof(obj)+(sum(recursive_size(v,seen) for v in obj) if isinstance(obj,tuple) else 0)

def run(studies,n):
    r,k,args,pin=setup(studies)
    source=next(Path(studies).glob('27-*'))/'trainer'/'compiled_replay.py'
    compiled=load('r27',source)
    compact=fast.bind(compiled)
    current=r._bank(k,args['current_pairs'],args['current_fit_ids'],False)
    previous=r._bank(k,args['replay_pairs'],args['replay_fit_ids'],True)
    prior=k._checked_model(args['prior_model'])[0]
    # Compare complete reference fit with unchanged validation and audit in
    # isolated clones of the exact source, not a bypassed fit admission.
    r27=load('fit27',r.__file__);r27._train=functools.partial(compiled.train,r)
    r29=load('fit29',r.__file__);r29._train=functools.partial(compact,r)
    def check_kernel(result):
        models,sha=result
        assert sha==pin['schedule_sha256']
        assert {k:r.digest(v) for k,v in models.items()}==pin['model_sha256']
    def check_fit(result):
        models,audit=result
        assert audit==pin
        assert {k:r.digest(v) for k,v in models.items()}==pin['model_sha256']
    kernel={'original':lambda:r._train(k,current,previous,prior),
            'compiled27':lambda:compiled.train(r,k,current,previous,prior),
            'compact29':lambda:compact(r,k,current,previous,prior)}
    full={'original':lambda:r.fit(k,**args),'compiled27':lambda:r27.fit(k,**args),'compact29':lambda:r29.fit(k,**args)}
    def measure(arms,check):
        names=list(arms)
        for f in arms.values():
            for _ in range(2):check(f())
        samples={name:dict(wall_ms=[],cpu_ms=[]) for name in arms}
        orderings=list(itertools.permutations(names))
        for i in range(n):
            for name in orderings[i%len(orderings)]:
                gc.collect()
                cpu=time.process_time_ns();wall=time.perf_counter_ns()
                x=arms[name]()
                end=time.perf_counter_ns();endcpu=time.process_time_ns()
                check(x)
                samples[name]['wall_ms'].append((end-wall)/1e6)
                samples[name]['cpu_ms'].append((endcpu-cpu)/1e6)
        return {name:{metric:stat(v) for metric,v in row.items()} for name,row in samples.items()}
    def memory(arms,check):
        result={}
        for name,f in arms.items():
            runs=[]
            for _ in range(2):
                gc.collect();tracemalloc.start()
                x=f()
                _,peak=tracemalloc.get_traced_memory();tracemalloc.stop()
                check(x);runs.append(peak)
            result[name]={'peaks_bytes':runs,'max_peak_bytes':max(runs)}
        return result
    nrows=len(current[0])+len(previous[0])
    blocks=pin['steps_each']//2
    new0=r._cycles(len(current[0]),r.SEED);new1=r._cycles(len(current[0]),r.SEED+1)
    repeat_block=sum(next(new0)==next(new1) for _ in range(blocks))
    retained=tuple(compiled._compile(r,b,limit) for b,limit in ((current,4096),(previous,512)))
    support=tuple(fast._support(r,b,limit) for b,limit in ((current,4096),(previous,512)))
    memory_layout={
        'reference_numeric_bytes':len(current[1])+len(previous[1]),
        'compiled27_recursive_decoded_bytes':recursive_size(retained),
        'compact29_metadata_payload_bytes':sum(len(x) for x in support),
        'compact29_recursive_metadata_bytes':recursive_size(support),
        'compact29_metadata_cap_bytes':fast.MAX_SUPPORT_BYTES,
    }
    del retained,support
    return dict(python=platform.python_version(),platform=platform.platform(),cpu_affinity=sorted(os.sched_getaffinity(0)),
                timer='wall perf_counter_ns and process_time_ns, each of six arm permutations in equal count, nearest-rank p95',
                samples_per_arm=n,source=dict(reference=compiled.REFERENCE_REPLAY_SHA,rank=compiled.REFERENCE_RANK_SHA,
                    compiled27=fast.COMPILED_SHA,compact29=hashlib.sha256(Path(fast.__file__).read_bytes()).hexdigest()),
                exact=dict(current_fit_sha=r.digest(args['current_pairs']),source_fit_sha=r.digest(args['replay_pairs']),
                           prior_sha=pin['prior_sha256'],buffer_sha=pin['buffer_numeric_sha256'],
                           models_sha=pin['model_sha256'],schedule_sha=pin['schedule_sha256']),
                work=dict(current_rows=len(current[0]),replay_rows=len(previous[0]),updates_per_arm=pin['steps_each'],
                          arms=4,blocks=blocks,same_current_row_blocks=repeat_block,
                          original_unpacks=pin['steps_each']*4,compiled27_unpacks=nrows,
                          compact29_preparation_unpacks=nrows,compact29_block_unpacks=3*blocks-repeat_block),
                layout=memory_layout,kernel=measure(kernel,check_kernel),full_fit=measure(full,check_fit),
                kernel_traced_memory=memory(kernel,check_kernel),full_fit_traced_memory=memory(full,check_fit))
if __name__=="__main__":
    p=argparse.ArgumentParser()
    p.add_argument('--studies',type=Path,required=True)
    p.add_argument('--iterations',type=int,default=18)
    p.add_argument('--out',type=Path,required=True)
    a=p.parse_args()
    if a.iterations<6 or a.iterations%6:raise ValueError("use a positive multiple of six timings")
    if hasattr(os,"sched_getaffinity"):
        allowed=sorted(os.sched_getaffinity(0));os.sched_setaffinity(0,{allowed[-3] if len(allowed)>2 else allowed[0]})
    report=run(a.studies,a.iterations)
    with a.out.open('x') as out:json.dump(report,out,sort_keys=True,indent=2,allow_nan=False)
    print(json.dumps({k:v if k not in ('kernel','full_fit') else {name:{m:{q:t for q,t in st.items() if q!='samples'} for m,st in vals.items()} for name,vals in v.items()} for k,v in report.items()},indent=2))
