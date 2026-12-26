#!/usr/bin/env python3
"""Model-free, exact-scope cross-encoder retrieval shadow evaluation.

Catalogue [{id,topic,scope}]. Panel [{id,lang,scope,gold:[record_id],
 scores:[{id,e5:-1..1,cross:0..1}], contrast_groups?:{id:kind}}].
Known foreign scores are validated and discarded. All scoped records must
be present once. Optional labels may be separate. Gold and contrast groups
are evaluation evidence only: neither can change candidate or rank decisions.
This script makes no runtime/product authorization or promotion decision.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
import os
import re
import sys
import unittest
from dataclasses import dataclass
from pathlib import Path

MAX_ROWS = 4096
MAX_FILE_BYTES = 64 * 1024 * 1024
TOP_K = 5
POLICIES = ('e5_top5', 'all_scope')
MINIMUMS = (.50, .65, .80, .90, .95, .98, .99, .995)
MARGINS = (.00, .02, .05, .10)
BASELINE = {'mode': 'frozen_original_e5', 'minimum_score': .82, 'minimum_margin': .01,
            'policy': 'distinct_topic_top2'}
CONTRAST_GROUPS = ('sibling', 'wrong', 'unsupported')
SCHEMA = 'reflexcore.cross-shadow-calibration.v1'
SELECTION_RULE = 'zero_wrong_positive_negative_foreign_accepts_min_one_exact_then_max_exact_simpler_pool_higher_minimum_margin'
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


def number(value, low, high, label):
    need(type(value) in (float, int), f'invalid {label}: expected number')
    try:
        result = float(value)
    except (ValueError, OverflowError):
        raise ValueError(f'invalid {label}: nonfinite') from None
    need(math.isfinite(result) and low <= result <= high, f'invalid {label}: out of bounds')
    return 0.0 if result == 0 else result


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
class Score:
    id: str
    e5: float
    cross: float


@dataclass(frozen=True)
class Query:
    id: str
    lang: str
    scope: str
    # Scoped score rows only, canonical order. No labels or query text.
    scores: tuple[Score, ...]


@dataclass(frozen=True)
class Label:
    gold: frozenset[str]
    # Explicit optional contrast annotations only, sorted and immutable.
    contrast: tuple[tuple[str, str], ...]
    has_contrast: bool


LABEL_FIELDS = {'gold', 'expected_record_ids', 'expected_topic', 'negative', 'contrast_groups'}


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


def alias(item, primary, other):
    need(primary in item or other in item, f'missing {primary}')
    if primary in item and other in item:
        need(item[primary] == item[other], f'conflicting {primary} aliases')
    return item[primary] if primary in item else item[other]


def parse_label(item, records, query):
    gold = alias(item, 'gold', 'expected_record_ids')
    need(isinstance(gold, list) and len(gold) <= len(query.scores), 'invalid gold list')
    ids = tuple(identity(rid, 'gold ID') for rid in gold)
    need(len(ids) == len(set(ids)), 'duplicate gold record')
    for rid in ids:
        need(rid in records and records[rid].scope == query.scope, 'missing or foreign gold record')
    if 'negative' in item:
        need(type(item['negative']) is bool and item['negative'] == (not ids), 'negative disagrees with gold')
    topics = {records[rid].topic for rid in ids}
    if 'expected_topic' in item:
        value = item['expected_topic']
        if ids:
            need(identity(value, 'expected topic') in topics, 'expected topic disagrees with gold')
        else:
            need(value is None or value == '', 'negative has expected topic')
    metadata = item.get('contrast_groups', {})
    need(isinstance(metadata, dict) and len(metadata) <= len(query.scores), 'invalid contrast groups')
    contrast = []
    for rid, kind in metadata.items():
        identity(rid, 'contrast record ID')
        need(rid in records and records[rid].scope == query.scope and rid not in ids,
             'contrast refers to missing, foreign, or gold record')
        need(kind in CONTRAST_GROUPS, 'unknown contrast class')
        if kind == 'sibling':
            need(bool(ids) and records[rid].topic in topics, 'sibling contradicts gold topic')
        if kind == 'wrong' and ids:
            need(records[rid].topic not in topics, 'wrong-topic label contradicts gold topic')
        contrast.append((rid, kind))
    return Label(frozenset(ids), tuple(sorted(contrast)), 'contrast_groups' in item)


def panel(value, records, labels_value=None):
    queries, labels = [], {}
    scoped_ids = {}
    for record in records.values():
        scoped_ids.setdefault(record.scope, set()).add(record.id)
    separate = None
    if labels_value is not None:
        separate = {}
        for item in rows(labels_value, 'labels'):
            need(set(item) <= {'id'} | LABEL_FIELDS, 'invalid separate label fields')
            qid = identity(item.get('id'), 'label identity')
            need(qid not in separate, 'duplicate separate label')
            separate[qid] = item
    # Bound total score rows, including discarded foreign rows. No unbounded
    # Cartesian input from a malformed score panel is needed in this study.
    score_row_budget = 2_000_000
    contrast_pair_budget = 2_000_000
    for item in rows(value, 'queries'):
        need(set(item) <= {'id', 'lang', 'language', 'scope', 'scores'} | LABEL_FIELDS, 'invalid query fields')
        qid = identity(item.get('id'), 'query identity')
        need(qid not in labels, 'duplicate query identity')
        lang = alias(item, 'lang', 'language')
        need(lang in ('ru', 'en'), 'query language must be ru or en')
        scope = identity(item.get('scope'), 'query scope', SCOPE)
        raw = item.get('scores')
        need(isinstance(raw, list) and len(raw) <= len(records), 'invalid score rows')
        score_row_budget -= len(raw)
        need(score_row_budget >= 0, 'score panel exceeds row budget')
        seen, scores = set(), []
        for row in raw:
            need(isinstance(row, dict) and set(row) == {'id', 'e5', 'cross'}, 'invalid score fields')
            rid = identity(row['id'], 'score record identity')
            need(rid in records, 'score for unknown record')
            need(rid not in seen, 'duplicate record score')
            seen.add(rid)
            parsed = Score(rid, number(row['e5'], -1, 1, 'E5 cosine'),
                           number(row['cross'], 0, 1, 'cross sigmoid'))
            if records[rid].scope == scope:
                scores.append(parsed)
        need({score.id for score in scores} == scoped_ids.get(scope, set()), 'missing scoped record scores')
        query = Query(qid, lang, scope, tuple(sorted(scores, key=lambda score: score.id)))
        if separate is not None:
            need(not (LABEL_FIELDS & item.keys()), 'inline and separate labels conflict')
            need(qid in separate, 'missing separate label')
            label_item = separate[qid]
        else:
            label_item = item
        label = parse_label(label_item, records, query)
        contrast_pair_budget -= len(label.gold) * len(label.contrast)
        need(contrast_pair_budget >= 0, 'contrast panel exceeds pair budget')
        labels[qid] = label
        queries.append(query)
    if separate is not None:
        need(set(labels) == set(separate), 'foreign separate label')
    return tuple(sorted(queries, key=lambda q: q.id)), labels


def raw_rank(scores, field):
    return tuple(sorted(scores, key=lambda score: (-getattr(score, field), score.id)))


def candidates(query, policy):
    if policy == POLICIES[0]:
        return raw_rank(query.scores, 'e5')[:TOP_K]
    need(policy == POLICIES[1], 'invalid candidate policy')
    return query.scores


def rerank(pool):
    return raw_rank(pool, 'cross')


def select(ranked, minimum, margin):
    if not ranked:
        return None, {'top_score': None, 'margin': None, 'reason': 'no_scope_candidates'}
    score = ranked[0].cross
    gap = score - ranked[1].cross if len(ranked) > 1 else None
    confidence = {'top_score': score, 'margin': gap}
    if score < minimum:
        return None, {**confidence, 'reason': 'below_minimum'}
    if gap is not None and gap < margin:
        return None, {**confidence, 'reason': 'below_margin'}
    return ranked[0].id, {**confidence, 'reason': 'accepted'}


def ratio(n, d):
    return n / d if d else None


def groups(queries):
    return {'overall': queries, 'ru': [q for q in queries if q.lang == 'ru'],
            'en': [q for q in queries if q.lang == 'en']}


def coverage(queries, labels, records, retriever):
    """Independent exact record and topic measures: not selector safety."""
    result = {}
    for name, group in groups(queries).items():
        positives = [q for q in group if labels[q.id].gold]
        negatives = [q for q in group if not labels[q.id].gold]
        gold_count = sum(len(labels[q.id].gold) for q in positives)
        topics = {q.id: {records[rid].topic for rid in labels[q.id].gold} for q in positives}
        topic_count = sum(len(topics[q.id]) for q in positives)
        ids_hits = id_queries = topic_hits = topic_queries = foreign_queries = 0
        for q in group:
            found = set(retriever(q))
            foreign_queries += any(records[rid].scope != q.scope for rid in found)
            if not labels[q.id].gold:
                continue
            found_topics = {records[rid].topic for rid in found}
            ih = len(found & labels[q.id].gold); th = len(found_topics & topics[q.id])
            ids_hits += ih; id_queries += ih > 0; topic_hits += th; topic_queries += th > 0
        result[name] = {
            'positive_queries': len(positives), 'negative_queries': len(negatives),
            'gold_records': gold_count, 'exact_record_hits': ids_hits,
            'exact_record_recall': ratio(ids_hits, gold_count),
            'exact_hit_queries': id_queries, 'exact_hit_rate': ratio(id_queries, len(positives)),
            'gold_topics': topic_count, 'topic_hits': topic_hits,
            'topic_recall': ratio(topic_hits, topic_count), 'topic_hit_queries': topic_queries,
            'topic_hit_rate': ratio(topic_queries, len(positives)),
            'negative_queries_with_raw_candidates': sum(bool(retriever(q)) for q in negatives),
            'foreign_scope_queries': foreign_queries,
        }
    return result


def raw_diagnostics(queries, labels, records):
    def per_rank(ranks):
        return {f'top{k}': coverage(queries, labels, records, lambda q: [s.id for s in ranks[q.id][:k]])
                for k in (1, TOP_K)}
    raw_e5 = {q.id: raw_rank(q.scores, 'e5') for q in queries}
    return {
        'e5': per_rank(raw_e5),
        'cross_e5_top5': per_rank({q.id: rerank(candidates(q, POLICIES[0])) for q in queries}),
        'cross_all_scope': per_rank({q.id: rerank(candidates(q, POLICIES[1])) for q in queries}),
    }


def measure(queries, labels, records, ranks, minimum, margin, details=False):
    decisions = []
    for q in queries:
        chosen, confidence = select(ranks[q.id], minimum, margin)
        gold = labels[q.id].gold
        accepted = chosen is not None
        topic_match = accepted and records[chosen].topic in {records[rid].topic for rid in gold}
        decisions.append({
            'id': q.id, 'lang': q.lang, 'scope': q.scope, 'gold': sorted(gold), 'chosen': chosen,
            'exact': accepted and chosen in gold, 'accepted': accepted, 'topic_match': topic_match,
            'foreign': accepted and records[chosen].scope != q.scope, 'confidence': confidence,
        })

    def aggregate(group):
        positive = [d for d in group if d['gold']]
        negative = [d for d in group if not d['gold']]
        hits = sum(d['exact'] for d in positive)
        wrong = sum(d['accepted'] and not d['exact'] for d in positive)
        negative_accepts = sum(d['accepted'] for d in negative)
        foreign = sum(d['foreign'] for d in group)
        return {
            'queries': len(group), 'positive_queries': len(positive), 'negative_queries': len(negative),
            'gold_records': sum(len(d['gold']) for d in positive),
            'exact_hits': hits, 'exact_hit_rate': ratio(hits, len(positive)),
            'exact_record_recall': ratio(hits, sum(len(d['gold']) for d in positive)),
            'wrong_positive_accepts': wrong,
            'wrong_topic_accepts': sum(d['accepted'] and not d['topic_match'] for d in positive),
            'wrong_sibling_accepts': sum(d['accepted'] and d['topic_match'] and not d['exact'] for d in positive),
            'positive_abstained': sum(not d['accepted'] for d in positive),
            'negative_false_accepts': negative_accepts, 'negative_abstained': len(negative) - negative_accepts,
            'negative_abstention': ratio(len(negative) - negative_accepts, len(negative)),
            'foreign_scope_accepts': foreign,
            'safe': len(positive) > 0 and len(negative) > 0 and wrong == negative_accepts == foreign == 0,
        }

    report = {'overall': aggregate(decisions),
              'ru': aggregate([d for d in decisions if d['lang'] == 'ru']),
              'en': aggregate([d for d in decisions if d['lang'] == 'en'])}
    if details:
        report['decisions'] = decisions
    return report


def baseline_diagnostic(queries, labels, records):
    def retrieve(q):
        best = {}
        for score in raw_rank(q.scores, 'e5'):
            topic = records[score.id].topic
            if topic not in best:
                best[topic] = score
        ranked = sorted(best.values(), key=lambda s: (-s.e5, records[s.id].topic, s.id))
        if not ranked or ranked[0].e5 < BASELINE['minimum_score']:
            return []
        if len(ranked) > 1 and ranked[0].e5 - ranked[1].e5 < BASELINE['minimum_margin']:
            return []
        return [s.id for s in ranked[:2] if s.e5 >= BASELINE['minimum_score']]
    report = coverage(queries, labels, records, retrieve)
    for key, values in report.items():
        values['negative_false_accepts'] = values.pop('negative_queries_with_raw_candidates')
        positive = [q for q in groups(queries)[key] if labels[q.id].gold]
        values['wrong_positive_queries_without_exact'] = sum(bool(retrieve(q)) and not (set(retrieve(q)) & labels[q.id].gold)
                                                              for q in positive)
        values['wrong_records_in_positive_results'] = sum(len(set(retrieve(q)) - labels[q.id].gold) for q in positive)
    return {'rule': dict(BASELINE), **report}


def contrast_diagnostic(queries, labels):
    """Gold-vs-annotated-negative pairs, macro-unadjusted pair counts.

    Optional explicit annotation classes only. No metadata => null. Negative
    queries have no gold pairs; their annotated score counts/means are
    reported separately. This diagnostic never participates in calibration.
    """
    if not any(labels[q.id].has_contrast for q in queries):
        return None
    output = {}
    for name, group in groups(queries).items():
        subset = {}
        for kind in CONTRAST_GROUPS:
            comparisons = {'e5': [], 'cross': []}
            negative_scores = {'e5': [], 'cross': []}
            annotated_queries = 0
            for q in group:
                label = labels[q.id]
                negatives = [rid for rid, cls in label.contrast if cls == kind]
                if negatives:
                    annotated_queries += 1
                values = {s.id: s for s in q.scores}
                for rid in negatives:
                    for field in ('e5', 'cross'):
                        if label.gold:
                            comparisons[field].extend(getattr(values[gid], field) - getattr(values[rid], field)
                                                      for gid in sorted(label.gold))
                        else:
                            negative_scores[field].append(getattr(values[rid], field))
            result = {'annotated_queries': annotated_queries}
            for field in ('e5', 'cross'):
                diff, neg = comparisons[field], negative_scores[field]
                result[field] = {'pairs': len(diff), 'gold_wins': sum(x > 0 for x in diff),
                                 'ties': sum(x == 0 for x in diff), 'gold_losses': sum(x < 0 for x in diff),
                                 'mean_gold_minus_contrast': ratio(math.fsum(diff), len(diff)),
                                 'negative_query_annotated_scores': len(neg),
                                 'negative_query_mean_score': ratio(math.fsum(neg), len(neg))}
            subset[kind] = result
        output[name] = {'queries_with_metadata': sum(labels[q.id].has_contrast for q in group), 'groups': subset}
    return output


def query_fingerprint(q):
    return digest((q.scope, [(s.id, s.e5, s.cross) for s in q.scores]))


def fingerprints(queries):
    # An empty unknown scope has no model-input scores to compare. Query IDs
    # still cannot overlap. Nonempty exact scoped scores cannot be reused.
    return sorted({query_fingerprint(q) for q in queries if q.scores})


def panel_hash(queries, labels):
    return digest([(q.id, q.lang, query_fingerprint(q), sorted(labels[q.id].gold),
                    labels[q.id].contrast, labels[q.id].has_contrast) for q in queries])


def grid():
    return tuple((policy, minimum, margin) for policy in POLICIES
                 for minimum in MINIMUMS for margin in MARGINS)


def calibrate(records, queries, labels, source_sha, calibration_input_sha256=None):
    identity(source_sha, 'source SHA', SOURCE_SHA)
    need(any(labels[q.id].gold for q in queries) and any(not labels[q.id].gold for q in queries), 'calibration must contain positives and negatives')
    if calibration_input_sha256 is not None:
        identity(calibration_input_sha256, 'calibration input SHA', HEX64)
    candidate_pools = {policy: {q.id: candidates(q, policy) for q in queries} for policy in POLICIES}
    ranked = {policy: {qid: rerank(pool) for qid, pool in pools.items()} for policy, pools in candidate_pools.items()}
    evaluated, feasible, best = [], 0, None
    for policy, minimum, margin in grid():
        report = measure(queries, labels, records, ranked[policy], minimum, margin)
        overall = report['overall']
        ok = overall['safe'] and overall['exact_hits'] > 0
        key = (overall['exact_hits'], -POLICIES.index(policy), minimum, margin)
        item = {'candidate_policy': policy, 'minimum_score': minimum, 'minimum_margin': margin,
                'feasible': ok, 'exact_hits': overall['exact_hits'], 'ru_exact_hits': report['ru']['exact_hits'],
                'negative_false_accepts': overall['negative_false_accepts'],
                'wrong_positive_accepts': overall['wrong_positive_accepts'],
                'foreign_scope_accepts': overall['foreign_scope_accepts']}
        evaluated.append(item)
        if ok:
            feasible += 1
            if best is None or key > best[0]: best = (key, item)
    audit = {'grid_evaluations': len(evaluated), 'feasible_configurations': feasible,
             'grid_definition_sha256': digest(grid()), 'grid_sha256': digest(evaluated),
             'grid_report': evaluated, 'raw_diagnostics': raw_diagnostics(queries, labels, records),
             'contrast_diagnostic': contrast_diagnostic(queries, labels),
             'existing_e5_diagnostic': baseline_diagnostic(queries, labels, records)}
    if best is None:
        return None, {'status': 'no_feasible_config', 'shadow_only': True, **audit}
    selected = best[1]
    policy, minimum, margin = (selected['candidate_policy'], selected['minimum_score'], selected['minimum_margin'])
    report = measure(queries, labels, records, ranked[policy], minimum, margin, details=True)
    config = {
        'schema': SCHEMA, 'source_sha': source_sha, 'evaluator_sha256': evaluator_hash(),
        'catalogue_sha256': catalogue_hash(records), 'calibration_sha256': panel_hash(queries, labels),
        'calibration_input_sha256': calibration_input_sha256 or panel_hash(queries, labels),
        'calibration_ids': [q.id for q in queries], 'calibration_score_fingerprints': fingerprints(queries),
        'baseline': dict(BASELINE), 'candidate_policy': policy, 'minimum_score': minimum, 'minimum_margin': margin,
        'grid_evaluations': len(evaluated), 'feasible_configurations': feasible,
        'grid_definition_sha256': audit['grid_definition_sha256'], 'grid_sha256': audit['grid_sha256'],
        'positive_queries': report['overall']['positive_queries'], 'negative_queries': report['overall']['negative_queries'],
        'exact_hits': report['overall']['exact_hits'], 'wrong_positive_accepts': 0, 'negative_false_accepts': 0,
        'foreign_scope_accepts': 0, 'selection_rule': SELECTION_RULE,
    }
    config['config_sha256'] = digest(config)
    return config, {'status': 'frozen', 'shadow_only': True, 'config': config, 'calibration': report,
                    'candidate_coverage': coverage(queries, labels, records, lambda q: [s.id for s in candidate_pools[policy][q.id]]),
                    **audit}


def validate_config(config, records, source_sha):
    identity(source_sha, 'source SHA', SOURCE_SHA)
    need(isinstance(config, dict) and config.get('schema') == SCHEMA, 'invalid frozen schema')
    expected_keys = {'schema', 'source_sha', 'evaluator_sha256', 'catalogue_sha256', 'calibration_sha256',
                     'calibration_input_sha256', 'calibration_ids', 'calibration_score_fingerprints', 'baseline',
                     'candidate_policy', 'minimum_score', 'minimum_margin', 'grid_evaluations', 'feasible_configurations',
                     'grid_definition_sha256', 'grid_sha256', 'positive_queries', 'negative_queries', 'exact_hits',
                     'wrong_positive_accepts', 'negative_false_accepts', 'foreign_scope_accepts', 'selection_rule', 'config_sha256'}
    need(set(config) == expected_keys, 'invalid frozen fields')
    checksum = config['config_sha256']
    need(isinstance(checksum, str) and HEX64.fullmatch(checksum) and checksum == digest({k: v for k, v in config.items() if k != 'config_sha256'}), 'frozen checksum mismatch')
    need(config['source_sha'] == source_sha and config['catalogue_sha256'] == catalogue_hash(records) and
         config['evaluator_sha256'] == evaluator_hash(), 'frozen source/catalogue/evaluator mismatch')
    need(config['candidate_policy'] in POLICIES and number(config['minimum_score'], 0, 1, 'frozen minimum') in MINIMUMS and
         number(config['minimum_margin'], 0, 1, 'frozen margin') in MARGINS, 'frozen choice outside grid')
    need(type(config['grid_evaluations']) is int and config['grid_evaluations'] == len(grid()) and
         config['grid_definition_sha256'] == digest(grid()) and
         type(config['feasible_configurations']) is int and 0 < config['feasible_configurations'] <= len(grid()), 'invalid frozen grid evidence')
    for key in ('calibration_sha256', 'calibration_input_sha256', 'grid_sha256'):
        identity(config[key], key, HEX64)
    for key in ('positive_queries', 'negative_queries', 'exact_hits'):
        need(type(config[key]) is int and config[key] > 0, 'frozen config lacks witnessed calibration evidence')
    need(config['exact_hits'] <= config['positive_queries'], 'invalid frozen calibration exact hits')
    for key in ('wrong_positive_accepts', 'negative_false_accepts', 'foreign_scope_accepts'):
        need(type(config[key]) is int and config[key] == 0, 'frozen config lacks calibration safety')
    need(config['baseline'] == BASELINE and config['selection_rule'] == SELECTION_RULE, 'frozen baseline or selection differs')
    ids = config['calibration_ids']; fps = config['calibration_score_fingerprints']
    need(isinstance(ids, list) and 0 < len(ids) <= MAX_ROWS and len(ids) == config['positive_queries'] + config['negative_queries'], 'invalid frozen calibration IDs')
    for qid in ids: identity(qid, 'calibration ID')
    need(ids == sorted(set(ids)), 'duplicate or noncanonical frozen IDs')
    need(isinstance(fps, list) and 0 < len(fps) <= len(ids) and all(isinstance(x, str) and HEX64.fullmatch(x) for x in fps), 'invalid frozen score fingerprints')
    need(fps == sorted(set(fps)), 'duplicate or noncanonical frozen score fingerprints')


def evaluate_frozen(records, queries, labels, config, source_sha):
    validate_config(config, records, source_sha)
    need(not ({q.id for q in queries} & set(config['calibration_ids'])), 'calibration/final ID overlap')
    need(not (set(fingerprints(queries)) & set(config['calibration_score_fingerprints'])), 'calibration/final nonempty score overlap')
    pools = {q.id: candidates(q, config['candidate_policy']) for q in queries}
    ranks = {q.id: rerank(pools[q.id]) for q in queries}
    report = measure(queries, labels, records, ranks, config['minimum_score'], config['minimum_margin'], details=True)
    baseline = baseline_diagnostic(queries, labels, records)
    improvements = {key: report[key]['exact_hits'] - baseline[key]['exact_hit_queries'] for key in ('overall', 'ru', 'en')}
    safe = report['overall']['safe']
    gate = safe and improvements['overall'] > 0
    return {'status': 'shadow_gate_pass' if gate else 'shadow_gate_failed', 'shadow_only': True,
            'config_sha256': config['config_sha256'], 'final_sha256': panel_hash(queries, labels),
            'gate': {'pass': gate, 'zero_negative_wrong_and_foreign_accepts_with_both_classes': safe,
                     'coverage_improvement': improvements['overall'] > 0,
                     'exact_hit_query_delta': improvements['overall'], 'exact_hit_query_delta_by_language': improvements},
            'final': report, 'existing_e5_diagnostic': baseline,
            'raw_diagnostics': raw_diagnostics(queries, labels, records),
            'contrast_diagnostic': contrast_diagnostic(queries, labels),
            'candidate_coverage': coverage(queries, labels, records, lambda q: [s.id for s in pools[q.id]])}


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
        sub.add_argument('--labels')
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
        labels_value = read_json(args.labels) if args.labels else None
        queries, labels = panel(panel_value, records, labels_value)
        if args.command == 'calibrate':
            config, report = calibrate(records, queries, labels, args.source_sha, digest([panel_value, labels_value]))
            if config is not None:
                write_exclusive(args.out_config, config)
        else:
            report = evaluate_frozen(records, queries, labels, config, args.source_sha)
            report['final_input_sha256'] = digest([panel_value, labels_value])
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

    def q(self, qid, gold, values, lang='ru', scope='bridge', **metadata):
        return {'id': qid, 'lang': lang, 'scope': scope, 'gold': gold,
                'scores': [{'id': rid, 'e5': e5, 'cross': cross} for rid, e5, cross in values],
                **metadata}

    def calibration(self):
        rec = self.records()
        rows = [self.q('ru', ['b'], [('a', .91, .65), ('b', .89, .998), ('c', .80, .2)]),
                self.q('en', ['c'], [('a', .75, .3), ('b', .7, .4), ('c', .9, .999)], 'en'),
                self.q('negative', [], [('a', .52, .78), ('b', .51, .5), ('c', .4, .45)]),
                self.q('empty-cal', [], [], scope='unknown')]
        queries, labels = panel(rows, rec)
        config, report = calibrate(rec, queries, labels, self.SOURCE, 'b' * 64)
        return rec, queries, labels, config, report

    def test_scoped_record_ranking_baseline_and_ties(self):
        rec = self.records()
        data = [('a', .91, .80), ('b', .89, .95), ('c', .85, .3), ('foreign', 1, 1)]
        q, labels = panel([self.q('x', ['b'], data)], rec)
        self.assertEqual({s.id for s in candidates(q[0], POLICIES[1])}, {'a', 'b', 'c'})
        self.assertEqual(select(rerank(candidates(q[0], POLICIES[0])), .80, .05)[0], 'b')
        raw = raw_diagnostics(q, labels, rec)
        self.assertEqual(raw['e5']['top1']['overall']['exact_hit_rate'], 0)
        self.assertEqual(raw['e5']['top1']['overall']['topic_hit_rate'], 1)
        self.assertEqual(raw['e5']['top5']['overall']['exact_hit_rate'], 1)
        self.assertEqual(raw['cross_all_scope']['top1']['overall']['exact_hit_rate'], 1)
        baseline = baseline_diagnostic(q, labels, rec)['overall']
        self.assertEqual(baseline['exact_hit_rate'], 0)  # E5 discarded the sibling, not cross.
        self.assertEqual(baseline['wrong_records_in_positive_results'], 2)
        ranked = rerank((Score('b', .95, .9), Score('a', .1, .9)))
        self.assertEqual(select(ranked, .90, 0)[0], 'a')
        self.assertIsNone(select(ranked, .90, .02)[0])
        self.assertEqual(select((Score('a', .1, .5),), .5, .1)[0], 'a')
        self.assertIsNone(select((), .5, 0)[0])
        self.assertEqual(select((Score('a', .1, .499),), .5, 0)[1]['reason'], 'below_minimum')
        wrong = measure(q, labels, rec, {'x': ranked}, .90, 0)['overall']
        self.assertEqual(wrong['wrong_sibling_accepts'], 1)
        self.assertFalse(wrong['safe'])

    def test_all_scope_candidate_rescues_e5_top5_miss(self):
        rec = catalogue([{'id': str(i), 'topic': 'same', 'scope': 'bridge'} for i in range(8)])
        positive = [(str(i), .95 - i*.02, .10 if i != 7 else .999) for i in range(8)]
        negative = [(str(i), .55 - i*.02, .12 if i != 7 else .75) for i in range(8)]
        queries, labels = panel([self.q('positive', ['7'], positive), self.q('negative', [], negative)], rec)
        q = next(q for q in queries if q.id == 'positive')
        self.assertEqual([x.id for x in candidates(q, POLICIES[0])], ['0', '1', '2', '3', '4'])
        self.assertEqual({x.id for x in candidates(q, POLICIES[1])}, {str(i) for i in range(8)})
        config, report = calibrate(rec, queries, labels, self.SOURCE)
        self.assertEqual(config['candidate_policy'], 'all_scope')
        self.assertEqual(config['minimum_score'], .995)
        self.assertEqual(config['minimum_margin'], .1)
        self.assertEqual(report['raw_diagnostics']['cross_e5_top5']['top1']['overall']['exact_hit_rate'], 0)
        self.assertEqual(report['raw_diagnostics']['cross_all_scope']['top1']['overall']['exact_hit_rate'], 1)
        self.assertEqual(report['grid_evaluations'], 64)

    def test_malformed_nonfinite_duplicate_foreign_and_missing_refused(self):
        rec = self.records()
        good = [('a', .9, .8), ('b', .8, .8), ('c', .7, .7)]
        for invalid in [(float('nan'), .8), (float('inf'), .8), (-1.1, .8), (1.1, .8),
                        (.9, float('nan')), (.9, float('-inf')), (.9, 1.1), (.9, -.1), (True, .8), (.9, False)]:
            with self.subTest(invalid=invalid):
                bad = [('a', *invalid), *good[1:]]
                self.assertRaises(ValueError, panel, [self.q('x', ['a'], bad)], rec)
        self.assertRaises(ValueError, panel, [self.q('x', ['a'], good[:2])], rec)
        self.assertRaises(ValueError, panel, [self.q('x', ['a'], good + [good[0]])], rec)
        self.assertRaises(ValueError, panel, [self.q('x', ['foreign'], good)], rec)
        self.assertRaises(ValueError, panel, [self.q('x', [], good, scope='bridge;command')], rec)
        self.assertRaises(ValueError, panel, [self.q('x', ['a'], good), self.q('x', ['a'], good)], rec)
        self.assertRaises(ValueError, panel, [self.q('x', ['a'], good + [('missing', .9, .9)])], rec)
        self.assertRaises(ValueError, panel, [self.q('x', [], good + [('foreign', .9, 1.1)])], rec)
        self.assertRaises(ValueError, catalogue, [{'id': 'x', 'topic': 'same', 'scope': 'bridge'}]*2)
        self.assertRaises(ValueError, panel, [], rec)
        self.assertRaises(ValueError, panel, [self.q('x', ['a', 'a'], good)], rec)
        q, labels = panel([self.q('foreign-negative', [], good, scope='unlisted')], rec)
        self.assertEqual(candidates(q[0], POLICIES[1]), ())
        result = measure(q, labels, rec, {q[0].id: ()}, .5, 0)['overall']
        self.assertEqual(result['negative_abstention'], 1)
        self.assertEqual(result['foreign_scope_accepts'], 0)
        # JSON duplicate names cannot silently shadow a field.
        self.assertRaises(ValueError, json.loads, '{"id":"a","id":"b"}', object_pairs_hook=unique_keys)

    def test_optional_contrast_only_metadata_groups(self):
        rec = self.records()
        vals = [('a', .91, .65), ('b', .89, .95), ('c', .88, .2)]
        positive = self.q('x', ['b'], vals, contrast_groups={'a': 'sibling', 'c': 'wrong'})
        negative = self.q('n', [], vals, contrast_groups={'b': 'unsupported'})
        queries, labels = panel([positive, negative], rec)
        result = contrast_diagnostic(queries, labels)['overall']['groups']
        self.assertEqual(result['sibling']['e5']['gold_losses'], 1)
        self.assertEqual(result['sibling']['cross']['gold_wins'], 1)
        self.assertEqual(result['wrong']['cross']['gold_wins'], 1)
        self.assertAlmostEqual(result['sibling']['cross']['mean_gold_minus_contrast'], .3)
        self.assertEqual(result['unsupported']['cross']['pairs'], 0)
        self.assertEqual(result['unsupported']['cross']['negative_query_annotated_scores'], 1)
        self.assertEqual(result['unsupported']['cross']['negative_query_mean_score'], .95)
        queries2, labels2 = panel([self.q('x', ['b'], vals), self.q('n', [], vals)], rec)
        self.assertIsNone(contrast_diagnostic(queries2, labels2))
        self.assertEqual(queries, queries2)  # No annotations can flow into rank selection.
        self.assertNotEqual(panel_hash(queries, labels), panel_hash(queries2, labels2))
        for wrong in [{'a':'wrong'}, {'b':'sibling'}, {'c':'sibling'}, {'foreign':'unsupported'}, {'a':'arbitrary'}]:
            self.assertRaises(ValueError, panel, [self.q('x', ['b'], vals, contrast_groups=wrong)], rec)
        unlabeled = dict(positive); unlabeled.pop('gold'); unlabeled.pop('contrast_groups')
        sq, sl = panel([unlabeled], rec, [{'id': 'x', 'gold': ['b'], 'contrast_groups': {'a': 'sibling', 'c': 'wrong'}}])
        self.assertEqual(sl['x'], labels['x'])
        self.assertRaises(ValueError, panel, [positive], rec, [{'id': 'x', 'gold': ['b']}])

    def test_safe_freeze_simpler_pool_and_final_gate(self):
        rec, queries, labels, config, report = self.calibration()
        self.assertIsNotNone(config)
        self.assertEqual(config['candidate_policy'], 'e5_top5')  # Both pools tie by exact hits.
        self.assertEqual(config['minimum_score'], .995)
        self.assertEqual(config['minimum_margin'], .1)
        self.assertEqual(config['calibration_input_sha256'], 'b' * 64)
        self.assertEqual(report['grid_evaluations'], 64)
        self.assertTrue(report['calibration']['overall']['safe'])
        self.assertEqual(report['calibration']['overall']['exact_hits'], 2)
        validate_config(config, rec, self.SOURCE)
        final = self.q('new', ['b'], [('a', .90, .64), ('b', .88, .997), ('c', .79, .19)])
        final_neg = self.q('new-neg', [], [('a', .51, .77), ('b', .50, .51), ('c', .41, .46)], 'en')
        # Unknown scopes contain no score evidence, so two empty scopes may
        # abstain in both splits with distinct IDs.
        empty = self.q('empty-final', [], [], scope='unknown')
        fq, fl = panel([final, final_neg, empty], rec)
        result = evaluate_frozen(rec, fq, fl, config, self.SOURCE)
        self.assertTrue(result['gate']['pass'])
        self.assertEqual(result['gate']['exact_hit_query_delta'], 1)
        self.assertEqual(result['gate']['exact_hit_query_delta_by_language']['ru'], 1)
        self.assertTrue(result['shadow_only'])
        bad = self.q('new-neg', [], [('a', .51, .999), ('b', .50, .51), ('c', .41, .46)], 'en')
        q, l = panel([final, bad], rec)
        failure = evaluate_frozen(rec, q, l, config, self.SOURCE)
        self.assertFalse(failure['gate']['pass'])
        self.assertEqual(failure['final']['overall']['negative_false_accepts'], 1)
        wrong = self.q('new', ['b'], [('a', .91, .999), ('b', .88, .77), ('c', .79, .19)])
        q, l = panel([wrong, final_neg], rec)
        failure = evaluate_frozen(rec, q, l, config, self.SOURCE)
        self.assertEqual(failure['final']['overall']['wrong_positive_accepts'], 1)
        self.assertFalse(failure['gate']['pass'])
        no_gain = self.q('new', ['b'], [('a', .80, .64), ('b', .95, .997), ('c', .79, .19)])
        q, l = panel([no_gain, final_neg], rec)
        failure = evaluate_frozen(rec, q, l, config, self.SOURCE)
        self.assertTrue(failure['final']['overall']['safe'])
        self.assertFalse(failure['gate']['pass'])
        self.assertEqual(failure['gate']['exact_hit_query_delta'], 0)
        q, l = panel([final], rec)
        self.assertFalse(evaluate_frozen(rec, q, l, config, self.SOURCE)['gate']['pass'])

    def test_no_feasible_requires_exact_positive_and_both_labels(self):
        rec = self.records()
        vals = [('a', .9, .80), ('b', .85, .7), ('c', .6, .3)]
        q, l = panel([self.q('positive', ['b'], vals), self.q('neg', [], vals)], rec)
        config, report = calibrate(rec, q, l, self.SOURCE)
        self.assertIsNone(config)
        self.assertEqual(report['feasible_configurations'], 0)
        self.assertEqual(report['status'], 'no_feasible_config')
        q, l = panel([self.q('positive', ['b'], vals)], rec)
        self.assertRaises(ValueError, calibrate, rec, q, l, self.SOURCE)

    def test_frozen_config_tamper_source_catalogue_overlap_and_exclusive_write(self):
        import tempfile
        rec, queries, labels, config, _ = self.calibration()
        self.assertRaises(ValueError, validate_config, config, rec, 'c' * 64)
        changed_rec = dict(rec); changed_rec['a'] = Record('a', 'different', 'bridge')
        self.assertRaises(ValueError, validate_config, config, changed_rec, self.SOURCE)
        wrong = dict(config); wrong['minimum_score'] = .98
        self.assertRaises(ValueError, validate_config, wrong, rec, self.SOURCE)
        wrong = dict(config); wrong['minimum_score'] = .42
        wrong['config_sha256'] = digest({k: v for k, v in wrong.items() if k != 'config_sha256'})
        self.assertRaises(ValueError, validate_config, wrong, rec, self.SOURCE)
        wrong = dict(config); wrong['baseline'] = {**BASELINE, 'minimum_score': .90}
        wrong['config_sha256'] = digest({k: v for k, v in wrong.items() if k != 'config_sha256'})
        self.assertRaises(ValueError, validate_config, wrong, rec, self.SOURCE)
        self.assertRaisesRegex(ValueError, 'ID overlap', evaluate_frozen, rec, queries, labels, config, self.SOURCE)
        sourceq = next(q for q in queries if q.id == 'ru')
        copied = self.q('renamed', ['b'], [(s.id, s.e5, s.cross) for s in sourceq.scores])
        fq, fl = panel([copied], rec)
        self.assertRaisesRegex(ValueError, 'score overlap', evaluate_frozen, rec, fq, fl, config, self.SOURCE)
        with tempfile.TemporaryDirectory(prefix='zxc-cross-test-') as tmp:
            path = Path(tmp) / 'frozen.json'
            write_exclusive(path, config)
            self.assertEqual(read_json(path), config)
            self.assertRaises(FileExistsError, write_exclusive, path, config)
            self.assertEqual(read_json(path), config)


if __name__ == '__main__':
    sys.exit(main())
