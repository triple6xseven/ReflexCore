"""Recreate owned initial states and independently resolve each of the 7,200 plan receipts."""
import argparse,collections,hashlib,importlib.util,json,sqlite3,sys,tempfile
from pathlib import Path
from trace_check import inspect

sys.dont_write_bytecode=True
PLANS=('abcd','abdc','bacd','badc','cdab','cdba','dcab','dcba','none')
BUDGETS=(4,7)
Q='abcd'


def load_module(p):
    spec=importlib.util.spec_from_file_location('public_fixture_only',p);m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m);return m


def lines(p):return [json.loads(l) for l in p.read_text().splitlines()]
def wire(v):return json.dumps(v,sort_keys=True,separators=(',',':'),allow_nan=False)
def sha(v):return hashlib.sha256(v).hexdigest()


def read_file(source,d,i):
    s=source.current_spec(i)
    source.instantiate(d,s)
    desc=json.loads((d/'descriptor.json').read_text())
    seed=0x34F120261224+i
    n=256+seed%768
    data=(hashlib.sha256(f'goal-bytes:{seed}'.encode()).digest()*(n//32+1))[:n]
    assert desc['expected_sha']==sha(data) and desc['expected_size']==n and seed==desc['seed']
    denied={q for q,s0 in s['predicates'].items() if s0=='U'}
    actual={p.relative_to(d).as_posix():p.read_bytes() for p in d.rglob('*') if p.is_file()}
    digest=sha(wire([[[k,sha(v)] for k,v in sorted(actual.items())],sorted(denied),s['terminal_available']]).encode())
    answers={}
    for q in Q:
        b='ab' if q in 'ab' else 'cd'
        if q in denied: answers[q]=('U',None,None);continue
        if q in 'ac':
            value=actual.get(b+'/object.bin')
            ok=value==data
            answers[q]=('T' if ok else 'F',None,sha(value) if ok else None)
        else:
            v=actual.get(b+'/terminal.json')
            obj=json.loads(v) if v is not None else {}
            want={'owner':desc['owner'],'task':desc['task'],'generation':desc['generation'],
                  'source':b+'/object.bin','bundle':b.upper(),'digest':sha(data),'length':len(data),'status':'completed'}
            answers[q]=('T' if obj==want else 'F',None,None)
    present=actual.get('output.bin')
    assert (present is not None)==desc['settled']
    assert present in (None,data)
    features=[]
    for j in range(2):
        history=desc['prior_histories'][j]
        assert len(history)==8 and set(history)<=set('TFU')
        features.extend([desc['ages'][j]/16,history.count('T')/max(1,8-history.count('U')),history.count('U')/8,desc['workloads'][j]/16])
    # Feature values are independently recomputed from bytes of stored descriptor, not current facts.
    return {'state_sha':digest,'facts':answers,'features':features,'costs':desc['costs'],'eligible':desc['eligible'],'settled':desc['settled'],
            'terminal_available':s['terminal_available'],'prior':present is not None,'prior_complete':present==data,
            'payload':data,'seed':seed,'descriptor':desc}


def read_sql(source,p,i):
    seed=0x34D220261224+i;s=source.scenario(seed)
    source.initialize(p,s)
    state_sha=sha(p.read_bytes())
    db=sqlite3.connect(p.resolve().as_uri()+'?mode=ro',uri=True)
    try:
        g,owner,gen,digest,settled,ab,cd=db.execute('SELECT * FROM goal').fetchone()
        data=hashlib.sha256(f'immutable-owned-content:{seed}'.encode()).digest()*4
        assert digest==sha(data)
        features=[]
        for j in range(2):
            age=20-dict(db.execute('SELECT bundle,observed_tick FROM bundle_meta'))[j]
            hist=[v for b,o,v in db.execute('SELECT * FROM history ORDER BY ordinal') if b==j]
            load=sum(1 for b,o in db.execute('SELECT * FROM workload') if b==j)
            assert len(hist)==8
            features.extend([age/20,hist.count('T')/max(1,8-hist.count('U')),hist.count('U')/8,load/24])
        c=dict(db.execute('SELECT * FROM question_cost'))
        facts={}
        for q in Q:
            j=0 if q in 'ab' else 1; kind=0 if q in 'ac' else 1
            tb=('source_rows','receipts')[kind]
            if s['failures'][j][kind]=='denied':
                db.set_authorizer(lambda op,table,*_:sqlite3.SQLITE_DENY if op==sqlite3.SQLITE_READ and table==tb else sqlite3.SQLITE_OK)
                try:db.execute('SELECT * FROM '+tb).fetchall()
                except sqlite3.DatabaseError:facts[q]=('U','read_denied',None)
                else:raise AssertionError('authorizer allowed denied source')
                finally:db.set_authorizer(None)
                continue
            rows=[r for r in db.execute('SELECT * FROM '+tb) if r[0]==j]
            if len(rows)>1:facts[q]=('U','ambiguous',None);continue
            if len(rows)==0:facts[q]=('F','missing',None);continue
            _,identity,w,e,field,value=rows[0]
            if value is None:facts[q]=('U','null',None)
            elif (identity,w,e)!=(g,owner,gen):facts[q]=('F','identity_generation',None)
            elif kind==0 and (field!='bytes' or value!=data):facts[q]=('F','typed_content',None)
            elif kind==1 and (field!=sha(data) or value!='complete'):facts[q]=('F','receipt_content',None)
            else:facts[q]=('T','observed',sha(value) if kind==0 else None)
        output=db.execute('SELECT * FROM output').fetchall()
        prior=bool(output)
        prior_complete=len(output)==1 and output[0][:4]==(g,owner,gen,data)
        assert len(output)<=1
        output_row=None if not prior else list(output[0][:3])+[sha(output[0][3]),output[0][4]]
        if s['witness_denied']:
            db.set_authorizer(lambda op,t,*_:sqlite3.SQLITE_DENY if op==sqlite3.SQLITE_READ and t=='output' else sqlite3.SQLITE_OK)
            try:db.execute('SELECT * FROM output').fetchall()
            except sqlite3.DatabaseError:pass
            else:raise AssertionError('authorizer allowed denied verifier')
            finally:db.set_authorizer(None)
    finally:db.close()
    assert state_sha==sha(p.read_bytes())
    return {'state_sha':state_sha,'facts':facts,'features':features,'costs':[c[q] for q in Q],'eligible':[bool(ab),bool(cd)],'settled':bool(settled),
            'terminal_available':not s['witness_denied'],'prior':prior,'prior_complete':prior_complete,'prior_row':output_row,
            'payload':data,'goal':g,'owner':owner,'generation':gen,'seed':seed,'spec':s}


def route(p,plan,budget):
    # Exact same state, independently reconstruct the trace and fees from
    # finite plan definition and observed initial facts.
    trace=[];paid=0;selected=None;refused=[];attempted_pair=None
    stop='settled_hint_verify' if p['settled'] else 'no_probe'
    if plan!='none' and not p['settled']:
        stop='exhausted'
        # Step over full pair blocks, not one globally positive list.
        for pair in (plan[:2],plan[2:]):
            index='abcd'.index(pair[0])//2
            assert all(Q.index(q)//2==index for q in pair)
            if not p['eligible'][index]:refused.append({'bundle':index,'reason':'not_allowed'});continue
            price={q:p['costs'][Q.index(q)] for q in pair}
            if sum(price.values())>budget-paid:refused.append({'bundle':index,'reason':'pair_does_not_fit'});continue
            passed=True
            for q in pair:
                paid+=price[q];trace.append(q)
                if p['facts'][q][0]!='T':passed=False;break
            if passed:
                attempted_pair=index
                if p['prior']:
                    stop='destination_occupied'
                else:
                    selected=index;stop='created'
                break
    completed=p['prior_complete'] or selected is not None
    if not p['terminal_available']:completed=None
    return {'trace':trace,'cost':paid,'completed':completed,'verified':completed is not None},selected,stop,refused,attempted_pair


def verify_row(row,w,p,domain,stats):
    for k in ('features','costs','eligible','settled'):
        assert row[k]==p[k],(domain,row['id'],k,row[k],p[k])
    assert row['budget']==w['budget'] and row['id']==w['id']
    if domain=='file':
        assert row['id']=='file-proof:'+str(p['seed']-0x34F120261224)
        assert w['seed']==p['seed']
        assert w['laboratory_predicates']=={q:p['facts'][q][0] for q in Q}
        assert w['descriptor']=={k:p['descriptor'][k] for k in w['descriptor']}
    else:
        assert row['id']=='sql:'+str(p['seed'])
        assert w['initial_file_sha256']==p['state_sha']
        assert (w['fixture_goal'],w['fixture_owner'],w['generation'],w['expected_sha'])==(p['goal'],p['owner'],p['generation'],sha(p['payload']))
        s=p['spec']
        assert w['faults']==s['failures'] and w['terminal_denied']==s['witness_denied'] and w['existing']==s['existing']
    for plan,a in row['results'].items():
        expected,selected,stop,refused,attempted_pair=route(p,plan,row['budget'])
        assert a==expected,(domain,row['id'],plan,a,expected)
        stats['plan_receipts']+=1
        stats['charged_units']+=a['cost'];stats['reads']+=len(a['trace'])
        stats['negative_or_unknown_reads']+=sum(p['facts'][q][0]!='T' for q in a['trace'])
        stats['missing_terminal']+=not a['verified']
        stats['complete']+=a['completed']==True
        stats['existing_refusal']+=attempted_pair is not None and selected is None
        stats['false_settled_terminal']+=p['settled'] and a['completed']==False
        if domain=='file':
            raw=w['proof'][plan]
            assert raw['initial_state_sha']==p['state_sha']
            assert raw['reads']==[[q,p['facts'][q][0]] for q in a['trace']]
            assert raw['selected_bundle']==[None,'AB','CD'][0 if selected is None else selected+1]
            assert raw['terminal_available']==p['terminal_available']
            digest=sha(p['payload']) if a['completed']==True else None
            assert raw['output_sha']==digest
        else:
            raw=w['plans'][plan]
            seen=[{'q':q,'status':p['facts'][q][0],'reason':p['facts'][q][1],
                   'charged':p['costs'][Q.index(q)],'payload_sha':p['facts'][q][2]} for q in a['trace']]
            assert seen==raw['observed'] and stop==raw['stop'] and selected==raw['produced'] and refused==raw['refused'],(domain,row['id'],plan,seen,raw)
            t=raw['terminal'];assert (t['completed'],t['verified'])==(a['completed'],a['verified'])
            if not p['terminal_available']:answer=None;term='unavailable'
            else:
                term='observed'
                answer=[] if not p['prior'] and selected is None else [p['prior_row']] if p['prior'] else [[p['goal'],p['owner'],p['generation'],sha(p['payload']),selected]]
            assert t['rows']==answer and t['terminal']==term,(domain,row['id'],plan,t,answer)


def run(domain,module,rows,proof):
    source=load_module(module);r=lines(rows);w=lines(proof);stats=collections.Counter()
    manifest=inspect(r);by={(v['id'],v['budget']):v for v in w};byrow={(v['id'],v['budget']):v for v in r}
    assert len(by)==len(w)==len(r)==len(byrow)==400
    with tempfile.TemporaryDirectory(prefix=f'voi34-{domain}-check-') as td:
        for i in range(200):
            p=read_file(source,Path(td)/str(i),i) if domain=='file' else read_sql(source,Path(td)/f'{i}.sqlite',i)
            key='file-proof:'+str(i) if domain=='file' else 'sql:'+str(p['seed'])
            stats['episodes']+=1;stats['settled_episodes']+=p['settled'];stats['stale_settlement_episodes']+=p['settled'] and not p['prior_complete']
            stats['terminal_unavailable_episodes']+=not p['terminal_available']
            for budget in BUDGETS:verify_row(byrow[(key,budget)],by[(key,budget)],p,domain,stats)
    return {'audit':dict(stats),'manifest':manifest,'source_sha':sha(module.read_bytes()),
            'rows_sha':sha(rows.read_bytes()),'proof_sha':sha(proof.read_bytes())}


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('domain',choices=['file','sql'])
    for k in ('fixture','rows','proof'):p.add_argument(k,type=Path)
    a=p.parse_args();print(json.dumps(run(a.domain,a.fixture,a.rows,a.proof),sort_keys=True,indent=2))
