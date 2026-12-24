"""Actual abrupt worker exits and independent restart witness panel."""
import argparse,hashlib,json,os,pathlib,subprocess,sys,tempfile
from collections import Counter
NODES=('a','b','c')
PHASES=('none','before-reserve','after-reserve','after-effect','after-settle')
HERE=pathlib.Path(__file__).with_name('durable.py')
def encode(x):return json.dumps(x,sort_keys=True,separators=(',',':'),allow_nan=False)
def call(root,task,command,*extra,crash=False):
 args=[sys.executable,str(HERE),command,str(root)]
 if command!='inspect':args+=['--task',task,'--version','v1','--grant','a,b,c']
 p=subprocess.run(args+list(extra),capture_output=True,timeout=10)
 if crash:
  if p.returncode!=73 or p.stdout:raise AssertionError('missing actual interruption')
  return {'exit_code':73}
 if p.returncode!=0:raise AssertionError('worker unexpected exit')
 return json.loads(p.stdout)
def snap(root):
 out={}
 for name in ('source','a','b','c','protected'):
  p=root/(name+'.bin')
  if p.exists():
   x=p.stat()
   out[name]=(x.st_dev,x.st_ino,x.st_size,x.st_mtime_ns,p.read_bytes())
 return out
def actual_bytes(task):
 ret={'source':hashlib.sha256(('source:'+task).encode()).digest()}
 prior='source'
 for n in NODES:
  ret[n]=hashlib.sha256(b'owned-job-v1\0'+task.encode()+b'\0v1\0'+n.encode()+b'\0'+ret[prior]).digest()
  prior=n
 return ret
def execute(rep,node,phase):
 task=f'durable-{rep}-{node}-{phase}'
 with tempfile.TemporaryDirectory(prefix='durable-panel-') as name:
  root=pathlib.Path(name)
  assert call(root,task,'init')['status']=='Ready'
  protected=b'fixture-protected-bytes'
  (root/'protected.bin').write_bytes(protected)
  for n in NODES[:NODES.index(node)]:
   assert call(root,task,'run','--node',n)['status']=='Verified'
  before=snap(root);worker=call(root,task,'run','--node',node,'--fault',phase,crash=phase!='none')
  after_worker=snap(root)
  observed=call(root,task,'inspect')
  resumed=call(root,task,'resume');after_resume=snap(root)
  again=call(root,task,'resume');final=call(root,task,'inspect');after_again=snap(root)
  expected=actual_bytes(task);unknown=phase in ('after-reserve','after-effect')
  assert resumed['status']==again['status']==final['status']==('Unknown' if unknown else 'Verified')
  i=NODES.index(node)
  assert observed['attempts']==i+(phase!='before-reserve')
  assert observed['settled']==i+(phase in ('none','after-settle'))
  assert observed['status']==('Unknown' if unknown else 'Verified' if observed['settled']==3 else 'Ready' if not observed['settled'] else 'Incomplete')
  assert all(after_worker[n]==x for n,x in before.items())
  assert all(after_resume[n]==x for n,x in after_worker.items())
  assert after_again==after_resume
  assert final['attempts']==(i+1 if unknown else 3)
  assert final['settled']==(i if unknown else 3)
  assert final['nodes'][node]['output_present']==(phase!='after-reserve')
  assert after_again['protected'][-1]==protected and after_again['source'][-1]==expected['source']
  assert all(v[-1]==expected[n] for n,v in after_again.items() if n!='protected')
  if unknown:assert after_resume==after_worker
  return {'task':task,'rep':rep,'node':node,'phase':phase,'worker':worker,'after_worker':observed,'resume':resumed,'repeat':again,'final':final,'exact_effect_bytes':True,'preexisting_identity_unchanged':True,'repeat_identity_unchanged':True,'protected_unchanged':True}
def study():
 rows=[execute(rep,n,p) for rep in range(4) for n in NODES for p in PHASES]
 assert len(rows)==60
 return {'scope':'actual child exit, local owned fixture; no power-loss claim','rows':rows,'summary':{p:dict(Counter(r['final']['status'] for r in rows if r['phase']==p)) for p in PHASES},'native_process_crashes':sum(r['worker'].get('exit_code')==73 for r in rows)}
if __name__=='__main__':
 p=argparse.ArgumentParser();p.add_argument('--out',type=pathlib.Path,required=True);a=p.parse_args()
 with a.out.open('x') as f:f.write(encode(study())+'\n')
