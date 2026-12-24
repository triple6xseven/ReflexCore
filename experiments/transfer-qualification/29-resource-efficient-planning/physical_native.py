"""Read-only planner subprocess used inside generated, owned physical sessions.

Decision-only worker, no input/game/device API. The session itself retains
admission, actual probes, repair and independent output witness.
"""
import argparse,collections,importlib.util,json,math,os,pathlib,resource,statistics,subprocess,sys,time,types
from protocol import *
from bench_worker import read_exact
sys.dont_write_bytecode=True
def load(name,p):
    spec=importlib.util.spec_from_file_location(name,p);m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m);return m
def stat(xs):return dict(n=len(xs),p50_us=statistics.median(xs)/1000,p95_us=sorted(xs)[math.ceil(.95*len(xs))-1]/1000)
def main():
    a=argparse.ArgumentParser()
    for arg in ('studies','run','native','out'):a.add_argument('--'+arg,type=pathlib.Path,required=True)
    a.add_argument('--rounds',type=int,default=5);a=a.parse_args()
    s=a.studies.resolve();s16=s/'16-goal-order-transfer';s24=s/'24-reused-observation-challenge';s26=s/'26-bounded-continual-replay';s27=s/'27-speed-qualification';s28=s/'28-physical-execution-speed'
    sys.path[:0]=[str(s16),str(s26),str(s27),str(s/'25-frozen-residual-ranker')]
    import experiment as e,panel26,marginal_fast as fast
    session=load('session',s24/'session24.py');integrity=load('integrity',s24/'integrity.py');candidate_file=load('prepared_file',s28/'file-adapter'/'prepared_file_adapter.py').PreparedLayoutFileAdapter
    candidate_sqlite=load('owned_sql',s28/'sqlite-adapter'/'sqlite_candidate.py').SQLiteAdapter
    witness=load('witness_full8',s28/'witness'/'full8'/'witness_fast.py')
    pairs=witness.bind(integrity)
    verification=types.SimpleNamespace(pairs=pairs,sha=integrity.sha,pin=integrity.pin)
    r=lambda p:json.loads(p.read_bytes())
    ref={x['receipt']['id']:{'receipt':x['receipt'],'audit':x['audit']} for x in r(a.run/'selected-receipts.json') if x['policy']=='gated'}
    frozen=r(a.run/'gate.json')
    # This benchmark is explicitly the abstention-only gate. No hidden bypass of
    # a candidate that could legally override the exact marginal baseline.
    if frozen['thresholds']!={'file':None,'sqlite':None}:raise ValueError('not an abstention-only panel')
    cases=[c for c in panel26.build(s)[0] if c['id'] in ref];assert len(cases)==len(ref)==128
    prior={c['id']:e.observed_prior(c) for c in cases}
    obs=r(a.run/'observations.json')
    def materialize(c):
        t=e.tempfile.TemporaryDirectory(prefix='native-planner-owned-')
        try:
            maker=candidate_file if c['engine']=='file' else candidate_sqlite
            return t,maker(pathlib.Path(t.name),list(c['expected']),list(c['initial']))
        except BaseException:t.cleanup();raise
    adapters=types.SimpleNamespace(materialize=materialize,closure=e.closure)
    p=subprocess.Popen([str(a.native.resolve())],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,bufsize=0)
    def trial(c,arm):
        decision=[]
        def decide(v):
            # Real current view still comes from session24, which independently
            # matches the observed records to the current owned materialization.
            assert [list(x) for x in v['observed']]==obs[str(c['id'])]['observed']
            t=time.perf_counter_ns()
            if arm=='python':
                b=fast.pick_order(v['graph'],v['weights'],v['cap'],v['prior'],v['observed'])
            else:
                f=request(dict(id=c['id'],graph=v['graph'],weights=v['weights'],cap=v['cap']),v['prior'],v['observed'])
                p.stdin.write(f);p.stdin.flush()
                id,status,best,den,n=unpack_response(read_exact(p.stdout,RESPONSE.size))
                if id!=c['id'] or status!=0:raise ValueError('uncertain planner response; no dispatch')
                b=fast.ORDERS[best]
            decision.append(time.perf_counter_ns()-t);return b
        t=time.perf_counter_ns();cp=time.process_time_ns()
        rec,log=session.run(adapters,verification,c,prior[c['id']],decide,mode='reuse')
        wall=time.perf_counter_ns()-t;cpu=time.process_time_ns()-cp
        log['events_pin']=integrity.pin(log.pop('events'))
        assert {'receipt':rec,'audit':log}==ref[c['id']]
        return wall,cpu,decision[0]
    samples={k:collections.defaultdict(list) for k in ('python','native')}
    try:
        # Prepare persistent worker once and warm both adapters.
        for c in (cases[0],cases[-1]):
            for k in samples:trial(c,k)
        for i in range(a.rounds):
            for c in cases[i:]+cases[:i]:
                for k in (('python','native') if (i+c['id'])%2==0 else ('native','python')):
                    samples[k][c['engine']].append(trial(c,k))
        mem={}
        for line in pathlib.Path(f'/proc/{p.pid}/status').read_text().splitlines():
            if line.startswith(('VmRSS:','VmHWM:')):
                k,v,_=line.split();mem[k[:-1]]=int(v)
        p.stdin.close();assert p.wait(timeout=5)==0,p.stderr.read()
        out=dict(qualification='REVIEW_ONLY',cases=len(cases),rounds=a.rounds,matched_physical_pairs=len(cases)*a.rounds,all_exact=True,planner_worker_rss_kib=mem,
                 arms={k:{eng:{tag:stat([x[i] for x in vv]) for i,tag in enumerate(('whole_wall','orchestrator_cpu_excludes_worker','decision_wall'))} for eng,vv in by.items()} for k,by in samples.items()},
                 scope='existing Study28 owned fixture adapters, disabled learned gate only, native exact marginal across fixed pipe; wall includes worker computation, actual physical file and SQL I/O; Python orchestrator remains; worker RSS is incremental not total; no Windows task claim')
        a.out.write_text(json.dumps(out,indent=2,sort_keys=True)+'\n');print(json.dumps(out,indent=2))
    finally:
        if p.poll() is None:p.kill();p.wait()
if __name__=='__main__':main()
