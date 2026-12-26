"""Blinded literal-span preparation; reuse exact pinned retrieval boundaries."""
import argparse
import hashlib
import json
import math
from pathlib import Path
import sys
import types
import unittest

HERE=Path(__file__).resolve().parent
HELPER=HERE.parent/'cross'/'prepare.py'
HELPER_SHA='9630f572a67774162ce996f16d717f646ef3befe7b23e3543cb6808bd665bb89'
REG_SHA='732024713896d99e1069ae0c45ad35b37b16a6cb627b2842023e7d1ed7b60768'
NLI_SHA='4c749df20cfccdf89a75183fafe57ee754534d9884d2484325b509c31e0f3f91'
raw=HELPER.read_bytes()
if hashlib.sha256(raw).hexdigest()!=HELPER_SHA:raise ValueError('pinned retrieval helper mismatch')
h=types.ModuleType('_span_cross_helper');h.__file__=str(HELPER);sys.modules[h.__name__]=h;exec(compile(raw,str(HELPER),'exec'),h.__dict__)
need=h.require


def blind_rows(rows):
    need(type(rows) is list and all(type(r) is dict and set(r)=={'id','scope','claim'} for r in rows),'non-blind claim input')
    # Reuse the prequalified query grammar and byte/scope/ID bounds.
    checked=h.blind_queries([{'id':r['id'],'scope':r['scope'],'query':r['claim']} for r in rows])
    return [{'id':r['id'],'scope':r['scope'],'claim':r['query']} for r in checked]


def prepare(queries,scoped,registry,e5,nli):
    queries=blind_rows(queries)
    need(all(scoped[q['scope']] for q in queries),'empty scope')
    results=[];metrics=[];e5_time=nli_time=0.;nli_count=0
    for q in queries:
        scope=q['scope'];claim=q['claim']; vectors=h.sequence(e5.encode([claim],'query'),'one query embedding')
        need(len(vectors)==1,'one query embedding required');v=h.unit_vector(vectors[0]);te,tok=h.measurements(e5,1,'last_encode_seconds');e5_time+=te
        ranked=sorted(scoped[scope],key=lambda r:(-h.cosine(v,r['vector']),r['id']))[:5]
        spans=[]
        for record in ranked:
            rid=record['id'];vv=registry.spans(scope,rid)
            need(type(vv) is list and len(vv)==2 and {s['field'] for s in vv}=={'statement','rationale'},'exact separate span fields required')
            for desc in vv:
                need(registry.verify(desc,scope,rid) and desc['record_id']==rid and desc['scope']==scope and desc['sha256']==h.sha(desc['text'].encode('utf-8')),'literal span invalid')
                spans.append(desc)
        scored=nli.score([(s['text'],claim) for s in spans]);need(type(scored) is list and len(scored)==len(spans),'NLI score count mismatch')
        tn,ntok=h.measurements(nli,len(spans),'last_score_seconds');nli_time+=tn;nli_count+=len(spans)
        final=[]
        for desc,scores in zip(spans,scored):
            need(type(scores) is dict and set(scores)=={'entailment','neutral','contradiction'},'bad NLI labels')
            probs={k:h.finite(v,'NLI score') for k,v in scores.items()}
            need(all(0<=v<=1 for v in probs.values()) and abs(math.fsum(probs.values())-1)<=1e-4,'NLI probabilities invalid')
            final.append({'record_id':desc['record_id'],'field':desc['field'],'sha256':desc['sha256'],**probs})
        results.append({**q,'scores':final});metrics.append({'id':q['id'],'scope':scope,'candidate_ids':[r['id'] for r in ranked],'e5_tokens':tok[0],'nli_min_tokens':min(ntok),'nli_max_tokens':max(ntok),'e5_seconds':te,'nli_seconds':tn})
    return results,{'e5_truncated':0,'nli_truncated':0,'e5_seconds':e5_time,'nli_seconds':nli_time,'nli_pair_count':nli_count,'query_count':len(queries),'ranking':metrics}


def run(a):
    need(a.revision==h.REVISION,'source revision mismatch');need(a.registry_sha==REG_SHA and a.nli_encoder_sha==NLI_SHA,'unexpected source pin')
    need(a.output.resolve()!=a.metadata.resolve() and not any(p.exists() or p.is_symlink() for p in (a.output,a.metadata)),'refuse existing output')
    blind=h.read_regular(a.blind,h.MAX_FILE_BYTES);queries=blind_rows(h.decode(blind))
    corpus=h.trusted_module(a.corpus,h.CORPUS_LOADER_SHA256,'_span_corpus');rows=corpus.load_corpus(a.repo,a.revision)
    need(h.sha(h.canonical(rows))==h.CORPUS_SHA256,'committed corpus mismatch')
    catalogue=h.decode(h.read_regular(a.catalogue,h.MAX_FILE_BYTES,h.CATALOGUE_SHA256));scoped=h.bind_catalogue(rows,catalogue)
    reg=h.trusted_module(a.registry,REG_SHA,'_span_registry').load_registry(a.repo,a.revision,a.corpus)
    e5=h.trusted_module(a.e5_encoder,h.E5_ENCODER_SHA256,'_span_e5').Encoder(a.e5_model)
    nli_mod=h.trusted_module(a.nli_encoder,NLI_SHA,'_span_nli');nli=nli_mod.NLIEncoder(a.nli_model)
    result,meta=prepare(queries,scoped,reg,e5,nli)
    h.write_new(a.output,result);meta.update({'blind_sha256':h.sha(blind),'output_sha256':h.sha(a.output.read_bytes()),'source_revision':a.revision,'source_pins':{'registry':REG_SHA,'nli':NLI_SHA,'helper':HELPER_SHA,'corpus':h.CORPUS_LOADER_SHA256,'e5':h.E5_ENCODER_SHA256,'catalogue':h.CATALOGUE_SHA256},'models':{'e5':{'load_seconds':e5.load_seconds},'nli':{'load_seconds':nli.load_seconds,'revision':nli_mod.REVISION,'model_sha256':nli_mod.MODEL_SHA256,'tokenizer_sha256':nli_mod.TOKENIZER_SHA256,'config_sha256':nli_mod.CONFIG_SHA256}}});h.write_new(a.metadata,meta)


class Tests(unittest.TestCase):
    def test_strict_blind_schema(self):
        a={'id':'one','scope':'bridge','claim':'A claim'}
        self.assertEqual(blind_rows([a]),[a]);self.assertRaises(ValueError,blind_rows,[dict(a,gold='x')]);self.assertRaises(ValueError,blind_rows,[a,a]);self.assertRaises(ValueError,blind_rows,[dict(a,claim='я'*65)])
    def test_scoped_span_order_and_tamper(self):
        class R:
            def spans(self,scope,rid):
                return [{'scope':scope,'record_id':rid,'field':f,'text':rid+' '+f,'sha256':h.sha((rid+' '+f).encode())} for f in ('statement','rationale')]
            def verify(self,s,scope,rid):return s in self.spans(scope,rid)
        class E:
            last_encode_seconds=.1;last_truncated=[False];last_truncated_count=0;last_token_counts=[5]
            def encode(self,q,kind):self.query=q;return [[1.]+[0.]*383]
        class N:
            last_score_seconds=.1;last_truncated_count=0
            def score(self,pairs):
                self.pairs=pairs;self.last_truncated=[False]*len(pairs);self.last_token_counts=[5]*len(pairs);return [{'entailment':.9,'neutral':.05,'contradiction':.05} for _ in pairs]
        v=[1.]+[0.]*383; scoped={'bridge':[{'id':'b','vector':v},{'id':'a','vector':v}],'universal':[{'id':'foreign','vector':v}]}; query=[{'id':'x','scope':'bridge','claim':'Claim'}];n=N();r=R();e=E();res,met=prepare(query,scoped,r,e,n)
        self.assertEqual(n.pairs,[('a statement','Claim'),('a rationale','Claim'),('b statement','Claim'),('b rationale','Claim')]);self.assertEqual(met['nli_pair_count'],4);self.assertEqual({x['record_id'] for x in res[0]['scores']},{'a','b'})
        r.verify=lambda *args:False;self.assertRaises(ValueError,prepare,query,scoped,r,e,n)
        r=R();e.last_truncated=[True];self.assertRaises(ValueError,prepare,query,scoped,r,e,n)


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--self-test',action='store_true')
    for key in ('blind','repo','corpus','catalogue','e5-encoder','e5-model','registry','nli-encoder','nli-model','output','metadata'):p.add_argument('--'+key,type=Path)
    for key in ('revision','registry-sha','nli-encoder-sha'):p.add_argument('--'+key)
    a=p.parse_args()
    if a.self_test:
        r=unittest.TextTestRunner(verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests));raise SystemExit(0 if r.wasSuccessful() else 1)
    need(all(v is not None for k,v in vars(a).items() if k!='self_test'),'explicit paths and pins required');run(a)
