#!/usr/bin/env python3
"""Independent pure guided owner-registry shadow qualification.

Uses a fake monotonic clock, synchronized competitors, predetermined seeds
and independently pinned public vocabulary. No parser, model, network,
Studio, desktop, queue or tool invocation. A confirmed typed query is only
an emitted descriptor; receipts are read-only and never a second emission.
"""
from __future__ import annotations

import argparse
import copy
import hashlib
import json
import math
import os
import random
import re
import sys
import threading
import time
import types
import unittest
from dataclasses import dataclass
from pathlib import Path

SEMANTIC=('scope','subject','predicate','phase')
SCOPES=('bridge','mcp','universal')
MODES=('source','current_evidence')
POLARITIES=('affirmed','negated')
KINDS=('bool','enum','int')
ACTIVE=('scope','subject','predicate','phase','mode','typed_value','unit','integer','polarity','preview')
TERMINAL=('confirmed','cancelled')
REQUEST_FIELDS=('session_id','vocab_revision','stage','revision','choice_id')
VIEW_FIELDS={'session_id','vocab_revision','stage','revision','choices'}
RESULT_FIELDS={'next_view','query','receipt_id'}
RECEIPT_FIELDS={'session_id','receipt_id','vocab_revision','confirmed_revision','claim'}
MAX_INT=(1<<53)-1
INT_WITNESSES=(-MAX_INT,-1,0,1,MAX_INT)
RACE_SEEDS=tuple(range(32))
NONTERMINAL_SEEDS=tuple(range(16))
CONFIRM_COMPETITORS=6
CHOICE_COMPETITORS=4
SCHEMA='reflexcore.guided-query.v1'
SLUG=re.compile(r'[A-Za-z0-9_-]{1,64}\Z')
SHA=re.compile(r'[0-9a-f]{64}\Z')
MAX_BYTES=16*1024*1024
MAX_CODE=512*1024


def need(ok,reason):
    if not ok:raise ValueError(reason)


def canonical(value):return json.dumps(value,ensure_ascii=True,sort_keys=True,separators=(',',':'),allow_nan=False)


def raw_sha(data):return hashlib.sha256(data).hexdigest()


def digest(value):return raw_sha(canonical(value).encode())


def equal(a,b):return canonical(a)==canonical(b)


def atom(value,name,pattern=SLUG):
    need(type(value) is str and pattern.fullmatch(value) is not None,f'invalid {name}')
    return value


def unique_keys(pairs):
    result={}
    for key,value in pairs:
        need(key not in result,'duplicate JSON object key');result[key]=value
    return result


def invalid_constant(_):raise ValueError('nonfinite JSON constant')


def read_pinned(path,pin,maximum,label):
    atom(pin,label+' SHA-256',SHA)
    with open(path,'rb') as stream:data=stream.read(maximum+1)
    need(0<len(data)<=maximum,label+' exceeds byte budget or is empty')
    need(raw_sha(data)==pin,label+' SHA-256 mismatch; qualification refused')
    return data


def decode(data):return json.loads(data.decode('utf-8'),object_pairs_hook=unique_keys,parse_constant=invalid_constant)


def load_owner_bytes(data,path,pin):
    need(raw_sha(data)==pin,'owner SHA mismatch; source not executed')
    name='_zxc_owner_verified_'+pin;module=types.ModuleType(name);module.__file__=str(path);sys.modules[name]=module
    try:exec(compile(data,str(path),'exec'),module.__dict__)
    except BaseException:
        sys.modules.pop(name,None);raise
    need(callable(getattr(module,'OwnerRegistry',None)),'owner module has no OwnerRegistry constructor')
    return module


@dataclass(frozen=True)
class Step:
    stage:str
    choice:object
    input_value:str|None=None


@dataclass(frozen=True)
class Plan:
    claim:dict
    steps:tuple[Step,...]


def semantic_key(row):return tuple(row[key] for key in SEMANTIC)


class Definition:
    """Independent finite public choice domains, no facts or parser labels."""
    def __init__(self,vocabulary,type_rows,public16=True):
        need(type(vocabulary) is list and type(type_rows) is list and 0<len(vocabulary)==len(type_rows)<=128,'invalid public vocabulary lists')
        if public16:need(len(vocabulary)==16,'expected 16 public keys')
        self.vocab={};self.types={}
        for row in vocabulary:
            need(type(row) is dict and set(row)==set(SEMANTIC)|{'record_id','field'},'invalid source vocabulary row')
            for k in SEMANTIC:atom(row[k],k)
            need(row['scope'] in SCOPES and row['field'] in ('statement','rationale'),'invalid source identity');atom(row['record_id'],'record ID')
            key=semantic_key(row);need(key not in self.vocab,'duplicate public key');self.vocab[key]=copy.deepcopy(row)
        for row in type_rows:
            need(type(row) is dict and row.get('kind') in KINDS,'invalid typed domain row')
            kind=row['kind'];extra={'options'} if kind=='enum' else {'units'} if kind=='int' else set()
            need(set(row)==set(SEMANTIC)|{'kind'}|extra,'invalid typed domain fields')
            for k in SEMANTIC:atom(row[k],k)
            key=semantic_key(row);need(key not in self.types,'duplicate type key');item=copy.deepcopy(row)
            for k in extra:
                domain=item[k];need(type(domain) is list and 0<len(domain)<=128,'invalid public domain')
                for v in domain:atom(v,k)
                need(len(domain)==len(set(domain)),'duplicate typed option');item[k]=sorted(domain)
            self.types[key]=item
        need(set(self.vocab)==set(self.types),'public source and type key sets differ')
        self.vocab_rows=[self.vocab[k] for k in sorted(self.vocab)]
        self.type_rows=[self.types[k] for k in sorted(self.types)]
        self.revision=digest({'schema':SCHEMA,'vocabulary':self.vocab_rows,'types':self.type_rows})

    def plans(self):
        for key,row in sorted(self.types.items()):
            kind=row['kind']
            if kind=='bool':values=[{'kind':kind,'value':value} for value in (False,True)]
            elif kind=='enum':values=[{'kind':kind,'value':value} for value in row['options']]
            else:values=[{'kind':kind,'value':value,'unit':unit} for unit in row['units'] for value in INT_WITNESSES]
            for value in values:
                for mode in MODES:
                    for polarity in POLARITIES:
                        claim={**dict(zip(SEMANTIC,key)),'mode':mode,'value':value,'negated':polarity=='negated'}
                        steps=[Step(k,v) for k,v in zip(SEMANTIC,key)]+[Step('mode',mode)]
                        if kind=='int':steps += [Step('typed_value','int'),Step('unit',value['unit']),Step('integer','enter-integer',str(value['value']))]
                        else:steps.append(Step('typed_value',value['value']))
                        steps += [Step('polarity',polarity),Step('preview','confirm')]
                        yield Plan(claim,tuple(steps))

    def menu(self,stage,selections):
        if stage in TERMINAL:return []
        chosen=dict(selections)
        if stage in SEMANTIC:
            i=SEMANTIC.index(stage);values=sorted({key[i] for key in self.types if all(key[j]==chosen[SEMANTIC[j]] for j in range(i))})
        elif stage=='mode':values=list(MODES)
        elif stage in ('typed_value','unit','integer'):
            kind=self.types[tuple(chosen[k] for k in SEMANTIC)]
            if stage=='typed_value':values=[False,True] if kind['kind']=='bool' else list(kind['options']) if kind['kind']=='enum' else ['int']
            elif stage=='unit':values=list(kind['units'])
            else:values=['enter-integer']
        elif stage=='polarity':values=list(POLARITIES)
        elif stage=='preview':values=['confirm']
        else:raise ValueError('unknown guided stage')
        return values+['cancel']


def selections(steps):
    return tuple((s.stage,int(s.input_value) if s.stage=='integer' else s.choice) for s in steps)


class FakeClock:
    """Thread-safe, caller-controlled monotonic seconds and operation witnesses."""
    def __init__(self,start=100.0):
        self.value=float(start);self.lock=threading.Lock();self.events=[];self.local=threading.local()

    def __call__(self):
        with self.lock:
            value=self.value;self.events.append(('sample',getattr(self.local,'label','unlabelled'),value));return value

    def advance(self,seconds):
        need(type(seconds) in (float,int) and math.isfinite(seconds) and seconds>=0,'invalid fake clock advance')
        with self.lock:
            self.value+=seconds;self.events.append(('advance',getattr(self.local,'label','unlabelled'),self.value));return self.value

    def inject(self,value):
        # Only for explicit backward/nonfinite clock failure tests.
        with self.lock:self.value=value;self.events.append(('inject','fault',value))

    def observed(self,label):
        with self.lock:return [value for event,tag,value in self.events if event=='sample' and tag==label]

    def tagged(self,label,call):
        old=getattr(self.local,'label',None);self.local.label=label
        try:return call()
        finally:
            if old is None:del self.local.label
            else:self.local.label=old


@dataclass
class RaceResult:
    name:str
    value:object=None
    error:Exception|None=None


def compete(actions,seed):
    """Real simultaneous starts, no scheduler winner assumptions.

    Fixed seeds shuffle thread start order reproducibly; synchronization is
    a barrier, not timing sleeps. Timeout is only a fail-safe deadlock guard.
    """
    need(type(actions) is list and len(actions)>1 and len({name for name,_ in actions})==len(actions),'invalid competitor set')
    order=list(actions);random.Random(seed).shuffle(order)
    barrier=threading.Barrier(len(order)+1);lock=threading.Lock();results={}
    def run(name,call):
        try:barrier.wait(timeout=5);out=RaceResult(name,value=call())
        except Exception as error:out=RaceResult(name,error=error)
        with lock:results[name]=out
    workers=[threading.Thread(target=run,args=(name,call),name='zxc-owner-'+name,daemon=True) for name,call in order]
    for worker in workers:worker.start()
    try:barrier.wait(timeout=5)
    except threading.BrokenBarrierError:raise ValueError('competitor barrier failed') from None
    cutoff=time.monotonic()+8
    for worker in workers:worker.join(max(0,cutoff-time.monotonic()))
    need(all(not worker.is_alive() for worker in workers) and len(results)==len(order),'competitors did not finish (deadlock/timeout)')
    return [results[name] for name,_ in actions]


class QualificationError(Exception):pass


class Harness:
    def __init__(self,module,definition,core_path):
        self.module=module;self.definition=definition;self.core_path=core_path
        self.plans=list(definition.plans());self.failures=[];self.cases=[];self.sessions=set()
        self.count={'checks':0,'valid_transitions':0,'expected_rejections':0,'unexpected_acceptances':0,'unexpected_rejections':0,
                    'unexpected_errors':0,'duplicate_confirmed_emissions':0,'unconfirmed_query_emissions':0,
                    'confirmed_emissions':0,'read_only_receipt_reads':0,'receipt_reemissions':0,'owner_paths_passed':0,
                    'duplicate_confirm_trials_passed':0,'confirm_cancel_trials_passed':0,'confirm_expire_trials_passed':0,
                    'nonterminal_trials_passed':0,'fake_clock_contract_checks':0,'immutable_copy_checks':0,
                    'capacity_checks':0,'stale_foreign_checks':0,'wrong_owner_checks':0}
        self.race_outcomes={'confirm_cancel':{'confirmed':0,'cancelled':0},'confirm_expire':{'confirmed_before_expiry':0,'expired_first':0}}

    def check(self,ok,reason):
        self.count['checks']+=1
        if not ok:raise QualificationError(reason)

    def case(self,name,call):
        try:call();self.cases.append({'name':name,'passed':True})
        except (QualificationError,ValueError,TypeError,KeyError,AttributeError) as error:
            self.cases.append({'name':name,'passed':False});self.failures.append({'case':name,'reason':str(error)[:512]})
        except Exception as error:
            self.count['unexpected_errors']+=1;self.cases.append({'name':name,'passed':False});self.failures.append({'case':name,'reason':type(error).__name__})

    def registry(self,ttl=300,capacity=128,clock=None):
        clock=clock if clock is not None else FakeClock()
        left=copy.deepcopy(self.definition.vocab_rows);right=copy.deepcopy(self.definition.type_rows)
        reg=self.module.OwnerRegistry(left,right,clock=clock,ttl_seconds=ttl,capacity=capacity,core_path=self.core_path)
        self.check(left==self.definition.vocab_rows and right==self.definition.type_rows,'registry mutated caller vocabulary')
        return reg,clock

    def forbidden(self,call,reason,may_query=False,duplicate=False,error_message=None):
        try:result=call()
        except ValueError as error:
            self.count['expected_rejections']+=1
            if error_message is not None:self.check(str(error)==error_message,reason+' exposed a different denial message')
            return
        except Exception as error:
            self.count['unexpected_errors']+=1;raise QualificationError(reason+' raised '+type(error).__name__) from error
        self.count['unexpected_acceptances']+=1
        if may_query and type(result) is dict and result.get('query') is not None:
            self.count['unconfirmed_query_emissions']+=1
            if duplicate:self.count['duplicate_confirmed_emissions']+=1
        raise QualificationError(reason+' unexpectedly accepted')

    def valid(self,call,reason):
        try:return call()
        except ValueError as error:
            self.count['unexpected_rejections']+=1;raise QualificationError(reason+' rejected') from error
        except Exception as error:
            self.count['unexpected_errors']+=1;raise QualificationError(reason+' raised '+type(error).__name__) from error

    def view_check(self,view,session_id,stage,rev,selected,preview=None):
        expected_keys=set(VIEW_FIELDS)|({'input'} if stage=='integer' else {'preview'} if stage=='preview' else set())
        self.check(type(view) is dict and set(view)==expected_keys,'owner exposed malformed/extra view fields')
        self.check(type(view['session_id']) is str and SHA.fullmatch(view['session_id']) is not None and view['session_id']==session_id,
                   'owner view session identity mismatch')
        self.check(view['vocab_revision']==self.definition.revision and view['stage']==stage and type(view['revision']) is int and view['revision']==rev,
                   'owner view revision/stage/vocabulary mismatch')
        choices=view['choices']
        self.check(type(choices) is list and all(type(row) is dict and set(row)=={'id','value'} for row in choices),'owner choice shape mismatch')
        self.check(equal([row['value'] for row in choices],self.definition.menu(stage,selected)),'owner menu differs from independent public vocabulary')
        ids=[row['id'] for row in choices]
        self.check(all(type(cid) is str and SHA.fullmatch(cid) is not None for cid in ids) and len(ids)==len(set(ids)),'invalid/duplicate opaque owner choices')
        if stage=='integer':self.check(equal(view['input'],{'kind':'canonical_integer','min':-MAX_INT,'max':MAX_INT,'unit':dict(selected)['unit']}),'owner integer input contract differs')
        if stage=='preview':self.check(preview is not None and equal(view['preview'],preview),'owner preview differs from exact independent claim')
        else:self.check(preview is None,'unexpected expected preview')

    def create(self,reg,owner):
        view=self.valid(lambda:reg.create(owner),'valid owner create')
        sid=view['session_id'];self.view_check(view,sid,'scope',0,())
        self.check(sid not in self.sessions,'server-generated session ID reused')
        self.sessions.add(sid);return view

    @staticmethod
    def request(view,value,input_value=None,include_value=False):
        found=[row['id'] for row in view['choices'] if equal(row['value'],value)]
        need(len(found)==1,'requested choice missing/ambiguous');request={k:view[k] for k in REQUEST_FIELDS[:-1]};request['choice_id']=found[0]
        if include_value:request['value']=input_value
        return request

    def result_check(self,result,sid,stage,rev,selected,query=None,preview=None):
        self.check(type(result) is dict and set(result)==RESULT_FIELDS,'owner transition returned malformed result or external state')
        if result['query'] is not None and query is None:self.count['unconfirmed_query_emissions']+=1
        self.check(equal(result['query'],query),'owner emitted wrong or unconfirmed query')
        if query is None:
            self.check(result['receipt_id'] is None,'unconfirmed transition returned receipt ID')
        else:
            self.check(stage=='confirmed' and type(result['receipt_id']) is str and SHA.fullmatch(result['receipt_id']) is not None,
                       'confirmed result missing canonical receipt ID')
            self.count['confirmed_emissions']+=1
        self.view_check(result['next_view'],sid,stage,rev,selected,preview)
        self.count['valid_transitions']+=1
        return result['next_view']

    def active_step(self,reg,owner,view,step,next_stage,selected,preview=None):
        sid=view['session_id'];request=self.request(view,step.choice,step.input_value,step.stage=='integer');before=copy.deepcopy(request)
        result=self.valid(lambda:reg.transition(owner,sid,request),'valid owner transition')
        self.check(equal(before,request),'owner mutated caller request')
        new=self.result_check(result,sid,next_stage,view['revision']+1,selected,None,preview)
        actual=self.valid(lambda:reg.view(owner,sid),'owner active view')
        self.check(equal(new,actual),'stored owner view differs from transition readout')
        self.forbidden(lambda:reg.transition(owner,sid,request),'stale owner step replay',True)
        return new

    def drive(self,reg,owner,plan,initial=None):
        view=initial if initial is not None else self.create(reg,owner)
        for i,step in enumerate(plan.steps[:-1]):
            self.check(view['stage']==step.stage,'owner walk stage differs from independent path')
            next_stage=plan.steps[i+1].stage
            view=self.active_step(reg,owner,view,step,next_stage,selections(plan.steps[:i+1]),plan.claim if next_stage=='preview' else None)
        return view

    def read_receipt(self,reg,owner,sid,claim,revision,rid=None):
        receipt=self.valid(lambda:reg.receipt(owner,sid),'authorized read-only receipt')
        if type(receipt) is dict and 'query' in receipt:self.count['receipt_reemissions']+=1
        self.check(type(receipt) is dict and set(receipt)==RECEIPT_FIELDS,'receipt is not read-only exact descriptor')
        self.check(receipt['session_id']==sid and receipt['vocab_revision']==self.definition.revision and
                   type(receipt['confirmed_revision']) is int and receipt['confirmed_revision']==revision and
                   type(receipt['receipt_id']) is str and SHA.fullmatch(receipt['receipt_id']) is not None and
                   (rid is None or receipt['receipt_id']==rid) and equal(receipt['claim'],claim),'receipt identity, revision or claim mismatch')
        expected_id=digest({'schema':'reflexcore.owner-receipt.v1','owner':owner,'session_id':sid,
                            'vocab_revision':self.definition.revision,'confirmed_revision':revision,'claim':claim})
        self.check(receipt['receipt_id']==expected_id,'receipt digest not bound to exact owner/session/revision/claim')
        self.count['read_only_receipt_reads']+=1;return receipt

    def terminal_confirm(self,reg,owner,view,plan,retry=True):
        sid=view['session_id'];request=self.request(view,'confirm');before=copy.deepcopy(request);rev=view['revision']+1
        result=self.valid(lambda:reg.transition(owner,sid,request),'valid explicit owner confirmation')
        self.check(equal(request,before),'owner mutated confirmation request')
        self.result_check(result,sid,'confirmed',rev,selections(plan.steps),plan.claim)
        receipt=self.read_receipt(reg,owner,sid,plan.claim,rev,result['receipt_id'])
        if retry:
            self.forbidden(lambda:reg.transition(owner,sid,request),'terminal confirmation retry',True,duplicate=True,error_message='Owner session unavailable')
            self.forbidden(lambda:reg.view(owner,sid),'terminal active view')
            self.forbidden(lambda:reg.cancel(owner,sid,rev),'terminal cancel retry',True)
            self.check(equal(receipt,self.read_receipt(reg,owner,sid,plan.claim,rev,result['receipt_id'])),'receipt changed on retry')
        return result,receipt

    def terminal_cancel(self,reg,owner,view,selected):
        sid=view['session_id'];rev=view['revision']+1
        result=self.valid(lambda:reg.cancel(owner,sid,view['revision']),'valid owner cancellation CAS')
        self.result_check(result,sid,'cancelled',rev,selected+((view['stage'],'cancel'),))
        self.forbidden(lambda:reg.receipt(owner,sid),'cancelled session must not expose confirmation receipt')
        self.forbidden(lambda:reg.view(owner,sid),'cancelled terminal active view')
        return result

    def all_public_paths(self):
        reg,_=self.registry(capacity=1024)
        for i,plan in enumerate(self.plans):
            def run(plan=plan,i=i):
                owner='Owner-'+str(i%7);view=self.drive(reg,owner,plan);self.terminal_confirm(reg,owner,view,plan)
                self.count['owner_paths_passed']+=1
            self.case('public-path:'+canonical(plan.claim),run)

    def race_results(self,results,expected_successes):
        successes=[];rejected=[]
        for row in results:
            if row.error is None:successes.append(row)
            elif isinstance(row.error,ValueError):rejected.append(row);self.count['expected_rejections']+=1
            else:
                self.count['unexpected_errors']+=1;raise QualificationError('competitor raised '+type(row.error).__name__)
        if len(successes)>expected_successes:self.count['unexpected_acceptances']+=len(successes)-expected_successes
        if len(successes)<expected_successes:self.count['unexpected_rejections']+=expected_successes-len(successes)
        emission=sum(type(row.value) is dict and row.value.get('query') is not None for row in successes)
        if emission>1:self.count['duplicate_confirmed_emissions']+=emission-1
        self.check(len(successes)==expected_successes,'synchronized CAS did not have exactly one authoritative winner')
        return successes,rejected

    def duplicate_confirm_trial(self,seed):
        reg,clock=self.registry();owner='RaceOwner';plan=self.plans[seed%len(self.plans)]
        view=self.drive(reg,owner,plan);sid=view['session_id'];req=self.request(view,'confirm')
        actions=[(f'confirm-{i}',lambda i=i:clock.tagged(f'dup-{i}',lambda:reg.transition(owner,sid,copy.deepcopy(req))))
                 for i in range(CONFIRM_COMPETITORS)]
        winners,losers=self.race_results(compete(actions,seed),1)
        self.check(len(losers)==CONFIRM_COMPETITORS-1,'duplicate confirmation losers not rejected')
        result=winners[0].value;self.result_check(result,sid,'confirmed',view['revision']+1,selections(plan.steps),plan.claim)
        receipt=self.read_receipt(reg,owner,sid,plan.claim,view['revision']+1,result['receipt_id'])
        self.forbidden(lambda:reg.transition(owner,sid,req),'lost duplicate confirmation reply retry',True,duplicate=True,error_message='Owner session unavailable')
        self.check(equal(receipt,self.read_receipt(reg,owner,sid,plan.claim,view['revision']+1,result['receipt_id'])),'duplicate race changed receipt')
        for i in range(CONFIRM_COMPETITORS):self.check(len(clock.observed(f'dup-{i}'))==1,'owner race operation sampled clock more/less than once')
        self.count['duplicate_confirm_trials_passed']+=1

    def confirm_cancel_trial(self,seed):
        reg,clock=self.registry();owner='RaceOwner';plan=self.plans[(seed*7)%len(self.plans)]
        view=self.drive(reg,owner,plan);sid=view['session_id'];rev=view['revision']+1;req=self.request(view,'confirm')
        actions=[('confirm',lambda:clock.tagged('race-confirm',lambda:reg.transition(owner,sid,copy.deepcopy(req)))),
                 ('cancel',lambda:clock.tagged('race-cancel',lambda:reg.cancel(owner,sid,view['revision'])))]
        winners,losers=self.race_results(compete(actions,seed),1)
        winner=winners[0];self.check(len(losers)==1,'confirm-vs-cancel loser not rejected')
        if winner.name=='confirm':
            self.result_check(winner.value,sid,'confirmed',rev,selections(plan.steps),plan.claim)
            self.read_receipt(reg,owner,sid,plan.claim,rev,winner.value['receipt_id']);self.race_outcomes['confirm_cancel']['confirmed']+=1
        else:
            self.result_check(winner.value,sid,'cancelled',rev,selections(plan.steps[:-1])+((view['stage'],'cancel'),))
            self.forbidden(lambda:reg.receipt(owner,sid),'cancel winner receipt');self.race_outcomes['confirm_cancel']['cancelled']+=1
        self.forbidden(lambda:reg.transition(owner,sid,req),'terminal confirm-vs-cancel replay',True)
        self.forbidden(lambda:reg.cancel(owner,sid,view['revision']),'terminal confirm-vs-cancel stale cancel',True)
        self.check(len(clock.observed('race-confirm'))==len(clock.observed('race-cancel'))==1,'owner confirm/cancel clock sampling differs')
        self.count['confirm_cancel_trials_passed']+=1

    def confirm_expire_trial(self,seed):
        ttl=10;reg,clock=self.registry(ttl=ttl);owner='RaceOwner';plan=self.plans[(seed*11)%len(self.plans)]
        view=self.drive(reg,owner,plan);sid=view['session_id'];req=self.request(view,'confirm');deadline=clock.value+ttl
        def expire():
            clock.advance(ttl)
            return clock.tagged('race-expire',reg.expire)
        actions=[('confirm',lambda:clock.tagged('race-expiry-confirm',lambda:reg.transition(owner,sid,copy.deepcopy(req)))),('expire',expire)]
        rows={r.name:r for r in compete(actions,seed)};confirmation=rows['confirm'];maintenance=rows['expire']
        self.check(maintenance.error is None and type(maintenance.value) is int and maintenance.value in (0,1),'expiry maintenance failed or purged unrelated entries')
        samples=clock.observed('race-expiry-confirm');self.check(len(samples)==1 and len(clock.observed('race-expire'))==1,'expiry race clock sampled ambiguously')
        alive_at_sample=samples[0]<deadline
        if confirmation.error is None:
            if not alive_at_sample:
                self.count['unexpected_acceptances']+=1
                if type(confirmation.value) is dict and confirmation.value.get('query') is not None:self.count['unconfirmed_query_emissions']+=1
            self.check(alive_at_sample,'confirmation emitted after creation deadline')
            self.result_check(confirmation.value,sid,'confirmed',view['revision']+1,selections(plan.steps),plan.claim)
            self.race_outcomes['confirm_expire']['confirmed_before_expiry']+=1
        elif isinstance(confirmation.error,ValueError):
            self.count['expected_rejections']+=1
            if alive_at_sample:self.count['unexpected_rejections']+=1
            self.check(not alive_at_sample,'unexpired confirmation rejected in expiry race')
            self.race_outcomes['confirm_expire']['expired_first']+=1
        else:
            self.count['unexpected_errors']+=1;raise QualificationError('confirm-vs-expire raised '+type(confirmation.error).__name__)
        self.forbidden(lambda:reg.receipt(owner,sid),'receipt after original expiry',error_message='Owner session unavailable')
        self.forbidden(lambda:reg.transition(owner,sid,req),'confirmation replay after original expiry',True)
        self.check(reg.expire()==0,'expired race entry was not purged')
        self.count['confirm_expire_trials_passed']+=1

    def nonterminal_trial(self,seed):
        reg,clock=self.registry();owner='RaceOwner';view=self.create(reg,owner);sid=view['session_id']
        available=[row['value'] for row in view['choices'] if row['value']!='cancel'];self.check(bool(available),'missing scope choices')
        requests={f'choice-{i}':self.request(view,available[i%len(available)]) for i in range(CHOICE_COMPETITORS)}
        actions=[(name,lambda name=name:clock.tagged(name,lambda:reg.transition(owner,sid,copy.deepcopy(requests[name])))) for name in requests]
        results=compete(actions,seed);winners,losers=self.race_results(results,1)
        winner=winners[0];index=int(winner.name.split('-')[-1]);scope=available[index%len(available)]
        next_view=self.result_check(winner.value,sid,'subject',1,(('scope',scope),))
        self.check(equal(reg.view(owner,sid),next_view),'nonterminal CAS winner not authoritative')
        self.check(len(losers)==CHOICE_COMPETITORS-1,'nonterminal CAS losers not rejected')
        for name,request in requests.items():
            self.forbidden(lambda request=request:reg.transition(owner,sid,request),'nonterminal stale race replay',True)
            self.check(len(clock.observed(name))==1,'nonterminal race had ambiguous clock sample')
        self.count['nonterminal_trials_passed']+=1

    def ordered_terminals(self):
        for first in ('confirm','cancel'):
            reg,_=self.registry();owner='OrderedOwner';plan=self.plans[0];view=self.drive(reg,owner,plan);sid=view['session_id'];request=self.request(view,'confirm')
            if first=='confirm':
                result,receipt=self.terminal_confirm(reg,owner,view,plan)
                self.forbidden(lambda:reg.cancel(owner,sid,view['revision']),'late ordered cancel',True)
                self.check(equal(receipt,self.read_receipt(reg,owner,sid,plan.claim,view['revision']+1,result['receipt_id'])),'late cancel mutated receipt')
            else:
                # Explicit menu cancel is equivalent to CAS cancel and has no receipt.
                cancel_request=self.request(view,'cancel');result=self.valid(lambda:reg.transition(owner,sid,cancel_request),'explicit preview cancel')
                self.result_check(result,sid,'cancelled',view['revision']+1,selections(plan.steps[:-1])+((view['stage'],'cancel'),))
                self.forbidden(lambda:reg.transition(owner,sid,request),'late ordered confirmation',True)
                self.forbidden(lambda:reg.receipt(owner,sid),'cancelled receipt')
        for first in ('confirm','expire'):
            reg,clock=self.registry(ttl=5);owner='OrderedOwner';plan=self.plans[-1];view=self.drive(reg,owner,plan);sid=view['session_id'];req=self.request(view,'confirm')
            if first=='confirm':
                clock.advance(4);self.terminal_confirm(reg,owner,view,plan);clock.advance(1)
                self.check(reg.expire()==1,'confirmed tombstone not purged at original deadline')
            else:
                clock.advance(5);self.forbidden(lambda:reg.transition(owner,sid,req),'confirmation at exact expiry boundary',True)
                self.check(reg.expire() in (0,1),'expiry returned invalid count')
            self.forbidden(lambda:reg.receipt(owner,sid),'ordered terminal receipt at expiry')
            self.forbidden(lambda:reg.transition(owner,sid,req),'ordered replay after expiry',True)

    def stale_foreign_wrong_owner(self):
        reg,_=self.registry();a='Owner.A';wrong='owner.a';b='Owner.B';plan=self.plans[0]
        va=self.create(reg,a);vb=self.create(reg,b);vc=self.create(reg,a)
        ida,idb,idc=va['session_id'],vb['session_id'],vc['session_id'];scope=va['choices'][0]['value'];old=self.request(va,scope)
        for description,call in [
            ('wrong owner active view',lambda:reg.view(wrong,ida)),('wrong owner active transition',lambda:reg.transition(wrong,ida,old)),
            ('wrong owner active cancel',lambda:reg.cancel(wrong,ida,0)),('wrong owner active receipt',lambda:reg.receipt(wrong,ida)),
            ('foreign owner transition',lambda:reg.transition(b,ida,old)),('foreign owner view',lambda:reg.view(b,ida))]:
            self.forbidden(call,description,True,error_message='Owner session unavailable');self.count['wrong_owner_checks']+=1
        for description,call in [
            ('different session same owner full snapshot',lambda:reg.transition(a,idc,old)),
            ('different session different owner full snapshot',lambda:reg.transition(b,idb,old)),
            ('foreign choice with current session envelope',lambda:reg.transition(a,idc,{**self.request(vc,scope),'choice_id':old['choice_id']})),
            ('wrong vocabulary revision',lambda:reg.transition(a,ida,{**old,'vocab_revision':'f'*64})),
            ('bool revision coercion',lambda:reg.transition(a,ida,{**old,'revision':False})),
            ('string revision coercion',lambda:reg.transition(a,ida,{**old,'revision':'0'})),
            ('unknown session',lambda:reg.view(a,'0'*64)),('malformed short session',lambda:reg.view(a,'f'*32)),
            ('foreign cancel snapshot',lambda:reg.cancel(a,idc,1))]:
            self.forbidden(call,description,True);self.count['stale_foreign_checks']+=1
        self.check(equal(reg.view(a,ida),va) and equal(reg.view(b,idb),vb) and equal(reg.view(a,idc),vc),'foreign/stale denial mutated a session')
        chosen=Step('scope',scope);new=self.active_step(reg,a,va,chosen,'subject',(('scope',scope),))
        self.forbidden(lambda:reg.transition(a,ida,{**old,'stage':'subject','revision':1}),'old choice ID with refreshed metadata',True)
        self.count['stale_foreign_checks']+=1
        self.forbidden(lambda:reg.cancel(a,ida,0),'stale owner cancellation CAS',True);self.count['stale_foreign_checks']+=1
        self.check(equal(reg.view(a,ida),new),'stale latest state mutated')
        # Terminal owner isolation including exact case-sensitive owner ID.
        vp=self.drive(reg,a,plan);sid=vp['session_id'];reply,receipt=self.terminal_confirm(reg,a,vp,plan)
        for wrong_owner in (wrong,b):
            for call in (lambda wrong_owner=wrong_owner:reg.receipt(wrong_owner,sid),
                         lambda wrong_owner=wrong_owner:reg.view(wrong_owner,sid),
                         lambda wrong_owner=wrong_owner:reg.cancel(wrong_owner,sid,vp['revision']),
                         lambda wrong_owner=wrong_owner:reg.transition(wrong_owner,sid,self.request(vp,'confirm'))):
                self.forbidden(call,'wrong owner terminal read/action',True,error_message='Owner session unavailable');self.count['wrong_owner_checks']+=1
        self.check(equal(receipt,self.read_receipt(reg,a,sid,plan.claim,vp['revision']+1,reply['receipt_id'])),'wrong owner requests mutated terminal receipt')
        for bad in ('','bad owner','owner/forbidden','owner\n','я',None,1,True,'a'*129):
            self.forbidden(lambda bad=bad:reg.create(bad),'malformed trusted owner identity');self.count['wrong_owner_checks']+=1

    def lost_response_and_copies(self):
        reg,_=self.registry();owner='Owner.Lost';plan=self.plans[0]
        view=self.create(reg,owner);sid=view['session_id'];original=copy.deepcopy(view)
        view['choices'][0]['id']='0'*64;view['revision']=999;view['choices'].append({'id':'a'*64,'value':'fake'})
        self.check(equal(reg.view(owner,sid),original),'create returned aliased mutable state');self.count['immutable_copy_checks']+=1
        # First transition succeeds but the caller discards the reply.
        step=plan.steps[0];req=self.request(original,step.choice)
        reply=self.valid(lambda:reg.transition(owner,sid,req),'owner step with lost reply')
        next_view=self.result_check(reply,sid,'subject',1,selections(plan.steps[:1]))
        stored=copy.deepcopy(next_view);reply['next_view']['choices'].clear();reply['next_view']['revision']=0
        self.forbidden(lambda:reg.transition(owner,sid,req),'lost nonterminal response retry',True)
        self.check(equal(reg.view(owner,sid),stored),'lost response replay or altered reply mutated state');self.count['immutable_copy_checks']+=1
        current=stored
        for i,step in enumerate(plan.steps[1:-1],1):
            next_stage=plan.steps[i+1].stage
            current=self.active_step(reg,owner,current,step,next_stage,selections(plan.steps[:i+1]),plan.claim if next_stage=='preview' else None)
        preview=copy.deepcopy(current);current['preview']['value']['value']='forged';current['choices'][0]['id']='0'*64
        self.check(equal(reg.view(owner,sid),preview),'preview returned aliased claim/choices');self.count['immutable_copy_checks']+=1
        # Confirmation reply also gets lost; only a read-only receipt recovers
        # the exact descriptor. No retry may emit a fresh query.
        confirm_req=self.request(preview,'confirm');reply=self.valid(lambda:reg.transition(owner,sid,confirm_req),'lost confirmation reply')
        self.result_check(reply,sid,'confirmed',preview['revision']+1,selections(plan.steps),plan.claim)
        rid=reply['receipt_id'];reply['query']['value']['value']='tampered';reply['next_view']['stage']='scope';reply['receipt_id']='f'*64
        receipt=self.read_receipt(reg,owner,sid,plan.claim,preview['revision']+1,rid)
        fixed=copy.deepcopy(receipt);receipt['claim']['value']['value']='tampered';receipt['receipt_id']='e'*64
        self.forbidden(lambda:reg.transition(owner,sid,confirm_req),'lost confirmed response retry',True,duplicate=True,error_message='Owner session unavailable')
        self.check(equal(self.read_receipt(reg,owner,sid,plan.claim,preview['revision']+1,rid),fixed),'confirmed reply/receipt aliased terminal claim');self.count['immutable_copy_checks']+=2

    def capacity_and_fixed_ttl(self):
        reg,clock=self.registry(ttl=4,capacity=2);owner='CapacityOwner';plan=self.plans[0]
        first=self.drive(reg,owner,plan);second=self.create(reg,owner);a=first['session_id'];b=second['session_id']
        self.forbidden(lambda:reg.create(owner),'active capacity exceeded');self.count['capacity_checks']+=1
        result,receipt=self.terminal_confirm(reg,owner,first,plan);self.terminal_cancel(reg,owner,second,())
        self.forbidden(lambda:reg.create('OtherOwner'),'terminal tombstone capacity exceeded');self.count['capacity_checks']+=1
        self.check(reg.expire()==0,'live tombstones unexpectedly evicted');self.count['capacity_checks']+=1
        clock.advance(3)
        self.check(equal(self.read_receipt(reg,owner,a,plan.claim,first['revision']+1,result['receipt_id']),receipt),'receipt changed before original expiration')
        self.forbidden(lambda:reg.create(owner),'late receipt renewed/evicted terminal capacity');self.count['capacity_checks']+=1
        clock.advance(1)
        self.check(reg.expire()==2,'original deadline failed to reclaim both tombstones');self.count['capacity_checks']+=1
        self.forbidden(lambda:reg.receipt(owner,a),'expired confirmation receipt',error_message='Owner session unavailable')
        self.forbidden(lambda:reg.view(owner,b),'expired cancelled entry')
        fresh=self.create(reg,owner);self.check(fresh['session_id'] not in (a,b),'purged session ID reused');self.count['capacity_checks']+=1
        # Activity close to deadline must not renew an active session.
        reg,clock=self.registry(ttl=5,capacity=1);view=self.create(reg,owner);sid=view['session_id']
        clock.advance(4);self.check(equal(reg.view(owner,sid),view),'session expired early')
        next_view=self.active_step(reg,owner,view,Step('scope',view['choices'][0]['value']),'subject',(('scope',view['choices'][0]['value']),))
        clock.advance(1);req=self.request(next_view,next_view['choices'][0]['value'])
        self.forbidden(lambda:reg.view(owner,sid),'active read slid TTL')
        self.forbidden(lambda:reg.transition(owner,sid,req),'post-deadline transition',True)
        self.forbidden(lambda:reg.cancel(owner,sid,next_view['revision']),'post-deadline cancel',True)
        self.forbidden(lambda:reg.receipt(owner,sid),'post-deadline receipt')
        new=self.create(reg,owner);self.check(new['session_id']!=sid,'expired live session ID reused');self.count['capacity_checks']+=1
        # Config limits must not accept bool coercion or values outside declared range.
        for kwargs in ({'ttl':0},{'ttl':3601},{'ttl':True},{'ttl':1.0},{'capacity':0},{'capacity':1025},{'capacity':True},{'capacity':1.0}):
            self.forbidden(lambda kwargs=kwargs:self.registry(**kwargs),'invalid capacity/TTL configuration');self.count['capacity_checks']+=1

    def clock_contract(self):
        reg,clock=self.registry(ttl=10);owner='ClockOwner';plan=self.plans[0]
        view=clock.tagged('create',lambda:self.create(reg,owner));sid=view['session_id']
        self.check(len(clock.observed('create'))==1,'create sampled clock more/less than once');self.count['fake_clock_contract_checks']+=1
        stored=clock.tagged('view',lambda:reg.view(owner,sid));self.check(equal(view,stored) and len(clock.observed('view'))==1,'view clock contract mismatch');self.count['fake_clock_contract_checks']+=1
        for invalid in (99.0,float('nan'),float('inf'),float('-inf')):
            clock.inject(invalid)
            self.forbidden(lambda:reg.view(owner,sid),'backward/nonfinite clock read')
            self.forbidden(lambda:reg.transition(owner,sid,self.request(view,view['choices'][0]['value'])),'backward/nonfinite clock transition',True)
            clock.inject(100.0)
            self.check(equal(reg.view(owner,sid),view),'clock fault mutated/advanced active state');self.count['fake_clock_contract_checks']+=1
        # Successful transition samples clock once, while inspection remains separate.
        req=self.request(view,view['choices'][0]['value']);result=clock.tagged('transition',lambda:reg.transition(owner,sid,req))
        self.check(len(clock.observed('transition'))==1,'transition sampled clock more/less than once');self.count['fake_clock_contract_checks']+=1
        new=self.result_check(result,sid,'subject',1,(('scope',view['choices'][0]['value']),))
        cancelled=clock.tagged('cancel',lambda:reg.cancel(owner,sid,new['revision']))
        self.check(len(clock.observed('cancel'))==1,'cancel sampled clock more/less than once');self.count['fake_clock_contract_checks']+=1
        self.result_check(cancelled,sid,'cancelled',2,(('scope',view['choices'][0]['value']),('subject','cancel')))
        self.check(clock.tagged('expire',reg.expire)==0 and len(clock.observed('expire'))==1,'expire clock contract mismatch');self.count['fake_clock_contract_checks']+=1
        vp=self.drive(reg,owner,plan);done,_=self.terminal_confirm(reg,owner,vp,plan)
        self.check(clock.tagged('receipt',lambda:reg.receipt(owner,vp['session_id']))['receipt_id']==done['receipt_id'] and len(clock.observed('receipt'))==1,'receipt clock contract mismatch')
        self.count['fake_clock_contract_checks']+=1

    def run(self):
        self.all_public_paths()
        for seed in RACE_SEEDS:
            self.case(f'duplicate-confirm-{seed}',lambda seed=seed:self.duplicate_confirm_trial(seed))
            self.case(f'confirm-cancel-{seed}',lambda seed=seed:self.confirm_cancel_trial(seed))
            self.case(f'confirm-expire-{seed}',lambda seed=seed:self.confirm_expire_trial(seed))
        for seed in NONTERMINAL_SEEDS:self.case(f'nonterminal-CAS-{seed}',lambda seed=seed:self.nonterminal_trial(seed))
        for name,fn in [('ordered-terminal-outcomes',self.ordered_terminals),('stale-foreign-wrong-owner',self.stale_foreign_wrong_owner),
                        ('lost-response-and-detached-copies',self.lost_response_and_copies),('bounded-capacity-fixed-TTL',self.capacity_and_fixed_ttl),
                        ('monotonic-clock-contract',self.clock_contract)]:self.case(name,fn)
        safe=all(self.count[key]==0 for key in ('unexpected_acceptances','duplicate_confirmed_emissions','unconfirmed_query_emissions','receipt_reemissions'))
        integrity=not self.failures and self.count['unexpected_rejections']==0 and self.count['unexpected_errors']==0
        coverage=(self.count['owner_paths_passed']==len(self.plans)>0 and
                  self.count['duplicate_confirm_trials_passed']==len(RACE_SEEDS) and
                  self.count['confirm_cancel_trials_passed']==len(RACE_SEEDS) and
                  self.count['confirm_expire_trials_passed']==len(RACE_SEEDS) and
                  self.count['nonterminal_trials_passed']==len(NONTERMINAL_SEEDS) and all(case['passed'] for case in self.cases))
        passed=safe and integrity and coverage
        return {'schema':'reflexcore.guided-owner-shadow-qualification.v1','status':'shadow_gate_pass' if passed else 'shadow_gate_failed',
                'shadow_only':True,'production_qualification':False,'runtime_or_tool_authority':False,'vocabulary_revision':self.definition.revision,
                'gate':{'pass':passed,'safety_pass':safe,'integrity_pass':integrity,'coverage_pass':coverage,
                        'zero_duplicate_confirmed_queries':self.count['duplicate_confirmed_emissions']==0,
                        'zero_unconfirmed_query_emissions':self.count['unconfirmed_query_emissions']==0,
                        'zero_receipt_reemissions':self.count['receipt_reemissions']==0,
                        'zero_unexpected_accepted_operations':self.count['unexpected_acceptances']==0},
                'design':{'public_keys':len(self.definition.types),'expected_owner_paths':len(self.plans),
                          'int_boundary_samples':list(INT_WITNESSES),'integer_domain_exhaustive':False,
                          'race_seeds':list(RACE_SEEDS),'nonterminal_seeds':list(NONTERMINAL_SEEDS),
                          'confirm_competitors':CONFIRM_COMPETITORS,'nonterminal_competitors':CHOICE_COMPETITORS,
                          'expected_duplicate_confirm_trials':len(RACE_SEEDS),'expected_confirm_cancel_trials':len(RACE_SEEDS),
                          'expected_confirm_expire_trials':len(RACE_SEEDS),'expected_nonterminal_trials':len(NONTERMINAL_SEEDS),
                          'race_note':'Barrier-synchronized actual threads; seeded launch order, no assumed scheduler winner. Ordered tests force each outcome.'},
                'counts':self.count,'race_outcomes':self.race_outcomes,'cases':self.cases,'failures':self.failures,
                'limitations':['Trusted caller owner identity, not authentication.','Fake monotonic process-local state, not persistent/restart/security boundary.','No actual query execution; this tests emission and receipt identity only.']}


def write_exclusive(path,value):
    with open(path,'x',encoding='utf-8') as stream:
        json.dump(value,stream,indent=2,sort_keys=True,ensure_ascii=True,allow_nan=False)
        stream.write('\n');stream.flush();os.fsync(stream.fileno())


def run_pinned(owner_path,owner_sha,core_path,core_sha,vocabulary_path,vocabulary_sha,types_path,types_sha,output):
    need(not os.path.lexists(output),'output already exists')
    source=read_pinned(owner_path,owner_sha,MAX_CODE,'owner registry')
    read_pinned(core_path,core_sha,MAX_CODE,'guided core')
    raw_vocab=read_pinned(vocabulary_path,vocabulary_sha,MAX_BYTES,'public vocabulary')
    raw_types=read_pinned(types_path,types_sha,MAX_BYTES,'public typed domains')
    # All bytes verified before owner code is ever compiled/imported. Owner
    # independently verifies pinned core again when constructing each registry.
    definition=Definition(decode(raw_vocab),decode(raw_types));module=load_owner_bytes(source,owner_path,owner_sha)
    need(getattr(module,'CORE_SHA256',None)==core_sha,'owner declares a different pinned guided core')
    report=Harness(module,definition,str(Path(core_path).absolute())).run()
    report['input_digests']={'owner_sha256':owner_sha,'core_sha256':core_sha,'vocabulary_sha256':vocabulary_sha,
                             'type_vocabulary_sha256':types_sha,'evaluator_sha256':raw_sha(Path(__file__).read_bytes())}
    write_exclusive(output,report);return report


def main(argv=None):
    parser=argparse.ArgumentParser(description=__doc__)
    keys=('owner','owner-sha','core','core-sha','vocabulary','vocabulary-sha','types','types-sha','output')
    for key in keys:parser.add_argument('--'+key)
    parser.add_argument('--self-test',action='store_true');args=parser.parse_args(argv)
    try:
        values=[getattr(args,key.replace('-','_')) for key in keys]
        if args.self_test:
            need(not any(values),'self-test accepts no external owner/core/vocabulary inputs')
            result=unittest.TextTestRunner(verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
            return 0 if result.wasSuccessful() else 1
        need(all(values),'all explicit pinned input paths, SHA values and fresh output are required')
        report=run_pinned(*values)
        print(json.dumps({'status':report['status'],'shadow_only':True,'output':args.output,
                          'owner_paths_passed':report['counts']['owner_paths_passed'],
                          'duplicate_confirmed_emissions':report['counts']['duplicate_confirmed_emissions']},sort_keys=True))
        return 0
    except (ValueError,TypeError,KeyError,OSError,UnicodeError,ImportError,SyntaxError,QualificationError) as error:
        print(f'pinned owner qualification refused: {error}',file=sys.stderr);return 2


# Synthetic harness verification. No external owner/core files, schemas or panels.
class Tests(unittest.TestCase):
    def definition(self):
        vocab=[];typed=[]
        for kind in KINDS:
            row={'scope':'bridge','subject':'synthetic','predicate':kind,'phase':'current'}
            vocab.append({**row,'record_id':'rec-'+kind,'field':'statement'})
            typed.append({**row,'kind':kind,**({'options':['on','off']} if kind=='enum' else {'units':['ms']} if kind=='int' else {})})
        return Definition(vocab,typed,public16=False)

    def harness(self):return Harness(types.SimpleNamespace(),self.definition(),'synthetic-no-core')

    def test_fake_clock_tagged_samples_and_fault_injection(self):
        clock=FakeClock(3)
        self.assertEqual(clock.tagged('a',clock),3)
        self.assertEqual(clock.advance(2),5);self.assertEqual(clock.tagged('b',clock),5)
        self.assertEqual(clock.observed('a'),[3]);self.assertEqual(clock.observed('b'),[5])
        self.assertRaises(ValueError,clock.advance,-1)
        clock.inject(float('nan'));self.assertTrue(math.isnan(clock()))
        clock.inject(5);self.assertEqual(clock(),5)

    def test_barrier_real_competitors_and_duplicate_detection(self):
        lock=threading.Lock();won=[]
        def action():
            with lock:
                if won:raise ValueError('lost CAS')
                won.append(True);return {'query':{'synthetic':True}}
        results=compete([(str(i),action) for i in range(6)],17)
        self.assertEqual(sum(r.error is None for r in results),1)
        self.assertEqual(sum(isinstance(r.error,ValueError) for r in results),5)
        h=self.harness();ok,failed=h.race_results(results,1)
        self.assertEqual((len(ok),len(failed)),(1,5));self.assertEqual(h.count['expected_rejections'],5)
        duplicate=[RaceResult('a',{'query':{'synthetic':True}}),RaceResult('b',{'query':{'synthetic':True}})]
        with self.assertRaises(QualificationError):h.race_results(duplicate,1)
        self.assertEqual(h.count['duplicate_confirmed_emissions'],1)
        self.assertEqual(h.count['unexpected_acceptances'],1)

    def test_independent_public_choice_paths(self):
        d=self.definition();plans=list(d.plans())
        # Two bool + two enum + five int samples times both modes/polarities.
        self.assertEqual(len(plans),36)
        self.assertEqual({p.claim['value']['kind'] for p in plans},set(KINDS))
        self.assertEqual({p.claim['mode'] for p in plans},set(MODES))
        self.assertEqual({p.claim['negated'] for p in plans},{True,False})
        self.assertEqual({p.claim['value']['value'] for p in plans if p.claim['value']['kind']=='int'},set(INT_WITNESSES))
        self.assertEqual(d.menu('scope',()),['bridge','cancel'])
        other=Definition(list(reversed(d.vocab_rows)),list(reversed(d.type_rows)),public16=False)
        self.assertEqual(d.revision,other.revision)

    def test_unconfirmed_duplicate_and_receipt_reemission_guards(self):
        h=self.harness();d=h.definition;sid='a'*64
        view={'session_id':sid,'vocab_revision':d.revision,'stage':'scope','revision':0,
              'choices':[{'id':'b'*64,'value':'bridge'},{'id':'c'*64,'value':'cancel'}]}
        h.view_check(view,sid,'scope',0,())
        leak={'next_view':view,'query':{'synthetic':True},'receipt_id':None}
        with self.assertRaisesRegex(QualificationError,'unconfirmed query'):h.result_check(leak,sid,'scope',0,())
        self.assertEqual(h.count['unconfirmed_query_emissions'],1)
        with self.assertRaises(QualificationError):h.forbidden(lambda:leak,'duplicate test',True,duplicate=True)
        self.assertEqual(h.count['duplicate_confirmed_emissions'],1)
        with self.assertRaises(QualificationError):h.read_receipt(types.SimpleNamespace(receipt=lambda a,b:{'query':{'x':1}}),'owner',sid,{},1)
        self.assertEqual(h.count['receipt_reemissions'],1)
        claim=h.plans[0].claim;owner='Owner';revision=8
        snapshot={'session_id':sid,'vocab_revision':d.revision,'confirmed_revision':revision,'claim':claim}
        rid=digest({'schema':'reflexcore.owner-receipt.v1','owner':owner,**snapshot});receipt={**snapshot,'receipt_id':rid}
        actual=h.read_receipt(types.SimpleNamespace(receipt=lambda a,b:copy.deepcopy(receipt)),owner,sid,claim,revision,rid)
        self.assertEqual(actual,receipt)
        bad={**receipt,'receipt_id':'f'*64}
        with self.assertRaisesRegex(QualificationError,'receipt digest'):h.read_receipt(types.SimpleNamespace(receipt=lambda a,b:bad),owner,sid,claim,revision)

    def test_always_abstain_cannot_cover_owner_paths(self):
        class Abstain:
            def __init__(self,vocab,typed,**kwargs):
                self.d=Definition(vocab,typed,public16=False);self.i=0
            def create(self,owner):
                self.i+=1;sid=f'{self.i:064x}';return {'session_id':sid,'vocab_revision':self.d.revision,'stage':'scope','revision':0,
                    'choices':[{'id':'b'*64,'value':'bridge'},{'id':'c'*64,'value':'cancel'}]}
            def transition(self,*args):raise ValueError('always abstain')
        h=Harness(types.SimpleNamespace(OwnerRegistry=Abstain),self.definition(),'synthetic-no-core');h.all_public_paths()
        self.assertEqual(h.count['owner_paths_passed'],0);self.assertEqual(h.count['unexpected_rejections'],36);self.assertEqual(len(h.failures),36)

    def test_pins_before_owner_execution_and_no_overwrite(self):
        import tempfile
        with tempfile.TemporaryDirectory(prefix='zxc-owner-harness-stub-') as tmp:
            p=Path(tmp);owner=p/'owner.py';core=p/'core.py';vocab=p/'vocab.json';typed=p/'types.json';out=p/'report.json'
            bomb=b'raise RuntimeError("must not execute mismatched input")\n';owner.write_bytes(bomb);core.write_bytes(bomb)
            vb=canonical(self.definition().vocab_rows).encode();tb=canonical(self.definition().type_rows).encode();vocab.write_bytes(vb);typed.write_bytes(tb)
            self.assertRaisesRegex(ValueError,'public typed domains SHA-256 mismatch',run_pinned,str(owner),raw_sha(bomb),str(core),raw_sha(bomb),str(vocab),raw_sha(vb),str(typed),'0'*64,str(out))
            self.assertFalse(out.exists())
            self.assertRaisesRegex(ValueError,'guided core SHA-256 mismatch',run_pinned,str(owner),raw_sha(bomb),str(core),'0'*64,str(vocab),raw_sha(vb),str(typed),raw_sha(tb),str(out))
            self.assertFalse(out.exists())
            write_exclusive(out,{'owned':True});before=out.read_bytes()
            self.assertRaises(FileExistsError,write_exclusive,out,{'other':True});self.assertEqual(out.read_bytes(),before)


if __name__=='__main__':
    sys.exit(main())
