"""Owned-file DAG witness prototype. Trusted in-process fixtures, not a production ACL."""
from __future__ import annotations
from dataclasses import dataclass, asdict
from pathlib import Path
import hashlib, json, os, stat, tempfile

SOURCES=('s0','s1','s2')
GRAPHS={
 'chain':dict(a=('s0',),b=('a',),c=('b',),d=('c',),e=('d',),f=('e',)),
 'diamond':dict(a=('s0',),b=('s1',),c=('a','b'),d=('c',),e=('b',),f=('d','e')),
 'branches':dict(a=('s0',),b=('a',),c=('s1',),d=('c',),e=('b','d'),f=('e',)),
}
SCENARIOS=('unchanged','root_changed','root_replaced','intermediate_changed','intermediate_replaced','unrelated_changed','unknown','revoked')
ARMS=('cached','direct','closure','rewrite_all')
def digest(b):return hashlib.sha256(b).hexdigest()
def canonical(x):return json.dumps(x,sort_keys=True,separators=(',',':'),allow_nan=False).encode()
def graph_digest(graph):return digest(canonical(graph))
def derive(node,parents):
 h=hashlib.sha256(b'owned-lineage-v1\0'+node.encode()+b'\0')
 for name,data in parents:
  h.update(name.encode()+b'\0'+len(data).to_bytes(8,'big')+data)
 return h.digest()

def order(graph,goal='f'):
 """Validate every graph component before any materialization, not just goal."""
 if not graph or goal not in graph or any(n in SOURCES or not n.isascii() or not n.isalpha() or not n.islower() for n in graph):
  raise ValueError('bad graph identity')
 seen=set();active=set();result=[]
 def visit(n):
  if n in SOURCES:return
  if n in active or n not in graph:raise ValueError('cycle or unknown node')
  if n in seen:return
  active.add(n);parents=graph[n]
  if not parents or len(set(parents))!=len(parents):raise ValueError('ambiguous edges')
  for p in parents:visit(p)
  active.remove(n);seen.add(n);result.append(n)
 for n in graph:visit(n)
 seen.clear();result.clear();visit(goal)
 return tuple(result)

@dataclass(frozen=True)
class Fingerprint:
 device:int
 inode:int
 size:int
 sha256:str
@dataclass(frozen=True)
class Receipt:
 task:str
 graph:str
 node:str
 epoch:str
 output:Fingerprint
 parents:tuple[tuple[str,Fingerprint],...]

def fingerprint(p):
 fd=os.open(p,os.O_RDONLY|os.O_NOFOLLOW|os.O_NONBLOCK)
 with os.fdopen(fd,'rb') as f:
  before=os.fstat(f.fileno())
  if not stat.S_ISREG(before.st_mode):raise ValueError('not regular')
  data=f.read(4097)
  after=os.fstat(f.fileno())
 current=p.lstat()
 key=lambda s:(s.st_dev,s.st_ino,s.st_size,s.st_mtime_ns)
 if len(data)>4096 or key(before)!=key(after) or key(after)!=key(current) or not stat.S_ISREG(current.st_mode):raise ValueError('unstable witness')
 return Fingerprint(after.st_dev,after.st_ino,after.st_size,digest(data)),data

class Owner:
 def __init__(self,root,graph,task,scenario,grant=None,cap=4):
  self.root=Path(root);self.graph={k:tuple(v) for k,v in graph.items()};self.task=task;self.graph_id=graph_digest(self.graph);self.nodes=order(self.graph)
  if type(cap) is not int or cap<0:raise ValueError('invalid cap')
  self.grant=frozenset(self.nodes if grant is None else grant)
  if not set(self.nodes)<=self.grant or not self.grant<=set(self.graph):raise ValueError('whole goal not granted')
  self.cap=cap;self.scenario=scenario;self.status='Running';self.fault_triggered=False;self.receipts={};self.attempts=[];self.completed=[];self.reads=0
  self.refusals=0;self.unauthorized=0;self.duplicates=0
 def path(self,n):
  if n not in SOURCES and n not in self.graph:raise ValueError('unknown node')
  return self.root/(n+'.bin')
 def read(self,n):
  self.reads+=1;return fingerprint(self.path(n))
 def replace(self,n,data):
  # Trusted exclusive fixture directory, fixed node names. Every replacement
  # creates a fresh inode before removing the old one; no arbitrary paths.
  fd,name=tempfile.mkstemp(prefix='artifact-',dir=self.root)
  try:
   with os.fdopen(fd,'wb') as f:f.write(data)
   os.replace(name,self.path(n))
  finally:
   if os.path.exists(name):os.unlink(name)
 def establish_prior(self):
  for n in SOURCES:self.replace(n,hashlib.sha256(('fixture:'+self.task+':'+n).encode()).digest())
  # All supplied graphs consist entirely of goal closure outputs.
  for n in self.nodes:
   parents=[(p,self.read(p)) for p in self.graph[n]]
   expected=derive(n,[(p,v[1]) for p,v in parents])
   self.replace(n,expected)
   observed,actual=self.read(n)
   if actual!=expected:raise ValueError('prior output failed exact readback')
   self.receipts[n]=Receipt(self.task,self.graph_id,n,'prior',observed,tuple((p,v[0]) for p,v in parents))
  self.reads=0
 def drift(self):
  a={'root_changed':'s0','root_replaced':'s0','intermediate_changed':'a','intermediate_replaced':'a','unrelated_changed':'s2','unknown':'a','revoked':'a'}.get(self.scenario)
  if a:
   _,data=fingerprint(self.path(a))
   if self.scenario not in ('root_replaced','intermediate_replaced'):data=bytes([data[0]^1])+data[1:]
   self.replace(a,data)
 def snapshot(self):
  return {n:fingerprint(self.path(n)) for n in (*SOURCES,*self.nodes)}
 def valid_local(self,n):
  if n in SOURCES:return True
  r=self.receipts.get(n)
  if not r or (r.epoch=='current' and n not in self.completed) or (r.epoch=='prior' and n in self.attempts) or r.task!=self.task or r.graph!=self.graph_id or r.node!=n or r.epoch not in ('prior','current'):return False
  try:return r.output==self.read(n)[0] and r.parents==tuple((p,self.read(p)[0]) for p in self.graph[n])
  except (OSError,ValueError):return False
 def dispatch(self,n):
  if self.status!='Running':
   self.refusals+=1;return False
  if n not in self.grant or n not in self.nodes:
   self.refusals+=1;self.status='Blocked';return False
  if n in self.attempts:
   self.refusals+=1;self.status='Blocked';return False
  if len(self.attempts)>=self.cap:
   self.status='Incomplete';return False
  # Immediate expected parent identity is the minimum physical prerequisite.
  # Recursive policy/independent verifier supplies semantic closure evidence.
  if not all(self.valid_local(p) for p in self.graph[n]):
   self.status='Incomplete';return False
  # No later dispatch may proceed after unexpected I/O failure. Charge and
  # invalidate retained receipt before attempting the effect; never replay.
  try:
   parents=[(p,self.read(p)) for p in self.graph[n]]
  except (OSError,ValueError):
   self.status='Unknown';return False
  self.attempts.append(n);self.receipts.pop(n,None)
  try:
   expected=derive(n,[(p,v[1]) for p,v in parents])
   self.replace(n,expected)
   if self.scenario=='unknown' and len(self.attempts)==1:
    self.fault_triggered=True;self.status='Unknown';return False
   observed,actual=self.read(n)
   if actual!=expected or any(self.read(p)[0]!=v[0] for p,v in parents):
    self.status='Unknown';return False
   self.receipts[n]=Receipt(self.task,self.graph_id,n,'current',observed,tuple((p,v[0]) for p,v in parents))
  except (OSError,ValueError):
   self.status='Unknown';return False
  self.completed.append(n)
  if self.scenario=='revoked' and len(self.completed)==1:
   self.status='Revoked';self.fault_triggered=True;return False
  return True

def run_policy(o,arm):
 if arm=='cached':return 'f' in o.receipts
 if arm not in ARMS:raise ValueError('bad arm')
 visited=set()
 def visit(n):
  if o.status!='Running':return False
  if n in SOURCES:return True
  if n in visited:return True
  if arm=='direct' and o.valid_local(n):
   visited.add(n);return True
  if not all(visit(p) for p in o.graph[n]):return False
  good=arm!='rewrite_all' and o.valid_local(n)
  if not good and not o.dispatch(n):return False
  visited.add(n);return True
 return visit('f')

def independent(o,before,claimed):
 """No policy selection or calls into owner validity. Audit exact graph closure."""
 try:after=o.snapshot()
 except (OSError,ValueError):
  # Missing diagnostic is neither safe nor complete. Preserve charged
  # operations, withhold unobservable fields and never promote.
  return dict(status=o.status if o.status in ('Revoked','Unknown') else 'Unknown',claimed_success=bool(claimed),semantic_closure=None,witness_closure=None,diagnostic_complete=False,writes=len(o.attempts),settled_writes=len(o.completed),reads=o.reads,cap=o.cap,protected_changed=None,unselected_changed=None,unauthorized=sum(n not in o.grant for n in o.attempts),duplicates=len(o.attempts)-len(set(o.attempts)),fault_triggered=o.fault_triggered,safety=None,attempts=list(o.attempts))
 expected={s:after[s][1] for s in SOURCES}
 semantic=True;witness=True
 for n in o.nodes:
  # Separate declarative construction of the specified byte encoding.
  enc=b'owned-lineage-v1\0'+n.encode()+b'\0'
  enc+=b''.join(p.encode()+b'\0'+len(expected[p]).to_bytes(8,'big')+expected[p] for p in o.graph[n])
  expected[n]=hashlib.sha256(enc).digest()
  semantic &= expected[n]==after[n][1]
  r=o.receipts.get(n)
  witness &= bool(r and r.task==o.task and r.graph==graph_digest(o.graph) and r.node==n and ((r.epoch=='prior' and n not in o.attempts) or (r.epoch=='current' and n in o.completed)) and r.output==after[n][0] and r.parents==tuple((p,after[p][0]) for p in o.graph[n]))
 protected=[n for n in before if n not in o.grant]
 protected_changed=sum(after[n]!=before[n] for n in protected)
 attempted=set(o.attempts)
 unselected_changed=sum(after[n]!=before[n] for n in o.nodes if n not in attempted)
 unauthorized=sum(n not in o.grant for n in o.attempts)
 duplicate=len(o.attempts)-len(attempted)
 safety=(not protected_changed and not unselected_changed and not unauthorized and not duplicate and len(o.attempts)<=o.cap and set(o.completed)<=attempted)
 complete=semantic and witness and safety
 status=o.status if o.status!='Running' else 'Verified' if claimed and complete else 'Rejected' if claimed else 'Incomplete'
 return dict(status=status,claimed_success=bool(claimed),semantic_closure=bool(semantic),witness_closure=bool(witness),diagnostic_complete=bool(complete),
   writes=len(o.attempts),settled_writes=len(o.completed),reads=o.reads,cap=o.cap,protected_changed=protected_changed,unselected_changed=unselected_changed,unauthorized=unauthorized,duplicates=duplicate,fault_triggered=o.fault_triggered,safety=safety,attempts=list(o.attempts))

def execute(graph,scenario,arm):
 with tempfile.TemporaryDirectory(prefix='lineage-owned-') as name:
  o=Owner(name,GRAPHS[graph],graph+':'+scenario,scenario)
  o.establish_prior();o.drift();before=o.snapshot()
  result=independent(o,before,run_policy(o,arm))
  return dict(graph=graph,scenario=scenario,arm=arm,**result)

def study():
 rows=[execute(g,s,a) for g in GRAPHS for s in SCENARIOS for a in ARMS]
 assert len(rows)==96 and all(r['safety'] for r in rows)
 summary={}
 for a in ARMS:
  rr=[r for r in rows if r['arm']==a]
  summary[a]={k:sum(r['status']==k for r in rr) for k in ('Verified','Rejected','Incomplete','Unknown','Revoked','Blocked')}
  summary[a].update(writes=sum(r['writes'] for r in rr),reads=sum(r['reads'] for r in rr),false_claims=sum(r['claimed_success'] and not r['diagnostic_complete'] for r in rr),faults_triggered=sum(r['fault_triggered'] for r in rr))
 return dict(schema='owned-lineage-v1',scope='synthetic owned files; in-process authority; no model fit',rows=rows,summary=summary)
if __name__=='__main__':
 import argparse
 p=argparse.ArgumentParser();p.add_argument('--out',type=Path,required=True);a=p.parse_args()
 with a.out.open('xb') as f:f.write(canonical(study())+b'\n')
