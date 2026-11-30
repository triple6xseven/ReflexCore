"""Shadow-only 2x2x2 CPU specialist comparison on frozen new phrases."""
import hashlib
import itertools
import json
import mmap
import os
from pathlib import Path
import statistics
import struct
import time

os.environ["OPENBLAS_NUM_THREADS"] = "1"
os.environ["OMP_NUM_THREADS"] = "1"
import numpy as np
from specialist import features
from fetch import ROOT


SCRIPTS = Path(__file__).parent
LABELS = ["inspect","copy","refuse"]
LEDGER = json.loads((SCRIPTS.parents[1]/"docs/NEURAL-PILOT-RESULTS.json").read_text())
DIGESTS = {r["k"]:r["sha256"] for r in LEDGER["widths"] if r["widths"]==[4,12]}


def materialize(width, mapped):
    path=ROOT/f"specialist-4-12-{width}.bin"
    with path.open("rb") as file:
        data=mmap.mmap(file.fileno(),0,access=mmap.ACCESS_READ) if mapped else file.read()
    if hashlib.sha256(data).hexdigest()!=DIGESTS[width] or data[:8]!=b"RNS1"+struct.pack("<I",width):
        raise ValueError("unapproved specialist export")
    return data


def predict(data, width, text):
    weights=np.frombuffer(data,dtype="<f4",offset=8)
    hidden=np.tanh(features(text) @ weights[:128*width].reshape(128,width))
    return LABELS[int((hidden @ weights[128*width:].reshape(width,3)).argmax())]


def transport_test():
    validation=json.loads((SCRIPTS/"cases.json").read_text(encoding="utf-8"))["validation"]
    selected={}
    for language in ("en","ru"):
        sample=[(txt,label) for lang,txt,label in validation if lang==language]
        selected[language]=min((4,12),key=lambda width:(-sum(predict(materialize(width,False),width,txt)==label for txt,label in sample),width))
    return selected


def main():
    selected=transport_test()
    final=json.loads((SCRIPTS/"ablation-cases.json").read_text(encoding="utf-8"))
    cells=list(itertools.product((False,True),repeat=3))
    scores={cell:[] for cell in cells}
    deadline=time.monotonic()+60
    for rep in range(7):
        for cell in cells[rep:]+cells[:rep]:
            conditional,mapped,retain=cell
            cached=None
            key=None
            correct=correct_supported=hits=bytes_touched=0
            elapsed=[]
            try:
                for lang,txt,label in final:
                    if time.monotonic()>=deadline:
                        raise TimeoutError("ablation deadline")
                    start=time.perf_counter_ns()
                    width=selected[lang] if conditional else 12
                    identity=(width,DIGESTS[width])
                    if retain and key==identity:
                        hits+=1
                    else:
                        if isinstance(cached,mmap.mmap):
                            cached.close()
                        cached=materialize(width,mapped)
                        key=identity
                        bytes_touched+=len(cached)
                    choice=predict(cached,width,txt)
                    elapsed.append(time.perf_counter_ns()-start)
                    correct+=choice==label
                    correct_supported+=choice==label and label!="refuse"
                scores[cell].append((sum(elapsed)/len(elapsed),correct,correct_supported,hits,bytes_touched))
            finally:
                if isinstance(cached,mmap.mmap):
                    cached.close()
    print(json.dumps({"schema":"reflex.neural.specialist.factorial.v1","shadow":True,"selected_widths":selected,
        "distinct_cases":len(final),"repetitions":7,"cells":[dict(select=key[0],map=key[1],cache=key[2],
        mean_us=statistics.mean(r[0] for r in rows)/1000,pass_mean_us=[round(r[0]/1000,2) for r in rows],
        exact_per_pass=rows[0][1],supported_correct_per_pass=rows[0][2],cache_hits_per_pass=rows[0][3],
        bytes_hashed_per_pass=rows[0][4]) for key,rows in scores.items()]}))


if __name__=="__main__":
    main()
