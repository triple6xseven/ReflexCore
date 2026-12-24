"""Materialize typed-fact evidence through the exact reviewed local reader.

This wrapper never interprets claims, mutates the checkout/index, or runs
any model. The JSON descriptors remain bounded read-only source evidence.
"""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess

REVISION='61cccc4e8b8c76f2d8f4987c31686fb47da11534'


def need(ok,reason):
    if not ok:raise ValueError(reason)


def sha(data):return hashlib.sha256(data).hexdigest()


def pairs(pairs):
    obj={}
    for key,value in pairs:
        need(key not in obj,'duplicate JSON field');obj[key]=value
    return obj


def main():
    p=argparse.ArgumentParser(description=__doc__)
    for k in ('repo','binary','facts','output'):p.add_argument('--'+k,type=Path,required=True)
    a=p.parse_args()
    need(subprocess.check_output(['git','rev-parse','HEAD'],cwd=a.repo,text=True).strip()==REVISION,'wrong committed source')
    need(not a.output.exists() and not a.output.is_symlink(),'refuse existing output')
    facts=json.loads(a.facts.read_bytes(),object_pairs_hook=pairs)
    need(isinstance(facts,list) and 0<len(facts)<=128,'bad fact manifest')
    rows={};cache=Path(subprocess.check_output(['git','rev-parse','--path-format=absolute','--git-common-dir'],cwd=a.repo,text=True).strip())/'reflex-knowledge-index-v1.sqlite'
    prior=(sha(cache.read_bytes()),cache.stat().st_mtime_ns) if cache.exists() else None
    for f in facts:
        need(type(f) is dict and set(f)=={'scope','subject','predicate','phase','value','closed','record_id','field','sha256'},'unknown fact keys')
        key=(f['scope'],f['record_id'],f['field'])
        if key in rows:
            need(rows[key]['sha256']==f['sha256'],'conflicting field hashes in manifest');continue
        scope,rid,field=key
        # No shell interpolation. Native exact reader validates source scope,
        # record ID, field and expected hash. Wrapper checks it independently.
        raw=subprocess.check_output([str(a.binary),'evidence',scope,rid,field,f['sha256']],cwd=a.repo,timeout=15)
        need(len(raw)<=4096,'oversized evidence descriptor')
        desc=json.loads(raw,object_pairs_hook=pairs)
        need(isinstance(desc,dict) and (desc['scope'],desc['record_id'],desc['field'])==key and desc['source_revision']==REVISION and desc['offset']==0 and desc['length']==len(desc['text'].encode('utf-8')) and sha(desc['text'].encode('utf-8'))==desc['sha256']==f['sha256'],'literal field mismatch')
        need(desc['status'] in {'active','stale','uncertain','historical','superseded','invalidated'},'native status missing')
        rows[key]=desc
    after=(sha(cache.read_bytes()),cache.stat().st_mtime_ns) if cache.exists() else None
    need(prior==after,'search cache changed')
    need(subprocess.check_output(['git','rev-parse','HEAD'],cwd=a.repo,text=True).strip()==REVISION,'worktree moved')
    with a.output.open('x') as out:json.dump(list(rows.values()),out,ensure_ascii=True,sort_keys=True,separators=(',',':'),allow_nan=False);out.write('\n')
    print({'descriptors':len(rows),'source_revision':REVISION,'binary_sha256':sha(a.binary.read_bytes()),'search_cache_unchanged':True})

if __name__=='__main__':main()
