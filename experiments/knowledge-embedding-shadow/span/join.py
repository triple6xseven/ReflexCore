"""Join independent literal-span gold with blinded candidates and exact readback."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import unicodedata

HERE=Path(__file__).resolve().parent
sys.path.insert(1,str(HERE.parent))
import corpus
from source import load_registry
REV='fd2cfaea84ae6c16e0b7089b9d213d921c6a7760'
CATALOGUE='d319e139845a7b1ce739e0d6366e805e3d7b51ca1c4e77e2bd8eba5689b35415'


def need(ok,msg):
    if not ok:raise ValueError(msg)


def sha(p):return hashlib.sha256(Path(p).read_bytes()).hexdigest()


def read(p):return json.loads(Path(p).read_bytes(),object_pairs_hook=corpus.strict_object,parse_constant=corpus.reject_constant)


def write(p,v):
    with Path(p).open('x') as out:
        json.dump(v,out,ensure_ascii=True,sort_keys=True,separators=(',',':'),allow_nan=False);out.write('\n')


def index(rows):
    need(isinstance(rows,list) and all(isinstance(r,dict) for r in rows),'bad row list')
    result={r['id']:r for r in rows};need(len(result)==len(rows),'duplicate row ID');return result


def identity(repo):
    need(subprocess.check_output(['git','rev-parse','HEAD'],cwd=repo,text=True).strip()==REV,'wrong source revision')
    files=[HERE/x for x in ('join.py','source.py','nli.py','prepare.py','evaluate.py')]+[HERE.parent/x for x in ('corpus.py','encoder.py','evaluate.py','cross/prepare.py')]
    result={'source_revision':REV,'catalogue_sha':CATALOGUE,'code':{str(p.relative_to(HERE.parent)):sha(p) for p in files},'rust_source':{x:hashlib.sha256(subprocess.check_output(['git','show',REV+':src/'+x],cwd=repo)).hexdigest() for x in ('repository_knowledge.rs','repository_knowledge_query.rs','repository_knowledge_rank.rs')}}
    return hashlib.sha256(json.dumps(result,sort_keys=True,separators=(',',':')).encode()).hexdigest()


def lexical(binary,repo,scope,query):
    return json.loads(subprocess.check_output([str(binary),scope,query],cwd=repo,timeout=15))


def run(a):
    source_id=identity(a.repo)
    if a.phase=='final':need(a.frozen and a.frozen_sha and sha(a.frozen)==a.frozen_sha,'frozen config required')
    else:need(not a.frozen and not a.frozen_sha,'unexpected configuration')
    need(sha(a.catalogue)==CATALOGUE,'wrong E5 catalogue')
    rows=corpus.load_corpus(a.repo,REV)
    registry=load_registry(a.repo,REV,HERE.parent/'corpus.py')
    keys={(r['scope'],r['id']):r['topic'] for r in rows}
    need(len(keys)==len(rows)==105 and {(r['scope'],r['id']):r['topic'] for r in read(a.catalogue)}==keys,'corpus/catalogue mismatch')
    cata=[{k:r[k] for k in ('scope','topic','id')} for r in rows]
    blind=index(read(a.blind));gold=index(read(a.gold));model=index(read(a.scored));meta=read(a.metadata)
    need(set(blind)==set(gold)==set(model),'panel IDs differ')
    panel,baseline=[],[]; readback={}; claims=set(); count=0
    for id,q in blind.items():
        g,m=gold[id],model[id]; scope=q['scope']; claim=q['claim']; target=g['target_record_id']; rec=g['gold_record_id']; fields=g['gold_fields']; topic=g['topic']
        need(set(q)=={'id','scope','claim'} and all(g[k]==q[k] for k in q) and m['scope']==scope and m.get('claim')==claim,'blind/model/gold binding mismatch')
        need(scope in ('bridge','universal','mcp') and 1<=len(claim.encode('utf-8'))<=128 and not any(unicodedata.category(c) in {'Cc','Cf','Cs'} for c in claim),'query invalid')
        key=(scope,claim.casefold());need(key not in claims,'duplicate claim');claims.add(key)
        need(keys.get((scope,target))==topic and ((rec==target and bool(fields) and not g['negative']) or (rec is None and not fields and g['negative'])),'gold target mismatch')
        need(len(fields)==len(set(fields)) and set(fields)<= {'statement','rationale'},'invalid gold fields')
        partition=hashlib.sha256((scope+':'+topic).encode()).hexdigest()[0]
        need(partition in ('01234567' if a.phase=='cal' else '89abcdef'),'gold partition violation')
        allowed={r['id'] for r in rows if r['scope']==scope}; scores=m['scores']
        actual_ids={p['record_id'] for p in scores};need(actual_ids<=allowed and len(actual_ids)==min(5,len(allowed)) and len(scores)==2*len(actual_ids),'candidate scope or bound mismatch')
        seen=set()
        for p in scores:
            rid=p['record_id']; field=p['field']; key=(scope,rid,field);need(key not in seen,'duplicate field');seen.add(key)
            spans={s['field']:s for s in registry.spans(scope,rid)}
            desc=spans.get(field);need(desc and registry.verify(desc,scope,rid) and desc['sha256']==p['sha256'],'literal span identity mismatch')
            # Independent actual reader by exact scoped ID; verify source fields,
            # declared provenance and status without relying on score confidence.
            if (scope,rid) not in readback:
                observed=lexical(a.binary,a.repo,scope,rid)
                need(len(observed)==1 and observed[0]['id']==rid,'exact reader record missing or ambiguous')
                observed=observed[0]
                for name,s in spans.items():
                    need(observed[name]==s['text'] and hashlib.sha256(observed[name].encode()).hexdigest()==s['sha256'] and observed['commit']==s['record_commit'] and observed['source']==s['source'],'reader/source bytes or metadata mismatch')
                readback[scope,rid]={'scope':scope,'id':rid,'status':observed['status'],'statement_sha256':spans['statement']['sha256'],'rationale_sha256':spans['rationale']['sha256']}
            count+=1
        need({(scope,rid,f) for rid in actual_ids for f in ('statement','rationale')}==seen,'missing candidate field')
        panel.append({'id':id,'scope':scope,'lang':'en' if g['language']=='en' else 'ru','claim':claim,'gold_record_id':rec,'gold_fields':fields,'target_record_id':target,'group':g['group'],'scores':scores})
        orig=lexical(a.binary,a.repo,scope,claim);need(all(x['id'] in allowed for x in orig),'reader scope escape')
        baseline.append({'id':id,'gold_record_id':rec,'ids':[x['id'] for x in orig],'statuses':[x['status'] for x in orig]})
    need(len(panel)==(24 if a.phase=='cal' else 28) and sum(x['gold_record_id'] is not None for x in panel)==len(panel)//2,'panel balance')
    # The preparation metadata is produced by a fixed pinned local driver.
    need(meta.get('blind_file_sha256',meta.get('blind_sha256'))==sha(a.blind) and meta.get('output_sha256')==sha(a.scored) and meta.get('e5_truncated')==meta.get('nli_truncated')==0,'scored bytes, blind or truncation mismatch')
    a.output.mkdir(parents=True,exist_ok=True)
    write(a.output/(a.phase+'-catalogue.json'),cata)
    write(a.output/(a.phase+'-panel.json'),panel)
    write(a.output/(a.phase+'-baseline.json'),baseline)
    write(a.output/(a.phase+'-readback.json'),{'span_checks':count,'unique_records':len(readback),'records':sorted(readback.values(),key=lambda x:(x['scope'],x['id']))})
    write(a.output/(a.phase+'-source.json'),{'source':source_id,'binary_sha':sha(a.binary),'blind_sha':sha(a.blind),'gold_sha':sha(a.gold),'scores_sha':sha(a.scored),'metadata_sha':sha(a.metadata)})
    print(source_id)


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('phase',choices=['cal','final'])
    for arg in ('repo','binary','catalogue','blind','gold','scored','metadata','output'):p.add_argument('--'+arg,type=Path,required=True)
    p.add_argument('--frozen',type=Path);p.add_argument('--frozen-sha');run(p.parse_args())
