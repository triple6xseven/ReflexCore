from pathlib import Path
from statistics import median
import tempfile
import time
import json
import os
from collections import Counter
import file_adapter_baseline
import file_adapter_cached

ARMS={"baseline":file_adapter_baseline.FileAdapter,"cached":file_adapter_cached.FileAdapter}
def record_values(n):
    src=[bytes([i])*64 for i in range(n)]
    dst=[bytes([i+80])*64 if i % 2 else x for i,x in enumerate(src)]
    return src,dst

def measure_calls(f):
    names=("open","close","stat","fstat","scandir","read","write","ftruncate","replace","unlink")
    old={n:getattr(os,n) for n in names}
    calls=Counter()
    def wrapper(n):
        def invoke(*args,**kwargs):
            calls[n]+=1
            return old[n](*args,**kwargs)
        return invoke
    for n in names:setattr(os,n,wrapper(n))
    try:f()
    finally:
        for n in names:setattr(os,n,old[n])
    return dict(calls)

def workload(adapter, kind, n, reps):
    for k in range(reps):
        if kind=="probe":
            for i in range(n):adapter.probe(i)
        elif kind=="snapshot":
            adapter.read_source();adapter.read_current()
        else:
            for i in range(n):adapter.repair(i,staged=(kind=="stage"))

report={}
with tempfile.TemporaryDirectory(prefix="file-layout-audit-") as directory:
    root=Path(directory)
    for n in [8,16]:
        for kind in ["probe","snapshot","direct","stage"]:
            instances={}
            for arm,cls in ARMS.items():
                target=root/f"{n}-{kind}-{arm}";target.mkdir()
                instances[arm]=cls(target,*record_values(n))
            try:
                calls={arm:measure_calls(lambda:workload(a,kind,n,1)) for arm,a in instances.items()}
                assert calls["baseline"]==calls["cached"],calls
                times={arm:[] for arm in instances}
                # Same generated operations, alternating order, no timing of construction.
                for pair in range(13):
                    order=("baseline","cached") if pair%2==0 else ("cached","baseline")
                    for arm in order:
                        start=time.perf_counter_ns()
                        workload(instances[arm],kind,n,30)
                        dt=time.perf_counter_ns()-start
                        if pair:times[arm].append(dt/30)
                a,b=(median(times[k])/1000 for k in ("baseline","cached"))
                key=f"{n}-{kind}"
                report[key]={"baseline_median_us_per_sweep":a,"cached_median_us_per_sweep":b,
                         "percent_change":(b/a-1)*100,"syscalls_per_sweep":calls["baseline"],
                         "raw_ns_per_sweep":times}
                print(key, f"{a:.2f}→{b:.2f}µs ({(b/a-1)*100:+.1f}%)",calls["baseline"],flush=True)
            finally:
                for a in instances.values():a.close()
Path(__file__).with_name("file-adapter-measurement.json").write_text(json.dumps(report,indent=2))
