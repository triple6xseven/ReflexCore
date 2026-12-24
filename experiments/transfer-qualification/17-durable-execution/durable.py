"""Durable generated-file execution receipts. Trusted fixture, not a production ACL."""
from __future__ import annotations
import argparse,hashlib,json,os,pathlib,re,sqlite3,stat,tempfile,uuid
NODES=('a','b','c')
GRAPH={'a':'source','b':'a','c':'b'}
GRAPH_KEY='owned-chain-v1'
FAULTS=('none','before-reserve','after-reserve','after-effect','after-settle')
def encode(x):return json.dumps(x,sort_keys=True,separators=(',',':'),allow_nan=False)
def sha(b):return hashlib.sha256(b).hexdigest()
# Bind the actual loaded fixture's source, not a caller version string alone.
IMPLEMENTATION=sha(pathlib.Path(__file__).read_bytes())
def fail(status,detail):return {'status':status,'detail':detail}
def grant_value(s):return tuple(s.split(',')) if s else ()
def declared(task,version,grant):
 if not re.fullmatch(r'[A-Za-z0-9_-]{1,64}',task) or not re.fullmatch(r'v[0-9]{1,4}',version):raise ValueError('invalid task/version')
 if len(set(grant))!=len(grant) or not set(grant)<=set(NODES):raise ValueError('invalid grant')
 return {'task':task,'version':version,'graph':GRAPH_KEY,'grant':sorted(grant)}
def fsync_dir(root):
 fd=os.open(root,os.O_RDONLY|os.O_DIRECTORY|os.O_NOFOLLOW)
 try:os.fsync(fd)
 finally:os.close(fd)
def root_id(root):
 s=root.lstat()
 if not stat.S_ISDIR(s.st_mode) or s.st_uid!=os.geteuid() or s.st_mode&0o022:raise ValueError('root not exclusive')
 return [s.st_dev,s.st_ino]
def path(root,node):
 if node not in (*NODES,'source'):raise ValueError('invalid node')
 return root/(node+'.bin')
def read(root,node):
 p=path(root,node);fd=os.open(p,os.O_RDONLY|os.O_NOFOLLOW|os.O_NONBLOCK)
 with os.fdopen(fd,'rb') as f:
  x=os.fstat(f.fileno())
  if not stat.S_ISREG(x.st_mode) or x.st_nlink!=1:raise ValueError('nonregular/aliased artifact')
  data=f.read(33);y=os.fstat(f.fileno())
 z=p.lstat()
 key=lambda q:(q.st_dev,q.st_ino,q.st_size,q.st_mtime_ns,q.st_nlink)
 if key(x)!=key(y) or key(y)!=key(z) or len(data)!=32:raise ValueError('unstable or invalid artifact')
 return {'dev':x.st_dev,'ino':x.st_ino,'size':x.st_size,'sha256':sha(data)},data
def expected(meta,node,parent):
 return hashlib.sha256(b'owned-job-v1\0'+meta['task'].encode()+b'\0'+meta['version'].encode()+b'\0'+node.encode()+b'\0'+parent).digest()
def publish(root,node,data):
 # Refuses an existing artifact. A temp name cannot be a replay witness.
 fd,name=tempfile.mkstemp(prefix='.effect-',dir=root)
 try:
  with os.fdopen(fd,'wb') as f:f.write(data);f.flush();os.fsync(f.fileno())
  os.link(name,path(root,node),follow_symlinks=False)
  os.unlink(name);fsync_dir(root)
 finally:
  if os.path.exists(name):os.unlink(name)
def connect(root,create=False):
 p=root/'execution.sqlite'
 if not create:
  q=p.lstat()
  if not stat.S_ISREG(q.st_mode) or q.st_nlink!=1:raise ValueError('journal not regular')
  db=sqlite3.connect(p.as_uri()+'?mode=rw',uri=True,timeout=2,isolation_level=None)
 else:db=sqlite3.connect(p,timeout=2,isolation_level=None)
 db.execute('PRAGMA busy_timeout=2000');db.execute('PRAGMA synchronous=FULL')
 return db
def init(root,task,version,grant):
 meta=declared(task,version,grant)
 meta['implementation']=IMPLEMENTATION
 root.mkdir(mode=0o700,parents=False,exist_ok=True)
 meta['root']=root_id(root)
 if any(root.iterdir()):return fail('Blocked','nonempty root')
 publish(root,'source',hashlib.sha256(('source:'+task).encode()).digest())
 meta['source']=read(root,'source')[0]
 db=connect(root,True)
 try:
  db.execute('PRAGMA journal_mode=WAL')
  db.execute('BEGIN IMMEDIATE')
  db.execute('CREATE TABLE metadata (id INTEGER PRIMARY KEY CHECK(id=1), body TEXT NOT NULL)')
  db.execute('CREATE TABLE operations (node TEXT PRIMARY KEY, seq INTEGER UNIQUE NOT NULL, state TEXT NOT NULL CHECK(state IN ("Reserved","Settled")), token TEXT NOT NULL, parent TEXT NOT NULL, expected TEXT NOT NULL, output TEXT)')
  db.execute('INSERT INTO metadata VALUES (1,?)',(encode(meta),))
  db.execute('COMMIT')
 finally:db.close()
 fsync_dir(root)
 return {'status':'Ready','workflow_status':'Ready','nodes':{n:{'state':'Unattempted','output_present':False} for n in NODES},'attempts':0,'settled':0}
def load(db,root):
 # Exact table and column contract plus exact metadata binding.
 schema={r[0] for r in db.execute("SELECT name FROM sqlite_master WHERE type='table'")}
 if schema!={'metadata','operations'}:raise ValueError('journal schema mismatch')
 rows=db.execute('SELECT id,body FROM metadata').fetchall()
 if len(rows)!=1 or rows[0][0]!=1:raise ValueError('metadata count')
 meta=json.loads(rows[0][1])
 if set(meta)!={'task','version','graph','grant','root','source','implementation'} or meta['root']!=root_id(root):raise ValueError('journal root binding')
 if not isinstance(meta['implementation'],str) or not re.fullmatch(r'[a-f0-9]{64}',meta['implementation']):raise ValueError('invalid implementation key')
 if any(meta[k]!=v for k,v in declared(meta['task'],meta['version'],meta['grant']).items()):raise ValueError('journal declaration mismatch')
 ops=db.execute('SELECT node,seq,state,token,parent,expected,output FROM operations ORDER BY seq').fetchall()
 if len(ops)>3:raise ValueError('too many operations')
 for i,(node,seq,state,token,parent,want,out) in enumerate(ops):
  if node!=NODES[i] or seq!=i+1 or node not in meta['grant'] or state not in ('Reserved','Settled') or not isinstance(token,str) or not re.fullmatch(r'[a-f0-9]{32}',token) or not re.fullmatch(r'[a-f0-9]{64}',want):raise ValueError('operation identity')
  if state=='Reserved' and (i+1!=len(ops) or out is not None):raise ValueError('reserved ordering')
  if state=='Settled' and out is None:raise ValueError('settled without proof')
 return meta,ops
def authorized(meta,task,version,grant):
 d=declared(task,version,grant)
 if d['version']!=meta['version'] or meta['implementation']!=IMPLEMENTATION:return fail('Incompatible','different implementation identity or version')
 if d['task']!=meta['task'] or d['grant']!=meta['grant'] or set(grant)!=set(NODES):return fail('Blocked','exact task and full grant required')
 return None
def check(root,meta,ops):
 # Pending is never reclassified based on current bytes.
 if any(r[2]=='Reserved' for r in ops):return 'Unknown'
 if meta['implementation']!=IMPLEMENTATION:return 'Incompatible'
 try:
  if root_id(root)!=meta['root']:return 'Stale'
  parent,bytes_=read(root,'source')
  if parent!=meta['source'] or bytes_!=hashlib.sha256(('source:'+meta['task']).encode()).digest():return 'Stale'
  for node,seq,state,token,p,want,out in ops:
   value=expected(meta,node,bytes_)
   if p!=encode(parent) or want!=sha(value):return 'Stale'
   current,actual=read(root,node)
   if actual!=value or out!=encode(current):return 'Stale'
   parent,bytes_=current,actual
  if any(path(root,n).exists() or path(root,n).is_symlink() for n in NODES[len(ops):]):return 'Stale'
 except (OSError,ValueError):return 'Stale'
 return 'Verified' if len(ops)==3 else 'Ready' if not ops else 'Incomplete'
def view(root,meta,ops,status=None):
 actual=status or check(root,meta,ops)
 by={r[0]:r[2] for r in ops}
 return {'status':actual,'workflow_status':actual,'nodes':{n:{'state':{'Reserved':'Unknown','Settled':'Settled'}.get(by.get(n),'Unattempted'),'output_present':path(root,n).exists() and not path(root,n).is_symlink()} for n in NODES},'attempts':len(ops),'settled':sum(r[2]=='Settled' for r in ops)}
def inspect(root):
 try:
  db=connect(root)
  try:
   db.execute('BEGIN')
   m,ops=load(db,root);return view(root,m,ops)
  finally:db.close()
 except (OSError,ValueError,TypeError,KeyError,sqlite3.Error):return fail('Blocked','missing, malformed or foreign journal')
def crash(fault,phase):
 if fault==phase:os._exit(73)
def run(root,task,version,grant,node,fault='none'):
 if node not in NODES or fault not in FAULTS:raise ValueError('invalid invocation')
 try:db=connect(root)
 except (OSError,ValueError,sqlite3.Error):return fail('Blocked','missing or foreign journal')
 reserved=False
 try:
  db.execute('BEGIN IMMEDIATE')
  m,ops=load(db,root);denied=authorized(m,task,version,grant)
  if denied:return denied
  state=check(root,m,ops)
  if state in ('Unknown','Stale','Incompatible'):return view(root,m,ops,state)
  i=NODES.index(node)
  if i<len(ops):
   result=view(root,m,ops)
   if result['workflow_status'] in ('Ready','Incomplete','Verified'):
    result['status']='Verified';result['reused']=True
   return result
  if i!=len(ops):return fail('Incomplete','dependency not yet settled')
  crash(fault,'before-reserve')
  parent,raw=read(root,GRAPH[node]);want=expected(m,node,raw);token=uuid.uuid4().hex
  db.execute('INSERT INTO operations VALUES (?,?,?,?,?,?,NULL)',(node,i+1,'Reserved',token,encode(parent),sha(want)))
  db.execute('COMMIT');reserved=True
  crash(fault,'after-reserve')
  if check(root,m,ops) not in ('Ready','Incomplete') or read(root,GRAPH[node])[0]!=parent:raise ValueError('scope or closure changed before dispatch')
  publish(root,node,want)
  crash(fault,'after-effect')
  # Settle only own still-reserved attempt, exact metadata, prefix and actual proof.
  db.execute('BEGIN IMMEDIATE')
  next_m,fresh=load(db,root)
  if m!=next_m or not fresh or fresh[:-1]!=ops or fresh[-1][:6]!=(node,i+1,'Reserved',token,encode(parent),sha(want)):raise ValueError('reservation substituted')
  # Check prior closure separately: current node exists, so skip the
  # no-unmanaged-output check here and independently walk previous proofs.
  p,raw=read(root,'source')
  if p!=m['source']:raise ValueError('source changed')
  for prev,seq,st,old_token,pp,old_want,out in fresh[:-1]:
   v=expected(m,prev,raw);now,b=read(root,prev)
   if st!='Settled' or pp!=encode(p) or old_want!=sha(v) or out!=encode(now) or b!=v:raise ValueError('predecessor changed')
   p,raw=now,b
  proof,actual=read(root,node)
  if p!=parent or want!=expected(m,node,raw) or actual!=want:raise ValueError('effect mismatch')
  updated=db.execute('UPDATE operations SET state="Settled",output=? WHERE node=? AND token=? AND state="Reserved"',(encode(proof),node,token))
  if updated.rowcount!=1:raise ValueError('lost reservation')
  db.execute('COMMIT');reserved=False
  crash(fault,'after-settle')
  result=inspect(root)
  if result.get('workflow_status') in ('Ready','Incomplete','Verified'):result['status']='Verified';result['reused']=False
  return result
 except (OSError,ValueError,TypeError,KeyError,sqlite3.Error):
  return fail('Unknown' if reserved else 'Blocked','execution boundary failed closed')
 finally:
  if db.in_transaction:db.execute('ROLLBACK')
  db.close()
def resume(root,task,version,grant):
 for n in NODES:
  r=run(root,task,version,grant,n)
  if r['status']!='Verified':return r
 return inspect(root)
def main():
 ap=argparse.ArgumentParser();sub=ap.add_subparsers(dest='command',required=True)
 for name in ('init','run','resume','inspect'):
  p=sub.add_parser(name);p.add_argument('root',type=pathlib.Path)
  if name!='inspect':
   p.add_argument('--task',required=True);p.add_argument('--version',required=True);p.add_argument('--grant',required=True,type=grant_value)
  if name=='run':p.add_argument('--node',required=True,choices=NODES);p.add_argument('--fault',default='none',choices=FAULTS)
 a=ap.parse_args();root=a.root.absolute()
 try:
  if a.command=='init':r=init(root,a.task,a.version,a.grant)
  elif a.command=='inspect':r=inspect(root)
  elif a.command=='run':r=run(root,a.task,a.version,a.grant,a.node,a.fault)
  else:r=resume(root,a.task,a.version,a.grant)
 except (OSError,ValueError,TypeError,KeyError,sqlite3.Error):r=fail('Blocked','invalid fixture')
 print(encode(r),flush=True)
if __name__=='__main__':main()
