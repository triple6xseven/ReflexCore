"""Exercise the same typed literal at every observed native source status."""
import argparse
import hashlib
import json
from pathlib import Path
import sys
import types

ENGINE_SHA='7ffe17ca20d3d373fd88ed870a7837e2a97b44ad08ff22fb0dc1f53acc50a1cb'


def need(ok,reason):
    if not ok:raise ValueError(reason)


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--native',type=Path,required=True);p.add_argument('--engine',type=Path,required=True);p.add_argument('--output',type=Path,required=True);a=p.parse_args()
    raw=a.engine.read_bytes();need(hashlib.sha256(raw).hexdigest()==ENGINE_SHA,'wrong engine source')
    m=types.ModuleType('_typed_status_engine');m.__file__=str(a.engine);sys.modules[m.__name__]=m;exec(compile(raw,str(a.engine),'exec'),m.__dict__)
    witness=json.loads(a.native.read_bytes());need(witness['schema']=='reflexcore.typed-status-witness.v1','wrong witness schema')
    statuses=set(['active','stale','uncertain','historical','superseded','invalidated']);need(set(witness['descriptors'])==statuses and all(witness['checks'].values()),'native status witness failed')
    rows=[]
    for status,s in sorted(witness['descriptors'].items()):
        need(s['status']==status and s['text'].startswith('Synthetic condition: the sample lamp is blue.'),'unexpected owned literal')
        f={'scope':s['scope'],'subject':'sample-lamp','predicate':'color','phase':'current','value':{'kind':'enum','value':'blue'},'closed':True,'record_id':s['record_id'],'field':s['field'],'sha256':s['sha256']}
        desc={(s['scope'],s['record_id'],s['field']):s}
        for mode in ('source','current_evidence'):
            for color in ('blue','red'):
                for neg in (False,True):
                    c={k:f[k] for k in ('scope','subject','predicate','phase')};c.update({'value':{'kind':'enum','value':color},'negated':neg,'mode':mode})
                    x=m.evaluate([f],desc,c);goal='not_established' if mode=='current_evidence' and status!='active' else ('supported' if (color=='blue') != neg else 'contradicted')
                    # No status can be upgraded into a live fact; source mode is
                    # strictly a verified record assertion, current_evidence is
                    # only eligibility of a native active source descriptor.
                    need(x['outcome']==goal,'unexpected typed status outcome')
                    for ref in x['source_refs']:need(ref['status']==status,'native status silently upgraded')
                    rows.append({'status':status,'mode':mode,'color':color,'negated':neg,'expected':goal,'outcome':x['outcome'],'reason':x['reason']})
    result={'checks':len(rows),'all_pass':True,'source_decisions':sum(x['mode']=='source' for x in rows),'nonactive_current_abstain':sum(x['mode']=='current_evidence' and x['status']!='active' and x['outcome']=='not_established' for x in rows),'rows':rows}
    with a.output.open('x') as out:json.dump(result,out,sort_keys=True,allow_nan=False);out.write('\n')
    print({k:v for k,v in result.items() if k!='rows'})

if __name__=='__main__':main()
