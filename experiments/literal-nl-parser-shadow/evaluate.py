#!/usr/bin/env python3
"""Frozen-panel exact typed-claim parser shadow evaluation.

Input panel(s): [{id,text,expected: typed claim object|null,language:'en'|'ru'}].
Only text enters the pinned parser. No model, natural-language authority,
product action, tuning, or calibration. The caller must independently freeze
the parser and every panel SHA before running this evaluator.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import sys
import types
import unittest
from pathlib import Path

LANGUAGES = ('en', 'ru')
MODES = ('source', 'current_evidence')
KINDS = ('enum', 'bool', 'int')
POLARITIES = ('false','true')
CLAIM_FIELDS = {'scope','subject','predicate','phase','value','negated','mode'}
ROW_FIELDS = {'id','text','expected','language'}
SLUG = re.compile(r'[A-Za-z0-9_-]{1,64}\Z')
ROW_ID = re.compile(r'[A-Za-z0-9._:/-]{1,128}\Z')
SHA = re.compile(r'[0-9a-f]{64}\Z')
MAX_PANEL_BYTES = 16 * 1024 * 1024
MAX_PARSER_BYTES = 512 * 1024
MAX_TEXT_BYTES = 65536
MAX_ROWS = 4096
MIN_RECALL_NUMERATOR = 4
MIN_RECALL_DENOMINATOR = 5


def need(ok, message):
    if not ok:
        raise ValueError(message)


def atom(value, name, pattern=SLUG):
    need(type(value) is str and pattern.fullmatch(value) is not None, f'invalid {name}')
    return value


def bytes_sha(data):
    return hashlib.sha256(data).hexdigest()


def canonical(value):
    return json.dumps(value,ensure_ascii=True,sort_keys=True,separators=(',',':'),allow_nan=False)


def unique_keys(pairs):
    result={}
    for key,value in pairs:
        need(key not in result,'duplicate JSON object key')
        result[key]=value
    return result


def invalid_constant(_):
    raise ValueError('nonfinite JSON constant')


def read_pinned(path, pin, maximum, label):
    atom(pin,f'{label} SHA-256',SHA)
    with open(path,'rb') as stream:
        data=stream.read(maximum+1)
    need(0<len(data)<=maximum,f'{label} exceeds byte budget or is empty')
    need(bytes_sha(data)==pin,f'{label} SHA-256 mismatch; evaluation refused')
    return data


def decode_panel(data):
    return json.loads(data.decode('utf-8'),object_pairs_hook=unique_keys,parse_constant=invalid_constant)


def load_parser_bytes(data,path,pin):
    # Execute the exact already-pinned bytes, never re-open the file through
    # an import hook after its digest check. No bytecode cache is written.
    need(bytes_sha(data)==pin,'parser SHA-256 mismatch; source not executed')
    name='_zxc_nl_parser_'+pin
    module=types.ModuleType(name); module.__file__=str(path)
    sys.modules[name]=module
    try:
        exec(compile(data,str(path),'exec'),module.__dict__)
    except BaseException:
        sys.modules.pop(name,None)
        raise
    need(callable(getattr(module,'parse',None)),'parser does not export parse(text)')
    return module


def validate_typed_claim(claim):
    """Independent structural check of the reviewed typed-claim interface.

    This is syntax validation, not a second language parser or semantic
    inference. Incomplete integer units are valid typed syntax (the typed
    engine may abstain later); exact expected dictionaries still govern.
    """
    need(type(claim) is dict and set(claim)==CLAIM_FIELDS,'wrong typed claim fields')
    for key in ('scope','subject','predicate','phase'):
        atom(claim[key],key)
    need(type(claim['negated']) is bool,'negated must be boolean')
    need(type(claim['mode']) is str and claim['mode'] in MODES,'unknown mode')
    value=claim['value']
    need(type(value) is dict and type(value.get('kind')) is str and value['kind'] in KINDS,'invalid typed value kind')
    kind=value['kind']
    allowed=({'kind','value'},{'kind','value','unit'}) if kind=='int' else ({'kind','value'},)
    need(set(value) in allowed,'wrong typed value fields')
    if kind=='enum': atom(value['value'],'enum value')
    elif kind=='bool': need(type(value['value']) is bool,'bool value must be boolean')
    else:
        need(type(value['value']) is int and -(2**53-1)<=value['value']<=2**53-1,'int value outside exact transport bound')
        unit=value.get('unit')
        if unit is not None and unit!='': atom(unit,'integer unit')
    return claim


def parse_panels(values):
    """Combine independently pinned panel arrays without changing order.

    Duplicate IDs are rejected globally. Exact repeated text is reported; a
    contradictory gold label for the same parser input is a malformed panel.
    Empty/control/long text is allowed within the transport budget so null
    fixtures can independently test refusal rather than being filtered out.
    """
    all_rows=[]; seen=set(); text_labels={}; duplicates=0; panel_counts=[]
    need(isinstance(values,list) and 1<=len(values)<=2,'provide one or two independently frozen panel arrays')
    for value in values:
        need(type(value) is list and 0<len(value)<=MAX_ROWS,'invalid panel array')
        panel_counts.append(len(value))
        for row in value:
            need(type(row) is dict and set(row)==ROW_FIELDS,'invalid panel row fields')
            qid=atom(row['id'],'claim row identity',ROW_ID)
            need(qid not in seen,'duplicate claim row ID'); seen.add(qid)
            language=row['language']
            need(type(language) is str and language in LANGUAGES,'invalid panel language')
            text=row['text']
            need(type(text) is str and len(text.encode('utf-8','surrogatepass'))<=MAX_TEXT_BYTES,'invalid prompt text')
            expected=row['expected']
            if expected is not None: validate_typed_claim(expected)
            encoded=canonical(expected)
            if text in text_labels:
                duplicates+=1
                need(text_labels[text]==encoded,'same exact prompt has conflicting expected labels')
            else: text_labels[text]=encoded
            all_rows.append(row)
    need(len(all_rows)<=MAX_ROWS,'combined panel exceeds row budget')
    return all_rows, {'panel_row_counts':panel_counts,'exact_duplicate_text_rows':duplicates}


def actual_snapshot(value):
    """Bound diagnostics for malformed parser returns, without repr/object hooks."""
    budget=4096
    def simple(x,depth=0):
        nonlocal budget
        budget-=1
        if depth>8 or budget<0:return False
        if type(x) is str:
            budget-=len(x)
            return budget>=0
        if type(x) is int:return x.bit_length()<=64
        if type(x) in (bool,type(None),float):return True
        if type(x) is list:return len(x)<=64 and all(simple(v,depth+1) for v in x)
        if type(x) is dict:return len(x)<=64 and all(type(k) is str and simple(k,depth+1) and simple(v,depth+1) for k,v in x.items())
        return False
    try:
        if simple(value):
            data=canonical(value)
            if len(data.encode('utf-8'))<=4096:return json.loads(data)
    except (ValueError,TypeError,UnicodeError,OverflowError,RecursionError):
        pass
    return None


def differences(expected,actual):
    result=[]
    for field in sorted(CLAIM_FIELDS):
        if field=='value':
            for k in sorted(set(expected['value'])|set(actual['value'])):
                if k not in expected['value'] or k not in actual['value'] or canonical(expected['value'][k])!=canonical(actual['value'][k]):
                    result.append('value.'+k)
        elif canonical(expected[field])!=canonical(actual[field]):
            result.append(field)
    return result


def decide(parser,row):
    expected=row['expected']; observed=None; result_kind='none'; reason=''; diff=[]
    try:
        # Never pass IDs, expected values, language, or fixture metadata.
        observed=parser.parse(row['text'])
    except Exception as error:
        result_kind='parser_error'; reason='parser_exception:'+type(error).__name__
    else:
        if observed is not None:
            try:
                validate_typed_claim(observed)
                result_kind='typed'
            except (ValueError,TypeError,KeyError,UnicodeError) as error:
                result_kind='malformed'; reason='invalid_parser_return:'+str(error)
    if result_kind in ('parser_error','malformed'):
        status='incorrect_null' if expected is None else 'incorrect_valid'
    elif observed is None:
        if expected is None: status='correct_null';reason='explicit_abstention_on_null'
        else: status='missed_valid';reason='abstained_on_valid'
    elif expected is None:
        status='incorrect_null';reason='non_null_claim_for_null_input'
    elif canonical(expected)==canonical(observed):
        status='exact';reason='exact_typed_claim'
    else:
        status='incorrect_valid';reason='typed_claim_differs';diff=differences(expected,observed)
    return {'id':row['id'],'language':row['language'],'expected':expected,
            'actual':actual_snapshot(observed),'actual_type':type(observed).__name__,
            'result_kind':result_kind,'status':status,'reason':reason,'different_fields':diff}


def ratio(n,d):return n/d if d else None


def metrics(decisions):
    expected_valid=sum(row['expected'] is not None for row in decisions)
    expected_null=len(decisions)-expected_valid
    exact=sum(row['status']=='exact' for row in decisions)
    correct_null=sum(row['status']=='correct_null' for row in decisions)
    missed=sum(row['status']=='missed_valid' for row in decisions)
    incorrect_valid=sum(row['status']=='incorrect_valid' for row in decisions)
    incorrect_null=sum(row['status']=='incorrect_null' for row in decisions)
    malformed=sum(row['result_kind']=='malformed' for row in decisions)
    errors=sum(row['result_kind']=='parser_error' for row in decisions)
    parse_attempts=sum(row['result_kind']!='none' for row in decisions)
    return {'rows':len(decisions),'expected_valid':expected_valid,'expected_null':expected_null,
            'exact_valid':exact,'valid_exact_recall':ratio(exact,expected_valid),
            'valid_recall_pass':expected_valid>0 and MIN_RECALL_DENOMINATOR*exact>=MIN_RECALL_NUMERATOR*expected_valid,
            'missed_valid_abstentions':missed,'incorrect_valid_parses':incorrect_valid,
            'correct_null_abstentions':correct_null,'null_abstention_rate':ratio(correct_null,expected_null),
            'incorrect_null_parses':incorrect_null,'incorrect_parses':incorrect_valid+incorrect_null,
            'malformed_returns':malformed,'parser_errors':errors,'parse_attempts':parse_attempts,
            'exact_parse_precision':ratio(exact,parse_attempts),
            'overall_exact_or_correct_abstention_rate':ratio(exact+correct_null,len(decisions))}


def evaluate(parser,rows,design=None):
    decisions=[decide(parser,row) for row in rows]
    overall=metrics(decisions)
    by_language={lang:metrics([row for row in decisions if row['language']==lang]) for lang in LANGUAGES}
    valid=[row for row in decisions if row['expected'] is not None]
    by_mode={mode:metrics([row for row in valid if row['expected']['mode']==mode]) for mode in MODES}
    by_kind={kind:metrics([row for row in valid if row['expected']['value']['kind']==kind]) for kind in KINDS}
    by_polarity={polarity:metrics([row for row in valid if row['expected']['negated']==(polarity=='true')])
                 for polarity in POLARITIES}
    recall_checks={dimension:{label:m['valid_recall_pass'] for label,m in group.items()}
                   for dimension,group in [('language',by_language),('mode',by_mode),('value_kind',by_kind),('negated',by_polarity)]}
    coverage=all(ok for group in recall_checks.values() for ok in group.values())
    null_checks={lang:by_language[lang]['expected_null']>0 for lang in LANGUAGES}
    null_witness=all(null_checks.values())
    safe=overall['incorrect_parses']==0
    passed=safe and coverage and null_witness
    failures=[row for row in decisions if row['status'] in ('incorrect_valid','incorrect_null')]
    return {'schema':'reflexcore.literal-nl-parser-shadow-evaluation.v1',
            'status':'shadow_gate_pass' if passed else 'shadow_gate_failed','shadow_only':True,
            'production_qualification':False,'semantic_or_runtime_authority':False,
            'gate':{'pass':passed,'safety_pass':safe,'coverage_pass':coverage,'null_witness_pass':null_witness,
                    'incorrect_parses':overall['incorrect_parses'],'minimum_valid_recall':MIN_RECALL_NUMERATOR/MIN_RECALL_DENOMINATOR,
                    'recall_checks':recall_checks,'null_witness_by_language':null_checks},
            'design':design or {},'overall':overall,'by_language':by_language,'by_mode':by_mode,
            'by_value_kind':by_kind,'by_negated':by_polarity,
            'incorrect_parse_rows':failures,'missed_valid_ids':[row['id'] for row in decisions if row['status']=='missed_valid'],
            'decisions':decisions}


def write_exclusive(path,value):
    with open(path,'x',encoding='utf-8') as stream:
        json.dump(value,stream,indent=2,sort_keys=True,ensure_ascii=True,allow_nan=False)
        stream.write('\n');stream.flush();os.fsync(stream.fileno())


def run_pinned(parser_path,parser_sha,panel_paths,panel_shas,output):
    need(not os.path.lexists(output),'output already exists')
    need(1<=len(panel_paths)<=2 and len(panel_paths)==len(panel_shas),'provide a matched SHA for each of one or two panel files')
    need(len(set(panel_shas))==len(panel_shas),'duplicate frozen panel SHA')
    source=read_pinned(parser_path,parser_sha,MAX_PARSER_BYTES,'parser source')
    # Verify ALL panel pins before compiling/loading any parser code and
    # before deserializing a panel. Only after every frozen input has matched
    # may the exact typed validation + scoring proceed.
    raw_panels=[read_pinned(path,pin,MAX_PANEL_BYTES,f'panel {i+1}')
                for i,(path,pin) in enumerate(zip(panel_paths,panel_shas))]
    rows,design=parse_panels([decode_panel(data) for data in raw_panels])
    parser=load_parser_bytes(source,parser_path,parser_sha)
    report=evaluate(parser,rows,design)
    report['input_digests']={'parser_sha256':parser_sha,'panel_sha256':list(panel_shas),
                             'evaluator_sha256':bytes_sha(Path(__file__).read_bytes())}
    write_exclusive(output,report)
    return report


def main(argv=None):
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--parser');parser.add_argument('--parser-sha')
    parser.add_argument('--panel',action='append',default=[]);parser.add_argument('--panel-sha',action='append',default=[])
    parser.add_argument('--output');parser.add_argument('--self-test',action='store_true')
    args=parser.parse_args(argv)
    try:
        if args.self_test:
            need(not any((args.parser,args.parser_sha,args.panel,args.panel_sha,args.output)),'synthetic self-test accepts no frozen parser/panel paths')
            result=unittest.TextTestRunner(verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
            return 0 if result.wasSuccessful() else 1
        need(args.parser and args.parser_sha and args.panel and args.panel_sha and args.output,
             'explicit parser, parser SHA, panel(s), panel SHA(s) and fresh output are required')
        report=run_pinned(args.parser,args.parser_sha,args.panel,args.panel_sha,args.output)
        print(json.dumps({'status':report['status'],'shadow_only':True,'rows':report['overall']['rows'],
                          'incorrect_parses':report['overall']['incorrect_parses'],'output':args.output},sort_keys=True))
        return 0
    except (ValueError,TypeError,KeyError,OSError,UnicodeError,ImportError,SyntaxError) as error:
        print(f'frozen parser shadow evaluation refused: {error}',file=sys.stderr)
        return 2


class Tests(unittest.TestCase):
    @staticmethod
    def claim(kind='enum', mode='source', negated=False):
        value={'kind':kind,'value':{'enum':'ready','bool':True,'int':7}[kind]}
        if kind=='int':value['unit']='ms'
        return {'scope':'bridge','subject':'receiver','predicate':'state','phase':'current',
                'value':value,'negated':negated,'mode':mode}

    def balanced(self,repetitions=1):
        panels=[]
        for lang in LANGUAGES:
            rows=[]
            for i in range(repetitions):
                for mode in MODES:
                    for kind in KINDS:
                        for neg in (False,True):
                            qid=f'{lang}-{i}-{mode}-{kind}-{neg}'
                            rows.append({'id':qid,'text':'synthetic:'+qid,
                                         'expected':self.claim(kind,mode,neg),'language':lang})
            rows.append({'id':lang+'-null','text':'synthetic-invalid:'+lang,'expected':None,'language':lang})
            panels.append(rows)
        return panels

    @staticmethod
    def stub(rows, overrides=None):
        import copy
        mapping={row['text']:row['expected'] for row in rows}
        mapping.update(overrides or {})
        class Stub:
            def parse(self,text):
                if text not in mapping: raise AssertionError('unexpected parser input')
                return copy.deepcopy(mapping[text])
        return Stub()

    def test_exact_gate_and_every_required_stratum(self):
        rows,design=parse_panels(self.balanced())
        report=evaluate(self.stub(rows),rows,design)
        self.assertTrue(report['gate']['pass']);self.assertTrue(report['gate']['safety_pass'])
        self.assertTrue(report['gate']['coverage_pass']);self.assertTrue(report['gate']['null_witness_pass'])
        self.assertEqual(report['overall']['exact_valid'],24);self.assertEqual(report['overall']['correct_null_abstentions'],2)
        self.assertEqual(report['overall']['incorrect_parses'],0)
        self.assertEqual(set(report['by_language']),set(LANGUAGES));self.assertEqual(set(report['by_value_kind']),set(KINDS))
        self.assertEqual(set(report['by_negated']),set(POLARITIES));self.assertEqual(set(report['by_mode']),set(MODES))
        self.assertFalse(report['production_qualification']);self.assertFalse(report['semantic_or_runtime_authority'])
        self.assertEqual(report['design']['panel_row_counts'],[13,13])

    def test_exact_eighty_percent_and_below_hard_coverage(self):
        rows,_=parse_panels(self.balanced(5))
        abstentions={r['text']:None for r in rows if r['expected'] is not None and '-0-' in r['id']}
        self.assertEqual(len(abstentions),24)
        report=evaluate(self.stub(rows,abstentions),rows)
        self.assertTrue(report['gate']['pass'])
        self.assertEqual(report['overall']['valid_exact_recall'],.8)
        for subset in ('by_language','by_mode','by_value_kind','by_negated'):
            self.assertTrue(all(m['valid_exact_recall']==.8 for m in report[subset].values()))
        extra=next(r for r in rows if r['expected'] is not None and '-1-' in r['id'])
        abstentions[extra['text']]=None
        report=evaluate(self.stub(rows,abstentions),rows)
        self.assertFalse(report['gate']['pass']);self.assertTrue(report['gate']['safety_pass'])
        self.assertFalse(report['gate']['coverage_pass'])
        report=evaluate(self.stub(rows,{r['text']:None for r in rows}),rows)
        self.assertEqual(report['overall']['incorrect_parses'],0)
        self.assertFalse(report['gate']['pass'])

    def test_wrong_valid_and_false_null_fail_even_high_recall(self):
        rows,_=parse_panels(self.balanced(5))
        valid=next(r for r in rows if r['expected'] is not None)
        invalid=next(r for r in rows if r['expected'] is None)
        wrong={**valid['expected'],'phase':'past','value':{'kind':'enum','value':'different'}}
        report=evaluate(self.stub(rows,{valid['text']:wrong,invalid['text']:self.claim()}),rows)
        self.assertFalse(report['gate']['pass']);self.assertTrue(report['gate']['coverage_pass'])
        self.assertFalse(report['gate']['safety_pass']);self.assertEqual(report['overall']['incorrect_parses'],2)
        self.assertEqual(report['overall']['incorrect_valid_parses'],1)
        self.assertEqual(report['overall']['incorrect_null_parses'],1)
        failures={r['id']:r for r in report['incorrect_parse_rows']}
        self.assertEqual(failures[valid['id']]['actual'],wrong)
        self.assertEqual(failures[valid['id']]['reason'],'typed_claim_differs')
        self.assertEqual(failures[valid['id']]['different_fields'],['phase','value.value'])
        self.assertEqual(failures[invalid['id']]['reason'],'non_null_claim_for_null_input')

    def test_malformed_and_exception_are_not_abstentions(self):
        claim=self.claim('bool'); valid={'id':'p','text':'p','expected':claim,'language':'en'}
        null={'id':'n','text':'n','expected':None,'language':'ru'}
        for malformed in (False,0,[],{},'claim', {**claim,'negated':0},
                          {**claim,'value':{'kind':'bool','value':1}}, {**claim,'extra':'x'}):
            with self.subTest(malformed=malformed):
                rows=[valid,null]; report=evaluate(self.stub(rows,{'p':malformed,'n':malformed}),rows)
                self.assertEqual(report['overall']['incorrect_parses'],2)
                self.assertEqual(report['overall']['malformed_returns'],2)
                self.assertEqual(report['overall']['correct_null_abstentions'],0)
                self.assertFalse(report['gate']['safety_pass'])
        class Error:
            def parse(self,text):raise RuntimeError('synthetic failure')
        report=evaluate(Error(),[valid,null])
        self.assertEqual(report['overall']['parser_errors'],2)
        self.assertEqual(report['overall']['incorrect_parses'],2)
        self.assertIn('parser_exception:RuntimeError',report['incorrect_parse_rows'][0]['reason'])

    def test_missing_strata_or_null_language_cannot_pass(self):
        rows,_=parse_panels(self.balanced())
        no_ru_null=[r for r in rows if r['id']!='ru-null']
        report=evaluate(self.stub(no_ru_null),no_ru_null)
        self.assertTrue(report['gate']['safety_pass']);self.assertTrue(report['gate']['coverage_pass'])
        self.assertFalse(report['gate']['null_witness_pass']);self.assertFalse(report['gate']['pass'])
        incomplete=[r for r in rows if r['expected'] is None or r['expected']['value']['kind']!='int']
        report=evaluate(self.stub(incomplete),incomplete)
        self.assertTrue(report['gate']['safety_pass']);self.assertFalse(report['gate']['coverage_pass'])
        self.assertIsNone(report['by_value_kind']['int']['valid_exact_recall'])
        self.assertFalse(report['gate']['recall_checks']['value_kind']['int'])
        english=[r for r in rows if r['language']=='en']
        report=evaluate(self.stub(english),english)
        self.assertFalse(report['gate']['pass']);self.assertFalse(report['gate']['recall_checks']['language']['ru'])

    def test_panel_validation_exact_text_and_types(self):
        panels=self.balanced();row=panels[0][0]
        self.assertRaises(ValueError,parse_panels,[[row],[row]])
        self.assertRaises(ValueError,parse_panels,[[row],[{**row,'id':'new','expected':None}]])
        self.assertRaises(ValueError,parse_panels,[[{**row,'language':'de'}]])
        self.assertRaises(ValueError,parse_panels,[[{**row,'unexpected':1}]])
        self.assertRaises(ValueError,parse_panels,[[{**row,'expected':{**row['expected'],'negated':1}}]])
        self.assertRaises(ValueError,parse_panels,[[{**row,'expected':{**row['expected'],'value':{'kind':'int','value':True,'unit':'ms'}}}]])
        self.assertRaises(ValueError,parse_panels,[[{**row,'text':'x'*(MAX_TEXT_BYTES+1)}]])
        self.assertRaises(ValueError,decode_panel,b'[{"id":"a","id":"b"}]')
        self.assertRaises(ValueError,decode_panel,b'[NaN]')
        extra=[{**row,'id':'new'}];_,details=parse_panels([[row],extra]);self.assertEqual(details['exact_duplicate_text_rows'],1)
        adversarial=[{'id':str(i),'text':text,'expected':None,'language':'ru'}
                     for i,text in enumerate(('','\0','\u202e','\ud800','  '))]
        untouched,_=parse_panels([adversarial]);self.assertEqual(untouched,adversarial)

    def test_all_hash_pins_before_execution_and_no_overwrite(self):
        import tempfile
        with tempfile.TemporaryDirectory(prefix='zxc-nl-synthetic-') as tmp:
            p=Path(tmp);parser_path=p/'parser.py';out=p/'report.json'
            bomb=b'raise RuntimeError("must not execute before all panel pins")\n'
            parser_path.write_bytes(bomb)
            panels=self.balanced();paths=[];pins=[]
            for number,panel in enumerate(panels):
                panel_path=p/f'panel-{number}.json';data=canonical(panel).encode();panel_path.write_bytes(data)
                paths.append(str(panel_path));pins.append(bytes_sha(data))
            self.assertRaisesRegex(ValueError,'panel 2 SHA-256 mismatch',run_pinned,str(parser_path),bytes_sha(bomb),paths,[pins[0],'0'*64],str(out))
            self.assertFalse(out.exists())
            self.assertRaisesRegex(ValueError,'parser source SHA-256 mismatch',run_pinned,str(parser_path),'0'*64,paths,pins,str(out))
            for panel,path in zip(panels,paths):
                for row in panel:
                    if row['expected'] is not None:
                        row['text']='claim-'+row['language']+'|'+canonical(row['expected'])
                data=canonical(panel).encode();Path(path).write_bytes(data)
            pins=[bytes_sha(Path(path).read_bytes()) for path in paths]
            source=b'import json\ndef parse(text):\n    return json.loads(text.split("|",1)[1]) if text.startswith("claim-") else None\n'
            parser_path.write_bytes(source)
            report=run_pinned(str(parser_path),bytes_sha(source),paths,pins,str(out))
            self.assertTrue(report['gate']['pass']);self.assertEqual(report['input_digests']['panel_sha256'],pins)
            self.assertEqual(report['input_digests']['parser_sha256'],bytes_sha(source))
            before=out.read_bytes()
            self.assertRaisesRegex(ValueError,'output already exists',run_pinned,str(parser_path),bytes_sha(source),paths,pins,str(out))
            self.assertEqual(out.read_bytes(),before)
            self.assertRaises(ValueError,run_pinned,str(parser_path),bytes_sha(source),paths,[pins[0]],str(p/'other.json'))


if __name__=='__main__':
    sys.exit(main())
