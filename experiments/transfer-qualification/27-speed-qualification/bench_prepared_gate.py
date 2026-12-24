"""Paired CPU and wall-clock benchmark; not full agent latency."""
import argparse, gc, json, math, pathlib, statistics,time
import replay_gate as g
from prepared_gate import PreparedGate
from test_prepared_gate import make,M
def metrics(samples):
    return {'p50_ns':statistics.median(samples),'p95_ns':sorted(samples)[math.ceil(.95*len(samples))-1],'min_ns':min(samples),'max_ns':max(samples)}
def args(r,f):return {**{k:r[k] for k in ('id','adapter','margin','candidate','baseline')},'model_sha':f['model_sha']}
def benchmark(f,rows,rounds=61):
    p=PreparedGate.prepare(f,model_sha=f['model_sha'],expected_pin=f['sha256'])
    rows=[args(r,f) for r in rows];a=lambda x:g.choose(f,**x);b=lambda x:p.choose(**x)
    ref=[a(x) for x in rows];assert ref==[b(x) for x in rows]
    def run(fn):
        t=time.perf_counter_ns();c=time.process_time_ns();res=[fn(x) for x in rows];return ((time.process_time_ns()-c)/len(rows),(time.perf_counter_ns()-t)/len(rows),res)
    for _ in range(5):run(a);run(b)
    data={k:[[],[]] for k in 'ab'};prep=[]
    for i in range(rounds):
        for k,fn in (('a',a),('b',b)) if i%2==0 else (('b',b),('a',a)):
            cpu,wall,res=run(fn);assert ref==res;data[k][0].append(cpu);data[k][1].append(wall)
        t=time.process_time_ns();p2=PreparedGate.prepare(f,model_sha=f['model_sha'],expected_pin=f['sha256']);prep.append(time.process_time_ns()-t);assert p==p2
    z={k:{'cpu':metrics(c),'wall':metrics(w)} for k,(c,w) in data.items()};ps=metrics(prep)
    return dict(cases=len(rows),rounds=rounds,prepare_cpu=ps,baseline=z['a'],prepared=z['b'],
                speedup_cpu_p50=z['a']['cpu']['p50_ns']/z['b']['cpu']['p50_ns'],
                break_even_calls=math.ceil(ps['p50_ns']/(z['a']['cpu']['p50_ns']-z['b']['cpu']['p50_ns'])),
                thresholds=f['thresholds'],exact_choices=len(rows),retained_eval_ids=len(p._eval))
def main():
    a=argparse.ArgumentParser();a.add_argument('--run',type=pathlib.Path,required=True);a.add_argument('--out',type=pathlib.Path,required=True);x=a.parse_args()
    f=json.loads((x.run/'gate.json').read_text());rows=json.loads((x.run/'eval-rows.json').read_text())
    e=make();diverse=[dict(id=i,adapter=g.ADAPTERS[i%2],margin=(i%7)*.01,candidate=[5,6,7],baseline=[7,6,5]) for i in e['evaluation_ids']]
    r={'actual_study26':benchmark(f,rows),'enabled_control':benchmark(e,diverse),'qualification':'REVIEW_ONLY','note':'per decision after warmup, CPU process time and wall, alternating batches; no scoring or I/O'}
    x.out.write_text(json.dumps(r,sort_keys=True,indent=2)+'\n');print(json.dumps(r,indent=2))
if __name__=='__main__':main()
