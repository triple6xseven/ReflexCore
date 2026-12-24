"""Fresh threshold, binding and immutable-snapshot controls; matched CPU timing."""
import argparse,copy,json,math,random,statistics,sys,time
from pathlib import Path
M='a'*64
def percentile(xs,q):return sorted(xs)[math.ceil(len(xs)*q)-1]
def main(studies,src):
    sys.path[:0]=[str(src),str(studies/'26-bounded-continual-replay')]
    import replay_gate as old
    from prepared_gate import PreparedGate
    cal=[]
    for i in range(32):
        file=i<16
        cal.append(dict(id=i,adapter='file' if file else 'sqlite',candidate=(5,6,7),baseline=(7,6,5),margin=.005 if i==0 else .1,
                        candidate_u=-.1 if i==0 else (.4 if i<16 else None), baseline_u=0.))
    ev=range(100,612)
    g=old.calibrate(cal,model_sha=M,calibration_ids=range(32),evaluation_ids=ev)
    assert g['thresholds']=={'file':.005,'sqlite':None}
    def prep():return PreparedGate.prepare(g,model_sha=M,expected_pin=g['sha256'])
    prepared=prep()
    rows=[];rng=random.Random(27_07)
    for i in ev:
        c,b=rng.choice(old.ORDERS),rng.choice(old.ORDERS)
        margin=rng.choice([0,.005,math.nextafter(.005,math.inf),.01,.1,1.]) if c!=b else 0
        rows.append(dict(id=i,adapter='file' if i%2 else 'sqlite',margin=margin,candidate=c,baseline=b,model_sha=M))
    truth=[old.choose(g,**x) for x in rows]
    assert [prepared.choose(**x) for x in rows]==truth
    def legacy():return [old.choose(g,**x) for x in rows]
    def fast():return [prepared.choose(**x) for x in rows]
    stats={'before':[],'after':[],'after_with_prep':[]};before=legacy;after=fast
    for j in range(9):
        functions=[('before',before),('after',after)]
        if j%2:functions.reverse()
        for k,f in functions:
            t=time.process_time_ns();values=f();elapsed=time.process_time_ns()-t;assert values==truth;stats[k].append(elapsed/1e6)
        t=time.process_time_ns();p=prep();values=[p.choose(**x) for x in rows];elapsed=time.process_time_ns()-t;assert values==truth;stats['after_with_prep'].append(elapsed/1e6)
    pin=g['sha256'];f=copy.deepcopy(g);g['thresholds']['file']=None;g['evaluation_ids'].clear()
    assert [prepared.choose(**x) for x in rows]==truth
    try:PreparedGate.prepare(g,model_sha=M,expected_pin=pin)
    except ValueError:pass
    else:raise AssertionError('mutated envelope accepted')
    print(json.dumps(dict(thresholds=f['thresholds'],calls=len(rows),same=sum(x==y['baseline'] for x,y in zip(truth,rows)),cpu_time_ms={k:dict(median=statistics.median(v),samples=v) for k,v in stats.items()}),sort_keys=True,indent=2))
if __name__=='__main__':
    p=argparse.ArgumentParser();p.add_argument('--studies',type=Path,required=True);p.add_argument('--source',type=Path,required=True);a=p.parse_args();main(a.studies,a.source)
