"""Actual native portable reader coverage for all admitted publicly reviewed slots."""
import argparse,collections,hashlib,importlib.util,json,pathlib,subprocess
PINS={"engine":"1416074d0599f2b7e187bae8f40a2dc4cfd6f62c9da50ee24c6c7c0f6e03d1ad","vocabulary":"c1cb5ca2fa9b05e875b56dce0c384ca07db231d00b2428b54b08d7f03766d1cb","facts":"ada09bbb9726027d50306f89fc7bc82f13c950754628caf6d779b6bf3fb81007","descriptors":"34d18837dd646fded234d3c87e19ab99888e28e370087c4fe9663762efc879a5","reader":"81c35fadbefd16492385434f58523b04529b7cbc5bc6440e5212ea8a6fc7d123"}
SLOTS=("scope","subject","predicate","phase")
REVISION="61cccc4e8b8c76f2d8f4987c31686fb47da11534"
CATALOGUE="644baa7fc8e962a842e41938d2c84149c3488fbf"
def sha(b):return hashlib.sha256(b).hexdigest()
def main():
 p=argparse.ArgumentParser()
 for k in (*PINS,'repo','output'):p.add_argument('--'+k,required=True)
 a=p.parse_args()
 def raw(k):
  b=pathlib.Path(getattr(a,k)).read_bytes();assert sha(b)==PINS[k];return b
 vals={k:json.loads(raw(k)) for k in ("vocabulary","facts","descriptors")};raw("reader");raw("engine")
 spec=importlib.util.spec_from_file_location('find_engine',a.engine);mod=importlib.util.module_from_spec(spec);spec.loader.exec_module(mod)
 def git(*args):return subprocess.check_output(['git','-C',a.repo,*args],text=True).strip()
 assert git('rev-parse','HEAD')==REVISION and git('rev-parse','--is-shallow-repository')=='true' and not git('status','--porcelain')
 cache=pathlib.Path(git('rev-parse','--path-format=absolute','--git-common-dir'))/'reflex-knowledge-index-v1.sqlite'
 def snap():return (sha(cache.read_bytes()),cache.stat().st_mtime_ns) if cache.exists() else None
 before=snap();refs={(r['scope'],r['record_id'],r['field']):r for r in vals['descriptors']}
 facts={tuple(r[k] for k in SLOTS):r for r in vals['facts']};calls=[];current=None;rows=[]
 def read(scope,rid,field,pin):
  assert current is not None
  f=facts[tuple(current[k] for k in SLOTS)]
  assert (scope,rid,field,pin)==(f['scope'],f['record_id'],f['field'],f['sha256'])
  raw=subprocess.check_output([str(pathlib.Path(a.reader).resolve()),'evidence',scope,rid,field,pin],cwd=a.repo,timeout=15);assert len(raw)<=4096
  d=json.loads(raw);assert d==refs[scope,rid,field]
  calls.append((scope,rid,field));return d
 engine=mod.FindEngine(vals['vocabulary'],vals['facts'],read,source_revision=REVISION,catalogue_blob=CATALOGUE)
 for public in vals['vocabulary']:
  for mode in ('source','current_evidence'):
   current={k:public[k] for k in SLOTS};current['mode']=mode
   prior=len(calls);result=engine.find(current)
   if mode=='source':
    assert result['outcome']=='found' and len(calls)==prior+1
    fact=facts[tuple(current[k] for k in SLOTS)];assert result['value']==fact['value'] and result['status']==refs[calls[-1]]['status']
   else:assert result['outcome']=='not_established' and result['literal'] is None and result['value'] is None and len(calls)==prior
   rows.append({'request':current,'outcome':result['outcome'],'status':result['status'],'read_count':len(calls)-prior})
 assert len(calls)==len(set(calls))==16
 assert git('rev-parse','HEAD')==REVISION and not git('status','--porcelain') and snap()==before
 out={'schema':'reflexcore.find-all-native.shadow.v1','source_revision':REVISION,'pins':PINS,'source_found':16,'current_refused_before_read':16,'actual_native_reads':16,'cache_unchanged':True,'native_status_counts':dict(collections.Counter(refs[k]['status'] for k in calls)),'rows':rows,'execution_authority':False}
 with pathlib.Path(a.output).open('x') as outfp:json.dump(out,outfp,sort_keys=True,indent=2);outfp.write('\n')
if __name__=='__main__':main()
