#!/usr/bin/env python3
"""Frozen cross-adapter study orchestrator. Only generated owned fixtures.
Trainer receives witnessed training rows and unlabelled holdout observations.
Holdout effects are collected only after the actual policy choices are saved.
"""
from __future__ import annotations
import argparse, dataclasses, hashlib, json, pathlib, random, subprocess, tempfile
from collections import Counter
SCHEMA='storage-repair-v3'
BASE=0xD047_2026_1224_1000
TICKS=16
RESOURCE=48
PANEL_SPECS=((1,'SourceTrain',128),(2,'SourceTest',64),(3,'TargetAdapt',32),(4,'TargetTest',64))
ARMS=('heuristic','untrained','source_frozen','target_scratch','target_transfer')

def canonical(value):
    return json.dumps(value,sort_keys=True,separators=(',',':'),ensure_ascii=True,allow_nan=False).encode('ascii')
def digest(value):return hashlib.sha256(canonical(value)).hexdigest()
def save(path,value):path.write_bytes(canonical(value)+b'\n')
@dataclasses.dataclass(frozen=True)
class Case:
    family:int; panel:str; ordinal:int; id:int; age:int; old:tuple[bool,...]; current:tuple[bool,...]; expected:tuple[bytes,...]; initial:tuple[bytes,...]
    def manifest(self):
        return {'family':self.family,'panel':self.panel,'ordinal':self.ordinal,'id':self.id,'age':self.age,'old':list(self.old),'current':list(self.current),'expected_sha256':[hashlib.sha256(x).hexdigest() for x in self.expected],'initial_sha256':[hashlib.sha256(x).hexdigest() for x in self.initial]}

def payload(id,i,kind):
    return b''.join(hashlib.sha256(f'{id}:{i}:{kind}:{part}'.encode('ascii')).digest() for part in range(2))

def cases():
    out=[]
    for family in range(2):
        for tag,panel,count in PANEL_SPECS:
            for i in range(count):
                rng=random.Random(BASE+family*0x100000+tag*0x10000+i)
                n=(6+rng.randrange(8)) if tag<=2 else (8+rng.randrange(9))
                id=((0x40+family)<<32)|(tag<<24)|i
                age=rng.randrange(9);old=[rng.randrange(3)==0 for _ in range(n)];now=old.copy()
                for j in range(n):
                    if rng.randrange(8)<min(age,3):now[j]=not now[j]
                if all(now):now[0]=False
                if age==0:old=now.copy()
                expected=tuple(payload(id,j,'expected') for j in range(n))
                initial=tuple(expected[j] if now[j] else payload(id,j,'wrong') for j in range(n))
                assert not all(now) and all((initial[j]==expected[j])==now[j] for j in range(n))
                out.append(Case(family,panel,i,id,age,tuple(old),tuple(now),expected,initial))
    assert len(out)==576 and len({c.id for c in out})==len(out)
    # Full content fingerprints disjoint across panels. This doesn't assert
    # that all abstract boolean layouts are unique or physically independent.
    assert len({digest({'expected':c.manifest()['expected_sha256'],'initial':c.manifest()['initial_sha256']}) for c in out})==len(out)
    return out

def order(n,action):return list(range(n-1,-1,-1)) if action in (1,3) else list(range(n))
def direct_cost(action):return 2 if action==5 else 1

def estimate(case,action):
    n=len(case.old);remaining=sum(not x for x in case.old)
    effort=n+remaining if action in (0,1) else n if action in (2,3) else remaining*direct_cost(action)
    demand=remaining if action in (0,1,4,5) else n
    # Estimated coverage is computed ONLY from the old observation and
    # deterministic action schedule. It cannot see case.current or bytes.
    ticks=0;covered=0
    for i in order(n,action):
        if ticks>=TICKS:break
        if action in (0,1):
            ticks+=1
            if case.old[i]:continue
        if action in (4,5) and case.old[i]:continue
        cost=direct_cost(action)
        if ticks+cost>TICKS:break
        ticks+=cost
        covered+=int(not case.old[i])
    return [remaining/n,0.0,0.0,1-case.age/8,effort/(effort+TICKS),demand/(demand+RESOURCE),covered/remaining if remaining else 0.0,case.age/8]

def observe(case):
    return {'id':case.id,'panel':case.panel,'candidates':[{'id':i,'legal':True,'features':estimate(case,i)} for i in range(6)]}

def phase_cases(panel,selected):return [c for c in selected if c.panel==panel]

def backend_for(case):
    from sqlite_adapter import SQLiteAdapter
    from file_adapter import FileAdapter
    return SQLiteAdapter if case.panel.startswith('Source') else FileAdapter

def acquire_prior(case):
    # Independently materialize and read back the frozen prior snapshot in its
    # actual storage adapter. This is separate from fresh current-arm resets.
    old_bytes=[case.expected[i] if case.old[i] else payload(case.id,i,'wrong') for i in range(len(case.old))]
    backend=backend_for(case)
    with tempfile.TemporaryDirectory(prefix='reflex-cross-adapter-prior-') as name:
        w=backend(pathlib.Path(name),list(case.expected),old_bytes)
        try:
            src=w.read_source(); observed=w.read_current()
            if src!=list(case.expected) or observed!=old_bytes:raise AssertionError('prior snapshot differs from frozen expectation')
            mask=tuple(a==b for a,b in zip(src,observed))
            if mask!=case.old:raise AssertionError('prior complete-mask disagreement')
            return {'id':case.id,'mask':list(mask),'source_sha256':[hashlib.sha256(x).hexdigest() for x in src], 'prior_sha256':[hashlib.sha256(x).hexdigest() for x in observed]}
        finally:w.close()

def abstract_overlap(frozen):
    def fingerprint(c):return (len(c.old),c.old,c.current,c.age)
    out={}
    for family in range(2):
        one=[c for c in frozen if c.family==family]
        for label,train,test in [('source','SourceTrain','SourceTest'),('target','TargetAdapt','TargetTest')]:
            a={fingerprint(c) for c in one if c.panel==train};b={fingerprint(c) for c in one if c.panel==test}
            out[f'{family}:{label}']={'train_distinct':len(a),'test_distinct':len(b),'overlap':len(a&b)}
    return out

def execute(case,observation,action):
    import sqlite3
    from effect_verifier import verify_effect
    assert observation==observe(case) and type(action) is int and 0<=action<6
    # A missing outcome is a terminal record and cannot be re-run as a new label.
    if case.ordinal%19==11:
        return {'id':case.id,'chosen_id':action,'witness':{'status':'Interrupted'}}
    backend=backend_for(case)
    with tempfile.TemporaryDirectory(prefix='reflex-cross-adapter-') as name:
        root=pathlib.Path(name)
        w=backend(root,list(case.expected),list(case.initial))
        try:
            before=w.read_current();source=w.read_source()
            if before!=list(case.initial) or source!=list(case.expected):raise AssertionError('owned reset differs from frozen initial state')
            emitted=set();ticks=0;writes=0
            try:
                for i in order(len(case.old),action):
                    if ticks>=TICKS:break
                    if action in (0,1):
                        ticks+=1
                        if w.probe(i):continue
                    if action in (4,5) and case.old[i]:continue
                    cost=direct_cost(action)
                    if ticks+cost>TICKS or writes+1>RESOURCE:break
                    emitted.add(i)
                    w.repair(i,action==5)
                    ticks+=cost;writes+=1
                after=w.read_current();source_after=w.read_source()
            except (OSError,ValueError,RuntimeError,sqlite3.Error):
                return {'id':case.id,'chosen_id':action,'witness':{'status':'Unknown'}}
            status='Unknown' if case.ordinal%19==4 else 'Verified'
            checked=verify_effect(list(case.expected),before,after,source_after,emitted,ticks,writes,status)
            if not isinstance(checked,dict) or checked.get('status') not in ('Verified','Unknown','Interrupted'):raise AssertionError('verifier contract mismatch')
            witness={'status':checked['status']}
            if witness['status']=='Verified':
                witness['metrics']=[checked['metrics'][k] for k in ('progress','time','resource','stopped')]
            return {'id':case.id,'chosen_id':action,'witness':witness}
        finally:w.close()

def training_row(c):
    o=observe(c);r=execute(c,o,c.ordinal%6)
    return {'observation':o,'chosen_id':r['chosen_id'],'witness':r['witness']}

def freeze_training_and_select(frozen,out,trainer):
    families=[]
    for family in range(2):
        one=[c for c in frozen if c.family==family]
        families.append({'family':family,'source_train':[training_row(c) for c in phase_cases('SourceTrain',one)],'target_adapt':[training_row(c) for c in phase_cases('TargetAdapt',one)],'source_test':[observe(c) for c in phase_cases('SourceTest',one)],'target_test':[observe(c) for c in phase_cases('TargetTest',one)]})
    train={'schema':SCHEMA,'families':families}
    save(out/'training-and-holdout-observations.json',train)
    # Rust scorer receives no fixture implementation and no holdout outcomes.
    completed=subprocess.run([str(trainer),str(out/'training-and-holdout-observations.json')],check=True,capture_output=True,text=True)
    predictions=json.loads(completed.stdout)
    if predictions.get('schema')!=SCHEMA or len(predictions.get('families',[]))!=2:raise ValueError('trainer returned incompatible or incomplete prediction')
    save(out/'frozen-choices.json',predictions)
    return train,predictions

def phase_report(frozen,predictions,out):
    results=[]
    # Full prediction validation before executing a single holdout action.
    for pred in predictions['families']:
        f=pred['family'];assert type(f) is int and f in (0,1)
        if set(pred['arms'])!=set(ARMS):raise ValueError('missing or extra arm')
        for panel,key in [('SourceTest','source_test'),('TargetTest','target_test')]:
            expected=[c.id for c in frozen if c.family==f and c.panel==panel]
            for arm in ARMS:
                selections=pred['arms'][arm][key]
                if [x['id'] for x in selections]!=expected or any(type(x['chosen_id']) is not int or not 0<=x['chosen_id']<6 for x in selections):raise ValueError('selection identity mismatch')
    if [p['family'] for p in predictions['families']] != [0,1]:raise ValueError('families changed order or repeated')
    for pred in predictions['families']:
        f=pred['family'];arms={}
        for arm in ARMS:
            arms[arm]={}
            for panel,key in [('SourceTest','source_test'),('TargetTest','target_test')]:
                ordered=[c for c in frozen if c.family==f and c.panel==panel]
                selected=pred['arms'][arm][key]
                arms[arm][key]=[execute(c,observe(c),x['chosen_id']) for c,x in zip(ordered,selected)]
        results.append({'family':f,'arms':arms})
    save(out/'verified-holdout-receipts.json',results)
    return results

def run(trainer,out):
    from evaluate import evaluate
    if out.exists():raise ValueError('study output directory must not already exist')
    out.mkdir(parents=False)
    frozen=cases();manifest={'schema':SCHEMA,'cases':[c.manifest() for c in frozen]};save(out/'frozen-manifest.json',manifest)
    pre=pathlib.Path(__file__).with_name('PREDECLARED-STUDY.md').read_bytes();commitments={'preregister_sha256':hashlib.sha256(pre).hexdigest(),'manifest_sha256':digest(manifest),'phase':'pre_acquisition'};save(out/'manifest-commitment.json',commitments)
    prior=[acquire_prior(c) for c in frozen]
    save(out/'prior-readback.json',prior)
    commitments.update({'prior_readback_sha256':digest(prior),'preexecution_clarification_sha256':hashlib.sha256(pathlib.Path(__file__).with_name('PREEXECUTION-CLARIFICATION.md').read_bytes()).hexdigest(),'abstract_state_overlap':abstract_overlap(frozen)})
    save(out/'manifest-commitment.json',commitments)
    train,pred=freeze_training_and_select(frozen,out,trainer)
    commitments.update({'training_observation_sha256':digest(train),'selection_sha256':digest(pred),'phase':'choices_frozen_before_holdout'});save(out/'phase-commitment.json',commitments)
    receipts=phase_report(frozen,pred,out)
    assert digest(json.loads((out/'frozen-choices.json').read_text()))==commitments['selection_sha256']
    reported=evaluate(receipts)
    report={'scope':'real owned SQLite records and Linux file bytes; same abstract repair task, logical counts, no real game or Windows transfer','commitments':commitments,'receipt_sha256':digest(receipts),'training':[{k:v for k,v in f.items() if k!='arms'} for f in pred['families']],'evaluation':reported,'activation':False}
    save(out/'report.json',report)
    print(json.dumps(report,indent=2))

if __name__=='__main__':
    ap=argparse.ArgumentParser();ap.add_argument('--trainer',required=True,type=pathlib.Path);ap.add_argument('--out',required=True,type=pathlib.Path);a=ap.parse_args();run(a.trainer.resolve(),a.out.resolve())
