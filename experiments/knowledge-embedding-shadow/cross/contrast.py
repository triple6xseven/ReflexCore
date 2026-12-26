"""Independent same-record relevance contrast; never feeds selector calibration."""
import argparse
import hashlib
import json
from pathlib import Path
import sys
import time

HERE=Path(__file__).resolve().parent
sys.path.insert(1,str(HERE.parent))
import corpus
from encoder import CrossEncoder
REV='fd2cfaea84ae6c16e0b7089b9d213d921c6a7760'


def require(c,m):
    if not c:raise ValueError(m)


def main():
    p=argparse.ArgumentParser(description=__doc__)
    for key in ('repo','model','panel','output','frozen'):p.add_argument('--'+key,type=Path,required=True)
    p.add_argument('--frozen-sha',required=True);a=p.parse_args()
    require(hashlib.sha256(a.frozen.read_bytes()).hexdigest()==a.frozen_sha,'frozen config required')
    records={(r['scope'],r['id']):r for r in corpus.load_corpus(a.repo,REV)}
    cases=json.loads(a.panel.read_bytes(),object_pairs_hook=corpus.strict_object,parse_constant=corpus.reject_constant)
    require(len(cases)==16 and len({c['id'] for c in cases})==16,'unexpected panel size')
    pairs=[]
    for c in cases:
        require(set(c)=={'id','scope','record_id','supported_question','unsupported_question','reason'},'invalid contrast row')
        r=records[(c['scope'],c['record_id'])]; passage=r['statement']+'\n'+r['rationale']
        for k in ('supported_question','unsupported_question'):
            q=c[k];require(isinstance(q,str) and 1<=len(q.encode('utf-8'))<=128,'invalid query')
            pairs.append((q,passage))
    engine=CrossEncoder(a.model);t=time.monotonic();scores=engine.score(pairs)
    require(len(scores)==32 and not any(engine.last_truncated),'invalid scores or truncation')
    results=[{'id':c['id'],'supported':float(scores[i*2]),'unsupported':float(scores[i*2+1])} for i,c in enumerate(cases)]
    diff=[r['supported']-r['unsupported'] for r in results]
    result={'rows':results,'supported_strictly_higher':sum(v>0 for v in diff),'ties':sum(v==0 for v in diff),'unsupported_higher':sum(v<0 for v in diff),'mean_gap':sum(diff)/len(diff),'min_gap':min(diff),'max_gap':max(diff),'pairs':len(pairs),'seconds':round(time.monotonic()-t,5),'truncation':sum(engine.last_truncated)}
    with a.output.open('x') as stream:json.dump(result,stream,sort_keys=True,allow_nan=False)
    print({k:v for k,v in result.items() if k!='rows'})

if __name__=='__main__':main()
