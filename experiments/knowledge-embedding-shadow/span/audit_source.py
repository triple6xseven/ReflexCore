"""Independent exact-reader witness of all admitted literal fields."""
import argparse
import collections
import hashlib
import json
from pathlib import Path
import subprocess
import sys
HERE=Path(__file__).resolve().parent
sys.path.insert(1,str(HERE.parent))
import corpus
from source import load_registry, REVISION


def need(ok,reason):
    if not ok:raise ValueError(reason)


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--repo',type=Path,required=True);p.add_argument('--binary',type=Path,required=True);a=p.parse_args()
    need(subprocess.check_output(['git','rev-parse','HEAD'],cwd=a.repo,text=True).strip()==REVISION,'wrong exact reader snapshot')
    registry=load_registry(a.repo,REVISION,HERE.parent/'corpus.py');rows=corpus.load_corpus(a.repo,REVISION)
    status=collections.Counter();n=forged=0
    for row in rows:
        scope,rid=row['scope'],row['id'];result=json.loads(subprocess.check_output([str(a.binary),scope,rid],cwd=a.repo,timeout=10))
        need(len(result)==1 and result[0]['id']==rid,'exact ID mismatch')
        obs=result[0];status[obs['status']]+=1
        for s in registry.spans(scope,rid):
            n+=1;need(registry.verify(s,scope,rid) and obs[s['field']]==s['text'] and obs['commit']==s['record_commit'] and obs['source']==s['source'] and hashlib.sha256(obs[s['field']].encode()).hexdigest()==s['sha256'],'literal field mismatch')
            f=dict(s,text=s['text']+'x',length=s['length']+1);f['sha256']=hashlib.sha256(f['text'].encode()).hexdigest();need(not registry.verify(f,scope,rid),'self-consistent forged span accepted');forged+=1
    print(json.dumps({'exact_readback_records':len(rows),'exact_fields':n,'forgeries_refused':forged,'native_status':dict(status)},sort_keys=True))

if __name__=='__main__':main()
