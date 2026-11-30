"""Bounded Windows file-read pilot on seeded synthetic expert accesses."""
from collections import Counter, OrderedDict, defaultdict
from pathlib import Path
import tempfile
import random
import time
import json

BLOCK=65536
def trace(seed,n):
    rng=random.Random(seed)
    last=0
    for _ in range(n):
        task=rng.randrange(2)
        step=(1,5)[task] if rng.random()<.85 else rng.randint(1,8)
        current=(last+step)%32
        yield task,last,current
        last=current

def replay(policy,file,learned):
    cache=OrderedDict()
    hits=useful=wasted=reads=stall=0
    start=time.perf_counter_ns()
    def fetch(index,prefetch):
        nonlocal reads,wasted
        if index in cache:return
        if len(cache)==4:
            _,(_,unused)=cache.popitem(last=False)
            wasted+=unused
        data=None
        if file is not None:
            file.seek(index*BLOCK)
            data=file.read(BLOCK)
            assert len(data)==BLOCK and data[:1]==bytes([index])
        reads+=1
        cache[index]=(data,prefetch)
    for task,last,current in trace(71,256):
        if policy=="sequential":fetch((last+1)%32,True)
        if policy=="trained":fetch((last+learned[task])%32,True)
        t=time.perf_counter_ns()
        if policy!="demand" and current in cache:
            hits+=1
            data,prefetched=cache.pop(current)
            useful+=prefetched
            cache[current]=(data,False)
        else:
            fetch(current,False)
        stall+=time.perf_counter_ns()-t
        if policy=="demand": cache.clear()
    wasted+=sum(int(item[1]) for item in cache.values())
    return dict(mode="file" if file is not None else "trace",policy=policy,n=256,hit=hits,useful=useful,wasted=wasted,
                requested_bytes=reads*BLOCK,bytes_read=reads*BLOCK if file is not None else 0,
                foreground_read_ns=stall,total_ns=time.perf_counter_ns()-start,
                retained_payload_limit=BLOCK*(1 if policy=="demand" else 4))

def main():
    counts=defaultdict(Counter)
    for task,last,current in trace(19,512):
        counts[task][(current-last)%32]+=1
    learned={task:count.most_common(1)[0][0] for task,count in counts.items()}
    for policy in ("demand","lru","sequential","trained"):
        print(json.dumps(replay(policy,None,learned)))
    with tempfile.TemporaryFile(buffering=0) as f:
        for i in range(32): f.write(bytes([i])*BLOCK)
        for policy in ("demand","lru","sequential","trained"):
            print(json.dumps(replay(policy,f,learned)))
if __name__=="__main__":main()
