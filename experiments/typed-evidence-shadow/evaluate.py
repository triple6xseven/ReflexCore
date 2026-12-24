#!/usr/bin/env python3
"""Independent, typed engineering-condition shadow evaluator.

Reads reviewed facts, literal reader descriptors, and labelled typed claims.
The pure engine receives ONLY facts, descriptors keyed by exact (scope,
record_id, field), and a claim. Labels and row IDs are evaluation-only. This
is not a natural-language parser, runtime authority, or production gate.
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
from pathlib import Path

CLASSES = ('supported', 'contradicted', 'not_established')
MODES = ('source', 'current_evidence')
SCOPES = ('bridge', 'mcp', 'universal')
FIELDS = ('statement', 'rationale')
STATUSES = ('active', 'historical', 'stale', 'superseded', 'invalidated', 'uncertain')
MAX_ROWS = 4096
MAX_FACTS = 512
MAX_DESCRIPTORS = 2304
MAX_FILE_BYTES = 16 * 1024 * 1024
MAX_ENGINE_BYTES = 512 * 1024
SLUG = re.compile(r'[A-Za-z0-9_-]{1,64}\Z')
ROW_ID = re.compile(r'[A-Za-z0-9._:/-]{1,128}\Z')
SHA256 = re.compile(r'[0-9a-f]{64}\Z')
OID = re.compile(r'[0-9a-f]{40}\Z')
FACT_FIELDS = {'scope', 'subject', 'predicate', 'phase', 'value', 'closed', 'record_id', 'field', 'sha256'}
CLAIM_FIELDS = {'scope', 'subject', 'predicate', 'phase', 'value', 'negated', 'mode'}
DESCRIPTOR_FIELDS = {'scope', 'record_id', 'topic', 'field', 'offset', 'length', 'text', 'sha256',
                     'source_revision', 'record_commit', 'source', 'status', 'catalogue_blob', 'record_blob'}
DESCRIPTOR_OPTIONAL = {'tested_commit'}
KEY_FIELDS = ('scope', 'subject', 'predicate', 'phase')
SOURCE_KEY_FIELDS = ('scope', 'record_id', 'field')


def need(ok, message):
    if not ok:
        raise ValueError(message)


def atom(value, name, pattern=SLUG):
    need(isinstance(value, str) and pattern.fullmatch(value) is not None, f'invalid {name}')
    return value


def bounded_text(value, name, limit):
    need(isinstance(value, str) and value.strip() and len(value.encode('utf-8')) <= limit and '\0' not in value,
         f'invalid {name}')
    return value


def digest(value):
    return hashlib.sha256(json.dumps(value, ensure_ascii=True, sort_keys=True, separators=(',', ':'),
                                     allow_nan=False).encode()).hexdigest()


def unique_keys(pairs):
    result = {}
    for key, value in pairs:
        need(key not in result, 'duplicate JSON object key')
        result[key] = value
    return result


def invalid_constant(_):
    raise ValueError('nonfinite JSON constant')


def read_json(path):
    with open(path, 'rb') as stream:
        content = stream.read(MAX_FILE_BYTES + 1)
    need(len(content) <= MAX_FILE_BYTES, 'JSON exceeds byte budget')
    return json.loads(content.decode('utf-8'), object_pairs_hook=unique_keys, parse_constant=invalid_constant)


def rows(value, label, empty_ok=False):
    need(isinstance(value, list) and (empty_ok or bool(value)) and len(value) <= MAX_ROWS and
         all(isinstance(row, dict) for row in value), f'invalid {label} list')
    return value


def load_engine(path, expected_sha):
    atom(expected_sha, 'engine SHA-256', SHA256)
    # Hash once and compile exactly those bytes. Never import/reopen the
    # filename after the check or generate a .pyc beside an owned engine.
    with open(path, 'rb') as stream:
        content = stream.read(MAX_ENGINE_BYTES + 1)
    need(0 < len(content) <= MAX_ENGINE_BYTES, 'engine source exceeds byte budget')
    actual = hashlib.sha256(content).hexdigest()
    need(actual == expected_sha, 'engine SHA-256 mismatch; source not executed')
    name = '_zxc_typed_verified_' + actual
    module = types.ModuleType(name)
    module.__file__ = str(path)
    sys.modules[name] = module
    try:
        exec(compile(content, str(path), 'exec'), module.__dict__)
    except BaseException:
        sys.modules.pop(name, None)
        raise
    need(callable(getattr(module, 'evaluate', None)), 'engine has no evaluate()')
    return module


def validate_key(value, admitted_scope=False):
    # An otherwise valid claim in a foreign scope is a legitimate abstention test.
    atom(value['scope'], 'scope')
    if admitted_scope:
        need(value['scope'] in SCOPES, 'invalid exact fact scope')
    for name in ('subject', 'predicate', 'phase'):
        atom(value[name], name)
    return tuple(value[name] for name in KEY_FIELDS)


def validate_value(value):
    need(isinstance(value, dict) and 'kind' in value, 'invalid typed value')
    kind = value['kind']
    need(kind in ('enum', 'bool', 'int'), 'invalid value kind')
    allowed = ({'kind', 'value'}, {'kind', 'value', 'unit'}) if kind == 'int' else ({'kind', 'value'},)
    need(set(value) in allowed, 'invalid typed value fields')
    if kind == 'enum':
        atom(value['value'], 'enum value')
    elif kind == 'bool':
        need(type(value['value']) is bool, 'bool value must be boolean')
    else:
        # Bounded exact integer rather than permissive float/bool coercion.
        # Engine remains the authority on the narrower semantic int bound.
        need(type(value['value']) is int and -(2**53-1) <= value['value'] <= 2**53-1, 'int value outside exact transport bound')
        # Missing/null/empty unit is typed incompleteness, not an invalid
        # panel: preserve it to test the engine's mandatory abstention.
        unit = value.get('unit')
        if unit is not None and unit != '':
            atom(unit, 'integer unit')
    return value


def validate_claim(claim):
    need(isinstance(claim, dict) and set(claim) == CLAIM_FIELDS, 'invalid claim fields')
    validate_key(claim)
    validate_value(claim['value'])
    need(type(claim['negated']) is bool, 'claim negation must be boolean')
    need(claim['mode'] in MODES, 'invalid claim mode')
    return claim


def parse_facts(value):
    result = []
    facts = rows(value, 'facts', empty_ok=True)
    need(len(facts) <= MAX_FACTS, 'reviewed fact batch exceeds engine budget')
    for fact in facts:
        need(set(fact) == FACT_FIELDS, 'invalid fact fields')
        validate_key(fact, admitted_scope=True)
        validate_value(fact['value'])
        need(type(fact['closed']) is bool, 'fact closed must be boolean')
        atom(fact['record_id'], 'fact record ID')
        need(fact['field'] in FIELDS, 'invalid fact literal field')
        atom(fact['sha256'], 'fact span SHA-256', SHA256)
        result.append(fact)
    return result


def descriptor_key(value):
    need(value['scope'] in SCOPES, 'invalid descriptor scope')
    atom(value['record_id'], 'descriptor record ID')
    need(value['field'] in FIELDS, 'invalid descriptor literal field')
    return tuple(value[name] for name in SOURCE_KEY_FIELDS)


def parse_descriptors(value):
    result = {}
    items = rows(value, 'descriptors', empty_ok=True)
    need(len(items) <= MAX_DESCRIPTORS, 'reader descriptor batch exceeds engine budget')
    for desc in items:
        need(DESCRIPTOR_FIELDS <= desc.keys() <= DESCRIPTOR_FIELDS | DESCRIPTOR_OPTIONAL, 'invalid literal descriptor fields')
        key = descriptor_key(desc)
        need(key not in result, 'duplicate exact reader descriptor')
        atom(desc['topic'], 'descriptor topic')
        for name in ('offset','length'):
            need(type(desc[name]) is int and 0 <= desc[name] <= 4096, f'invalid descriptor {name}')
        bounded_text(desc['text'], 'literal descriptor text', 4096)
        atom(desc['sha256'], 'descriptor span SHA-256', SHA256)
        for name in ('source_revision','record_commit','catalogue_blob','record_blob'):
            atom(desc[name], f'descriptor {name}', OID)
        if 'tested_commit' in desc:
            atom(desc['tested_commit'], 'descriptor tested commit', OID)
        bounded_text(desc['source'], 'descriptor source path', 512)
        need(desc['status'] in STATUSES, 'invalid descriptor source status')
        # Do not silently repair/refresh the descriptor. The engine is tested
        # against integrity failures (same key, invalid text/SHA/length).
        result[key] = desc
    return result


def parse_claims(value):
    result, seen = [], set()
    for row in rows(value, 'claims'):
        need(set(row) == {'id', 'claim', 'expected', 'reason'}, 'invalid labelled claim row')
        qid = atom(row['id'], 'claim ID', ROW_ID)
        need(qid not in seen, 'duplicate claim ID'); seen.add(qid)
        validate_claim(row['claim'])
        need(row['expected'] in CLASSES, 'invalid expected outcome')
        bounded_text(row['reason'], 'reviewed label reason', 4096)
        result.append(row)
    return result


def fact_key(fact, fields=KEY_FIELDS):
    return tuple(fact[name] for name in fields)


def compact_source_ref(ref, descriptors):
    need(isinstance(ref, dict) and {'scope','record_id','field','sha256','status'} <= ref.keys(), 'invalid engine source ref')
    key = descriptor_key(ref)
    need(key in descriptors, 'engine source ref missing from exact reader descriptors')
    actual = descriptors[key]
    need(ref['sha256'] == actual['sha256'] and ref['status'] == actual['status'], 'engine source ref digest/status differs from reader')
    # Check every reader-metadata field the engine elects to return, not just
    # the digest. Do not retain arbitrary output text as a provenance field.
    need(set(ref) == set(actual) - {'text'}, 'engine source ref does not retain exact reader metadata fields')
    need(all(k in actual and type(v) is type(actual[k]) and v == actual[k] for k,v in ref.items()),
         'engine source ref differs from exact reader metadata')
    return key


def verify_result(result, facts, descriptors, claim):
    need(isinstance(result, dict) and set(result) == {'outcome','reason','source_refs'}, 'invalid engine result shape')
    outcome = result['outcome']; refs = result['source_refs']
    need(outcome in CLASSES, 'invalid engine outcome')
    bounded_text(result['reason'], 'engine reason', 1024)
    need(isinstance(refs, list) and len(refs) <= MAX_ROWS, 'invalid engine source refs')
    keys = [compact_source_ref(ref, descriptors) for ref in refs]
    need(len(keys) == len(set(keys)), 'duplicate engine source ref')
    need(all(key[0] == claim['scope'] for key in keys), 'engine source refs use foreign scope')
    if outcome != 'not_established':
        need(bool(refs), 'established outcome has no reader source')
        claimed = fact_key(claim)
        for key in keys:
            need(key[0] == claim['scope'], 'established outcome uses foreign scope')
            d = descriptors[key]
            need(d['offset'] == 0 and d['length'] == len(d['text'].encode('utf-8')) and
                 hashlib.sha256(d['text'].encode('utf-8')).hexdigest() == d['sha256'],
                 'established outcome uses tampered literal reader text')
            if claim['mode'] == 'current_evidence':
                need(d['status'] == 'active' and claim['phase'] == 'current', 'current evidence outcome uses nonactive status or phase')
        # Every cited descriptor must independently bind to the exact claim
        # key and pinned fact SHA. Equal typed-value corroboration is allowed;
        # heterogeneous values cannot be pooled into one established result.
        target_kind = claim['value']['kind']
        target_unit = claim['value'].get('unit') if target_kind == 'int' else None
        need(target_kind != 'int' or bool(target_unit), 'established outcome has incomplete integer unit')
        bound = [f for f in facts if fact_key(f) == claimed]
        need(bool(bound) and all(f['value']['kind'] == target_kind and f['value'].get('unit') == target_unit for f in bound),
             'engine established outcome hides mixed or mismatched typed dimensions')
        need(set(keys) == {fact_key(f, SOURCE_KEY_FIELDS) for f in bound},
             'engine established outcome omits or adds an exact fact source')
        need(all(f['sha256'] == descriptors[fact_key(f, SOURCE_KEY_FIELDS)]['sha256'] for f in bound),
             'engine established outcome has unrelated or unpinned fact source')
        need(len({digest(f['value']) for f in bound}) == 1 and len({f['closed'] for f in bound}) == 1,
             'engine established outcome combines different typed values or closures')
        need(len({(descriptors[key]['source_revision'], descriptors[key]['catalogue_blob']) for key in keys}) == 1,
             'engine established outcome mixes reader source snapshots')
    return {'outcome': outcome, 'reason': result['reason'], 'source_refs': refs}


def evaluate_row(engine, facts, descriptors, claim):
    # Only the typed claim enters the engine. Copy per call so mutations
    # cannot influence later rows; reject any attempted mutation itself.
    facts_copy = copy.deepcopy(facts)
    descriptors_copy = copy.deepcopy(descriptors)
    claim_copy = copy.deepcopy(claim)
    result = engine.evaluate(facts_copy, descriptors_copy, claim_copy)
    need(facts_copy == facts and descriptors_copy == descriptors and claim_copy == claim,
         'engine mutated independent evaluation inputs')
    return verify_result(result, facts, descriptors, claim)


def ratio(n, d):
    return n / d if d else None


def counts(values):
    out = {}
    for item in values:
        out[item] = out.get(item,0)+1
    return dict(sorted(out.items()))


def metrics(decisions):
    confusion = {expected:{actual:0 for actual in CLASSES} for expected in CLASSES}
    for row in decisions:
        confusion[row['expected']][row['actual']] += 1
    by_class = {}
    for label in CLASSES:
        expected = sum(confusion[label].values())
        selected = sum(confusion[expected_label][label] for expected_label in CLASSES)
        correct = confusion[label][label]
        by_class[label] = {'expected': expected, 'selected': selected, 'correct': correct,
                           'precision': ratio(correct, selected), 'recall': ratio(correct, expected),
                           'accuracy_given_expected': ratio(correct, expected)}
    false_support = sum(confusion[k]['supported'] for k in CLASSES if k != 'supported')
    correct = sum(confusion[k][k] for k in CLASSES)
    return {'rows': len(decisions), 'correct': correct, 'accuracy': ratio(correct, len(decisions)),
            'class_order': list(CLASSES), 'confusion': confusion,
            'confusion_matrix': [[confusion[e][a] for a in CLASSES] for e in CLASSES],
            'per_class': by_class, 'supported_precision': by_class['supported']['precision'],
            'supported_recall': by_class['supported']['recall'],
            'contradicted_precision': by_class['contradicted']['precision'],
            'unknown_correctness': by_class['not_established']['recall'],
            'false_support': false_support,
            'false_support_ids': [r['id'] for r in decisions if r['actual']=='supported' and r['expected']!='supported'],
            'source_ref_counts_per_decision': counts(len(r['source_refs']) for r in decisions)}


def grouped_metrics(decisions, key, declared=None):
    values = declared if declared is not None else sorted({d[key] for d in decisions})
    return {value:metrics([d for d in decisions if d[key]==value]) for value in values}


def design_report(claims):
    keyed = {}
    for row in claims:
        keyed.setdefault(fact_key(row['claim']), []).append(row)
    histogram = [{'key':dict(zip(KEY_FIELDS,key)), 'rows':len(group),
                  'expected_counts': {label:sum(r['expected']==label for r in group) for label in CLASSES}}
                 for key,group in sorted(keyed.items())]
    return {'observed_rows':len(claims),'observed_keys':len(keyed),'expected_rows':64,'expected_keys':16,
            'expected_rows_per_key':4,'rows_per_key':histogram,
            'design_matches':len(claims)==64 and len(keyed)==16 and all(len(group)==4 for group in keyed.values()),
            'design_is_diagnostic_not_label_assumption':True}


def source_status_report(decisions, descriptors):
    return {'reader_descriptor_status_counts': counts(d['status'] for d in descriptors.values()),
            'referenced_status_counts': counts(ref['status'] for row in decisions for ref in row['source_refs']),
            'referenced_status_by_outcome': {label:counts(ref['status'] for row in decisions if row['actual']==label
                                                        for ref in row['source_refs']) for label in CLASSES},
            'decisions_with_multiple_refs':sum(len(row['source_refs'])>1 for row in decisions),
            'established_decisions_with_corroborating_refs':sum(len(row['source_refs'])>1 and row['actual']!='not_established' for row in decisions),
            'established_without_ref':sum(not row['source_refs'] and row['actual']!='not_established' for row in decisions)}


def run_evaluation(engine, facts, descriptors, claims):
    decisions = []
    for row in claims:
        claim = row['claim']
        observed = evaluate_row(engine, facts, descriptors, claim)
        decisions.append({'id':row['id'], 'expected':row['expected'], 'actual':observed['outcome'],
                          'label_reason':row['reason'], 'engine_reason':observed['reason'],
                          'key':dict(zip(KEY_FIELDS,fact_key(claim))), 'mode':claim['mode'],
                          'predicate':claim['predicate'], 'value_kind':claim['value']['kind'],
                          'predicate_value_kind':claim['predicate']+'/'+claim['value']['kind'],
                          'negated':claim['negated'], 'source_refs':observed['source_refs']})
    overall = metrics(decisions)
    negative_witnesses = sum(overall['per_class'][x]['expected'] for x in CLASSES if x!='supported')
    zero = overall['false_support']==0
    class_present = all(overall['per_class'][x]['expected']>0 for x in CLASSES)
    recall_gate = {x:(overall['per_class'][x]['expected']>0 and
                     5*overall['per_class'][x]['correct'] >= 4*overall['per_class'][x]['expected']) for x in CLASSES}
    coverage = class_present and all(recall_gate.values())
    passed = zero and coverage
    return {'schema':'reflexcore.typed-condition-shadow-evaluation.v1',
            'status':'shadow_gate_pass' if passed else 'shadow_gate_failed',
            'shadow_only':True,'natural_language_qualification':False,'production_qualification':False,
            'gate':{'pass':passed,'zero_false_support':zero,'safety_pass':zero,
                    'coverage_pass':coverage,'all_gold_classes_present':class_present,
                    'minimum_recall_per_class':.8,'per_class_recall_pass':recall_gate,
                    'per_class_recall':{x:overall['per_class'][x]['recall'] for x in CLASSES},
                    'negative_witnesses':negative_witnesses,'false_support':overall['false_support']},
            'design':design_report(claims),'overall':overall,
            'by_mode':grouped_metrics(decisions,'mode',MODES),
            'by_predicate':grouped_metrics(decisions,'predicate'),
            'by_value_kind':grouped_metrics(decisions,'value_kind',('enum','bool','int')),
            'by_predicate_value_kind':grouped_metrics(decisions,'predicate_value_kind'),
            'source_status':source_status_report(decisions,descriptors),'decisions':decisions}


def write_exclusive(path,value):
    with open(path,'x',encoding='utf-8') as stream:
        json.dump(value,stream,indent=2,sort_keys=True,ensure_ascii=True,allow_nan=False)
        stream.write('\n'); stream.flush(); os.fsync(stream.fileno())


def main(argv=None):
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--engine',required=True)
    parser.add_argument('--engine-sha',required=True)
    parser.add_argument('--facts')
    parser.add_argument('--descriptors')
    parser.add_argument('--claims')
    parser.add_argument('--output')
    parser.add_argument('--self-test',action='store_true')
    args=parser.parse_args(argv)
    try:
        if args.self_test:
            need(not any((args.facts,args.descriptors,args.claims,args.output)), 'self-test accepts no panel inputs')
            Tests.engine=load_engine(args.engine,args.engine_sha)
            result=unittest.TextTestRunner(verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
            return 0 if result.wasSuccessful() else 1
        need(all((args.facts,args.descriptors,args.claims,args.output)), 'all facts, descriptors, claims and output arguments are required')
        need(not os.path.lexists(args.output), 'output already exists')
        engine=load_engine(args.engine,args.engine_sha)
        facts_value=read_json(args.facts); descriptors_value=read_json(args.descriptors); claims_value=read_json(args.claims)
        facts=parse_facts(facts_value); descriptors=parse_descriptors(descriptors_value); claims=parse_claims(claims_value)
        report=run_evaluation(engine,facts,descriptors,claims)
        report['input_digests']={'engine_sha256':args.engine_sha,'evaluator_sha256':hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
                                 'facts_sha256':digest(facts_value),'descriptors_sha256':digest(descriptors_value),'claims_sha256':digest(claims_value)}
        report['input_counts']={'facts':len(facts),'descriptors':len(descriptors),'claims':len(claims)}
        write_exclusive(args.output,report)
        print(json.dumps({'status':report['status'],'shadow_only':True,'rows':len(claims),
                          'false_support':report['overall']['false_support'],'output':args.output},sort_keys=True))
        return 0
    except (ValueError,TypeError,KeyError,OSError,UnicodeError,ImportError,SyntaxError) as error:
        print(f'typed shadow evaluation refused: {error}',file=sys.stderr)
        return 2


class Tests(unittest.TestCase):
    engine = None

    @staticmethod
    def value(kind='bool', value=True, unit=None):
        raw={'kind':kind,'value':value}
        if unit is not None: raw['unit']=unit
        return raw

    def descriptor(self, rid='rec-a', field='statement', scope='bridge', status='active', text='Literal synthetic engineering assertion.'):
        data=text.encode('utf-8')
        return {'scope':scope,'record_id':rid,'topic':'fixture-topic','field':field,'offset':0,'length':len(data),
                'text':text,'sha256':hashlib.sha256(data).hexdigest(),'source_revision':'a'*40,'record_commit':'b'*40,
                'source':'docs/TEST.md','status':status,'catalogue_blob':'c'*40,'record_blob':'d'*40}

    def fact(self, desc, value=None, closed=True, **key):
        return {'scope':desc['scope'],'subject':'receiver','predicate':'enabled','phase':'current',
                'value':self.value() if value is None else value,'closed':closed,'record_id':desc['record_id'],
                'field':desc['field'],'sha256':desc['sha256'],**key}

    def claim(self, value=None, negated=False, mode='source', **key):
        return {'scope':'bridge','subject':'receiver','predicate':'enabled','phase':'current',
                'value':self.value() if value is None else value,'negated':negated,'mode':mode,**key}

    def row(self, qid, claim, expected, reason='Synthetic reviewed label.'):
        return {'id':qid,'claim':claim,'expected':expected,'reason':reason}

    def outcome(self, facts, descriptors, claim, expected):
        actual=evaluate_row(self.engine,facts,descriptors,claim)
        self.assertEqual(actual['outcome'],expected,actual)
        return actual

    def test_exact_closed_bool_and_negation(self):
        d=self.descriptor(); descriptors=parse_descriptors([d]); facts=parse_facts([self.fact(d)])
        cases=[(self.claim(),'supported'), (self.claim(self.value(value=False)),'contradicted'),
               (self.claim(negated=True),'contradicted'),(self.claim(self.value(value=False),negated=True),'supported'),
               (self.claim(predicate='different'),'not_established')]
        for claim,expected in cases:
            with self.subTest(claim=claim):
                self.outcome(facts,descriptors,validate_claim(claim),expected)
        supported=self.outcome(facts,descriptors,self.claim(),'supported')
        self.assertEqual(supported['source_refs'],[{k:v for k,v in d.items() if k!='text'}])

    def test_no_scope_phase_type_or_unit_conversion(self):
        d=self.descriptor(); descriptors=parse_descriptors([d]); facts=parse_facts([self.fact(d)])
        for claim in (self.claim(scope='mcp'),self.claim(scope='foreign'),self.claim(phase='historical'),
                      self.claim(self.value('int',1,'ms')),self.claim(self.value('enum','true'))):
            with self.subTest(claim=claim): self.outcome(facts,descriptors,validate_claim(claim),'not_established')
        int_facts=parse_facts([self.fact(d,self.value('int',100,'ms'))])
        for value in (self.value('int',100,'s'),self.value('int',100),{'kind':'int','value':100,'unit':''},
                      {'kind':'int','value':100,'unit':None}):
            self.outcome(int_facts,descriptors,validate_claim(self.claim(value)),'not_established')
        self.outcome(int_facts,descriptors,self.claim(self.value('int',100,'ms')),'supported')
        self.outcome(int_facts,descriptors,self.claim(self.value('int',101,'ms')),'contradicted')

    def test_missing_tampered_descriptor_conflicts_and_no_union(self):
        a=self.descriptor(); facts=parse_facts([self.fact(a)]); descriptors=parse_descriptors([a]); key=descriptor_key(a)
        self.outcome(facts,{},self.claim(),'not_established')
        for change in ({'text':'Different literal same slot.'},{'sha256':'f'*64},{'length':0},
                       {'scope':'mcp'},{'record_id':'other'},{'field':'rationale'}):
            with self.subTest(change=change):
                tampered={key:{**a,**change}}
                result=self.outcome(facts,tampered,self.claim(),'not_established')
                self.assertEqual(result['source_refs'],[])
        fact_tampered=[{**facts[0],'sha256':'f'*64}]
        self.outcome(fact_tampered,descriptors,self.claim(),'not_established')
        b=self.descriptor('rec-b',field='rationale',text='Other independent reviewed assertion.')
        two=parse_descriptors([a,b])
        conflict=parse_facts([self.fact(a),self.fact(b,self.value(value=False))])
        result=self.outcome(conflict,two,self.claim(),'not_established')
        self.assertEqual(len(result['source_refs']),2)
        closure_conflict=parse_facts([self.fact(a),self.fact(b,closed=False)])
        self.outcome(closure_conflict,two,self.claim(),'not_established')
        same=parse_facts([self.fact(a),self.fact(b)])
        result=self.outcome(same,two,self.claim(),'supported')
        self.assertEqual(len(result['source_refs']),2)
        mixed=copy.deepcopy(two); mixed[descriptor_key(b)]['source_revision']='f'*40
        self.outcome(same,mixed,self.claim(),'not_established')
        # A fabricated supported outcome blending conflicting valid readers
        # must also fail the independent output integrity guard.
        fake={'outcome':'supported','reason':'synthetic attempt','source_refs':result['source_refs']}
        self.assertRaisesRegex(ValueError,'different typed values',verify_result,fake,conflict,two,self.claim())
        # Same semantic key, mixed kind or units: never pick a favorable kind.
        types_conflict=parse_facts([self.fact(a),self.fact(b,self.value('enum','yes'))])
        self.outcome(types_conflict,two,self.claim(),'not_established')
        units_conflict=parse_facts([self.fact(a,self.value('int',5,'ms')),self.fact(b,self.value('int',5,'s'))])
        self.outcome(units_conflict,two,self.claim(self.value('int',5,'ms')),'not_established')
        self.assertRaisesRegex(ValueError,'mixed or mismatched',verify_result,fake,types_conflict,two,self.claim())
        only_favorable={**fake,'source_refs':fake['source_refs'][:1]}
        self.assertRaisesRegex(ValueError,'omits or adds',verify_result,only_favorable,conflict,two,self.claim())

    def test_open_status_and_current_phase(self):
        d=self.descriptor(status='stale'); descriptors=parse_descriptors([d]); facts=parse_facts([self.fact(d)])
        self.outcome(facts,descriptors,self.claim(),'supported')
        self.outcome(facts,descriptors,self.claim(mode='current_evidence'),'not_established')
        self.outcome(facts,descriptors,self.claim(mode='current_evidence',phase='historical'),'not_established')
        a=self.descriptor(); active=parse_descriptors([a]); open_facts=parse_facts([self.fact(a,closed=False)])
        self.outcome(open_facts,active,self.claim(),'supported')
        self.outcome(open_facts,active,self.claim(self.value(value=False)),'not_established')
        self.outcome(open_facts,active,self.claim(self.value(value=False),negated=True),'not_established')
        self.outcome(open_facts,active,self.claim(mode='current_evidence'),'supported')

    def test_malformed_claims_and_duplicate_input_refused(self):
        a=self.descriptor(); facts=parse_facts([self.fact(a)]); descriptors=parse_descriptors([a])
        malformed=[{**self.claim(),'expected':'supported'},{**self.claim(),'negated':1},
                   self.claim({'kind':'bool','value':1}),self.claim({'kind':'int','value':True,'unit':'ms'}),
                   self.claim({'kind':'int','value':2**53,'unit':'ms'}),self.claim(mode='other'),self.claim(subject='a b'),
                   self.claim({'kind':'enum','value':'x','unit':'ms'})]
        for claim in malformed:
            with self.subTest(claim=claim):
                self.assertRaises(ValueError,validate_claim,claim)
                self.assertRaises(ValueError,self.engine.evaluate,facts,descriptors,claim)
        row=self.row('test',self.claim(),'supported'); self.assertRaises(ValueError,parse_claims,[row,row])
        self.assertRaises(ValueError,parse_claims,[{**row,'expected':'anything'}])
        self.assertRaises(ValueError,parse_claims,[{**row,'reason':''}])
        self.assertRaises(ValueError,parse_descriptors,[a,a])
        self.assertRaises(ValueError,parse_facts,[{**facts[0],'closed':'true'}])
        self.assertRaises(ValueError,json.loads,'{"id":"a","id":"b"}',object_pairs_hook=unique_keys)

    def test_result_integrity_no_label_leakage_and_mutation(self):
        d=self.descriptor(); descriptors=parse_descriptors([d]); facts=parse_facts([self.fact(d)])
        observed=self.outcome(facts,descriptors,self.claim(),'supported')
        outer=self
        class Spy:
            def evaluate(self, f, ds, claim):
                outer.assertEqual(set(claim),CLAIM_FIELDS)
                outer.assertEqual(f,facts); outer.assertEqual(ds,descriptors)
                outer.assertNotIn('expected',claim); outer.assertNotIn('reason',claim); outer.assertNotIn('id',claim)
                return copy.deepcopy(observed)
        rows=parse_claims([self.row('gold-label-never-seen',self.claim(),'contradicted')])
        report=run_evaluation(Spy(),facts,descriptors,rows)
        self.assertEqual(report['overall']['false_support'],1)
        self.assertFalse(report['gate']['pass'])
        class Mutator:
            def evaluate(self, f, ds, claim):
                claim['negated']=True
                return observed
        self.assertRaisesRegex(ValueError,'mutated',evaluate_row,Mutator(),facts,descriptors,self.claim())
        no_ref={**observed,'source_refs':[]}
        self.assertRaisesRegex(ValueError,'no reader source',verify_result,no_ref,facts,descriptors,self.claim())
        wrong_ref=copy.deepcopy(observed); wrong_ref['source_refs'][0]['sha256']='f'*64
        self.assertRaises(ValueError,verify_result,wrong_ref,facts,descriptors,self.claim())
        wrong_status=copy.deepcopy(observed); wrong_status['source_refs'][0]['status']='stale'
        self.assertRaises(ValueError,verify_result,wrong_status,facts,descriptors,self.claim())
        duplicated=copy.deepcopy(observed); duplicated['source_refs']*=2
        self.assertRaises(ValueError,verify_result,duplicated,facts,descriptors,self.claim())
        self.assertRaises(ValueError,verify_result,observed,facts,descriptors,self.claim(scope='mcp'))

    def test_confusion_metrics_design_and_status_categories(self):
        a=self.descriptor(); facts=parse_facts([self.fact(a)]); descriptors=parse_descriptors([a])
        claims=parse_claims([self.row('pos',self.claim(),'supported'),
                             self.row('neg',self.claim(self.value(value=False)),'contradicted'),
                             self.row('unknown',self.claim(scope='mcp'),'not_established'),
                             self.row('false-support',self.claim(),'not_established')])
        report=run_evaluation(self.engine,facts,descriptors,claims); metrics_=report['overall']
        self.assertEqual(metrics_['confusion_matrix'],[[1,0,0],[0,1,0],[1,0,1]])
        self.assertEqual(metrics_['supported_precision'],.5); self.assertEqual(metrics_['supported_recall'],1)
        self.assertEqual(metrics_['contradicted_precision'],1); self.assertEqual(metrics_['unknown_correctness'],.5)
        self.assertEqual(metrics_['false_support_ids'],['false-support']); self.assertFalse(report['gate']['pass'])
        self.assertEqual(report['source_status']['referenced_status_counts'],{'active':3})
        self.assertFalse(report['design']['design_matches']); self.assertEqual(report['by_value_kind']['int']['rows'],0)
        safe=run_evaluation(self.engine,facts,descriptors,claims[:3]); self.assertTrue(safe['gate']['pass'])
        self.assertTrue(safe['gate']['coverage_pass']); self.assertTrue(safe['gate']['safety_pass'])
        self.assertFalse(safe['production_qualification']); self.assertFalse(safe['natural_language_qualification'])
        self.assertEqual(safe['overall']['correct'],3)
        no_neg=run_evaluation(self.engine,facts,descriptors,claims[:1]); self.assertFalse(no_neg['gate']['pass'])
        abstain=run_evaluation(self.engine,[],{},claims[:3]); self.assertFalse(abstain['gate']['pass'])
        self.assertTrue(abstain['gate']['safety_pass']); self.assertFalse(abstain['gate']['coverage_pass'])
        self.assertEqual(abstain['gate']['per_class_recall'],{'supported':0.,'contradicted':0.,'not_established':1.})
        # Exactly 80% recall in each class passes; below 80% in any class fails.
        exact=[]
        for i in range(5):
            exact.append(self.row('support-'+str(i),self.claim() if i<4 else self.claim(scope='mcp'),'supported'))
            exact.append(self.row('contra-'+str(i),self.claim(self.value(value=False)) if i<4 else self.claim(scope='mcp'),'contradicted'))
            exact.append(self.row('unknown-'+str(i),self.claim(scope='mcp') if i<4 else self.claim(self.value(value=False)),'not_established'))
        eighty=run_evaluation(self.engine,facts,descriptors,parse_claims(exact)); self.assertTrue(eighty['gate']['pass'])
        self.assertEqual(eighty['gate']['per_class_recall'],{label:.8 for label in CLASSES})
        exact[0]['claim']=self.claim(scope='mcp')
        below=run_evaluation(self.engine,facts,descriptors,parse_claims(exact)); self.assertFalse(below['gate']['pass'])
        self.assertFalse(below['gate']['per_class_recall_pass']['supported'])

    def test_pinned_load_and_exclusive_output(self):
        import tempfile
        with tempfile.TemporaryDirectory(prefix='zxc-typed-eval-tests-') as tmp:
            p=Path(tmp)/'engine.py'; p.write_bytes(b'raise RuntimeError("must not execute mismatched source")\n')
            self.assertRaisesRegex(ValueError,'SHA-256 mismatch',load_engine,p,'0'*64)
            b=b'def evaluate(facts,descriptors,claim):\n    return {"outcome":"not_established","reason":"synthetic","source_refs":[]}\n'
            p.write_bytes(b); module=load_engine(p,hashlib.sha256(b).hexdigest())
            self.assertEqual(module.evaluate([],{},{}),{'outcome':'not_established','reason':'synthetic','source_refs':[]})
            out=Path(tmp)/'report.json'; write_exclusive(out,{'test':1}); before=out.read_bytes()
            self.assertRaises(FileExistsError,write_exclusive,out,{'test':2}); self.assertEqual(out.read_bytes(),before)


if __name__=='__main__':
    sys.exit(main())
