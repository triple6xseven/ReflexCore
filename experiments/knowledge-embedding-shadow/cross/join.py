"""Join frozen scoped relevance scores with independent gold; not a runtime tool."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import unicodedata

HERE = Path(__file__).resolve().parent
sys.path.insert(0,str(HERE.parent))
import corpus
REV = 'fd2cfaea84ae6c16e0b7089b9d213d921c6a7760'
CATALOGUE = 'd319e139845a7b1ce739e0d6366e805e3d7b51ca1c4e77e2bd8eba5689b35415'


def need(ok,reason):
    if not ok:
        raise ValueError(reason)


def sha(p):
    return hashlib.sha256(Path(p).read_bytes()).hexdigest()


def read(p):
    return json.loads(Path(p).read_bytes(), object_pairs_hook=corpus.strict_object, parse_constant=corpus.reject_constant)


def write(p,obj):
    with Path(p).open('x') as f:
        json.dump(obj,f,ensure_ascii=True,sort_keys=True,separators=(',',':'),allow_nan=False)
        f.write('\n')


def source_identity(repo):
    need(subprocess.check_output(['git','rev-parse','HEAD'],cwd=repo,text=True).strip()==REV,'wrong source checkout')
    names=(HERE/'join.py', HERE/'prepare.py', HERE/'encoder.py', HERE/'evaluate.py',HERE.parent/'corpus.py',HERE.parent/'encoder.py',HERE.parent/'evaluate.py')
    manifest={'revision':REV,'catalogue':CATALOGUE,'files':{str(x.relative_to(HERE.parent)):sha(x) for x in names},'rust_source':{x:hashlib.sha256(subprocess.check_output(['git','show',REV+':src/'+x],cwd=repo)).hexdigest() for x in ('repository_knowledge.rs','repository_knowledge_query.rs','repository_knowledge_rank.rs')}}
    return hashlib.sha256(json.dumps(manifest,sort_keys=True,separators=(',',':')).encode()).hexdigest()


def index(rows):
    need(isinstance(rows,list) and all(isinstance(r,dict) for r in rows),'wrong panel list')
    result={r['id']:r for r in rows}; need(len(result)==len(rows),'duplicate panel ID'); return result


def lexical(binary,repo,scope,query):
    result=json.loads(subprocess.check_output([str(binary),scope,query],cwd=repo,timeout=15))
    return {'ids':[r['id'] for r in result],'statuses':[r['status'] for r in result]}


def run(a):
    source=source_identity(a.repo)
    if a.phase=='final':
        need(a.frozen and a.frozen_sha and sha(a.frozen)==a.frozen_sha,'final requires frozen configuration')
    else:
        need(not a.frozen and not a.frozen_sha,'unexpected configuration')
    need(sha(a.catalogue)==CATALOGUE,'unexpected E5 catalogue')
    records=corpus.load_corpus(a.repo,REV)
    keys={(r['scope'],r['id']):r['topic'] for r in records}
    need(len(keys)==len(records)==105,'committed corpus changed')
    need({(r['scope'],r['id']):r['topic'] for r in read(a.catalogue)}==keys,'catalogue/record mismatch')
    data=read(a.scored); meta=read(a.metadata); blind=index(read(a.blind)); gold=index(read(a.gold)); scored=index(data)
    need(meta['schema']=='reflexcore.cross-shadow-prepare.v1' and meta['blind_file_sha256']==sha(a.blind) and meta['revision']==REV and meta['catalogue_sha256']==CATALOGUE and meta['cross_encoder_sha256']==sha(HERE/'encoder.py') and meta['cross_truncated']==meta['e5_truncated']==0 and meta['query_count']==len(scored),'scoring metadata mismatch')
    need(set(blind)==set(gold)==set(scored),'label or score IDs differ')
    identity=[{k:r[k] for k in ('scope','topic','id')} for r in records]
    panel,baseline=[],[]
    for id,q in blind.items():
        g,p=gold[id],scored[id]
        need(set(q)=={'id','scope','query'} and all(g[k]==q[k] for k in q),'wrong blind projection')
        scope=q['scope']; query=q['query']; target=g['expected_record_ids']; topic=g['expected_topic']
        need(scope in ('bridge','universal','mcp') and 1<=len(query.encode('utf-8'))<=128 and not any(unicodedata.category(c) in {'Cc','Cf','Cs'} for c in query),'invalid scope or query')
        need(p['scope']==scope and p.get('original',query)==query,'wrong scored request')
        need(bool(target)!=g['negative'] and (len(target)==1 if target else topic is None),'unexpected gold set')
        if target:
            need(keys.get((scope,target[0]))==topic,'gold scope mismatch')
            c=hashlib.sha256((scope+':'+topic).encode()).hexdigest()[0]
            need(c in ('01234567' if a.phase=='cal' else '89abcdef'),'gold partition violation')
        allowed={r['id'] for r in records if r['scope']==scope}
        rs=p['scores']; need(len(rs)==len(allowed) and {v['id'] for v in rs}==allowed,'scored record scope mismatch')
        lang='en' if g['language']=='en' else 'ru'
        entry={'id':id,'scope':scope,'lang':lang,'gold':target,'scores':rs}
        if target:
            entry['contrast_groups']={rid:'sibling' for rid in allowed-set(target) if keys[(scope,rid)]==topic}
        panel.append(entry)
        v=lexical(a.binary,a.repo,scope,query); need(set(v['ids'])<=allowed,'lexical scope escape')
        baseline.append({'id':id,'gold':target,'lexical':v})
    need(len(panel)==(24 if a.phase=='cal' else 28) and sum(bool(p['gold']) for p in panel)==(12 if a.phase=='cal' else 14),'unexpected panel balance')
    a.output.mkdir(exist_ok=True,parents=True)
    write(a.output/(a.phase+'-catalogue.json'),identity)
    write(a.output/(a.phase+'-panel.json'),panel)
    write(a.output/(a.phase+'-baseline.json'),baseline)
    write(a.output/(a.phase+'-source.json'),{'source':source,'binary_sha':sha(a.binary),'blind_sha':sha(a.blind),'gold_sha':sha(a.gold),'scored_sha':sha(a.scored),'metadata_sha':sha(a.metadata)})
    print(source)


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('phase',choices=['cal','final'])
    for arg in ('repo','binary','catalogue','blind','gold','scored','metadata','output'):
        p.add_argument('--'+arg,type=Path,required=True)
    p.add_argument('--frozen',type=Path);p.add_argument('--frozen-sha');run(p.parse_args())
