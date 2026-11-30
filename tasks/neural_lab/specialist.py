"""Bounded nested-width text classifier pilot, including independent fixed-width baselines."""
import hashlib
import json
import os
from pathlib import Path
import struct
import time
import numpy as np

def features(text):
    out=np.zeros(128)
    for word in text.lower().split():
        for i in range(len(word)):
            h=2166136261
            for b in word[i:i+3].encode():
                h=((h^b)*16777619)&0xffffffff
            out[h%128]+=1
    return out/max(1,np.linalg.norm(out))

def main():
    root=Path(os.environ["LOCALAPPDATA"])/"ReflexNeuralLab"
    path=Path(__file__).with_name("cases.json")
    data=json.loads(path.read_text(encoding="utf-8"))
    labels=["inspect","copy","refuse"]
    x=np.array([features(v[1]) for v in data["train"]])
    y=np.eye(3)[[labels.index(v[2]) for v in data["train"]]]
    test=np.array([features(v[1]) for v in data["test"]])
    expected=[labels.index(v[2]) for v in data["test"]]
    table=(y.T@x)/y.sum(axis=0)[:,None]
    print("centroid",int(np.sum((test@table.T).argmax(axis=1)==expected)),len(test))
    for widths in [(4,),(12,),(4,12)]:
        rng=np.random.default_rng(42)
        w=rng.normal(0,.1,(128,max(widths)))
        v=rng.normal(0,.1,(max(widths),3))
        base=hashlib.sha256(w.tobytes()+v.tobytes()).hexdigest()
        start=time.perf_counter()
        for step in range(24):
            dw=np.zeros_like(w); dv=np.zeros_like(v)
            for k in widths:
                h=np.tanh(x@w[:,:k])
                logits=h@v[:k]
                p=np.exp(logits-logits.max(axis=1,keepdims=True))
                e=(p/p.sum(axis=1,keepdims=True)-y)/len(x)
                dv[:k]+=h.T@e
                dw[:,:k]+=x.T@((e@v[:k].T)*(1-h*h))
            w-=1.5*dw/len(widths); v-=1.5*dv/len(widths)
        for k in widths:
            blob=b"RNS1"+struct.pack("<I",k)+w[:,:k].astype("<f4").tobytes()+v[:k].astype("<f4").tobytes()
            dest=root/("specialist-"+("-".join(map(str,widths)))+f"-{k}.bin")
            dest.write_bytes(blob)
            result=(np.tanh(test@w[:,:k])@v[:k]).argmax(axis=1).tolist()
            print(json.dumps(dict(widths=widths,k=k,params=k*131,training_params=max(widths)*131,
                base_f64=base,sha256=hashlib.sha256(blob).hexdigest(),bytes=len(blob),outcomes=result,
                correct=sum(a==b for a,b in zip(result,expected)),n=len(test),elapsed=time.perf_counter()-start)))
if __name__=="__main__": main()
