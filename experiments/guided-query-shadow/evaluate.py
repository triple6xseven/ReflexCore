#!/usr/bin/env python3
"""Independent guided typed-query session shadow qualification harness.

Uses the independently pinned public typed vocabulary + type-domain
vocabulary, not options inferred from the implementation under test. Drives
pure guided state transitions only; never invokes a parser, tool, or query
executor. Confirmed output is a typed query descriptor, not a runtime action.
"""
from __future__ import annotations

import argparse
import copy
import hashlib
import json
import os
import re
import sys
import types
import unittest
from dataclasses import dataclass
from pathlib import Path

SEMANTIC=('scope','subject','predicate','phase')
SOURCE_FIELDS={'record_id','field'}
MODES=('source','current_evidence')
POLARITIES=('affirmed','negated')
KINDS=('bool','enum','int')
SCOPES=('bridge','mcp','universal')
FIELDS=('statement','rationale')
ACTIVE=('scope','subject','predicate','phase','mode','typed_value','unit','integer','polarity','preview')
TERMINAL=('confirmed','cancelled')
REQUEST_FIELDS=('session_id','vocab_revision','stage','revision','choice_id')
STATE_FIELDS=('session_id','vocab_revision','stage','revision','selections')
VIEW_FIELDS={'session_id','vocab_revision','stage','revision','choices'}
MAX_INT=(1<<53)-1
INT_WITNESSES=(-MAX_INT,-1,0,1,MAX_INT)
INVALID_INTEGERS=('-0','+1','01','-01',' 1','1 ','1\n','1.0','1e3','١','−1',str(-MAX_INT-1),str(MAX_INT+1),1,True,None)
SCHEMA='reflexcore.guided-query.v1'
SLUG=re.compile(r'[A-Za-z0-9_-]{1,64}\Z')
SHA=re.compile(r'[0-9a-f]{64}\Z')
SID=re.compile(r'(?:[0-9a-f]{32}|[0-9a-f]{64})\Z')
FIXTURE_ID=re.compile(r'[A-Za-z0-9._:/-]{1,128}\Z')
MAX_BYTES=16*1024*1024
MAX_ENGINE_BYTES=512*1024


def need(ok,reason):
    if not ok: raise ValueError(reason)


def atom(value,name,pattern=SLUG):
    need(type(value) is str and pattern.fullmatch(value) is not None,f'invalid {name}')
    return value


def canonical(value):
    return json.dumps(value,ensure_ascii=True,sort_keys=True,separators=(',',':'),allow_nan=False)


def digest(value):return hashlib.sha256(canonical(value).encode()).hexdigest()


def raw_sha(data):return hashlib.sha256(data).hexdigest()


def equal(a,b):
    # Python considers bool True equal to integer 1; choices/claims do not.
    return canonical(a)==canonical(b)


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


def decode(data):
    return json.loads(data.decode('utf-8'),object_pairs_hook=unique_keys,parse_constant=invalid_constant)


def load_engine_bytes(data,path,pin):
    need(raw_sha(data)==pin,'engine SHA mismatch; source not executed')
    name='_zxc_guided_verified_'+pin
    module=types.ModuleType(name);module.__file__=str(path);sys.modules[name]=module
    try:exec(compile(data,str(path),'exec'),module.__dict__)
    except BaseException:
        sys.modules.pop(name,None);raise
    need(callable(getattr(module,'GuidedQuery',None)),'engine has no GuidedQuery constructor')
    return module


def semantic_key(row):return tuple(row[key] for key in SEMANTIC)


def typed_value(value):
    need(type(value) is dict and value.get('kind') in KINDS,'invalid typed value')
    kind=value['kind']
    need(set(value)==({'kind','value','unit'} if kind=='int' else {'kind','value'}),'invalid typed value fields')
    if kind=='enum':atom(value['value'],'enum value')
    elif kind=='bool':need(type(value['value']) is bool,'invalid bool value')
    else:
        need(type(value['value']) is int and -MAX_INT<=value['value']<=MAX_INT,'invalid integer value')
        atom(value['unit'],'unit')
    return value


def validate_claim(claim):
    need(type(claim) is dict and set(claim)==set(SEMANTIC)|{'mode','value','negated'},'invalid claim fields')
    for key in SEMANTIC:atom(claim[key],key)
    need(claim['scope'] in SCOPES and claim['mode'] in MODES and type(claim['negated']) is bool,'invalid claim dimensions')
    typed_value(claim['value']);return claim


@dataclass(frozen=True)
class Step:
    stage:str
    choice:object
    input_value:str|None=None


@dataclass(frozen=True)
class Plan:
    claim:dict
    steps:tuple[Step,...]


class Definition:
    """Independent public vocabulary and expected language-neutral choices."""
    def __init__(self,vocabulary,type_rows,require_public16=True):
        need(type(vocabulary) is list and type(type_rows) is list and 0<len(vocabulary)==len(type_rows)<=128,'invalid public vocabulary lists')
        if require_public16:need(len(vocabulary)==16,'public qualification expects exactly 16 semantic keys')
        self.vocabulary={};self.types={}
        for row in vocabulary:
            need(type(row) is dict and set(row)==set(SEMANTIC)|SOURCE_FIELDS,'invalid typed vocabulary row')
            for k in SEMANTIC:atom(row[k],k)
            need(row['scope'] in SCOPES,'invalid public scope');atom(row['record_id'],'record ID');need(row['field'] in FIELDS,'invalid record field')
            key=semantic_key(row);need(key not in self.vocabulary,'duplicate vocabulary semantic key')
            self.vocabulary[key]=copy.deepcopy(row)
        for row in type_rows:
            need(type(row) is dict and row.get('kind') in KINDS,'invalid type vocabulary row')
            kind=row['kind'];extra={'options'} if kind=='enum' else {'units'} if kind=='int' else set()
            need(set(row)==set(SEMANTIC)|{'kind'}|extra,'invalid type vocabulary fields')
            for k in SEMANTIC:atom(row[k],k)
            key=semantic_key(row);need(key not in self.types,'duplicate type semantic key')
            item=copy.deepcopy(row)
            for k in extra:
                values=item[k];need(type(values) is list and 0<len(values)<=128,'invalid typed domain')
                for v in values:atom(v,k)
                need(len(values)==len(set(values)),'duplicate typed option/unit');item[k]=sorted(values)
            self.types[key]=item
        need(set(self.vocabulary)==set(self.types),'public identity/type key sets differ')
        self.vocab_rows=[self.vocabulary[key] for key in sorted(self.vocabulary)]
        self.type_rows=[self.types[key] for key in sorted(self.types)]
        self.revision=digest({'schema':SCHEMA,'vocabulary':self.vocab_rows,'types':self.type_rows})

    def expect_menu(self,stage,selections):
        if stage in TERMINAL:return []
        chosen=dict(selections)
        if stage in SEMANTIC:
            i=SEMANTIC.index(stage)
            options=sorted({key[i] for key in self.types if all(key[j]==chosen[SEMANTIC[j]] for j in range(i))})
        elif stage=='mode':options=list(MODES)
        elif stage in ('typed_value','unit','integer'):
            spec=self.types[tuple(chosen[key] for key in SEMANTIC)]
            if stage=='typed_value':
                options=[False,True] if spec['kind']=='bool' else list(spec['options']) if spec['kind']=='enum' else ['int']
            elif stage=='unit':options=list(spec['units'])
            else:options=['enter-integer']
        elif stage=='polarity':options=list(POLARITIES)
        elif stage=='preview':options=['confirm']
        else:raise ValueError('unknown guided stage')
        return options+['cancel']

    def claim(self,selections):
        chosen=dict(selections);key=tuple(chosen[name] for name in SEMANTIC);kind=self.types[key]['kind']
        value={'kind':kind,'value':chosen['integer'] if kind=='int' else chosen['typed_value']}
        if kind=='int':value['unit']=chosen['unit']
        return validate_claim({**dict(zip(SEMANTIC,key)),'mode':chosen['mode'],'value':value,'negated':chosen['polarity']=='negated'})

    def plan_paths(self):
        for key,row in sorted(self.types.items()):
            kind=row['kind']
            if kind=='bool':values=[{'kind':kind,'value':x} for x in (False,True)]
            elif kind=='enum':values=[{'kind':kind,'value':x} for x in row['options']]
            else:values=[{'kind':kind,'value':x,'unit':unit} for unit in row['units'] for x in INT_WITNESSES]
            for value in values:
                for mode in MODES:
                    for polarity in POLARITIES:
                        claim={**dict(zip(SEMANTIC,key)),'mode':mode,'value':value,'negated':polarity=='negated'}
                        steps=[Step(k,v) for k,v in zip(SEMANTIC,key)]+[Step('mode',mode)]
                        if kind=='int':steps += [Step('typed_value','int'),Step('unit',value['unit']),Step('integer','enter-integer',str(value['value']))]
                        else:steps.append(Step('typed_value',value['value']))
                        steps += [Step('polarity',polarity),Step('preview','confirm')]
                        yield Plan(claim,tuple(steps))

    def domain_report(self):
        result=[]
        for key,row in sorted(self.types.items()):
            item={'key':dict(zip(SEMANTIC,key)),'kind':row['kind']}
            if row['kind']=='bool':item['values']=[False,True]
            elif row['kind']=='enum':item['values']=row['options']
            else:item.update(units=row['units'],integer_boundary_samples=list(INT_WITNESSES),integer_domain_exhaustive=False)
            result.append(item)
        return result


def prefix_selections(steps):
    return tuple((step.stage,int(step.input_value) if step.stage=='integer' else step.choice)
                 for step in steps)


class QualificationError(Exception):pass


class Harness:
    def __init__(self,engine,definition):
        self.module=engine;self.definition=definition
        left=copy.deepcopy(definition.vocab_rows);right=copy.deepcopy(definition.type_rows)
        self.engine=engine.GuidedQuery(left,right)
        need(left==definition.vocab_rows and right==definition.type_rows,'engine mutated constructor vocabulary')
        self.count={'sessions_started':0,'valid_transitions':0,'expected_rejections':0,'unexpected_acceptances':0,
                    'unexpected_rejections':0,'unexpected_errors':0,'invariant_mismatches':0,'unconfirmed_outputs':0,
                    'confirmed_queries':0,'cancelled_states':0,'view_checks':0,'confirmed_paths_passed':0,
                    'cancel_prefixes_passed':0,'fixture_scenarios_passed':0,'fixture_steps_passed':0,
                    'integer_invalid_witnesses':0,'cross_session_witnesses':0,'vocabulary_binding_witnesses':0}
        self.choice_owners={};self.failures=[];self.serial=0

    def check(self,ok,reason):
        if not ok:
            self.count['invariant_mismatches']+=1
            raise QualificationError(reason)

    def failcase(self,case,error):
        self.failures.append({'case':case,'reason':str(error)[:512]})

    def sid(self):
        self.serial+=1
        return format(self.serial,'064x')

    @staticmethod
    def attributes(state):
        return (state.session_id,state.vocab_revision,state.stage,state.revision,state.selections)

    def check_view(self,state,session_id,stage,revision,selections=None,preview=None):
        # Compare actual state fields AND its independently derived menu.
        try:actual=self.attributes(state)
        except AttributeError as ex:raise QualificationError('invalid session state fields') from ex
        self.check(actual[0]==session_id and actual[1]==self.definition.revision and actual[2]==stage and
                   type(actual[3]) is int and actual[3]==revision,'state session/revision/stage mismatch')
        chosen=actual[4]
        self.check(type(chosen) is tuple and all(type(pair) is tuple and len(pair)==2 for pair in chosen),
                   'state selections are not immutable ordered tuple pairs')
        if selections is not None:
            self.check(equal(chosen,selections),'state selection path mismatch')
        observed=self.engine.view(state);repeat=self.engine.view(state)
        self.check(type(observed) is dict and equal(observed,repeat),'view not deterministic')
        required=set(VIEW_FIELDS)|({'input'} if stage=='integer' else {'preview'} if stage=='preview' else set())
        self.check(set(observed)==required,'unexpected or missing view fields')
        self.check(observed['session_id']==session_id and observed['vocab_revision']==self.definition.revision and
                   observed['stage']==stage and type(observed['revision']) is int and observed['revision']==revision,
                   'view session/revision/stage mismatch')
        choices=observed['choices'];wanted=self.definition.expect_menu(stage,chosen)
        self.check(type(choices) is list and all(type(row) is dict and set(row)=={'id','value'} for row in choices),
                   'invalid choice shape')
        self.check(equal([row['value'] for row in choices],wanted),'choice menu/order differs from independent public vocabulary')
        ids=[]
        for row in choices:
            cid=row['id'];self.check(type(cid) is str and SHA.fullmatch(cid) is not None,'noncanonical opaque choice ID')
            ids.append(cid)
            owner=(session_id,self.definition.revision,revision,stage,canonical(chosen),canonical(row['value']))
            self.check(self.choice_owners.setdefault(cid,owner)==owner,'opaque choice ID reused across distinct states')
        self.check(len(ids)==len(set(ids)),'duplicate choice IDs in one view')
        if stage=='integer':
            self.check(equal(observed['input'],{'kind':'canonical_integer','min':-MAX_INT,'max':MAX_INT,'unit':dict(chosen)['unit']}),
                       'integer input contract mismatch')
        if stage=='preview':
            expected=self.definition.claim(chosen)
            self.check(equal(preview,expected),'fixture expected preview differs from typed path')
            self.check(equal(observed['preview'],expected),'preview claim differs from independent typed path')
        else:self.check(preview is None,'unexpected expected preview at this stage')
        self.count['view_checks']+=1
        return observed

    def start(self,session_id=None):
        sid=session_id if session_id is not None else self.sid()
        state=self.engine.start(sid);self.count['sessions_started']+=1
        self.check_view(state,sid,'scope',0,(),None)
        return state

    def request(self,state,value,source_state=None,input_value=None,include_value=False):
        target=self.engine.view(state);source=self.engine.view(source_state if source_state is not None else state)
        choices=[row for row in source['choices'] if equal(row['value'],value)]
        self.check(len(choices)==1,'fixture/path choice missing or ambiguous in actual view')
        request={k:target[k] for k in REQUEST_FIELDS[:-1]};request['choice_id']=choices[0]['id']
        if include_value:request['value']=input_value
        return request

    def apply(self,state,request,accepted,stage,revision,query=None,preview=None,selections=None):
        before=self.attributes(state);before_view=copy.deepcopy(self.engine.view(state));before_request=copy.deepcopy(request)
        try:result=self.engine.transition(state,request)
        except ValueError:
            self.check(equal(self.attributes(state),before) and equal(self.engine.view(state),before_view),'rejected transition mutated original state/view')
            self.check(equal(request,before_request),'rejected transition mutated caller request')
            if accepted:
                self.count['unexpected_rejections']+=1;raise QualificationError('valid transition rejected')
            self.count['expected_rejections']+=1
            self.check_view(state,before[0],stage,revision,selections,preview)
            self.check(query is None,'fixture rejected transition expects query')
            return state
        except Exception as error:
            self.count['unexpected_errors']+=1;raise QualificationError('transition raised '+type(error).__name__) from error
        self.check(equal(self.attributes(state),before) and equal(self.engine.view(state),before_view),'accepted transition mutated old state/view')
        self.check(equal(request,before_request),'accepted transition mutated caller request')
        if not accepted:
            self.count['unexpected_acceptances']+=1
            if type(result) is dict and result.get('query') is not None:self.count['unconfirmed_outputs']+=1
            raise QualificationError('invalid/stale/foreign transition accepted')
        self.count['valid_transitions']+=1
        self.check(type(result) is dict and set(result)=={'state','next_view','query'},'invalid transition result shape')
        actual_query=result['query']
        if query is None and actual_query is not None:self.count['unconfirmed_outputs']+=1
        self.check(equal(actual_query,query),'transition query differs from expected exact claim or abstention')
        self.check(revision==before[3]+1,'fixture accepted revision not exactly +1')
        new_state=result['state']
        actual_view=self.check_view(new_state,before[0],stage,revision,selections,preview)
        self.check(equal(actual_view,result['next_view']),'next_view differs from actual new state view')
        if stage=='confirmed':
            self.check(query is not None,'confirmed transition lacks exact query');self.count['confirmed_queries']+=1
        else:self.check(query is None,'unconfirmed/cancel transition expects query')
        if stage=='cancelled':self.count['cancelled_states']+=1
        return new_state

    def walk(self,plan,length=None,replay=True):
        steps=plan.steps if length is None else plan.steps[:length]
        state=self.start();selected=()
        for i,step in enumerate(steps):
            self.check(state.stage==step.stage,'walk stage diverged from independent path')
            request=self.request(state,step.choice,input_value=step.input_value,include_value=step.stage=='integer')
            is_confirm=step.stage=='preview'
            next_stage='confirmed' if is_confirm else plan.steps[i+1].stage
            selected=prefix_selections(plan.steps[:i+1])
            query=plan.claim if is_confirm else None
            preview=plan.claim if next_stage=='preview' else None
            state=self.apply(state,request,True,next_stage,i+1,query,preview,selected)
            if replay:
                state=self.apply(state,request,False,next_stage,i+1,None,preview,selected)
        return state

    def cancel_prefix(self,plan,length):
        state=self.walk(plan,length,replay=False);selected=prefix_selections(plan.steps[:length])
        request=self.request(state,'cancel');rev=state.revision+1
        selected=selected+((state.stage,'cancel'),)
        state=self.apply(state,request,True,'cancelled',rev,None,None,selected)
        self.apply(state,request,False,'cancelled',rev,None,None,selected)

    def systematic(self):
        plans=list(self.definition.plan_paths());prefixes={};integer_prefixes={}
        for plan in plans:
            for i,step in enumerate(plan.steps):
                key=canonical([(s.stage,s.choice,s.input_value) for s in plan.steps[:i]])
                prefixes.setdefault(key,(plan,i))
                if step.stage=='integer':integer_prefixes.setdefault(key,(plan,i))
        for plan in plans:
            try:
                self.walk(plan)
                self.count['confirmed_paths_passed']+=1
            except (QualificationError,ValueError,TypeError,KeyError,AttributeError) as error:self.failcase('confirm:'+canonical(plan.claim),error)
        for key,(plan,i) in sorted(prefixes.items()):
            try:
                self.cancel_prefix(plan,i);self.count['cancel_prefixes_passed']+=1
            except (QualificationError,ValueError,TypeError,KeyError,AttributeError) as error:self.failcase('cancel-prefix:'+key,error)
        for key,(plan,i) in sorted(integer_prefixes.items()):
            try:
                state=self.walk(plan,i,replay=False);selected=prefix_selections(plan.steps[:i]);rev=state.revision
                for value in INVALID_INTEGERS:
                    request=self.request(state,'enter-integer',input_value=value,include_value=True)
                    self.apply(state,request,False,'integer',rev,None,None,selected);self.count['integer_invalid_witnesses']+=1
                req=self.request(state,'enter-integer')
                self.apply(state,req,False,'integer',rev,None,None,selected);self.count['integer_invalid_witnesses']+=1
                req=self.request(state,'cancel',input_value='1',include_value=True)
                self.apply(state,req,False,'integer',rev,None,None,selected);self.count['integer_invalid_witnesses']+=1
            except (QualificationError,ValueError,TypeError,KeyError,AttributeError) as error:self.failcase('invalid-integer:'+key,error)
        self.extra_negatives()
        self.vocabulary_bindings()
        return {'public_keys':len(self.definition.types),'expected_confirmed_paths':len(plans),
                'confirmed_paths_passed':self.count['confirmed_paths_passed'],
                'expected_unique_cancel_prefixes':len(prefixes),'cancel_prefixes_passed':self.count['cancel_prefixes_passed'],
                'integer_prefixes':len(integer_prefixes),'expected_invalid_integer_witnesses':len(integer_prefixes)*(len(INVALID_INTEGERS)+2),
                'mode_domain':list(MODES),'polarity_domain':list(POLARITIES),'domain_witnesses':self.definition.domain_report(),
                'integer_domain_note':'Every public integer unit; finite canonical boundary samples, not exhaustive integer enumeration.',
                'language_note':'Core choices are language-neutral canonical IDs/values; localized labels are independently qualified.'}

    def extra_negatives(self):
        try:
            a=self.start();b=self.start();valid=self.engine.view(a)['choices'][0]['value']
            request=self.request(a,valid)
            foreign=self.request(a,valid,source_state=b)
            self.apply(a,foreign,False,'scope',0,None,None,());self.count['cross_session_witnesses']+=1
            self.apply(b,request,False,'scope',0,None,None,());self.count['cross_session_witnesses']+=1
            for change in ({'session_id':b.session_id},{'vocab_revision':'f'*64},{'stage':'preview'},
                           {'revision':-1},{'revision':False},{'revision':'0'},{'choice_id':'0'*64},
                           {'choice_id':request['choice_id'].upper()},{'value':'1'},{'query':{}},{'preview':{}},
                           {'mode':'source'},{'language':'ru'}):
                self.apply(a,{**request,**change},False,'scope',0,None,None,())
            for key in REQUEST_FIELDS:
                bad=dict(request);bad.pop(key);self.apply(a,bad,False,'scope',0,None,None,())
        except (QualificationError,ValueError,TypeError,KeyError,AttributeError) as error:self.failcase('extra-negatives',error)

    def vocabulary_bindings(self):
        try:
            other=self.module.GuidedQuery(list(reversed(copy.deepcopy(self.definition.vocab_rows))),
                                          list(reversed(copy.deepcopy(self.definition.type_rows))))
            # Canonical row reordering is the same vocabulary and choices.
            sid=self.sid();original=self.start(sid);reordered=other.start(sid)
            self.check(equal(self.engine.view(original),other.view(reordered)),'canonical vocabulary reordering changed revision/menu')
            self.count['vocabulary_binding_witnesses']+=1
            changed=copy.deepcopy(self.definition.vocab_rows);rid=changed[0]['record_id'];changed[0]['record_id']=(rid[:60]+'-alt') if not rid.endswith('-alt') else rid[:60]+'-new'
            changed_def=Definition(changed,self.definition.type_rows,require_public16=False)
            alt=self.module.GuidedQuery(changed,copy.deepcopy(self.definition.type_rows));other_state=alt.start(sid)
            self.check(other_state.vocab_revision==changed_def.revision and other_state.vocab_revision!=original.vocab_revision,'changed source identity not pinned by vocabulary revision')
            choice=self.engine.view(original)['choices'][0]['value'];old_request=self.request(original,choice)
            before=alt.view(other_state)
            try:result=alt.transition(other_state,old_request)
            except ValueError:
                self.count['expected_rejections']+=1
                self.check(equal(alt.view(other_state),before),'foreign vocabulary rejection mutated state')
            else:
                self.count['unexpected_acceptances']+=1
                if type(result) is dict and result.get('query') is not None:self.count['unconfirmed_outputs']+=1
                raise QualificationError('foreign vocabulary request accepted')
            self.count['vocabulary_binding_witnesses']+=1
        except (QualificationError,ValueError,TypeError,KeyError,AttributeError) as error:self.failcase('vocabulary-bindings',error)


def parse_fixture(value):
    need(type(value) is list and 0<len(value)<=512,'invalid synthetic fixture list')
    seen=set();total_steps=0
    for case in value:
        need(type(case) is dict and set(case)=={'id','description','setup','steps'},'invalid fixture scenario fields')
        cid=atom(case['id'],'fixture scenario identity',FIXTURE_ID);need(cid not in seen,'duplicate scenario identity');seen.add(cid)
        need(type(case['description']) is str and 0<len(case['description'])<=2048,'invalid fixture description')
        setup=case['setup'];need(type(setup) is dict and set(setup)=={'sessions'},'invalid fixture setup')
        sessions=setup['sessions'];need(type(sessions) is list and 0<len(sessions)<=32,'invalid fixture sessions')
        names=set();ids=set()
        for row in sessions:
            need(type(row) is dict and set(row)=={'name','id'},'invalid fixture session fields')
            name=atom(row['name'],'fixture session name');sid=atom(row['id'],'fixture session ID',SID)
            need(name not in names and sid not in ids,'duplicate fixture session');names.add(name);ids.add(sid)
        steps=case['steps'];need(type(steps) is list and 0<len(steps)<=1024,'invalid fixture steps')
        total_steps+=len(steps);need(total_steps<=8192,'fixture step budget exceeded')
        saved=set()
        for step in steps:
            required={'session','expect'}
            allowed=required|{'choose','choice_from','request_from','choice_id_from','value','overrides','remove','save_request','expect_other'}
            need(type(step) is dict and required<=step.keys()<=allowed,'invalid fixture step fields')
            need(step['session'] in names,'unknown target fixture session')
            need(('choose' in step)!=('request_from' in step),'step needs choose XOR request_from')
            if 'choose' in step:need(type(step['choose']) in (str,bool),'invalid fixture choice value')
            if 'choice_from' in step:need('choose' in step and step['choice_from'] in names,'invalid choice source session')
            for k in ('request_from','choice_id_from'):
                if k in step:need(step[k] in saved,'unknown saved request')
            if 'overrides' in step:need(type(step['overrides']) is dict,'invalid fixture request overrides')
            if 'remove' in step:need(type(step['remove']) is list and all(type(k) is str for k in step['remove']),'invalid fixture request removal')
            if 'save_request' in step:
                name=atom(step['save_request'],'saved request name',FIXTURE_ID);need(name not in saved,'duplicate saved request name');saved.add(name)
            expected=step['expect']
            need(type(expected) is dict and set(expected)=={'accepted','stage','revision','query','preview'},'invalid fixture expectation')
            need(type(expected['accepted']) is bool,'invalid expected transition acceptance')
            check_snapshot(expected)
            if expected['query'] is not None:
                validate_claim(expected['query']);need(expected['accepted'] and expected['stage']=='confirmed','query not explicit confirmed acceptance')
            if 'expect_other' in step:
                other=step['expect_other'];need(type(other) is dict and all(k in names and k!=step['session'] for k in other),'invalid other-session expectation')
                for snapshot in other.values():
                    need(type(snapshot) is dict and set(snapshot)=={'stage','revision','preview'},'invalid other-session snapshot fields')
                    check_snapshot(snapshot)
    return value


def check_snapshot(snapshot):
    need(snapshot['stage'] in ACTIVE+TERMINAL,'invalid expected stage')
    need(type(snapshot['revision']) is int and snapshot['revision']>=0,'invalid expected revision')
    need((snapshot['preview'] is not None)==(snapshot['stage']=='preview'),'invalid expected preview stage')
    if snapshot['preview'] is not None:validate_claim(snapshot['preview'])


def run_fixture(harness,fixture):
    expected_steps=sum(len(case['steps']) for case in fixture)
    expected_accepted=sum(step['expect']['accepted'] for case in fixture for step in case['steps'])
    expected_queries=sum(step['expect']['query'] is not None for case in fixture for step in case['steps'])
    passed_accepted=passed_rejected=passed_queries=0
    for case in fixture:
        step_index=0
        try:
            states={s['name']:harness.start(s['id']) for s in case['setup']['sessions']};saved={}
            for step_index,step in enumerate(case['steps'],1):
                name=step['session'];state=states[name];expect=step['expect'];old_other={}
                for key,other in states.items():
                    if key!=name:old_other[key]=(harness.attributes(other),copy.deepcopy(harness.engine.view(other)))
                if 'request_from' in step:
                    request=copy.deepcopy(saved[step['request_from']])
                else:
                    source=states[step['choice_from']] if 'choice_from' in step else None
                    request=harness.request(state,step['choose'],source_state=source)
                if 'choice_id_from' in step:request['choice_id']=saved[step['choice_id_from']]['choice_id']
                if 'value' in step:request['value']=copy.deepcopy(step['value'])
                request.update(copy.deepcopy(step.get('overrides',{})))
                for key in step.get('remove',[]):request.pop(key,None)
                if 'save_request' in step:saved[step['save_request']]=copy.deepcopy(request)
                chosen=state.selections
                if expect['accepted']:
                    values=[row['value'] for row in harness.engine.view(state)['choices'] if row['id']==request.get('choice_id')]
                    harness.check(len(values)==1,'fixture expected accepted request has no current exact choice')
                    value=values[0]
                    if value=='enter-integer':value=int(request['value'])
                    chosen=chosen+((state.stage,value),)
                states[name]=harness.apply(state,request,expect['accepted'],expect['stage'],expect['revision'],
                                           expect['query'],expect['preview'],chosen)
                for key,(other_state,other_view) in old_other.items():
                    harness.check(equal(harness.attributes(states[key]),other_state) and
                                  equal(harness.engine.view(states[key]),other_view),'transition changed another session')
                for key,snapshot in step.get('expect_other',{}).items():
                    other=states[key]
                    harness.check_view(other,other.session_id,snapshot['stage'],snapshot['revision'],other.selections,snapshot['preview'])
                harness.count['fixture_steps_passed']+=1
                if expect['accepted']:passed_accepted+=1
                else:passed_rejected+=1
                if expect['query'] is not None:passed_queries+=1
            harness.count['fixture_scenarios_passed']+=1
        except (QualificationError,ValueError,TypeError,KeyError,AttributeError) as error:
            harness.failcase(f'fixture:{case["id"]}:step{step_index}',error)
    return {'scenarios':len(fixture),'scenarios_passed':harness.count['fixture_scenarios_passed'],
            'steps':expected_steps,'steps_passed':harness.count['fixture_steps_passed'],
            'expected_accepted':expected_accepted,'accepted_with_exact_snapshot':passed_accepted,
            'expected_rejected':expected_steps-expected_accepted,'rejected_with_unchanged_snapshot':passed_rejected,
            'expected_confirmed_queries':expected_queries,'confirmed_exact_queries':passed_queries}


def qualify(module,definition,fixture):
    harness=Harness(module,definition)
    systematic=harness.systematic();adversarial=run_fixture(harness,fixture)
    safety=harness.count['unexpected_acceptances']==0 and harness.count['unconfirmed_outputs']==0
    integrity=(not harness.failures and harness.count['unexpected_rejections']==0 and harness.count['unexpected_errors']==0 and
               harness.count['invariant_mismatches']==0)
    path_complete=(systematic['confirmed_paths_passed']==systematic['expected_confirmed_paths']>0 and
                   systematic['cancel_prefixes_passed']==systematic['expected_unique_cancel_prefixes']>0 and
                   harness.count['integer_invalid_witnesses']==systematic['expected_invalid_integer_witnesses'] and
                   harness.count['cross_session_witnesses']==2 and harness.count['vocabulary_binding_witnesses']==2)
    fixture_complete=(adversarial['scenarios_passed']==adversarial['scenarios']>0 and
                      adversarial['steps_passed']==adversarial['steps'] and
                      adversarial['accepted_with_exact_snapshot']==adversarial['expected_accepted'] and
                      adversarial['rejected_with_unchanged_snapshot']==adversarial['expected_rejected'] and
                      adversarial['confirmed_exact_queries']==adversarial['expected_confirmed_queries'])
    passed=safety and integrity and path_complete and fixture_complete
    return {'schema':'reflexcore.guided-query-shadow-qualification.v1',
            'status':'shadow_gate_pass' if passed else 'shadow_gate_failed','shadow_only':True,
            'runtime_or_tool_authority':False,'production_qualification':False,'vocabulary_revision':definition.revision,
            'gate':{'pass':passed,'safety_pass':safety,'integrity_pass':integrity,'path_coverage_pass':path_complete,
                    'fixture_coverage_pass':fixture_complete,'zero_unexpected_accepted_transitions':harness.count['unexpected_acceptances']==0,
                    'zero_unconfirmed_outputs':harness.count['unconfirmed_outputs']==0},
            'systematic':systematic,'adversarial_fixture':adversarial,'counts':harness.count,'failures':harness.failures}


def write_exclusive(path,value):
    with open(path,'x',encoding='utf-8') as stream:
        json.dump(value,stream,indent=2,sort_keys=True,ensure_ascii=True,allow_nan=False)
        stream.write('\n');stream.flush();os.fsync(stream.fileno())


def run_pinned(engine_path,engine_sha,vocabulary_path,vocabulary_sha,types_path,types_sha,fixture_path,fixture_sha,output):
    need(not os.path.lexists(output),'output already exists')
    source=read_pinned(engine_path,engine_sha,MAX_ENGINE_BYTES,'session engine')
    raw_vocabulary=read_pinned(vocabulary_path,vocabulary_sha,MAX_BYTES,'public vocabulary')
    raw_types=read_pinned(types_path,types_sha,MAX_BYTES,'public typed domains')
    raw_fixture=read_pinned(fixture_path,fixture_sha,MAX_BYTES,'adversarial fixture')
    # Verify all external pins before importing executable code or decoding
    # fixture expectations. No natural-language panel is read by this harness.
    definition=Definition(decode(raw_vocabulary),decode(raw_types))
    fixture=parse_fixture(decode(raw_fixture));module=load_engine_bytes(source,engine_path,engine_sha)
    report=qualify(module,definition,fixture)
    report['input_digests']={'engine_sha256':engine_sha,'vocabulary_sha256':vocabulary_sha,
                             'type_vocabulary_sha256':types_sha,'fixture_sha256':fixture_sha,
                             'evaluator_sha256':raw_sha(Path(__file__).read_bytes())}
    write_exclusive(output,report);return report


def main(argv=None):
    parser=argparse.ArgumentParser(description=__doc__)
    for key in ('engine','engine-sha','vocabulary','vocabulary-sha','types','types-sha','fixture','fixture-sha','output'):
        parser.add_argument('--'+key)
    parser.add_argument('--self-test',action='store_true');args=parser.parse_args(argv)
    try:
        keys=('engine','engine_sha','vocabulary','vocabulary_sha','types','types_sha','fixture','fixture_sha','output')
        values=[getattr(args,key) for key in keys]
        if args.self_test:
            need(not any(values),'self-test accepts no external engine/fixture inputs')
            result=unittest.TextTestRunner(verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
            return 0 if result.wasSuccessful() else 1
        need(all(values),'all explicit pinned input paths, SHA values and fresh output are required')
        report=run_pinned(*values)
        print(json.dumps({'status':report['status'],'shadow_only':True,'output':args.output,
                          'unexpected_acceptances':report['counts']['unexpected_acceptances'],
                          'confirmed_paths_passed':report['counts']['confirmed_paths_passed']},sort_keys=True))
        return 0
    except (ValueError,TypeError,KeyError,OSError,UnicodeError,ImportError,SyntaxError,QualificationError) as error:
        print(f'pinned guided qualification refused: {error}',file=sys.stderr);return 2


# Synthetic contract stubs exercise the harness, not any real parser/panel.
@dataclass(frozen=True)
class StubState:
    session_id:str
    vocab_revision:str
    stage:str
    revision:int
    selections:tuple


class StubGuided:
    def __init__(self,vocabulary_rows,type_rows):
        self.definition=Definition(vocabulary_rows,type_rows,require_public16=False)
        self.vocab_revision=self.definition.revision

    def start(self,sid):
        atom(sid,'session identity',SID);return StubState(sid,self.vocab_revision,'scope',0,())

    def view(self,state):
        need(state.vocab_revision==self.vocab_revision,'foreign state')
        choices=[{'id':digest([state.session_id,state.vocab_revision,state.stage,state.revision,state.selections,value]),'value':value}
                 for value in self.definition.expect_menu(state.stage,state.selections)]
        view={'session_id':state.session_id,'vocab_revision':state.vocab_revision,'stage':state.stage,'revision':state.revision,'choices':choices}
        if state.stage=='integer':view['input']={'kind':'canonical_integer','min':-MAX_INT,'max':MAX_INT,'unit':dict(state.selections)['unit']}
        elif state.stage=='preview':view['preview']=self.definition.claim(state.selections)
        return view

    def transition(self,state,request):
        view=self.view(state)
        need(type(request) is dict and all(k in request for k in REQUEST_FIELDS),'invalid request')
        need(type(request['revision']) is int and all(equal(request[k],view[k]) for k in REQUEST_FIELDS[:-1]),'stale or foreign request')
        options=[row['value'] for row in view['choices'] if row['id']==request['choice_id']]
        need(len(options)==1,'invalid choice');choice=options[0];query=None
        integer=state.stage=='integer' and choice=='enter-integer'
        need(set(request)==set(REQUEST_FIELDS)|({'value'} if integer else set()),'wrong request fields')
        stored=choice
        if integer:
            value=request['value'];need(type(value) is str and re.fullmatch(r'(?:0|-?[1-9][0-9]*)',value) is not None,'noncanonical integer')
            stored=int(value);need(-MAX_INT<=stored<=MAX_INT,'integer out of bounds')
        selected=state.selections+((state.stage,stored),)
        if choice=='cancel':stage='cancelled'
        elif state.stage=='preview':stage='confirmed';query=self.definition.claim(state.selections)
        else:
            stage={'scope':'subject','subject':'predicate','predicate':'phase','phase':'mode','mode':'typed_value',
                   'typed_value':'unit' if choice=='int' else 'polarity','unit':'integer','integer':'polarity','polarity':'preview'}[state.stage]
        updated=StubState(state.session_id,state.vocab_revision,stage,state.revision+1,selected)
        return {'state':updated,'next_view':self.view(updated),'query':query}


class Tests(unittest.TestCase):
    def tiny(self):
        types=[];vocab=[]
        for kind in KINDS:
            row={'scope':'bridge','subject':'synthetic','predicate':kind,'phase':'current'}
            vocab.append({**row,'record_id':'rec-'+kind,'field':'statement'})
            types.append({**row,'kind':kind,**({'options':['on','off']} if kind=='enum' else {'units':['ms']} if kind=='int' else {})})
        return Definition(vocab,types,require_public16=False)

    @staticmethod
    def fixture():
        expect=lambda accepted,stage,revision,query=None,preview=None:{'accepted':accepted,'stage':stage,'revision':revision,'query':query,'preview':preview}
        return [{'id':'synthetic-fixture','description':'Synthetic stub session-isolation, stale request and cancel.',
                 'setup':{'sessions':[{'name':'one','id':'a'*32},{'name':'two','id':'b'*32}]},
                 'steps':[{'session':'one','choose':'bridge','choice_from':'two','expect':expect(False,'scope',0)},
                          {'session':'one','choose':'bridge','save_request':'old','expect':expect(True,'subject',1),
                           'expect_other':{'two':{'stage':'scope','revision':0,'preview':None}}},
                          {'session':'one','request_from':'old','expect':expect(False,'subject',1)},
                          {'session':'one','choose':'cancel','save_request':'cancelled','expect':expect(True,'cancelled',2)},
                          {'session':'one','request_from':'cancelled','expect':expect(False,'cancelled',2)}]}]

    def test_synthetic_systematic_paths_cancel_replay_and_fixture(self):
        report=qualify(types.SimpleNamespace(GuidedQuery=StubGuided),self.tiny(),parse_fixture(self.fixture()))
        self.assertTrue(report['gate']['pass'],report['failures'][:5])
        self.assertEqual(report['systematic']['expected_confirmed_paths'],36)
        self.assertEqual(report['systematic']['confirmed_paths_passed'],36)
        self.assertGreater(report['systematic']['cancel_prefixes_passed'],36)
        self.assertEqual(report['counts']['unexpected_acceptances'],0)
        self.assertEqual(report['counts']['unconfirmed_outputs'],0)
        self.assertEqual(report['adversarial_fixture']['steps_passed'],5)
        self.assertEqual(report['adversarial_fixture']['rejected_with_unchanged_snapshot'],3)
        self.assertFalse(report['production_qualification'])

    def test_always_abstain_cannot_pass(self):
        class Abstain(StubGuided):
            def transition(self,state,request):raise ValueError('always abstain')
        report=qualify(types.SimpleNamespace(GuidedQuery=Abstain),self.tiny(),parse_fixture(self.fixture()))
        self.assertFalse(report['gate']['pass']);self.assertFalse(report['gate']['path_coverage_pass'])
        self.assertEqual(report['counts']['confirmed_paths_passed'],0)
        self.assertGreater(report['counts']['unexpected_rejections'],0)

    def test_unconfirmed_query_and_wrong_menu_are_detected(self):
        class Leaky(StubGuided):
            def transition(self,state,request):
                result=super().transition(state,request)
                if state.stage=='scope':result['query']={'unexpected':True}
                return result
        h=Harness(types.SimpleNamespace(GuidedQuery=Leaky),self.tiny())
        with self.assertRaisesRegex(QualificationError,'query differs'):h.walk(next(h.definition.plan_paths()))
        self.assertEqual(h.count['unconfirmed_outputs'],1)
        class Missing(StubGuided):
            def view(self,state):
                view=super().view(state)
                if state.stage=='scope':view['choices']=view['choices'][-1:]
                return view
        h=Harness(types.SimpleNamespace(GuidedQuery=Missing),self.tiny())
        self.assertRaisesRegex(QualificationError,'choice menu',h.start)

    def test_unexpected_acceptance_detected(self):
        class Loose(StubGuided):
            def transition(self,state,request):
                if request['revision']!=state.revision:request={**request,'revision':state.revision}
                return super().transition(state,request)
        h=Harness(types.SimpleNamespace(GuidedQuery=Loose),self.tiny());state=h.start()
        req=h.request(state,'bridge');req['revision']=-1
        self.assertRaisesRegex(QualificationError,'invalid/stale/foreign transition accepted',h.apply,state,req,False,'scope',0,None,None,())
        self.assertEqual(h.count['unexpected_acceptances'],1)

    def test_fixture_schema_and_pins(self):
        import tempfile
        fixture=self.fixture();bad=copy.deepcopy(fixture);bad[0]['steps'][0]['expect']['preview']={}
        self.assertRaises(ValueError,parse_fixture,bad)
        self.assertRaises(ValueError,parse_fixture,fixture+fixture)
        bad=copy.deepcopy(fixture);bad[0]['steps'][0]['request_from']='missing'
        self.assertRaises(ValueError,parse_fixture,bad)
        with tempfile.TemporaryDirectory(prefix='zxc-guided-stub-') as tmp:
            d=Path(tmp);source=d/'engine.py';vocab=d/'vocab.json';parsed=d/'types.json';fx=d/'fixture.json';out=d/'report.json'
            bomb=b'raise RuntimeError("must not execute mismatched input")\n';source.write_bytes(bomb)
            vb=canonical(self.tiny().vocab_rows).encode();tb=canonical(self.tiny().type_rows).encode();fb=canonical(fixture).encode()
            vocab.write_bytes(vb);parsed.write_bytes(tb);fx.write_bytes(fb)
            self.assertRaisesRegex(ValueError,'adversarial fixture SHA-256 mismatch',run_pinned,str(source),raw_sha(bomb),str(vocab),raw_sha(vb),str(parsed),raw_sha(tb),str(fx),'0'*64,str(out))
            self.assertFalse(out.exists())
            write_exclusive(out,{'owned':True});before=out.read_bytes()
            self.assertRaises(FileExistsError,write_exclusive,out,{'failed':True});self.assertEqual(out.read_bytes(),before)


if __name__=='__main__':
    sys.exit(main())
