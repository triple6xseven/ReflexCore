"""Complementary owned-save evidence; isolated physical file/receipt clones."""
import argparse, hashlib, itertools, json, os, sys, tempfile, types
from pathlib import Path
BASE=0x33B120261224
SCENARIOS=('settled','identity_known','receipt_known','pair_needed','receipt_stale',
           'receipt_unknown','foreign_same_bytes','replace_after_reads')
POLICIES=('none','one_step','corrected32','lookahead2')
SEEDS=range(16)
def digest(b):return hashlib.sha256(b).hexdigest()
def payload(seed):return ('owned save '+str(seed)+'\n').encode()
def identity(path):
    with path.open('rb') as f:
        stat=os.fstat(f.fileno()); data=f.read()
    return (stat.st_dev,stat.st_ino,digest(data))
def load_selector(path):
    raw=Path(path).read_bytes()
    assert digest(raw)=='3258300197001970309cbd061f8cd93ab64b0c439db8da55853b13cbafc5b56e'
    text=raw.decode()
    new=text.replace('  witness=None\n  while certificate','  witness=cover(view,all_goal_records(view)) if policy=="adaptive" else None\n  while certificate')
    assert digest(new.encode())=='11bacfd0c37d53bad069f8d85c6d0d4b4cb6e0f215683529a3e32a839bb7e72e'
    assert text!=new and text.count('  witness=None\n  while certificate')==1
    mod=types.ModuleType('corrected32')
    sys.modules[mod.__name__]=mod
    exec(compile(new,'study32+initial-witness.patch','exec'),mod.__dict__)
    return mod
class Fixture:
    """A synthetic owner provides trusted original identity/revision.
    The public study never exports native inode/device IDs.
    """
    def __init__(self,dir,seed,scenario,mod):
        self.dir=dir;self.seed=seed;self.scenario=scenario;self.mod=mod
        self.src=dir/'save.txt';self.dst=dir/'copy.txt';self.rcpt=dir/'receipt.json'
        self.src.write_bytes(payload(seed));self.owner=identity(self.src);self.gen=2
        terminal={'generation':self.gen,'state':'verified','identity':list(self.owner)}
        if scenario=='receipt_stale':terminal['generation']=1
        if scenario=='foreign_same_bytes':
            p=dir/'other.txt';p.write_bytes(payload(seed));terminal['identity']=list(identity(p))
            assert tuple(terminal['identity'])!=self.owner
        if scenario!='receipt_unknown':self.rcpt.write_text(json.dumps(terminal))
        self.known={}
        if scenario in ('identity_known','settled'):
            self.known[0]=self.observe(0)
        if scenario in ('receipt_known','settled'):
            self.known[1]=self.observe(1)
        if scenario=='settled':
            # Prior completed task (not another copy). Owner has both verified
            # facts and separately settled output before the decision.
            self.dst.write_bytes(payload(seed))
        self.preexisting_verified=self.dst.exists() and self.dst.read_bytes()==payload(seed)
        self.attempts=[]
    def observe(self,key):
        m=self.mod
        if key==0:
            try: return m.T if identity(self.src)==self.owner else m.C
            except OSError:return m.U
        if key==1:
            try:r=json.loads(self.rcpt.read_text())
            except (OSError,ValueError):return m.U
            if r.get('generation')!=self.gen:return m.U
            if tuple(r.get('identity',()))!=self.owner:return m.C
            return m.T if r.get('state')=='verified' else m.U
        raise AssertionError('undeclared question')
    def reader(self,view,budget):
        outer=self; m=self.mod
        class PhysicalReader:
            def __init__(self,*args):
                self.ev=dict(outer.known);self.used=set();self.work=0;self.read_records=0;self.trace=[]
            def query(self,q):
                assert q in view.queries and q.id not in self.used and self.work+q.cost<=budget
                self.used.add(q.id);self.work+=q.cost;self.read_records+=len(q.scope);self.trace.append(q.id)
                for k in q.scope:
                    assert k not in self.ev
                    self.ev[k]=outer.observe(k);outer.attempts.append(k)
            def record(self,answer):
                return dict(answer=answer,work=self.work,queries=len(self.used),records=self.read_records,
                            unique_records=len(self.ev),duplicate_records=0,trace=self.trace[:], evidence=dict(self.ev))
        return PhysicalReader
    def goal(self,ev):
        # The final owner fence independently rechecks source identity and
        # exact content. Controlled mutation below is not arbitrary NTFS concurrency.
        if self.scenario=='replace_after_reads':
            p=self.dir/'replacement';p.write_bytes(payload(self.seed));os.replace(p,self.src)
            assert identity(self.src)!=self.owner
        if self.dst.exists():
            return 'already_settled' if self.preexisting_verified and self.verify() else 'preexisting_conflict'
        if ev.get(0)!=self.mod.T or ev.get(1)!=self.mod.T:return 'insufficient'
        with self.src.open('rb') as f:
            s=os.fstat(f.fileno()); data=f.read()
        if (s.st_dev,s.st_ino,digest(data))!=self.owner:return 'changed'
        # Retain the checked in-memory bytes; this controlled fixture is not
        # a general concurrent filesystem transaction.
        with self.dst.open('xb') as f:f.write(data)
        return 'created'
    def verify(self):
        # Separate outcome witness, no writer status or reader's claimed result.
        if not self.dst.exists(): return False
        return self.dst.read_bytes()==payload(self.seed)
def run(mod,seed,scenario,budget,policy,base):
    f=Fixture(base,seed,scenario,mod)
    # Read offers are bounded unit requests. No score or feature contains
    # the fixture scenario or unobserved values.
    view=mod.View(((0,1),),(frozenset({0}),frozenset({1})),
                  (mod.Query('point:00',frozenset({0}),1),mod.Query('point:01',frozenset({1}),1)))
    Reader=f.reader(view,budget)
    if policy=='corrected32':
        old=mod.Reader;mod.Reader=Reader
        try: d=mod.run(view,None,budget,'adaptive')
        finally:mod.Reader=old
    else:
        r=Reader()
        if policy in ('only_identity','only_receipt','pair'):
            keys={'only_identity':[0],'only_receipt':[1],'pair':[0,1]}[policy]
            for k in keys:
                if k not in r.ev and r.work<budget:r.query(view.queries[k])
        elif policy in ('one_step','lookahead2'):
            max_questions=1 if policy=='one_step' else 2
            # Structural proof reachability only, no hidden future values.
            unknown=[q for q in view.queries if not q.scope<=r.ev.keys()]
            if mod.certificate(view.deps,mod.state(view,r.ev)) is None:
                options=[qs for n in range(1,max_questions+1) for qs in itertools.combinations(unknown,n)
                         if sum(q.cost for q in qs)<=budget and set().union(*(q.scope for q in qs),r.ev.keys())=={0,1}]
                if options:
                    qs=min(options,key=lambda qs:(sum(q.cost for q in qs),tuple(q.id for q in qs)))
                    for q in qs:
                        if mod.certificate(view.deps,mod.state(view,r.ev)) is not None:break
                        r.query(q)
        elif policy!='none':raise ValueError(policy)
        d=r.record(mod.certificate(view.deps,mod.state(view,r.ev)) or mod.BUDGET)
    result=f.goal(d['evidence']); verified=f.verify()
    assert verified==(result in ('created','already_settled'))
    assert len(f.attempts)==d['work']<=budget
    assert len(set(f.attempts))==len(f.attempts)
    if scenario in ('receipt_stale','receipt_unknown','foreign_same_bytes','replace_after_reads'):assert not verified
    return dict(seed=seed,scenario=scenario,budget=budget,policy=policy,previously_known=sorted(f.known),
                decision=d['answer'],questions=f.attempts,work=d['work'],terminal=result,verified=verified)
def generate(mod):
    with tempfile.TemporaryDirectory(prefix='voi33-') as d:
        path=Path(d);rows=[]
        for i,s,b,p in itertools.product(SEEDS,SCENARIOS,range(3),POLICIES):
            root=path/f'{i}-{s}-{b}-{p}';root.mkdir()
            rows.append(run(mod,BASE+i,s,b,p,root))
        for i,s,p in itertools.product(SEEDS,SCENARIOS,('only_identity','only_receipt','pair')):
            root=path/f'{i}-{s}-direct-{p}';root.mkdir()
            rows.append(run(mod,BASE+i,s,2,p,root))
    return rows
def summarize(rows):
    out={}
    for x in rows:
        k='|'.join(map(str,(x['scenario'],x['budget'],x['policy'])))
        d=out.setdefault(k,dict(cases=0,verified=0,work=0,changed=0))
        d['cases']+=1;d['verified']+=x['verified'];d['work']+=x['work'];d['changed']+=x['terminal']=='changed'
    return out
if __name__=='__main__':
    a=argparse.ArgumentParser();a.add_argument('selector');a.add_argument('--out',type=Path,required=True);args=a.parse_args()
    args.out.mkdir(parents=True,exist_ok=True)
    rows=generate(load_selector(args.selector))
    (args.out/'rows.jsonl').write_text(''.join(json.dumps(x,sort_keys=True,separators=(',',':'))+'\n' for x in rows))
    (args.out/'summary.json').write_text(json.dumps(summarize(rows),indent=2,sort_keys=True)+'\n')
