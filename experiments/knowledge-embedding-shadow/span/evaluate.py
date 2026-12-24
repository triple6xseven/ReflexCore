#!/usr/bin/env python3
"""Literal-span NLI research shadow evaluator (no model/runtime access).

Every query has at most five exact-scope candidate records, each with its
statement and rationale scored against the query. A score covers a single
committed span, whose SHA-256 reference is independently verified upstream.
One descriptor (record, field, SHA-256) can be selected, never concatenated
or pooled. Gold, target and pair labels are excluded from ranking inputs.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
import os
import re
import sys
import unicodedata
import unittest
from dataclasses import dataclass
from pathlib import Path

MAX_ROWS = 4096
MAX_FILE_BYTES = 64 * 1024 * 1024
TOP_K = 5
FIELDS = ('statement', 'rationale')
ENTAIL_MINIMUMS = (.50, .70, .85, .95, .98)
CONTRADICTION_MAXIMUMS = (.05, .15, .25)
MARGINS = (.00, .05, .10)
PROB_SUM_TOLERANCE = 1e-4
SCHEMA = 'reflexcore.literal-span-nli-shadow.v1'
SELECTION_RULE = ('exact_record_and_acceptable_field_zero_wrong_or_negative_accepts_then_max_correct_'
                  'higher_entailment_lower_contradiction_higher_margin')
IDENTITY = re.compile(r'[A-Za-z0-9._:/-]{1,128}\Z')
SCOPE = re.compile(r'[A-Za-z0-9][A-Za-z0-9_-]{0,63}\Z')
HEX64 = re.compile(r'[0-9a-f]{64}\Z')
SOURCE_SHA = re.compile(r'(?:[0-9a-f]{40}|[0-9a-f]{64})\Z')


def need(ok, message):
    if not ok:
        raise ValueError(message)


def identity(value, label, pattern=IDENTITY):
    need(isinstance(value, str) and pattern.fullmatch(value) is not None, f'invalid {label}')
    return value


def probability(value, label):
    need(type(value) in (float, int), f'invalid {label}: expected number')
    try:
        value = float(value)
    except (ValueError, OverflowError):
        raise ValueError(f'invalid {label}: nonfinite') from None
    need(math.isfinite(value) and 0 <= value <= 1, f'invalid {label}: outside [0,1]')
    return 0.0 if value == 0 else value


def digest(value):
    return hashlib.sha256(json.dumps(value, ensure_ascii=True, sort_keys=True,
                                     separators=(',', ':'), allow_nan=False).encode()).hexdigest()


def evaluator_hash():
    return hashlib.sha256(Path(__file__).read_bytes()).hexdigest()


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
    return json.loads(content.decode('utf-8'), object_pairs_hook=unique_keys,
                      parse_constant=invalid_constant)


def rows(value, wrapper):
    if isinstance(value, dict):
        need(set(value) == {wrapper}, f'expected only {wrapper} wrapper')
        value = value[wrapper]
    need(isinstance(value, list) and 0 < len(value) <= MAX_ROWS and
         all(isinstance(row, dict) for row in value), f'invalid {wrapper} rows')
    return value


@dataclass(frozen=True)
class Record:
    id: str
    topic: str
    scope: str


@dataclass(frozen=True)
class SpanScore:
    record_id: str
    field: str
    entailment: float
    neutral: float
    contradiction: float
    sha256: str

    def descriptor(self):
        return {'record_id': self.record_id, 'field': self.field, 'sha256': self.sha256}


@dataclass(frozen=True)
class Query:
    id: str
    lang: str
    scope: str
    scores: tuple[SpanScore, ...]


@dataclass(frozen=True)
class Evidence:
    gold_record_id: str | None
    gold_fields: frozenset[str]
    target_record_id: str
    group: str
    claim_fingerprint: str | None

    @property
    def is_positive(self):
        return self.gold_record_id is not None


@dataclass(frozen=True)
class Panel:
    queries: tuple[Query, ...]
    evidence: dict[str, Evidence]
    spans: dict[tuple[str, str], str]


def catalogue(value):
    result = {}
    for item in rows(value, 'records'):
        need(set(item) == {'id', 'topic', 'scope'}, 'invalid catalogue fields')
        rid = identity(item['id'], 'record identity')
        need(rid not in result, 'duplicate record identity')
        result[rid] = Record(rid, identity(item['topic'], 'topic identity'),
                             identity(item['scope'], 'record scope', SCOPE))
    return result


def catalogue_hash(records):
    return digest([(r.id, r.topic, r.scope) for r in sorted(records.values(), key=lambda r: r.id)])


def parse_claim(item, scope):
    if 'claim' not in item:
        return None
    value = item['claim']
    need(isinstance(value, str) and 0 < len(value.encode('utf-8')) <= 4096 and '\0' not in value,
         'invalid optional claim text')
    canonical = ' '.join(unicodedata.normalize('NFC', value).casefold().split())
    need(bool(canonical), 'empty optional claim')
    return digest((scope, canonical))


def parse_evidence(item, records, q):
    target = identity(item['target_record_id'], 'target record identity')
    need(target in records and records[target].scope == q.scope, 'missing or foreign target record')
    group = identity(item['group'], 'pair group')
    gold = item['gold_record_id']
    if gold is not None:
        gold = identity(gold, 'gold record identity')
        need(gold == target, 'positive gold and pair target differ')
    raw_fields = item['gold_fields']
    need(isinstance(raw_fields, list) and len(raw_fields) <= len(FIELDS) and
         all(field in FIELDS for field in raw_fields), 'invalid gold fields')
    need(len(raw_fields) == len(set(raw_fields)), 'duplicate gold field')
    need(bool(raw_fields) == (gold is not None), 'positive needs fields; negative must have none')
    return Evidence(gold, frozenset(raw_fields), target, group, parse_claim(item, q.scope))


def panel(value, records):
    result, evidence, registry = [], {}, {}
    expected = {'id', 'scope', 'lang', 'gold_record_id', 'gold_fields', 'target_record_id', 'group', 'scores'}
    pairs = {}
    claims = set()
    for item in rows(value, 'queries'):
        need(expected <= item.keys() and item.keys() <= expected | {'claim'}, 'invalid query fields')
        qid = identity(item['id'], 'query identity')
        need(qid not in evidence, 'duplicate query identity')
        lang = item['lang']
        need(lang in ('ru', 'en'), 'query language must be ru or en')
        scope = identity(item['scope'], 'query scope', SCOPE)
        raw = item['scores']
        need(isinstance(raw, list) and len(raw) <= 2 * TOP_K and len(raw) % 2 == 0, 'invalid candidate score rows')
        scores = []; seen = {}
        for row in raw:
            need(isinstance(row, dict) and set(row) == {'record_id', 'field', 'entailment', 'neutral', 'contradiction', 'sha256'}, 'invalid span score fields')
            rid = identity(row['record_id'], 'score record identity')
            need(rid in records and records[rid].scope == scope, 'missing or foreign score record')
            field = row['field']
            need(field in FIELDS, 'invalid span field')
            need(field not in seen.setdefault(rid, set()), 'duplicate record/field score')
            seen[rid].add(field)
            e = probability(row['entailment'], 'entailment')
            n = probability(row['neutral'], 'neutral')
            c = probability(row['contradiction'], 'contradiction')
            need(abs(math.fsum((e, n, c)) - 1.0) <= PROB_SUM_TOLERANCE, 'NLI probabilities do not sum to one')
            sha = identity(row['sha256'], 'span SHA256', HEX64)
            need(registry.setdefault((rid, field), sha) == sha, 'span SHA differs across query evidence')
            scores.append(SpanScore(rid, field, e, n, c, sha))
        need(len(seen) <= TOP_K and all(fields == set(FIELDS) for fields in seen.values()),
             'each candidate record needs exactly both committed fields')
        q = Query(qid, lang, scope, tuple(sorted(scores, key=lambda s: (s.record_id, FIELDS.index(s.field)))))
        label = parse_evidence(item, records, q)
        if label.claim_fingerprint is not None:
            need(label.claim_fingerprint not in claims, 'duplicate exact scoped claim')
            claims.add(label.claim_fingerprint)
        pairs.setdefault(label.group, []).append((q, label))
        result.append(q); evidence[qid] = label
    for members in pairs.values():
        need(len(members) == 2 and sum(label.is_positive for _, label in members) == 1,
             'every group needs exactly one positive and one negative')
        a, b = members
        need(a[0].scope == b[0].scope and a[1].target_record_id == b[1].target_record_id,
             'paired queries differ in scope or target')
    return Panel(tuple(sorted(result, key=lambda q: q.id)), evidence, registry)


def span_registry_rows(spans):
    return [{'record_id': rid, 'field': field, 'sha256': sha}
            for (rid, field), sha in sorted(spans.items())]


def panel_hash(data):
    return digest([(q.id, q.lang, q.scope,
                    [(s.record_id, s.field, s.entailment, s.neutral, s.contradiction, s.sha256) for s in q.scores],
                    data.evidence[q.id].gold_record_id, sorted(data.evidence[q.id].gold_fields),
                    data.evidence[q.id].target_record_id, data.evidence[q.id].group,
                    data.evidence[q.id].claim_fingerprint) for q in data.queries])


@dataclass(frozen=True)
class RecordRank:
    best: SpanScore
    field_tie: bool


def rank(q):
    candidates = {}
    for s in q.scores:
        candidates.setdefault(s.record_id, []).append(s)
    ranked = []
    for fields in candidates.values():
        ordered = sorted(fields, key=lambda s: (-s.entailment, FIELDS.index(s.field)))
        ranked.append(RecordRank(ordered[0], ordered[0].entailment == ordered[1].entailment))
    return tuple(sorted(ranked, key=lambda r: (-r.best.entailment, r.best.record_id)))


def choose(ranked, entail_min, contra_max, minimum_margin):
    if not ranked:
        return None, {'reason': 'no_candidates', 'top_entailment': None, 'top_neutral': None,
                      'top_contradiction': None, 'record_margin': None, 'record_tie': False, 'field_tie': False}
    top = ranked[0]
    s = top.best
    gap = s.entailment - ranked[1].best.entailment if len(ranked) > 1 else None
    conf = {'top_entailment': s.entailment, 'top_neutral': s.neutral, 'top_contradiction': s.contradiction,
            'record_margin': gap, 'record_tie': gap == 0.0, 'field_tie': top.field_tie}
    # Diagnostic tie order is stable, but an exact tie has no unique safe
    # descriptor. Do not select by contradiction or fall back to another row.
    if top.field_tie or gap == 0.0:
        return None, {**conf, 'reason': 'exact_tie'}
    if s.entailment <= max(s.neutral, s.contradiction):
        return None, {**conf, 'reason': 'entailment_not_dominant'}
    if s.entailment < entail_min:
        return None, {**conf, 'reason': 'below_entailment'}
    if s.contradiction > contra_max:
        return None, {**conf, 'reason': 'above_contradiction'}
    if gap is not None and gap < minimum_margin:
        return None, {**conf, 'reason': 'below_record_margin'}
    return s.descriptor(), {**conf, 'reason': 'accepted'}


def ratio(n, d):
    return n / d if d else None


def groups(data):
    return {'overall': data.queries, 'ru': [q for q in data.queries if q.lang == 'ru'],
            'en': [q for q in data.queries if q.lang == 'en']}


def raw_diagnostics(data, ranks):
    output = {}
    for subset, queries in groups(data).items():
        rows = []
        for q in queries:
            label = data.evidence[q.id]
            ranked = ranks[q.id]
            candidate = {r.best.record_id: r for r in ranked}
            available_gold = candidate.get(label.gold_record_id)
            top = ranked[0] if ranked else None
            record_tie = bool(top and len(ranked) > 1 and top.best.entailment == ranked[1].best.entailment)
            top_record_exact = label.is_positive and bool(top and top.best.record_id == label.gold_record_id)
            top_field_exact = top_record_exact and top.best.field in label.gold_fields
            gold_field_exact = label.is_positive and bool(available_gold and available_gold.best.field in label.gold_fields)
            rows.append({'positive': label.is_positive, 'candidate_count': len(candidate),
                         'gold_retrieved': bool(available_gold), 'target_retrieved': label.target_record_id in candidate,
                         'has_candidates': bool(top), 'raw_top_record_exact': top_record_exact,
                         'raw_top_field_exact': top_field_exact, 'raw_record_tie': record_tie,
                         'raw_top_field_tie': bool(top and top.field_tie),
                         'raw_gold_oracle_field_exact': gold_field_exact,
                         'raw_gold_oracle_field_tie': bool(available_gold and available_gold.field_tie)})
        positives = [r for r in rows if r['positive']]; negatives = [r for r in rows if not r['positive']]
        gold_retrieved = sum(r['gold_retrieved'] for r in positives)
        record_hits = sum(r['raw_top_record_exact'] for r in positives)
        exact_hits = sum(r['raw_top_field_exact'] for r in positives)
        oracle_field_hits = sum(r['raw_gold_oracle_field_exact'] for r in positives)
        output[subset] = {
            'queries': len(rows), 'positive_queries': len(positives), 'negative_queries': len(negatives),
            'candidate_records_total': sum(r['candidate_count'] for r in rows),
            'e5_gold_in_candidates': gold_retrieved, 'e5_candidate_recall': ratio(gold_retrieved, len(positives)),
            'negative_target_in_candidates': sum(r['target_retrieved'] for r in negatives),
            'negative_target_candidate_recall': ratio(sum(r['target_retrieved'] for r in negatives), len(negatives)),
            'nli_raw_top_record_exact_hits': record_hits, 'nli_raw_top_record_accuracy': ratio(record_hits, len(positives)),
            'nli_raw_top_record_accuracy_given_gold_candidate': ratio(record_hits, gold_retrieved),
            'nli_raw_top_record_and_field_exact_hits': exact_hits,
            'nli_raw_top_record_and_field_accuracy': ratio(exact_hits, len(positives)),
            'nli_raw_top_field_accuracy_given_top_gold_record': ratio(exact_hits, record_hits),
            'nli_raw_oracle_gold_record_field_exact_hits': oracle_field_hits,
            'nli_raw_oracle_gold_record_field_accuracy': ratio(oracle_field_hits, gold_retrieved),
            'nli_raw_gold_record_field_ties': sum(r['raw_gold_oracle_field_tie'] for r in positives),
            'nli_raw_record_ties': sum(r['raw_record_tie'] for r in rows),
            'nli_raw_top_field_ties': sum(r['raw_top_field_tie'] for r in rows),
            'negative_queries_with_raw_candidates': sum(r['has_candidates'] for r in negatives),
            'raw_rank_is_diagnostic_not_acceptance': True,
        }
    return output


def pair_metrics(decisions):
    by_group = {}
    for decision in decisions:
        by_group.setdefault(decision['group'], []).append(decision)
    pairs = []
    for group, rows in sorted(by_group.items()):
        pos = next(row for row in rows if row['is_positive'])
        neg = next(row for row in rows if not row['is_positive'])
        pairs.append({'group': group, 'scope': pos['scope'], 'target_record_id': pos['target_record_id'],
                      'lang': pos['lang'] if pos['lang'] == neg['lang'] else 'mixed',
                      'positive_id': pos['id'], 'negative_id': neg['id'],
                      'positive_correct': pos['correct'], 'positive_abstained': not pos['accepted'],
                      'negative_abstained': not neg['accepted'], 'negative_false_accept': neg['accepted'],
                      'positive_wrong_accept': pos['accepted'] and not pos['correct'],
                      'pair_correct': pos['correct'] and not neg['accepted']})
    def aggregate(group):
        return {'groups': len(group), 'both_correct_groups': sum(row['pair_correct'] for row in group),
                'both_correct_rate': ratio(sum(row['pair_correct'] for row in group), len(group)),
                'both_abstained_groups': sum(row['positive_abstained'] and row['negative_abstained'] for row in group),
                'wrong_positive_groups': sum(row['positive_wrong_accept'] for row in group),
                'negative_false_accept_groups': sum(row['negative_false_accept'] for row in group)}
    return {'overall': aggregate(pairs), **{lang: aggregate([row for row in pairs if row['lang'] == lang])
                                          for lang in ('ru', 'en', 'mixed')}, 'groups': pairs}


def measure(data, records, ranks, entail_min, contra_max, margin, details=False):
    decisions = []
    for q in data.queries:
        label = data.evidence[q.id]
        chosen, conf = choose(ranks[q.id], entail_min, contra_max, margin)
        accepted = chosen is not None
        exact_record = accepted and chosen['record_id'] == label.gold_record_id
        exact_field = exact_record and chosen['field'] in label.gold_fields
        foreign = accepted and records[chosen['record_id']].scope != q.scope
        decisions.append({'id': q.id, 'lang': q.lang, 'scope': q.scope, 'group': label.group,
                          'target_record_id': label.target_record_id, 'is_positive': label.is_positive,
                          'gold_record_id': label.gold_record_id, 'gold_fields': sorted(label.gold_fields),
                          'chosen': chosen, 'accepted': accepted, 'exact_record': exact_record,
                          'correct': exact_field and not foreign, 'foreign': foreign, 'confidence': conf})

    def aggregate(group):
        positive = [d for d in group if d['is_positive']]
        negative = [d for d in group if not d['is_positive']]
        hits = sum(d['correct'] for d in positive)
        record_hits = sum(d['exact_record'] for d in positive)
        wrong_record = sum(d['accepted'] and not d['exact_record'] for d in positive)
        wrong_field = sum(d['exact_record'] and not d['correct'] for d in positive)
        wrong = sum(d['accepted'] and not d['correct'] for d in positive)
        false_accepts = sum(d['accepted'] for d in negative)
        foreign = sum(d['foreign'] for d in group)
        reasons = {}
        for d in group:
            reason = d['confidence']['reason']
            reasons[reason] = reasons.get(reason, 0) + 1
        return {'queries': len(group), 'positive_queries': len(positive), 'negative_queries': len(negative),
                'correct_positive_accepts': hits, 'correct_positive_rate': ratio(hits, len(positive)),
                'correct_record_positive_accepts': record_hits,
                'correct_field_given_correct_record': ratio(hits, record_hits),
                'wrong_positive_accepts': wrong, 'wrong_record_positive_accepts': wrong_record,
                'wrong_field_positive_accepts': wrong_field,
                'positive_abstained': sum(not d['accepted'] for d in positive),
                'negative_false_accepts': false_accepts, 'negative_abstained': len(negative) - false_accepts,
                'negative_abstention': ratio(len(negative) - false_accepts, len(negative)),
                'foreign_scope_accepts': foreign, 'decision_reasons': reasons,
                'safe': bool(positive and negative and wrong == false_accepts == foreign == 0)}
    report = {'overall': aggregate(decisions),
              'ru': aggregate([d for d in decisions if d['lang'] == 'ru']),
              'en': aggregate([d for d in decisions if d['lang'] == 'en'])}
    if details:
        report['decisions'] = decisions
        report['paired_group_metrics'] = pair_metrics(decisions)
    return report


def grid():
    return tuple((e, c, m) for e in ENTAIL_MINIMUMS for c in CONTRADICTION_MAXIMUMS for m in MARGINS)


def calibrate(records, data, source_sha, calibration_input_sha256=None):
    identity(source_sha, 'source SHA', SOURCE_SHA)
    if calibration_input_sha256 is not None:
        identity(calibration_input_sha256, 'calibration input SHA', HEX64)
    need(any(x.is_positive for x in data.evidence.values()) and any(not x.is_positive for x in data.evidence.values()),
         'calibration needs positive and negative witnesses')
    ranks = {q.id: rank(q) for q in data.queries}
    evaluated, feasible, best = [], 0, None
    for entail, contra, margin in grid():
        report = measure(data, records, ranks, entail, contra, margin)
        overall = report['overall']
        ok = overall['safe'] and overall['correct_positive_accepts'] > 0
        item = {'minimum_entailment': entail, 'maximum_contradiction': contra, 'minimum_record_margin': margin,
                'feasible': ok, 'correct_positive_accepts': overall['correct_positive_accepts'],
                'wrong_positive_accepts': overall['wrong_positive_accepts'],
                'negative_false_accepts': overall['negative_false_accepts'],
                'foreign_scope_accepts': overall['foreign_scope_accepts']}
        evaluated.append(item)
        if ok:
            feasible += 1
            key = (item['correct_positive_accepts'], entail, -contra, margin)
            if best is None or key > best[0]: best = (key, item)
    audit = {'grid_evaluations': len(evaluated), 'feasible_configurations': feasible,
             'grid_definition_sha256': digest(grid()), 'grid_sha256': digest(evaluated),
             'grid_report': evaluated, 'raw_diagnostics': raw_diagnostics(data, ranks)}
    if best is None:
        return None, {'status': 'no_feasible_config', 'shadow_only': True, **audit}
    selected = best[1]
    entail, contra, margin = (selected['minimum_entailment'], selected['maximum_contradiction'],
                              selected['minimum_record_margin'])
    report = measure(data, records, ranks, entail, contra, margin, details=True)
    config = {
        'schema': SCHEMA, 'source_sha': source_sha, 'evaluator_sha256': evaluator_hash(),
        'catalogue_sha256': catalogue_hash(records), 'calibration_sha256': panel_hash(data),
        'calibration_input_sha256': calibration_input_sha256 or panel_hash(data),
        'calibration_ids': [q.id for q in data.queries],
        'calibration_groups': sorted({x.group for x in data.evidence.values()}),
        'calibration_claim_fingerprints': sorted({x.claim_fingerprint for x in data.evidence.values() if x.claim_fingerprint}),
        'calibration_span_registry': span_registry_rows(data.spans),
        'minimum_entailment': entail, 'maximum_contradiction': contra, 'minimum_record_margin': margin,
        'grid_evaluations': len(evaluated), 'feasible_configurations': feasible,
        'grid_definition_sha256': audit['grid_definition_sha256'], 'grid_sha256': audit['grid_sha256'],
        'positive_queries': report['overall']['positive_queries'], 'negative_queries': report['overall']['negative_queries'],
        'correct_positive_accepts': report['overall']['correct_positive_accepts'],
        'wrong_positive_accepts': 0, 'negative_false_accepts': 0, 'foreign_scope_accepts': 0,
        'selection_rule': SELECTION_RULE, 'probability_sum_tolerance': PROB_SUM_TOLERANCE,
    }
    config['config_sha256'] = digest(config)
    return config, {'status': 'frozen', 'shadow_only': True, 'config': config, 'calibration': report, **audit}


def validate_config(config, records, source_sha):
    identity(source_sha, 'source SHA', SOURCE_SHA)
    need(isinstance(config, dict) and config.get('schema') == SCHEMA, 'invalid frozen schema')
    expected_keys = {'schema', 'source_sha', 'evaluator_sha256', 'catalogue_sha256', 'calibration_sha256',
                     'calibration_input_sha256', 'calibration_ids', 'calibration_groups', 'calibration_claim_fingerprints',
                     'calibration_span_registry', 'minimum_entailment', 'maximum_contradiction', 'minimum_record_margin',
                     'grid_evaluations', 'feasible_configurations', 'grid_definition_sha256', 'grid_sha256',
                     'positive_queries', 'negative_queries', 'correct_positive_accepts', 'wrong_positive_accepts',
                     'negative_false_accepts', 'foreign_scope_accepts', 'selection_rule', 'probability_sum_tolerance',
                     'config_sha256'}
    need(set(config) == expected_keys, 'invalid frozen fields')
    checksum = config['config_sha256']
    need(isinstance(checksum, str) and HEX64.fullmatch(checksum) and checksum == digest({k: v for k, v in config.items() if k != 'config_sha256'}), 'frozen checksum mismatch')
    need(config['source_sha'] == source_sha and config['catalogue_sha256'] == catalogue_hash(records) and
         config['evaluator_sha256'] == evaluator_hash(), 'frozen source/catalogue/evaluator mismatch')
    need(probability(config['minimum_entailment'], 'frozen entailment') in ENTAIL_MINIMUMS and
         probability(config['maximum_contradiction'], 'frozen contradiction') in CONTRADICTION_MAXIMUMS and
         probability(config['minimum_record_margin'], 'frozen margin') in MARGINS, 'frozen choice outside grid')
    need(type(config['grid_evaluations']) is int and config['grid_evaluations'] == len(grid()) and
         config['grid_definition_sha256'] == digest(grid()) and type(config['feasible_configurations']) is int and
         0 < config['feasible_configurations'] <= len(grid()), 'invalid frozen grid evidence')
    for key in ('calibration_sha256', 'calibration_input_sha256', 'grid_sha256'):
        identity(config[key], key, HEX64)
    for key in ('positive_queries', 'negative_queries', 'correct_positive_accepts'):
        need(type(config[key]) is int and config[key] > 0, 'frozen config lacks witnessed calibration evidence')
    need(config['correct_positive_accepts'] <= config['positive_queries'] == config['negative_queries'], 'invalid frozen paired evidence counts')
    for key in ('wrong_positive_accepts', 'negative_false_accepts', 'foreign_scope_accepts'):
        need(type(config[key]) is int and config[key] == 0, 'frozen config lacks calibration safety')
    need(config['selection_rule'] == SELECTION_RULE and config['probability_sum_tolerance'] == PROB_SUM_TOLERANCE,
         'frozen selection or probability policy differs')
    for key, length, pattern in [('calibration_ids', config['positive_queries']*2, IDENTITY),
                                 ('calibration_groups', config['positive_queries'], IDENTITY)]:
        values = config[key]
        need(isinstance(values, list) and 0 < len(values) <= MAX_ROWS and len(values) == length, f'invalid frozen {key}')
        for value in values: identity(value, key, pattern)
        need(values == sorted(set(values)), f'noncanonical or duplicate {key}')
    claims = config['calibration_claim_fingerprints']
    need(isinstance(claims, list) and len(claims) <= len(config['calibration_ids']), 'invalid frozen claim fingerprints')
    for claim in claims: identity(claim, 'claim fingerprint', HEX64)
    need(claims == sorted(set(claims)), 'noncanonical frozen claims')
    raw_spans = config['calibration_span_registry']; spans = {}
    need(isinstance(raw_spans, list) and 0 < len(raw_spans) <= 2 * len(records), 'invalid frozen span registry')
    for row in raw_spans:
        need(isinstance(row, dict) and set(row) == {'record_id', 'field', 'sha256'}, 'invalid frozen span row')
        rid = identity(row['record_id'], 'frozen record identity')
        field = row['field']
        need(rid in records and field in FIELDS and (rid, field) not in spans, 'invalid frozen span identity')
        spans[(rid, field)] = identity(row['sha256'], 'frozen span SHA', HEX64)
    need(raw_spans == span_registry_rows(spans) and all((rid, field) in spans for rid, _ in spans for field in FIELDS),
         'noncanonical or incomplete frozen span registry')
    return spans


def evaluate_frozen(records, data, config, source_sha):
    cal_spans = validate_config(config, records, source_sha)
    need(not ({q.id for q in data.queries} & set(config['calibration_ids'])), 'calibration/final ID overlap')
    need(not ({x.group for x in data.evidence.values()} & set(config['calibration_groups'])), 'calibration/final group overlap')
    need(not ({x.claim_fingerprint for x in data.evidence.values() if x.claim_fingerprint} & set(config['calibration_claim_fingerprints'])),
         'calibration/final exact claim overlap')
    need(all(cal_spans[key] == sha for key, sha in data.spans.items() if key in cal_spans), 'calibration/final span SHA mismatch')
    ranks = {q.id: rank(q) for q in data.queries}
    report = measure(data, records, ranks, config['minimum_entailment'], config['maximum_contradiction'],
                     config['minimum_record_margin'], details=True)
    overall = report['overall']
    safe = overall['safe']
    enough = overall['correct_positive_accepts'] * 2 >= overall['positive_queries'] > 0
    gate = safe and enough
    return {'status': 'shadow_gate_pass' if gate else 'shadow_gate_failed', 'shadow_only': True,
            'config_sha256': config['config_sha256'], 'final_sha256': panel_hash(data),
            'gate': {'pass': gate, 'zero_wrong_positive_negative_foreign_accepts': safe,
                     'minimum_correct_positive_rate': .5, 'correct_positive_rate': overall['correct_positive_rate'],
                     'at_least_half_positive_correct': enough},
            'final': report, 'raw_diagnostics': raw_diagnostics(data, ranks)}


def write_exclusive(path, value):
    with open(path, 'x', encoding='utf-8') as stream:
        json.dump(value, stream, indent=2, sort_keys=True, allow_nan=False)
        stream.write('\n'); stream.flush(); os.fsync(stream.fileno())


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest='command', required=True)
    commands.add_parser('self-test')
    for name in ('calibrate', 'evaluate'):
        sub = commands.add_parser(name)
        sub.add_argument('--catalogue', required=True)
        sub.add_argument('--panel', required=True)
        sub.add_argument('--source-sha', required=True)
        sub.add_argument('--out-config' if name == 'calibrate' else '--config', required=True)
    args = parser.parse_args(argv)
    if args.command == 'self-test':
        result = unittest.TextTestRunner(verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
        return 0 if result.wasSuccessful() else 1
    try:
        records = catalogue(read_json(args.catalogue))
        if args.command == 'evaluate':
            config = read_json(args.config)
            # Refuse stale source/selector before opening any final panel.
            validate_config(config, records, args.source_sha)
        panel_value = read_json(args.panel)
        data = panel(panel_value, records)
        if args.command == 'calibrate':
            config, report = calibrate(records, data, args.source_sha, digest(panel_value))
            if config is not None:
                write_exclusive(args.out_config, config)
        else:
            report = evaluate_frozen(records, data, config, args.source_sha)
            report['final_input_sha256'] = digest(panel_value)
        print(json.dumps(report, ensure_ascii=False, sort_keys=True, allow_nan=False))
        return 2 if report['status'] == 'no_feasible_config' else 0
    except (ValueError, TypeError, KeyError, OSError, UnicodeError) as error:
        print(f'shadow evaluation refused: {error}', file=sys.stderr)
        return 2


class Tests(unittest.TestCase):
    SOURCE = 'a' * 64

    def records(self):
        return catalogue([{'id': 'a', 'topic': 'same', 'scope': 'bridge'},
                          {'id': 'b', 'topic': 'same', 'scope': 'bridge'},
                          {'id': 'c', 'topic': 'other', 'scope': 'bridge'},
                          {'id': 'foreign', 'topic': 'same', 'scope': 'mcp'}])

    def score(self, rid, field, entail, neutral=None, contra=None, sha=None):
        if contra is None: contra = 0.0
        if neutral is None: neutral = 1.0 - entail - contra
        return {'record_id': rid, 'field': field, 'entailment': entail, 'neutral': neutral,
                'contradiction': contra, 'sha256': sha or hashlib.sha256(f'{rid}:{field}'.encode()).hexdigest()}

    def candidate(self, rid, e1, e2):
        return [self.score(rid, 'statement', e1), self.score(rid, 'rationale', e2)]

    def row(self, qid, group, target, positive, scores, lang='ru', scope='bridge', fields=None, **extra):
        return {'id': qid, 'scope': scope, 'lang': lang, 'group': group,
                'gold_record_id': target if positive else None, 'gold_fields': (fields or ['statement']) if positive else [],
                'target_record_id': target, 'scores': scores, **extra}

    def pair(self, group, target, pos_scores, neg_scores, lang='ru', fields=None):
        return [self.row(group+'-pos', group, target, True, pos_scores, lang, fields=fields),
                self.row(group+'-neg', group, target, False, neg_scores, lang)]

    def calibration(self):
        rec = self.records()
        rows = (self.pair('cal1', 'b', self.candidate('b', .995, .3)+self.candidate('a', .7, .4),
                          self.candidate('b', .8, .2)+self.candidate('a', .7, .4)) +
                self.pair('cal2', 'c', self.candidate('c', .2, .99), self.candidate('c', .3, .2), 'en', ['rationale']))
        data = panel(rows, rec)
        config, report = calibrate(rec, data, self.SOURCE, 'b'*64)
        return rec, data, config, report

    def test_exact_record_field_and_no_sibling_pool(self):
        rec = self.records()
        scores = self.candidate('a', .99, .2)+self.candidate('b', .91, .8)
        data = panel(self.pair('test', 'b', scores, self.candidate('b', .2, .3)), rec)
        ranks = {q.id: rank(q) for q in data.queries}
        pos = ranks['test-pos']
        self.assertEqual(len(pos), 2)  # Topic siblings remain independent records.
        chosen, conf = choose(pos, .85, .05, .0)
        self.assertEqual(chosen, self.score_descriptor('a', 'statement'))
        report = measure(data, rec, ranks, .85, .05, 0, details=True)
        self.assertEqual(report['overall']['wrong_record_positive_accepts'], 1)
        self.assertFalse(report['overall']['safe'])
        diag = raw_diagnostics(data, ranks)['overall']
        self.assertEqual(diag['e5_candidate_recall'], 1)
        self.assertEqual(diag['nli_raw_top_record_exact_hits'], 0)
        self.assertEqual(diag['nli_raw_oracle_gold_record_field_accuracy'], 1)
        data2 = panel(self.pair('test', 'b', self.candidate('b', .2, .99), self.candidate('b', .2, .3)), rec)
        report2 = measure(data2, rec, {q.id: rank(q) for q in data2.queries}, .85, .05, 0, details=True)
        self.assertEqual(report2['overall']['wrong_field_positive_accepts'], 1)
        self.assertEqual(report2['overall']['correct_record_positive_accepts'], 1)
        self.assertEqual(report2['overall']['correct_field_given_correct_record'], 0)

    def score_descriptor(self, rid, field):
        row = self.score(rid, field, .6)
        return {key: row[key] for key in ('record_id', 'field', 'sha256')}

    def test_ties_dominance_threshold_and_no_fallback(self):
        rec = self.records()
        neg = self.candidate('b', .2, .3)
        cases = [
            (self.candidate('b', .91, .91), .5, .25, 0, 'exact_tie'),
            (self.candidate('a', .91, .20)+self.candidate('b', .91, .30), .5, .25, 0, 'exact_tie'),
            (self.candidate('b', .5, .2), .5, .25, 0, 'entailment_not_dominant'),
            (self.candidate('b', .7, .2), .85, .25, 0, 'below_entailment'),
            ([self.score('b', 'statement', .77, .01, .22), self.score('b', 'rationale', .75, .2, .05)], .5, .15, 0, 'above_contradiction'),
            (self.candidate('b', .93, .2)+self.candidate('a', .91, .3), .5, .25, .05, 'below_record_margin'),
            ([], .5, .25, 0, 'no_candidates'),
        ]
        for scores, e, c, m, expected in cases:
            with self.subTest(expected=expected):
                data = panel(self.pair('test', 'b', scores, neg), rec)
                ranked = rank(next(q for q in data.queries if q.id == 'test-pos'))
                chosen, conf = choose(ranked, e, c, m)
                self.assertIsNone(chosen); self.assertEqual(conf['reason'], expected)
        # Single-record evidence needs no invented runner-up margin.
        one = panel(self.pair('one', 'b', [self.score('b','statement',.85,.10,.05), self.score('b','rationale',.3)], neg), rec)
        selected, confidence = choose(rank(next(q for q in one.queries if q.id == 'one-pos')), .85, .05, .10)
        self.assertEqual(selected, self.score_descriptor('b', 'statement'))
        self.assertIsNone(confidence['record_margin'])

    def test_candidate_recall_absent_gold_and_negative_target(self):
        rec = self.records()
        rows = self.pair('x', 'b', self.candidate('a', .2, .1), [])
        data = panel(rows, rec)
        ranks = {q.id: rank(q) for q in data.queries}
        raw = raw_diagnostics(data, ranks)['overall']
        self.assertEqual(raw['e5_candidate_recall'], 0)
        self.assertEqual(raw['negative_target_candidate_recall'], 0)
        self.assertIsNone(raw['nli_raw_top_field_accuracy_given_top_gold_record'])
        self.assertIsNone(raw['nli_raw_oracle_gold_record_field_accuracy'])
        report = measure(data, rec, ranks, .5, .25, 0, details=True)
        self.assertEqual(report['overall']['positive_abstained'], 1)
        self.assertEqual(report['paired_group_metrics']['overall']['both_abstained_groups'], 1)
        self.assertEqual(report['overall']['negative_abstention'], 1)

    def test_malformed_scores_identity_and_pair_rejected(self):
        import copy
        rec = self.records()
        good = self.pair('x', 'b', self.candidate('b', .8, .2), self.candidate('b', .2, .3))
        def invalid(change):
            rows = copy.deepcopy(good); change(rows)
            self.assertRaises((ValueError,TypeError), panel, rows, rec)
        for value in (float('nan'), float('inf'), -1, 1.01, True, '0.5'):
            invalid(lambda a, value=value: a[0]['scores'][0].update(entailment=value))
        invalid(lambda a:a[0]['scores'][0].update(neutral=.1))  # sum=.9
        invalid(lambda a:a[0]['scores'][0].update(sha256='x'*64))
        invalid(lambda a:a[0]['scores'][0].update(sha256='A'*64))
        invalid(lambda a:a[0]['scores'][0].update(field='combined'))
        invalid(lambda a:a[0]['scores'][0].update(sha256='a'*64))  # valid format, conflicting same span
        invalid(lambda a:a[0]['scores'][0].update(record_id='foreign'))
        invalid(lambda a:a[0]['scores'][0].update(record_id='unknown'))
        invalid(lambda a:a[0]['scores'].pop())
        invalid(lambda a:a[0]['scores'].extend(a[0]['scores']))
        invalid(lambda a:a[0]['scores'][0].update(field='rationale'))
        invalid(lambda a:a[1].update(id=a[0]['id']))
        invalid(lambda a:a[0].update(gold_record_id='a'))
        invalid(lambda a:a[0].update(gold_fields=[]))
        invalid(lambda a:a[0].update(gold_fields=['statement','statement']))
        invalid(lambda a:a[1].update(gold_fields=['statement']))
        invalid(lambda a:a[1].update(target_record_id='a'))
        invalid(lambda a:a[1].update(group='different'))
        invalid(lambda a:a[1].update(gold_record_id='b',gold_fields=['statement']))
        invalid(lambda a:a[0].update(lang='de'))
        invalid(lambda a:a.pop())
        invalid(lambda a:a.append({**a[1], 'id':'extra'}))
        invalid(lambda a:a[0].update(claim='   '))
        invalid(lambda a:[r.update(claim='Одинаковый текст') for r in a])
        many = catalogue([{'id': str(i), 'topic':'same', 'scope':'bridge'} for i in range(6)])
        scores = [s for i in range(6) for s in self.candidate(str(i), .3, .2)]
        self.assertRaises(ValueError, panel, self.pair('many','0',scores,[]), many)
        self.assertRaises(ValueError, json.loads, '{"id":"a","id":"b"}', object_pairs_hook=unique_keys)
        self.assertRaises(ValueError, catalogue, [{'id':'x','topic':'same','scope':'bridge'}]*2)
        # Tiny softmax serialization drift within declared tolerance remains valid.
        valid = copy.deepcopy(good); valid[0]['scores'][0]['neutral'] += .00001
        self.assertIsNotNone(panel(valid, rec))

    def test_calibration_fixed_grid_and_heldout_half_gate(self):
        rec, data, config, report = self.calibration()
        self.assertEqual(report['grid_evaluations'], 45)
        self.assertEqual(config['minimum_entailment'], .98)
        self.assertEqual(config['maximum_contradiction'], .05)
        self.assertEqual(config['minimum_record_margin'], .1)
        self.assertEqual(config['calibration_input_sha256'], 'b'*64)
        self.assertEqual(report['calibration']['overall']['correct_positive_accepts'], 2)
        self.assertEqual(report['calibration']['paired_group_metrics']['overall']['both_correct_groups'], 2)
        validate_config(config, rec, self.SOURCE)
        rows = (self.pair('final1', 'b', self.candidate('b', .991, .3)+self.candidate('a', .7,.4),
                          self.candidate('b', .79, .2)) + self.pair('final2','c',[],[], 'en', ['rationale']))
        fresh = panel(rows, rec)
        result = evaluate_frozen(rec, fresh, config, self.SOURCE)
        self.assertTrue(result['shadow_only']); self.assertTrue(result['gate']['pass'])
        self.assertEqual(result['gate']['correct_positive_rate'], .5)
        self.assertEqual(result['raw_diagnostics']['overall']['e5_candidate_recall'], .5)
        self.assertEqual(result['final']['paired_group_metrics']['overall']['both_correct_rate'], .5)
        self.assertEqual(result['final']['ru']['correct_positive_accepts'], 1)
        self.assertEqual(result['final']['en']['positive_abstained'], 1)
        pos = next(d for d in result['final']['decisions'] if d['id']=='final1-pos')
        self.assertEqual(pos['chosen'], self.score_descriptor('b','statement'))
        # Same group and target, but accept a non-gold field in new negative or positive.
        bad = self.pair('f3','b',self.candidate('b',.2,.991),self.candidate('b',.99,.2))
        result = evaluate_frozen(rec,panel(bad,rec),config,self.SOURCE)
        self.assertFalse(result['gate']['pass'])
        self.assertEqual(result['final']['overall']['wrong_field_positive_accepts'],1)
        self.assertEqual(result['final']['overall']['negative_false_accepts'],1)
        abstain = self.pair('f4','c',[],[])
        result = evaluate_frozen(rec,panel(abstain,rec),config,self.SOURCE)
        self.assertTrue(result['final']['overall']['safe'])
        self.assertFalse(result['gate']['pass'])

    def test_no_feasible_zero_correct_or_unsafe(self):
        rec = self.records(); wrong = self.candidate('a', .999,.2)
        data = panel(self.pair('x','b',wrong,self.candidate('b',.1,.2)),rec)
        config, report = calibrate(rec,data,self.SOURCE)
        self.assertIsNone(config); self.assertEqual(report['feasible_configurations'],0)
        high = self.candidate('b',.999,.2)
        data = panel(self.pair('x','b',high,high),rec)
        config, report = calibrate(rec,data,self.SOURCE)
        self.assertIsNone(config); self.assertEqual(report['status'],'no_feasible_config')

    def test_freeze_source_catalogue_group_id_claim_span_overlap(self):
        import copy
        import tempfile
        rec, data, config, _ = self.calibration()
        self.assertRaises(ValueError, validate_config,config,rec,'c'*64)
        changed_rec = dict(rec); changed_rec['a'] = Record('a','different','bridge')
        self.assertRaises(ValueError, validate_config,config,changed_rec,self.SOURCE)
        wrong=dict(config); wrong['minimum_entailment']=.95
        self.assertRaises(ValueError,validate_config,wrong,rec,self.SOURCE)
        wrong=dict(config); wrong['minimum_entailment']=.4
        wrong['config_sha256']=digest({k:v for k,v in wrong.items() if k!='config_sha256'})
        self.assertRaises(ValueError,validate_config,wrong,rec,self.SOURCE)
        self.assertRaisesRegex(ValueError,'ID overlap',evaluate_frozen,rec,data,config,self.SOURCE)
        rows = self.pair('cal1','b',self.candidate('b',.99,.2),[])
        rows[0]['id']='new-positive'; rows[1]['id']='new-negative'
        self.assertRaisesRegex(ValueError,'group overlap',evaluate_frozen,rec,panel(rows,rec),config,self.SOURCE)
        rows = self.pair('new','b',self.candidate('b',.99,.2),[])
        rows[0]['scores'][0]['sha256']='f'*64
        self.assertRaisesRegex(ValueError,'span SHA mismatch',evaluate_frozen,rec,panel(rows,rec),config,self.SOURCE)
        cla = self.pair('claim-cal','b',self.candidate('b',.99,.2),[])
        cla[0]['claim']='  Точный  пример '; cla[1]['claim']='Другой пример'
        cc,_=calibrate(rec,panel(cla,rec),self.SOURCE)
        ff = self.pair('claim-final','b',self.candidate('b',.99,.2),[])
        ff[0]['claim']='ТОЧНЫЙ пример'; ff[1]['claim']='Еще один пример'
        self.assertRaisesRegex(ValueError,'claim overlap',evaluate_frozen,rec,panel(ff,rec),cc,self.SOURCE)
        with tempfile.TemporaryDirectory(prefix='zxc-span-test-') as tmp:
            path=Path(tmp)/'frozen.json'; write_exclusive(path,config)
            self.assertEqual(read_json(path),config)
            self.assertRaises(FileExistsError,write_exclusive,path,config)
            self.assertEqual(read_json(path),config)


if __name__ == '__main__':
    sys.exit(main())
