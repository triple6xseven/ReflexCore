"""Fresh benign physical session equivalence; no external data, action/GUI or model."""
import argparse,collections,copy,hashlib,importlib.util,itertools,json,os,sqlite3,sys,tempfile,time,types
from pathlib import Path
from unittest.mock import patch
sys.dont_write_bytecode=True
def load(name,path):
    spec=importlib.util.spec_from_file_location(name,path);m=importlib.util.module_from_spec(spec);sys.modules[name]=m;spec.loader.exec_module(m);return m
def require(x,msg):
    if not x:raise ValueError(msg)
def init(studies):
    p16=studies/'16-goal-order-transfer';p24=studies/'24-reused-observation-challenge';p26=studies/'26-bounded-continual-replay'
    sys.path.insert(0,str(p16))
    e=load('baseline_exp',p16/'experiment.py')
    panel=load('panel28_control',p26/'panel26.py')
    s=load('baseline_session',p24/'session24.py')
    witness=load('baseline_integrity',p24/'integrity.py')
    independent=load('independent_control',p24/'independent-review'/'independent_session.py')
    return e,panel,s,witness,independent
class Counts:
    def __init__(self):self.current=collections.Counter()
    def __enter__(self):
        from contextlib import ExitStack
        self.stack=ExitStack()
        def wrap(name,f):
            def counted(*a,**kw):
                self.current[name]+=1
                r=f(*a,**kw)
                if name=='read':self.current['read_bytes']+=len(r)
                if name=='write':self.current['write_bytes']+=r
                return r
            return counted
        for n in ('open','close','read','write','stat','fstat','scandir','ftruncate','replace'):
            self.stack.enter_context(patch.object(os,n,wrap(n,getattr(os,n))))
        f=sys.modules.get('candidate_file')
        if f is not None and hasattr(f,'_openat2'):
            self.stack.enter_context(patch.object(f,'_openat2',wrap('openat2',f._openat2)))
        connect=sqlite3.connect
        def db(*a,**kw):
            self.current['sql_connect']+=1
            con=connect(*a,**kw)
            def trace(statement):
                words=statement.strip().split()
                k=words[0].upper() if words else 'empty'
                self.current['sql_'+k]+=1
            con.set_trace_callback(trace)
            return con
        self.stack.enter_context(patch.object(sqlite3,'connect',db))
        return self.current
    def __exit__(self,*args):return self.stack.__exit__(*args)
def candidate_exp(e,file,sql):
    # Reuse exact original materialize but with only adapter classes substituted.
    fm=load('candidate_file',file) if file else None
    f=getattr(fm,'PreparedLayoutFileAdapter',getattr(fm,'FastFileAdapter',fm.FileAdapter)) if fm else e.FileAdapter
    q=load('candidate_sql',sql).SQLiteAdapter if sql else e.SQLiteAdapter
    v=types.SimpleNamespace(**vars(e));v.FileAdapter=f;v.SQLiteAdapter=q
    for name in ('materialize','observed_prior'):
        old=getattr(e,name);setattr(v,name,types.FunctionType(old.__code__,vars(v),name,old.__defaults__,old.__closure__))
    return v
def candidates(panel):
    # Fresh ordinals absent from Study26 selected IDs. No outcome filtering.
    result=[]
    for role in ('file_eval','sqlite_eval'):
        for ordinal in range(304,320):
            c=panel.candidate(role,ordinal)
            if c['fault'] in ('unknown','revoked'):
                # Fault-control case intentionally dispatches at least one valid repair.
                c['cap']=8;c['initial']=[hashlib.sha512(f'audit28-fault:{c["id"]}:{i}'.encode()).digest() for i in range(8)]
            result.append(c)
    return result
def call(e,s,w,c,mode,order):
    seen=[]
    def select(view):
        require(set(view)=={'graph','weights','cap','prior','observed'},'planner received privileged field')
        seen.append(view);return order
    r,a=s.run(e,w,c,list(c['old']),select,mode=mode)
    require(len(seen)==1,'callback count')
    return r,a
def exact(e,a,s0,s1,w0,w1,ind,panel):
    tempfile.gettempdir()  # Initialize process-global tempdir probe outside counters.
    result={k:{'attempts':0,'status':collections.Counter(),'logical_probes':0,'effect_reads':0,'writes':0,'before':collections.Counter(),'after':collections.Counter()} for k in ('file','sqlite')}
    for c in candidates(panel):
        manifest=e.case_manifest(c)
        for mode,order in itertools.product(('reuse','stale','reread'),ind.ORDERS):
            with Counts() as before:r,au=call(e,s0,w0,c,mode,order)
            with Counts() as after:z,az=call(a,s1,w1,c,mode,order)
            ex=ind.verify(manifest,mode,z)
            require(r==z and au==az,'receipt/audit mismatch')
            require(az['post_pin']==ex['post_pin'] and ind.pin(az['events'])==ex['events_pin'] and az['pre_witness']==ex['pre_witness'],'independent witness mismatch')
            stat=result[c['engine']];stat['attempts']+=1;stat['status'][z['status']]+=1;stat['logical_probes']+=z['probes'];stat['effect_reads']+=z['effect_reads'];stat['writes']+=z['writes'];stat['before'].update(before);stat['after'].update(after)
    return result
def main():
    p=argparse.ArgumentParser()
    p.add_argument('--studies',type=Path,required=True)
    for k in ('file','sqlite','integrity','session'):p.add_argument('--'+k,type=Path)
    opt=p.parse_args();e,panel,s,w,ind=init(opt.studies);ce=candidate_exp(e,opt.file,opt.sqlite)
    im=load('candidate_integrity',opt.integrity) if opt.integrity else None
    pairs=(im.bind(w) if hasattr(im,'bind') else im.pairs) if im else w.pairs
    ci=types.SimpleNamespace(pairs=pairs,sha=w.sha,pin=w.pin)
    cs=load('candidate_session',opt.session) if opt.session else s
    print(json.dumps(exact(e,ce,s,cs,w,ci,ind,panel),sort_keys=True,indent=2))
if __name__=='__main__':main()
