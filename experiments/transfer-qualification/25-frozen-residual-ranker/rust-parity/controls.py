"""Generate disposable synthetic parity controls; no trained model or real data."""
import argparse,hashlib,importlib.util,json,math,random,sys
from pathlib import Path
def main():
    parser=argparse.ArgumentParser()
    parser.add_argument('studies',type=Path)
    parser.add_argument('out',type=Path)
    a=parser.parse_args()
    prior=a.studies/'16-goal-order-transfer'
    sys.path.insert(0,str(prior))
    import model
    spec=importlib.util.spec_from_file_location('study16',prior/'experiment.py')
    e=importlib.util.module_from_spec(spec);spec.loader.exec_module(e)
    r=random.Random(74192)
    base=model._fresh(874246)
    residual=[r.uniform(-1,1) for _ in range(22)]
    scratch=[r.uniform(-1,1) for _ in range(22)]
    records=[]
    for c in e.cases():
        memberships=[e.closure(c['graph'],g) for g in e.GOALS]
        if set(c['scope'])<=set(c['grant']):
            ids=sorted(c['scope'],key=lambda i:(-sum(i in g for g in memberships),i))[:2]
        else:ids=[]
        observed={i:c['initial'][i]==c['expected'][i] for i in ids}
        p=c['old'];mixed=[observed.get(i,v) for i,v in enumerate(p)]
        row={k:c[k] for k in ('id','graph','weights','cap')}
        row.update(prior=p,observed=list(observed.items()),reference=[])
        for o in e.ORDERS:
            cl=[e.closure(c['graph'],g) for g in o]
            x=e.features(c,o,mixed)
            x+=[sum(i in observed for i in g)/8 for g in cl]
            x+=[sum(i in observed and not observed[i] for i in g)/8 for g in cl]
            x+=[sum(i in observed and p[i]!=observed[i] for i in g)/8 for g in cl]
            y=model.predict(base,x[:13])
            row['reference'].append(dict(order=o,features=x,base=y,
                 residual=y+math.fsum(w*v for w,v in zip(residual,x)),
                 scratch=math.fsum(w*v for w,v in zip(scratch,x))))
        records.append(row)
    data=json.dumps(dict(base=base,residual=residual,scratch=scratch,cases=records),allow_nan=False,sort_keys=True,separators=(',',':')).encode()
    with a.out.open('xb') as f:f.write(data)
    print(hashlib.sha256(data).hexdigest())
if __name__=='__main__':main()
