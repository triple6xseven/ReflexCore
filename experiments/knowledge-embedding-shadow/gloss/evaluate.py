#!/usr/bin/env python3
"""Model-free, scoped record-level E5 original/gloss + lexical shadow study.

Catalogue [{id,topic,scope}]. Panel [{id,lang,scope,gold:[record_id,...],
scores:[{id,original:-1..1,gloss:-1..1,lexical:0..1},...]}]. Every record
in the query's scope must have an exact score row. Known foreign rows may
be supplied, are validated, and are never ranked. Gold is evaluation-only.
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
POLICIES = ('original_top5', 'union_original_gloss_top5')
GLOSS_WEIGHTS = (0.0, 0.5, 1.0)
LEXICAL_WEIGHTS = (0.0, 0.1, 0.2, 0.3)
MINIMUMS = tuple(i / 100 for i in range(65, 96))
MARGINS = (0.0, 0.01, 0.02, 0.03)
SCHEMA = 'reflexcore.gloss-shadow-calibration.v1'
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
    original: float
    gloss: float
    lexical: float


@dataclass(frozen=True)
class Query:
    id: str
    lang: str
    scope: str
    # Scoped score rows only, canonical order. No gold or query text.
    scores: tuple[Score, ...]


@dataclass(frozen=True)
class Ranking:
    id: str
    score: float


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


def parse_gold(item, records, query):
    gold = alias(item, 'gold', 'expected_record_ids')
    need(isinstance(gold, list) and len(gold) <= len(records), 'invalid gold list')
    ids = tuple(identity(rid, 'gold ID') for rid in gold)
    need(len(ids) == len(set(ids)), 'duplicate gold record')
    for rid in ids:
        need(rid in records and records[rid].scope == query.scope, 'missing or foreign gold record')
    if 'negative' in item:
        need(type(item['negative']) is bool and item['negative'] == (not ids), 'negative disagrees with gold')
    if 'expected_topic' in item:
        topic = item['expected_topic']
        if ids:
            need(identity(topic, 'expected topic') in {records[rid].topic for rid in ids}, 'expected topic disagrees with gold')
        else:
            need(topic is None or topic == '', 'negative has expected topic')
    return frozenset(ids)


def panel(value, records, labels_value=None):
    queries, labels = [], {}
    scoped_ids = {}
    for record in records.values():
        scoped_ids.setdefault(record.scope, set()).add(record.id)
    separate = None
    if labels_value is not None:
        separate = {}
        for item in rows(labels_value, 'labels'):
            need(set(item) <= {'id', 'gold', 'expected_record_ids', 'expected_topic', 'negative'}, 'invalid separate label fields')
            qid = identity(item.get('id'), 'label identity')
            need(qid not in separate, 'duplicate separate label')
            separate[qid] = item
    for item in rows(value, 'queries'):
        need(set(item) <= {'id', 'lang', 'language', 'scope', 'scores', 'gold',
                           'expected_record_ids', 'expected_topic', 'negative', 'query'}, 'invalid query fields')
        qid = identity(item.get('id'), 'query identity')
        need(qid not in labels, 'duplicate query identity')
        lang = alias(item, 'lang', 'language')
        need(lang in ('ru', 'en'), 'query language must be ru or en')
        scope = identity(item.get('scope'), 'query scope', SCOPE)
        raw = item.get('scores')
        need(isinstance(raw, list) and len(raw) <= len(records), 'invalid score rows')
        seen, scores = set(), []
        for row in raw:
            need(isinstance(row, dict) and set(row) == {'id', 'original', 'gloss', 'lexical'}, 'invalid score fields')
            rid = identity(row['id'], 'score record identity')
            need(rid in records, 'score for unknown record')
            need(rid not in seen, 'duplicate record score')
            seen.add(rid)
            parsed = Score(rid, number(row['original'], -1, 1, 'original cosine'),
                           number(row['gloss'], -1, 1, 'gloss cosine'),
                           number(row['lexical'], 0, 1, 'lexical support'))
            if records[rid].scope == scope:
                scores.append(parsed)
        need({score.id for score in scores} == scoped_ids.get(scope, set()), 'missing scoped record scores')
        query = Query(qid, lang, scope, tuple(sorted(scores, key=lambda score: score.id)))
        if separate is not None:
            need(not ({'gold', 'expected_record_ids', 'expected_topic', 'negative'} & item.keys()), 'inline and separate labels conflict')
            need(qid in separate, 'missing separate label')
            gold_item = separate[qid]
        else:
            gold_item = item
        labels[qid] = parse_gold(gold_item, records, query)
        queries.append(query)
    if separate is not None:
        need(set(labels) == set(separate), 'foreign separate label')
    return tuple(sorted(queries, key=lambda q: q.id)), labels


def raw_rank(query, field):
    return tuple(sorted(query.scores, key=lambda score: (-getattr(score, field), score.id)))


def candidates(query, policy):
    original = raw_rank(query, 'original')[:TOP_K]
    if policy == POLICIES[0]:
        return original
    need(policy == POLICIES[1], 'invalid candidate policy')
    union = {score.id: score for score in original}
    union.update({score.id: score for score in raw_rank(query, 'gloss')[:TOP_K]})
    return tuple(union[rid] for rid in sorted(union))


def blend(score, gloss_weight, lexical_weight):
    semantic = (1.0 - gloss_weight) * score.original + gloss_weight * score.gloss
    return (1.0 - lexical_weight) * semantic + lexical_weight * score.lexical


def rerank(pool, gloss_weight, lexical_weight):
    return tuple(sorted((Ranking(s.id, blend(s, gloss_weight, lexical_weight)) for s in pool),
                        key=lambda r: (-r.score, r.id)))


def select(ranked, minimum, margin):
    if not ranked:
        return None, {'top_score': None, 'margin': None, 'reason': 'no_scope_candidates'}
    score = ranked[0].score
    gap = score - ranked[1].score if len(ranked) > 1 else None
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
    """Independent exact ID and topic measures for a supplied unfiltered rank."""
    result = {}
    for name, group in groups(queries).items():
        positives = [q for q in group if labels[q.id]]
        negatives = [q for q in group if not labels[q.id]]
        gold_count = sum(len(labels[q.id]) for q in positives)
        topics = {q.id: {records[rid].topic for rid in labels[q.id]} for q in positives}
        topic_count = sum(len(topics[q.id]) for q in positives)
        ids_hits = id_queries = topic_hits = topic_queries = 0
        for q in positives:
            found = set(retriever(q))
            found_topics = {records[rid].topic for rid in found}
            ih = len(found & labels[q.id]); th = len(found_topics & topics[q.id])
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
        }
    return result


def raw_diagnostics(queries, labels, records):
    output = {}
    for field in ('original', 'gloss'):
        ranks = {q.id: raw_rank(q, field) for q in queries}
        output[field] = {
            'top1': coverage(queries, labels, records, lambda q: [s.id for s in ranks[q.id][:1]]),
            'top5': coverage(queries, labels, records, lambda q: [s.id for s in ranks[q.id][:5]]),
        }
    return output


def measure(queries, labels, records, ranks, minimum, margin, details=False):
    decisions = []
    for q in queries:
        chosen, confidence = select(ranks[q.id], minimum, margin)
        gold = labels[q.id]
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


def baseline_config(minimum=None, margin=None, abstain_all=False):
    if abstain_all:
        need(minimum is None and margin is None, 'abstain-all baseline conflicts with thresholds')
        return {'mode': 'abstain_all'}
    minimum = number(minimum, .65, .95, 'baseline minimum')
    margin = number(margin, 0, .03, 'baseline margin')
    need(minimum in MINIMUMS and margin in MARGINS, 'baseline is outside original frozen grid')
    return {'mode': 'frozen_original_e5', 'minimum_score': minimum, 'minimum_margin': margin}


def baseline_diagnostic(queries, labels, records, baseline):
    def retrieve(q):
        if baseline['mode'] == 'abstain_all':
            return []
        # Reproduce the earlier frozen original-E5 diagnostic, distinct
        # topics then top1 gap, not the new record-level acceptance rule.
        best = {}
        for score in raw_rank(q, 'original'):
            topic = records[score.id].topic
            if topic not in best:
                best[topic] = score
        ranked = sorted(best.values(), key=lambda s: (-s.original, records[s.id].topic, s.id))
        if not ranked or ranked[0].original < baseline['minimum_score']:
            return []
        if len(ranked) > 1 and ranked[0].original - ranked[1].original < baseline['minimum_margin']:
            return []
        return [s.id for s in ranked[:2] if s.original >= baseline['minimum_score']]
    report = coverage(queries, labels, records, retrieve)
    # Unlike raw ranks this is an actual frozen baseline selector.
    for subset in report.values():
        subset['negative_false_accepts'] = subset.pop('negative_queries_with_raw_candidates')
    return {'rule': baseline, **report}


def query_fingerprint(q):
    return digest((q.scope, [(s.id, s.original, s.gloss, s.lexical) for s in q.scores]))


def panel_hash(queries, labels):
    return digest([(q.id, q.lang, query_fingerprint(q), sorted(labels[q.id])) for q in queries])


def calibrate(records, queries, labels, source_sha, baseline):
    identity(source_sha, 'source SHA', SOURCE_SHA)
    need(any(labels[q.id] for q in queries) and any(not labels[q.id] for q in queries), 'calibration must contain positives and negatives')
    grid, summaries, feasible, best = [], [], 0, None
    pools = {policy: {q.id: candidates(q, policy) for q in queries} for policy in POLICIES}
    for policy in POLICIES:
        for gw in GLOSS_WEIGHTS:
            for lw in LEXICAL_WEIGHTS:
                ranks = {q.id: rerank(pools[policy][q.id], gw, lw) for q in queries}
                recipe_best = None
                recipe_feasible = 0
                for minimum in MINIMUMS:
                    for margin in MARGINS:
                        report = measure(queries, labels, records, ranks, minimum, margin)
                        overall = report['overall']
                        ok = overall['safe'] and overall['exact_hits'] > 0
                        key = (overall['exact_hits'], report['ru']['exact_hits'], -lw, -gw,
                               -POLICIES.index(policy), minimum, margin)
                        item = {'candidate_policy': policy, 'gloss_weight': gw, 'lexical_weight': lw,
                                'minimum_score': minimum, 'minimum_margin': margin, 'feasible': ok,
                                'exact_hits': overall['exact_hits'], 'ru_exact_hits': report['ru']['exact_hits'],
                                'negative_false_accepts': overall['negative_false_accepts'],
                                'wrong_positive_accepts': overall['wrong_positive_accepts']}
                        grid.append(item)
                        if ok:
                            feasible += 1; recipe_feasible += 1
                            if recipe_best is None or key > recipe_best[0]: recipe_best = (key, item)
                            if best is None or key > best[0]: best = (key, item)
                summaries.append({'candidate_policy': policy, 'gloss_weight': gw, 'lexical_weight': lw,
                                  'feasible': recipe_feasible,
                                  'best_safe': recipe_best[1] if recipe_best else None})
    audit = {'grid_evaluations': len(grid), 'feasible_configurations': feasible,
             'grid_sha256': digest(grid), 'recipe_summary': summaries,
             'raw_diagnostics': raw_diagnostics(queries, labels, records),
             'existing_e5_diagnostic': baseline_diagnostic(queries, labels, records, baseline)}
    if best is None:
        return None, {'status': 'no_feasible_config', **audit}
    selected = best[1]
    policy, gw, lw = selected['candidate_policy'], selected['gloss_weight'], selected['lexical_weight']
    minimum, margin = selected['minimum_score'], selected['minimum_margin']
    ranks = {q.id: rerank(pools[policy][q.id], gw, lw) for q in queries}
    report = measure(queries, labels, records, ranks, minimum, margin, details=True)
    config = {
        'schema': SCHEMA, 'source_sha': source_sha, 'evaluator_sha256': evaluator_hash(),
        'catalogue_sha256': catalogue_hash(records), 'calibration_sha256': panel_hash(queries, labels),
        'calibration_ids': [q.id for q in queries],
        'calibration_score_fingerprints': sorted({query_fingerprint(q) for q in queries}),
        'baseline': baseline, 'candidate_policy': policy, 'gloss_weight': gw, 'lexical_weight': lw,
        'minimum_score': minimum, 'minimum_margin': margin,
        'grid_evaluations': len(grid), 'feasible_configurations': feasible, 'grid_sha256': audit['grid_sha256'],
        'positive_queries': report['overall']['positive_queries'], 'negative_queries': report['overall']['negative_queries'],
        'exact_hits': report['overall']['exact_hits'], 'wrong_positive_accepts': 0, 'negative_false_accepts': 0,
        'selection_rule': 'zero_negative_and_wrong_positive_accepts_positive_hits_then_max_exact_ru_simpler_conservative',
    }
    config['config_sha256'] = digest(config)
    return config, {'status': 'frozen', 'config': config, 'calibration': report,
                    'candidate_coverage': coverage(queries, labels, records, lambda q: [s.id for s in pools[policy][q.id]]), **audit}


def validate_config(config, records, source_sha):
    identity(source_sha, 'source SHA', SOURCE_SHA)
    need(isinstance(config, dict) and config.get('schema') == SCHEMA, 'invalid frozen schema')
    checksum = config.get('config_sha256')
    need(isinstance(checksum, str) and HEX64.fullmatch(checksum) and checksum == digest({k: v for k, v in config.items() if k != 'config_sha256'}), 'frozen checksum mismatch')
    need(config.get('source_sha') == source_sha and config.get('catalogue_sha256') == catalogue_hash(records) and
         config.get('evaluator_sha256') == evaluator_hash(), 'frozen source/catalogue/evaluator mismatch')
    need(config.get('candidate_policy') in POLICIES and number(config.get('gloss_weight'), 0, 1, 'frozen gloss') in GLOSS_WEIGHTS and
         number(config.get('lexical_weight'), 0, 1, 'frozen lexical') in LEXICAL_WEIGHTS and
         number(config.get('minimum_score'), .65, .95, 'frozen minimum') in MINIMUMS and
         number(config.get('minimum_margin'), 0, .03, 'frozen margin') in MARGINS, 'frozen choice outside grid')
    need(config.get('grid_evaluations') == len(POLICIES)*len(GLOSS_WEIGHTS)*len(LEXICAL_WEIGHTS)*len(MINIMUMS)*len(MARGINS) and
         type(config.get('feasible_configurations')) is int and 0 < config['feasible_configurations'] <= config['grid_evaluations'], 'invalid frozen grid evidence')
    for key in ('positive_queries', 'negative_queries', 'exact_hits'):
        need(type(config.get(key)) is int and config[key] > 0, 'frozen config lacks witnessed calibration evidence')
    for key in ('wrong_positive_accepts', 'negative_false_accepts'):
        need(type(config.get(key)) is int and config[key] == 0, 'frozen config lacks calibration safety')
    baseline = config.get('baseline')
    need(isinstance(baseline, dict), 'missing frozen baseline')
    if baseline.get('mode') == 'abstain_all':
        need(baseline == baseline_config(abstain_all=True), 'invalid abstain baseline')
    else:
        need(baseline == baseline_config(baseline.get('minimum_score'), baseline.get('minimum_margin')), 'invalid frozen baseline')
    ids = config.get('calibration_ids'); fps = config.get('calibration_score_fingerprints')
    need(isinstance(ids, list) and 0 < len(ids) <= MAX_ROWS, 'invalid frozen calibration IDs')
    for qid in ids: identity(qid, 'calibration ID')
    need(len(ids) == len(set(ids)), 'duplicate frozen IDs')
    need(isinstance(fps, list) and 0 < len(fps) <= len(ids) and all(isinstance(x, str) and HEX64.fullmatch(x) for x in fps), 'invalid frozen score fingerprints')
    need(len(fps) == len(set(fps)), 'duplicate frozen score fingerprints')


def evaluate_frozen(records, queries, labels, config, source_sha):
    validate_config(config, records, source_sha)
    need(not ({q.id for q in queries} & set(config['calibration_ids'])), 'calibration/final ID overlap')
    need(not ({query_fingerprint(q) for q in queries} & set(config['calibration_score_fingerprints'])), 'calibration/final score overlap')
    pools = {q.id: candidates(q, config['candidate_policy']) for q in queries}
    ranks = {q.id: rerank(pools[q.id], config['gloss_weight'], config['lexical_weight']) for q in queries}
    report = measure(queries, labels, records, ranks, config['minimum_score'], config['minimum_margin'], details=True)
    baseline = baseline_diagnostic(queries, labels, records, config['baseline'])
    improvement = report['overall']['exact_hits'] - baseline['overall']['exact_hit_queries']
    safe = report['overall']['safe']
    gate = safe and improvement > 0
    return {'status': 'shadow_gate_pass' if gate else 'shadow_gate_failed', 'shadow_only': True,
            'config_sha256': config['config_sha256'], 'final_sha256': panel_hash(queries, labels),
            'gate': {'pass': gate, 'zero_negative_and_wrong_accepts': safe,
                     'coverage_improvement': improvement > 0, 'exact_hit_query_delta': improvement},
            'final': report, 'existing_e5_diagnostic': baseline,
            'raw_diagnostics': raw_diagnostics(queries, labels, records),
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
        if name == 'calibrate':
            sub.add_argument('--baseline-minimum', type=float)
            sub.add_argument('--baseline-margin', type=float)
            sub.add_argument('--baseline-abstain-all', action='store_true')
    args = parser.parse_args(argv)
    if args.command == 'self-test':
        result = unittest.TextTestRunner(verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
        return 0 if result.wasSuccessful() else 1
    try:
        records = catalogue(read_json(args.catalogue))
        if args.command == 'evaluate':
            config = read_json(args.config)
            # Refuse stale policy/source before opening any final panel.
            validate_config(config, records, args.source_sha)
        else:
            baseline = baseline_config(args.baseline_minimum, args.baseline_margin, args.baseline_abstain_all)
        queries, labels = panel(read_json(args.panel), records, read_json(args.labels) if args.labels else None)
        if args.command == 'calibrate':
            config, report = calibrate(records, queries, labels, args.source_sha, baseline)
            if config is not None:
                write_exclusive(args.out_config, config)
        else:
            report = evaluate_frozen(records, queries, labels, config, args.source_sha)
        print(json.dumps(report, ensure_ascii=False, sort_keys=True, allow_nan=False))
        return 2 if report['status'] == 'no_feasible_config' else 0
    except (ValueError, TypeError, KeyError, OSError, UnicodeError) as error:
        print(f'shadow evaluation refused: {error}', file=sys.stderr)
        return 2


class Tests(unittest.TestCase):
    SOURCE = 'a' * 64
    BASELINE = {'mode': 'frozen_original_e5', 'minimum_score': .95, 'minimum_margin': .03}

    def records(self):
        return catalogue([{'id': 'a', 'topic': 'same', 'scope': 'bridge'},
                          {'id': 'b', 'topic': 'same', 'scope': 'bridge'},
                          {'id': 'c', 'topic': 'other', 'scope': 'bridge'},
                          {'id': 'foreign', 'topic': 'same', 'scope': 'mcp'}])

    def q(self, qid, gold, values, lang='ru', scope='bridge'):
        return {'id': qid, 'lang': lang, 'scope': scope, 'gold': gold,
                'scores': [{'id': rid, 'original': orig, 'gloss': gloss, 'lexical': lex}
                           for rid, orig, gloss, lex in values]}

    def test_siblings_retained_and_foreign_excluded(self):
        records = self.records()
        values = [('a', .91, .70, 0), ('b', .89, .95, 1), ('c', .80, .80, 0), ('foreign', 1, 1, 1)]
        queries, labels = panel([self.q('x', ['b'], values)], records)
        q = queries[0]
        pool = candidates(q, POLICIES[1])
        self.assertEqual({s.id for s in pool}, {'a', 'b', 'c'})
        self.assertEqual(select(rerank(pool, 0, 0), .65, 0)[0], 'a')
        self.assertEqual(select(rerank(pool, .5, .2), .65, .03)[0], 'b')
        raw = raw_diagnostics(queries, labels, records)
        self.assertEqual(raw['original']['top1']['overall']['exact_hit_rate'], 0)
        self.assertEqual(raw['original']['top1']['overall']['topic_hit_rate'], 1)
        self.assertEqual(raw['original']['top5']['overall']['exact_hit_rate'], 1)
        wrong = measure(queries, labels, records, {'x': rerank(pool, 0, 0)}, .65, 0)['overall']
        self.assertEqual(wrong['wrong_sibling_accepts'], 1)
        self.assertFalse(wrong['safe'])

    def test_top5_union_and_record_tie(self):
        records = catalogue([{'id': str(i), 'topic': 'same', 'scope': 'bridge'} for i in range(8)])
        vals = [(str(i), .95 - i*.02, .81 + i*.02, .1) for i in range(8)]
        queries, _ = panel([self.q('x', ['7'], vals)], records)
        q = queries[0]
        self.assertEqual([x.id for x in candidates(q, POLICIES[0])], ['0', '1', '2', '3', '4'])
        self.assertEqual({x.id for x in candidates(q, POLICIES[1])}, {str(i) for i in range(8)})
        ranked = rerank((Score('b', .8, .8, .2), Score('a', .8, .8, .2)), 0, 0)
        self.assertEqual(select(ranked, .65, 0)[0], 'a')
        self.assertIsNone(select(ranked, .65, .01)[0])
        self.assertIsNone(select((), .65, 0)[0])

    def test_malformed_duplicate_and_missing_scores_refused(self):
        rec = self.records()
        good = [('a', .9, .8, 0), ('b', .8, .8, 0), ('c', .7, .8, 0)]
        for invalid in [(float('nan'), .8, 0), (float('inf'), .8, 0), (1.1, .8, 0), (.9, -.1, 1.1), (True, .8, 0)]:
            bad = [('a', *invalid), *good[1:]]
            self.assertRaises(ValueError, panel, [self.q('x', ['a'], bad)], rec)
        self.assertRaises(ValueError, panel, [self.q('x', ['a'], good[:2])], rec)
        self.assertRaises(ValueError, panel, [self.q('x', ['a'], good + [good[0]])], rec)
        self.assertRaises(ValueError, panel, [self.q('x', ['foreign'], good)], rec)
        self.assertRaises(ValueError, panel, [self.q('x', [], good, scope='bridge;command')], rec)
        self.assertRaises(ValueError, panel, [self.q('x', ['a'], good), self.q('x', ['a'], good)], rec)
        self.assertRaises(ValueError, catalogue, [{'id': 'x', 'topic': 'same', 'scope': 'bridge'}]*2)
        self.assertRaises(ValueError, panel, [], rec)
        q, labels = panel([self.q('foreign-negative', [], good, scope='unlisted')], rec)
        self.assertEqual(candidates(q[0], POLICIES[1]), ())
        result = measure(q, labels, rec, {q[0].id: ()}, .65, 0)['overall']
        self.assertEqual(result['negative_abstention'], 1)

    def test_freeze_safe_positive_and_final_gate(self):
        rec = self.records()
        ru = self.q('ru', ['b'], [('a', .91, .70, 0), ('b', .89, .95, 1), ('c', .80, .80, 0)])
        en = self.q('en', ['c'], [('a', .75, .70, 0), ('b', .7, .71, 0), ('c', .9, .96, 1)], 'en')
        neg = self.q('neg', [], [('a', .52, .56, 0), ('b', .51, .58, 0), ('c', .4, .45, 0)])
        queries, labels = panel([ru,en,neg], rec)
        config, report = calibrate(rec, queries, labels, self.SOURCE, self.BASELINE)
        self.assertEqual(report['grid_evaluations'], 2976)
        self.assertIsNotNone(config)
        self.assertTrue(report['calibration']['overall']['safe'])
        self.assertEqual(report['calibration']['overall']['exact_hits'], 2)
        final = self.q('new', ['b'], [('a', .90, .71, 0), ('b', .88, .97, 1), ('c', .79, .79, 0)])
        final_neg = self.q('new-neg', [], [('a', .51, .55, 0), ('b', .50, .57, 0), ('c', .41, .46, 0)])
        fq, fl = panel([final, final_neg], rec)
        result = evaluate_frozen(rec, fq, fl, config, self.SOURCE)
        self.assertTrue(result['gate']['pass'])
        self.assertEqual(result['gate']['exact_hit_query_delta'], 1)
        self.assertRaises(ValueError, evaluate_frozen, rec, queries, labels, config, self.SOURCE)
        self.assertRaises(ValueError, validate_config, config, rec, 'b'*64)
        self.assertRaises(ValueError, validate_config, {**config, 'minimum_score': .65}, rec, self.SOURCE)
        unsafe = self.q('unsafe', [], [('a', .89, .75, 0), ('b', .87, .98, 1), ('c', .77, .77, 0)])
        uq, ul = panel([final, unsafe], rec)
        self.assertFalse(evaluate_frozen(rec, uq, ul, config, self.SOURCE)['gate']['pass'])

    def test_all_abstain_or_wrong_positive_not_feasible(self):
        rec = self.records()
        neg = self.q('neg', [], [('a', 1, 1, 1), ('b', 0, 0, 0), ('c', 0, 0, 0)])
        pos = self.q('pos', ['b'], [('a', .1, .1, 0), ('b', .2, .2, 0), ('c', .1, .1, 0)])
        queries, labels = panel([neg, pos], rec)
        config, report = calibrate(rec, queries, labels, self.SOURCE, self.BASELINE)
        self.assertIsNone(config)
        self.assertEqual(report['status'], 'no_feasible_config')
        self.assertEqual(report['feasible_configurations'], 0)
        # Here all negatives abstain, but every positive also abstains.
        low_neg = self.q('low-neg', [], [('a', .1, .1, 0), ('b', .1, .1, 0), ('c', .1, .1, 0)])
        queries, labels = panel([low_neg, pos], rec)
        config, _ = calibrate(rec, queries, labels, self.SOURCE, self.BASELINE)
        self.assertIsNone(config)


if __name__ == '__main__':
    raise SystemExit(main())
