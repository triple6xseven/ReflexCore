"""Interleaved owned fixture microbenchmark; excludes construction and mutation."""
import argparse
import json
from pathlib import Path
import statistics
import tempfile
import time

from sqlite_adapter import SQLiteAdapter as Baseline
from sqlite_candidate import SQLiteAdapter as Candidate
from rejected_fusion import SQLiteAdapter as Rejected

def stats(ns):
    s=sorted(ns);return dict(n=len(s),p50_us=statistics.median(s)/1000,p95_us=s[(len(s)*95+99)//100-1]/1000)

def main():
    p=argparse.ArgumentParser();p.add_argument('--out',type=Path,required=True);a=p.parse_args()
    result={}
    for name in ('probe','read_current','read_source'):
        with tempfile.TemporaryDirectory() as d:
            root=Path(d);spec=([bytes([i])*64 for i in range(8)],[bytes([i+8])*64 for i in range(8)])
            arms=[]
            try:
                for i,cls in enumerate((Baseline,Candidate,Rejected)):
                    path=root/str(i);path.mkdir();arms.append(cls(path,*spec))
                ns=[[],[],[]]
                for i in range(2048):
                    out=[None]*3
                    for j in (i%3,(i+1)%3,(i+2)%3):
                        fn=getattr(arms[j],name);args=(i%8,) if name=='probe' else ()
                        t=time.perf_counter_ns();out[j]=fn(*args);ns[j].append(time.perf_counter_ns()-t)
                    assert out[0]==out[1]==out[2]
                result[name]=dict(zip(('baseline','candidate','rejected_fusion'),[stats(v) for v in ns]))
            finally:
                for arm in arms:arm.close()
    a.out.write_text(json.dumps(result,sort_keys=True,indent=2)+'\n')
    print(json.dumps(result,sort_keys=True,indent=2))
if __name__=='__main__':main()
