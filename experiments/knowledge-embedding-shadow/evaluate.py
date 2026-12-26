#!/usr/bin/env python3
"""Deterministic, model-free multilingual retrieval evaluation on supplied vectors.

Catalogue: [{id,topic,scope,embedding:[384 finite unit floats]}]. Panel:
[{id,lang:'ru'|'en',scope,embedding,gold:[record_id,...]}]. Gold may instead
be supplied in --labels [{id,gold:[...]}]; an empty gold set is a negative.
Calibration and final are separate inputs. Inference never receives gold.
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

DIM = 384
NORM_TOLERANCE = 1e-4
MAX_ROWS = 4096
MAX_FILE_BYTES = 64 * 1024 * 1024
THRESHOLDS = tuple(i / 100 for i in range(65, 96))
MARGINS = (0.0, 0.01, 0.02, 0.03)
SCHEMA = 'reflexcore.e5-retrieval-calibration.v1'
IDENTITY = re.compile(r'[A-Za-z0-9._:/-]{1,128}\Z')
SCOPE = re.compile(r'[A-Za-z0-9][A-Za-z0-9_-]{0,63}\Z')
HEX = re.compile(r'[0-9a-f]{64}\Z')


def need(ok, message):
    if not ok:
        raise ValueError(message)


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
        data = stream.read(MAX_FILE_BYTES + 1)
    need(len(data) <= MAX_FILE_BYTES, 'JSON exceeds byte budget')
    return json.loads(data.decode('utf-8'), object_pairs_hook=unique_keys,
                      parse_constant=invalid_constant)


def digest(value):
    return hashlib.sha256(json.dumps(value, sort_keys=True, separators=(',', ':'),
                                     ensure_ascii=True, allow_nan=False).encode()).hexdigest()


def identity(value, label, pattern=IDENTITY):
    need(isinstance(value, str) and pattern.fullmatch(value) is not None,
         f'invalid {label}')
    return value


def finite_number(value, label):
    need(type(value) in (float, int), f'invalid {label}: expected number')
    try:
        number = float(value)
    except (OverflowError, ValueError):
        raise ValueError(f'invalid {label}: nonfinite number') from None
    need(math.isfinite(number), f'invalid {label}: nonfinite number')
    return 0.0 if number == 0.0 else number


def vector(values):
    need(isinstance(values, list) and len(values) == DIM, 'wrong embedding dimension')
    raw = tuple(finite_number(value, 'embedding component') for value in values)
    need(all(abs(v) <= 1 + NORM_TOLERANCE for v in raw), 'embedding not unit normalized')
    norm = math.sqrt(math.fsum(v * v for v in raw))
    need(norm > 0 and abs(norm - 1.0) <= NORM_TOLERANCE,
         'embedding not unit normalized')
    return tuple(v / norm for v in raw), digest(raw)


@dataclass(frozen=True)
class Record:
    id: str
    topic: str
    scope: str
    vector: tuple[float, ...]
    vector_hash: str


@dataclass(frozen=True)
class Query:
    id: str
    lang: str
    scope: str
    vector: tuple[float, ...]
    vector_hash: str


@dataclass(frozen=True)
class Hit:
    id: str
    topic: str
    score: float


def rows(value, wrapper, allow_empty=False):
    if isinstance(value, dict):
        need(set(value) == {wrapper}, f'expected only {wrapper} wrapper')
        value = value[wrapper]
    need(isinstance(value, list) and len(value) <= MAX_ROWS and (allow_empty or value),
         f'invalid {wrapper} row count')
    need(all(isinstance(row, dict) for row in value), f'invalid {wrapper} row')
    return value


def catalogue(value):
    result = {}
    for item in rows(value, 'records'):
        need(set(item) == {'id', 'topic', 'scope', 'embedding'}, 'invalid catalogue fields')
        rid = identity(item['id'], 'record identity')
        need(rid not in result, 'duplicate record identity')
        embedding, vector_hash = vector(item['embedding'])
        result[rid] = Record(rid, identity(item['topic'], 'topic identity'),
                             identity(item['scope'], 'record scope', SCOPE),
                             embedding, vector_hash)
    return result


def catalogue_hash(records):
    return digest([(r.id, r.topic, r.scope, r.vector_hash)
                   for r in sorted(records.values(), key=lambda r: r.id)])


def alias(item, primary, other):
    first, second = primary in item, other in item
    need(first or second, f'missing {primary}')
    if first and second:
        need(item[primary] == item[other], f'conflicting {primary} aliases')
    return item[primary] if first else item[other]


def label_gold(item, record_map, query):
    gold = alias(item, 'gold', 'expected_record_ids')
    need(isinstance(gold, list) and len(gold) <= len(record_map), 'invalid gold records')
    gold = tuple(identity(rid, 'gold record identity') for rid in gold)
    need(len(set(gold)) == len(gold), 'duplicate gold record identity')
    for rid in gold:
        need(rid in record_map, 'gold record is absent')
        need(record_map[rid].scope == query.scope, 'gold is outside query scope')
    if 'negative' in item:
        need(type(item['negative']) is bool and item['negative'] == (not gold),
             'negative label disagrees with gold')
    if 'expected_topic' in item:
        topic = item['expected_topic']
        if gold:
            need(identity(topic, 'expected topic') in {record_map[r].topic for r in gold},
                 'expected topic disagrees with gold')
        else:
            need(topic is None or topic == '', 'negative has an expected topic')
    return frozenset(gold)


def panel(value, records, labels_value=None):
    queries, labels = [], {}
    label_map = None
    if labels_value is not None:
        label_map = {}
        for item in rows(labels_value, 'labels'):
            need(set(item) <= {'id', 'gold', 'expected_record_ids', 'expected_topic', 'negative'},
                 'invalid separate label fields')
            qid = identity(item.get('id'), 'label identity')
            need(qid not in label_map, 'duplicate label identity')
            label_map[qid] = item
    for item in rows(value, 'queries'):
        need(set(item) <= {'id', 'lang', 'language', 'scope', 'embedding', 'query',
                           'gold', 'expected_record_ids', 'expected_topic', 'negative'},
             'invalid query fields')
        qid = identity(item.get('id'), 'query identity')
        need(qid not in labels, 'duplicate query identity')
        lang = alias(item, 'lang', 'language')
        need(lang in ('ru', 'en'), 'query language must be ru or en')
        scope = identity(item.get('scope'), 'query scope', SCOPE)
        embedding, vector_hash = vector(item.get('embedding'))
        query = Query(qid, lang, scope, embedding, vector_hash)
        if label_map is not None:
            need(not ({'gold', 'expected_record_ids', 'negative', 'expected_topic'} & item.keys()),
                 'inline labels must not accompany separate labels')
            need(qid in label_map, 'missing separate label')
            label_item = label_map[qid]
        else:
            label_item = item
        labels[qid] = label_gold(label_item, records, query)
        queries.append(query)
    if label_map is not None:
        need(set(labels) == set(label_map), 'foreign separate label')
    return tuple(sorted(queries, key=lambda query: query.id)), labels


def cosine(a, b):
    return max(-1.0, min(1.0, math.fsum(x * y for x, y in zip(a, b))))


def rank(query: Query, records):
    """Best record per distinct exact-scope topic, deterministic ties."""
    best = {}
    for record in records.values():
        if record.scope != query.scope:
            continue
        hit = Hit(record.id, record.topic, cosine(query.vector, record.vector))
        prior = best.get(hit.topic)
        if prior is None or (-hit.score, hit.id) < (-prior.score, prior.id):
            best[hit.topic] = hit
    return tuple(sorted(best.values(), key=lambda hit: (-hit.score, hit.topic, hit.id)))


def select(ranked, minimum, margin):
    """Only scores and configuration decide; no label enters this path."""
    if not ranked:
        return (), {'top_score': None, 'margin': None, 'reason': 'no_scope_candidates'}
    first = ranked[0].score
    gap = first - ranked[1].score if len(ranked) > 1 else None
    confidence = {'top_score': first, 'margin': gap}
    if first < minimum:
        return (), {**confidence, 'reason': 'below_minimum'}
    if gap is not None and gap < margin:
        return (), {**confidence, 'reason': 'below_margin'}
    return tuple(hit for hit in ranked[:2] if hit.score >= minimum), {
        **confidence, 'reason': 'accepted'}


def ratio(numerator, denominator):
    return numerator / denominator if denominator else None


def measure(queries, labels, ranks, records, minimum, margin, details=False):
    results = []
    for query in queries:
        returned, confidence = select(ranks[query.id], minimum, margin)
        gold = labels[query.id]
        gold_topics = {records[rid].topic for rid in gold}
        ids = [hit.id for hit in returned]
        wrong_topics = sum(hit.topic not in gold_topics for hit in returned) if gold else 0
        foreign = sum(records[hit.id].scope != query.scope for hit in returned)
        results.append({
            'id': query.id, 'lang': query.lang, 'scope': query.scope,
            'gold': sorted(gold), 'record_hits': len(gold.intersection(ids)),
            'top1_hit': bool(ids and ids[0] in gold), 'accepted': bool(ids),
            'wrong_topics': wrong_topics, 'wrong_records': sum(rid not in gold for rid in ids),
            'foreign_scope_records': foreign,
            'returned': [hit.__dict__ for hit in returned], 'confidence': confidence,
        })

    def aggregate(group):
        positive = [r for r in group if r['gold']]
        negative = [r for r in group if not r['gold']]
        gold_count = sum(len(r['gold']) for r in positive)
        hits = sum(r['record_hits'] for r in positive)
        hit_queries = sum(r['record_hits'] > 0 for r in positive)
        full = sum(r['record_hits'] == len(r['gold']) for r in positive)
        top1 = sum(r['top1_hit'] for r in positive)
        false_accepts = sum(r['accepted'] for r in negative)
        wrong_queries = sum(r['wrong_topics'] > 0 for r in positive)
        wrong_records = sum(r['wrong_records'] for r in positive)
        foreign = sum(r['foreign_scope_records'] for r in group)
        return {
            'queries': len(group), 'positive_queries': len(positive), 'negative_queries': len(negative),
            'gold_record_count': gold_count, 'exact_record_hits_at_2': hits,
            'exact_record_recall_at_2': ratio(hits, gold_count),
            'positive_hit_queries_at_2': hit_queries, 'positive_hit_rate_at_2': ratio(hit_queries, len(positive)),
            'positive_full_recall_queries': full, 'positive_full_recall_rate': ratio(full, len(positive)),
            'top1_exact_queries': top1, 'top1_exact_rate': ratio(top1, len(positive)),
            'positive_abstained': sum(not r['accepted'] for r in positive),
            'positive_wrong_topic_queries': wrong_queries,
            'positive_wrong_topic_records': sum(r['wrong_topics'] for r in positive),
            'positive_wrong_records': wrong_records,
            'negative_false_accepts': false_accepts,
            'negative_abstained': len(negative) - false_accepts,
            'negative_abstention': ratio(len(negative) - false_accepts, len(negative)),
            'foreign_scope_records': foreign,
            'negative_safety_pass': len(negative) > 0 and false_accepts == 0 and foreign == 0,
        }

    report = {'overall': aggregate(results),
              'ru': aggregate([r for r in results if r['lang'] == 'ru']),
              'en': aggregate([r for r in results if r['lang'] == 'en'])}
    if details:
        report['decisions'] = results
    return report


def calibration_key(report, minimum, margin):
    all_rows = report['overall']
    # Denominators are fixed throughout the grid: integer counts avoid
    # floating comparison ambiguity. Safety is a separate hard prerequisite.
    return (all_rows['exact_record_hits_at_2'], report['ru']['exact_record_hits_at_2'],
            all_rows['top1_exact_queries'], -all_rows['positive_wrong_topic_queries'],
            -all_rows['positive_wrong_records'], minimum, margin)


def panel_fingerprint(queries, labels):
    return digest([(q.id, q.lang, q.scope, q.vector_hash, sorted(labels[q.id])) for q in queries])


def query_fingerprint(query):
    return digest((query.scope, query.vector_hash))


def calibrate(records, queries, labels):
    need(any(labels[q.id] for q in queries), 'calibration has no positive evidence')
    need(any(not labels[q.id] for q in queries), 'calibration has no negative evidence')
    ranks = {q.id: rank(q, records) for q in queries}
    best = None
    grid = []
    feasible = 0
    for minimum in THRESHOLDS:
        for margin in MARGINS:
            report = measure(queries, labels, ranks, records, minimum, margin)
            row = report['overall']
            ok = row['negative_safety_pass']
            key = calibration_key(report, minimum, margin)
            grid.append({'minimum': minimum, 'margin': margin, 'feasible': ok,
                         'exact_record_hits_at_2': row['exact_record_hits_at_2'],
                         'ru_exact_record_hits_at_2': report['ru']['exact_record_hits_at_2'],
                         'negative_false_accepts': row['negative_false_accepts'],
                         'top1_exact_queries': row['top1_exact_queries'],
                         'positive_wrong_topic_queries': row['positive_wrong_topic_queries'],
                         'positive_wrong_records': row['positive_wrong_records']})
            if ok:
                feasible += 1
                if best is None or key > best[0]:
                    best = (key, minimum, margin)
    audit = {'grid_evaluations': len(grid), 'feasible_configurations': feasible,
             'grid_results': grid}
    if best is None:
        return None, {'status': 'no_feasible_config', **audit}
    _, minimum, margin = best
    report = measure(queries, labels, ranks, records, minimum, margin, details=True)
    config = {
        'schema': SCHEMA, 'dimension': DIM, 'catalogue_sha256': catalogue_hash(records),
        'calibration_panel_sha256': panel_fingerprint(queries, labels),
        'calibration_ids': [q.id for q in queries],
        'calibration_vector_fingerprints': sorted({query_fingerprint(q) for q in queries}),
        'minimum_score': minimum, 'minimum_margin': margin, 'grid_evaluations': len(grid),
        'feasible_configurations': feasible, 'grid_audit_sha256': digest(grid),
        'negative_queries': report['overall']['negative_queries'],
        'negative_false_accepts': report['overall']['negative_false_accepts'],
        'selection_rule': 'all_negatives_abstain_then_max_record_hits_ru_hits_top1_fewer_errors_conservative_grid',
    }
    config['config_sha256'] = digest(config)
    return config, {'status': 'frozen', 'config': config, 'calibration': report, **audit}


def validate_config(config, records):
    need(isinstance(config, dict) and config.get('schema') == SCHEMA, 'invalid frozen config schema')
    checksum = config.get('config_sha256')
    need(isinstance(checksum, str) and HEX.fullmatch(checksum) is not None and
         checksum == digest({k: v for k, v in config.items() if k != 'config_sha256'}),
         'frozen config digest mismatch')
    need(config.get('dimension') == DIM and config.get('catalogue_sha256') == catalogue_hash(records),
         'frozen config catalogue mismatch')
    minimum = finite_number(config.get('minimum_score'), 'frozen minimum')
    margin = finite_number(config.get('minimum_margin'), 'frozen margin')
    need(minimum in THRESHOLDS and margin in MARGINS, 'frozen choice is outside grid')
    need(config.get('grid_evaluations') == len(THRESHOLDS) * len(MARGINS) and
         type(config.get('feasible_configurations')) is int and
         0 < config['feasible_configurations'] <= config['grid_evaluations'], 'invalid frozen grid evidence')
    need(type(config.get('negative_queries')) is int and config['negative_queries'] > 0 and
         type(config.get('negative_false_accepts')) is int and config['negative_false_accepts'] == 0,
         'frozen config lacks negative abstention evidence')
    ids = config.get('calibration_ids')
    fingerprints = config.get('calibration_vector_fingerprints')
    need(isinstance(ids, list) and ids and len(ids) <= MAX_ROWS, 'invalid calibration identities')
    for qid in ids:
        identity(qid, 'calibration identity')
    need(len(ids) == len(set(ids)), 'duplicate calibration identities')
    need(isinstance(fingerprints, list) and fingerprints and len(fingerprints) <= len(ids) and all(
        isinstance(fp, str) and HEX.fullmatch(fp) for fp in fingerprints), 'invalid calibration fingerprints')
    need(len(fingerprints) == len(set(fingerprints)), 'duplicate calibration fingerprints')
    return minimum, margin


def evaluate_frozen(records, queries, labels, config):
    minimum, margin = validate_config(config, records)
    need(not ({q.id for q in queries} & set(config['calibration_ids'])), 'calibration/final query overlap')
    need(not ({query_fingerprint(q) for q in queries} & set(config['calibration_vector_fingerprints'])),
         'calibration/final exact scoped-vector overlap')
    return {'status': 'evaluated_frozen', 'config_sha256': config['config_sha256'],
            'minimum_score': minimum, 'minimum_margin': margin,
            'final_panel_sha256': panel_fingerprint(queries, labels),
            'final': measure(queries, labels, {q.id: rank(q, records) for q in queries},
                             records, minimum, margin, details=True)}


def write_exclusive(path, value):
    # Immutable workflow boundary: never replace an existing frozen config.
    with open(path, 'x', encoding='utf-8') as stream:
        json.dump(value, stream, sort_keys=True, indent=2, allow_nan=False)
        stream.write('\n')
        stream.flush()
        os.fsync(stream.fileno())


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest='command', required=True)
    commands.add_parser('self-test')
    for command in ('calibrate', 'evaluate'):
        sub = commands.add_parser(command)
        sub.add_argument('--catalogue', required=True)
        sub.add_argument('--panel', required=True)
        sub.add_argument('--labels')
        sub.add_argument('--out-config' if command == 'calibrate' else '--config', required=True)
    args = parser.parse_args(argv)
    if args.command == 'self-test':
        result = unittest.TextTestRunner(verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
        return 0 if result.wasSuccessful() else 1
    try:
        records = catalogue(read_json(args.catalogue))
        config = None
        if args.command == 'evaluate':
            # Check frozen identity before opening the final panel or labels.
            config = read_json(args.config)
            validate_config(config, records)
        queries, labels = panel(read_json(args.panel), records,
                                read_json(args.labels) if args.labels else None)
        if args.command == 'calibrate':
            config, report = calibrate(records, queries, labels)
            if config is not None:
                write_exclusive(args.out_config, config)
        else:
            report = evaluate_frozen(records, queries, labels, config)
        print(json.dumps(report, ensure_ascii=False, sort_keys=True, allow_nan=False))
        return 2 if report['status'] == 'no_feasible_config' else 0
    except (ValueError, KeyError, TypeError, OSError, UnicodeError) as error:
        print(f'evaluation refused: {error}', file=sys.stderr)
        return 2


class Tests(unittest.TestCase):
    @staticmethod
    def unit(score=1.0, axis=0, spare=2):
        result = [0.0] * DIM
        result[axis] = score
        result[spare] = math.sqrt(1.0 - score * score)
        return result

    def rec(self, rid, topic, scope='bridge', score=1.0, axis=0):
        return {'id': rid, 'topic': topic, 'scope': scope, 'embedding': self.unit(score, axis)}

    def q(self, qid, gold, lang='ru', scope='bridge', score=1.0, axis=0):
        return {'id': qid, 'scope': scope, 'lang': lang, 'embedding': self.unit(score, axis), 'gold': gold}

    def test_scope_and_two_distinct_topics_with_independent_minimum(self):
        records = catalogue([self.rec('a', 'one', score=.95), self.rec('a2', 'one', score=.9),
                             self.rec('b', 'two', score=.8), self.rec('foreign', 'one', 'mcp')])
        queries, _ = panel([self.q('x', ['a'])], records)
        ranked = rank(queries[0], records)
        self.assertEqual([x.id for x in ranked], ['a', 'b'])
        self.assertEqual([x.id for x in select(ranked, .79, .03)[0]], ['a', 'b'])
        self.assertEqual([x.id for x in select(ranked, .81, .03)[0]], ['a'])
        unknown, _ = panel([self.q('n', [], scope='other')], records)
        self.assertEqual(select(rank(unknown[0], records), .65, .0)[0], ())

    def test_exact_ties_are_stable_and_margin_abstains(self):
        records = catalogue([self.rec('z', 'alpha', score=.8), self.rec('a', 'alpha', score=.8),
                             self.rec('b', 'beta', score=.8)])
        queries, _ = panel([self.q('x', ['a'])], records)
        ranked = rank(queries[0], records)
        self.assertEqual([x.id for x in ranked], ['a', 'b'])
        hits, confidence = select(ranked, .65, 0.0)
        self.assertEqual(confidence['margin'], 0.0)
        self.assertEqual([x.id for x in hits], ['a', 'b'])
        self.assertEqual(select(ranked, .65, .01)[0], ())
        self.assertEqual(ranked, rank(queries[0], dict(reversed(list(records.items())))))
        self.assertIsNone(select(ranked[:1], .65, .03)[1]['margin'])

    def test_record_level_gold_and_negative_accept_is_never_partial_success(self):
        records = catalogue([self.rec('wrong', 'one'), self.rec('gold', 'one', score=.9)])
        queries, labels = panel([self.q('pos', ['gold']), self.q('neg', [])], records)
        report = measure(queries, labels, {q.id: rank(q, records) for q in queries}, records, .65, 0)['overall']
        self.assertEqual(report['exact_record_recall_at_2'], 0.0)
        self.assertEqual(report['positive_wrong_topic_queries'], 0)
        self.assertEqual(report['positive_wrong_records'], 1)
        self.assertEqual(report['negative_false_accepts'], 1)
        self.assertFalse(report['negative_safety_pass'])

    def test_calibration_grid_freeze_and_final_overlap(self):
        records = catalogue([self.rec('a', 'one'), self.rec('b', 'two', axis=1)])
        queries, labels = panel([self.q('ru', ['a'], score=.8), self.q('en', ['b'], 'en', score=.9, axis=1),
                                 self.q('negative', [], score=.7)], records)
        config, result = calibrate(records, queries, labels)
        self.assertEqual(result['grid_evaluations'], 124)
        self.assertIsNotNone(config)
        self.assertEqual(result['calibration']['overall']['negative_abstention'], 1)
        self.assertEqual(result['calibration']['ru']['exact_record_recall_at_2'], 1)
        self.assertEqual(result['calibration']['en']['exact_record_recall_at_2'], 1)
        self.assertGreater(config['minimum_score'], .7)
        final, final_labels = panel([self.q('new', ['a'], score=.85)], records)
        final_report = evaluate_frozen(records, final, final_labels, config)
        self.assertEqual(final_report['final']['overall']['exact_record_recall_at_2'], 1)
        self.assertRaises(ValueError, evaluate_frozen, records, queries, labels, config)
        duplicate, duplicate_labels = panel([self.q('renamed', ['a'], score=.8)], records)
        self.assertRaises(ValueError, evaluate_frozen, records, duplicate, duplicate_labels, config)
        self.assertRaises(ValueError, validate_config, {**config, 'minimum_score': .66}, records)
        modified = catalogue([self.rec('a', 'one', score=.99), self.rec('b', 'two', axis=1)])
        self.assertRaises(ValueError, validate_config, config, modified)

    def test_no_feasible_grid_fails_closed(self):
        records = catalogue([self.rec('a', 'one'), self.rec('b', 'two', axis=1)])
        queries, labels = panel([self.q('pos', ['a']), self.q('neg', [])], records)
        config, report = calibrate(records, queries, labels)
        self.assertIsNone(config)
        self.assertEqual(report['status'], 'no_feasible_config')
        self.assertEqual(report['feasible_configurations'], 0)

    def test_malformed_nonfinite_and_foreign_gold_refused(self):
        records = catalogue([self.rec('a', 'one'), self.rec('foreign', 'other', 'mcp')])
        for malformed in ([0.0] * DIM, [True] + [0.0] * (DIM - 1), [float('nan')] + [0.0] * (DIM - 1),
                          [float('inf')] + [0.0] * (DIM - 1), [2.0] + [0.0] * (DIM - 1), [1.0]):
            self.assertRaises(ValueError, vector, malformed)
        q = self.q('x', ['foreign'])
        self.assertRaises(ValueError, panel, [q], records)
        self.assertRaises(ValueError, panel, [self.q('x', ['missing'])], records)
        self.assertRaises(ValueError, panel, [self.q('x', ['a'], scope='bridge;command')], records)
        self.assertRaises(ValueError, catalogue, [self.rec('a', 'one'), self.rec('a', 'two')])
        self.assertRaises(ValueError, panel, [self.q('x', ['a']), self.q('x', ['a'])], records)

    def test_separate_labels_are_checked_not_given_to_rank(self):
        records = catalogue([self.rec('a', 'one')])
        row = self.q('x', ['a'])
        row.pop('gold')
        queries, labels = panel([row], records, [{'id': 'x', 'gold': ['a']}])
        self.assertEqual(labels['x'], {'a'})
        self.assertFalse(hasattr(queries[0], 'gold'))
        self.assertRaises(ValueError, panel, [row], records, [{'id': 'y', 'gold': ['a']}])
        self.assertRaises(ValueError, panel, [row], records, [{'id': 'x', 'gold': ['a'], 'negative': True}])


if __name__ == '__main__':
    raise SystemExit(main())
