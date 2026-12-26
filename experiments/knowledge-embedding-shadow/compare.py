import argparse,json,pathlib,subprocess,time,hashlib
a=argparse.ArgumentParser(description='Compare frozen shadow output to the portable verbatim Rust reader')
a.add_argument('--repo',required=True,type=pathlib.Path)
a.add_argument('--binary',required=True,type=pathlib.Path)
a.add_argument('--output-dir',required=True,type=pathlib.Path)
opts=a.parse_args()
ROOT=opts.output_dir.resolve()
BINARY=opts.binary.resolve()
REPO=opts.repo.resolve()
if subprocess.check_output(['git','rev-parse','HEAD'],cwd=REPO,text=True).strip()!='fd2cfaea84ae6c16e0b7089b9d213d921c6a7760': raise SystemExit('Exact source snapshot required')
HERE=pathlib.Path(__file__).resolve().parent
for name,report,section in [('calibration','calibration-report.json','calibration'),('holdout','final-report.json','final')]:
    rows=json.load(open(HERE/(name+'.json'))); result=json.load(open(ROOT/report))[section]
    model={x['id']:x for x in result['decisions']}
    start=time.monotonic(); out=[]
    for q in rows:
        rec=json.loads(subprocess.check_output([BINARY,q['scope'],q['query']],cwd=REPO,timeout=10))
        ids=[r['id'] for r in rec]; gold=set(q['expected_record_ids'])
        m=model[q['id']]
        model_ids=[r['id'] if isinstance(r,dict) else r for r in m['returned']]
        # A conservative empty-result fallback preserves every returned lexical record.
        hybrid=ids if ids else model_ids
        out.append({'id':q['id'],'lang':'ru' if q['language']!='en' else 'en','gold':sorted(gold),'lexical':ids,'model':model_ids,'hybrid_descriptive':hybrid,'statuses':[r['status'] for r in rec]})
    def measure(key):
        res={}
        for lang in ['en','ru','all']:
            a=[x for x in out if lang=='all' or x['lang']==lang]
            pos=[x for x in a if x['gold']];neg=[x for x in a if not x['gold']]
            res[lang]={'exact_record_hits':sum(bool(set(x[key])&set(x['gold'])) for x in pos),'positives':len(pos),'negative_abstain':sum(not x[key] for x in neg),'negatives':len(neg),'positive_wrong_records':sum(len(set(x[key])-set(x['gold'])) for x in pos)}
        return res
    result={'panel':name,'elapsed_seconds':round(time.monotonic()-start,3),'lexical':measure('lexical'),'model':measure('model'),'empty_lexical_fallback_descriptive':measure('hybrid_descriptive'),'rows':out}
    p=ROOT/(name+'-comparison.json')
    with p.open('x') as f: json.dump(result,f,ensure_ascii=True,sort_keys=True)
    print(name,hashlib.sha256(p.read_bytes()).hexdigest(),json.dumps({k:v for k,v in result.items() if k!='rows'}),flush=True)
