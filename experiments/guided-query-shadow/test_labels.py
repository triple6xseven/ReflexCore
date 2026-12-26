#!/usr/bin/env python3
"""Independent, standard-library coverage tests for display-only guided-query labels.

This test never reads empirical fact values, chooses a claim or evaluates evidence.
The guided engine is responsible for issuing and validating opaque session/step IDs.
The renderer defined here maps only exact canonical option IDs to localized labels;
there is deliberately no function that resolves a localized label to a choice ID.
"""
import argparse
import copy
import hashlib
import json
from pathlib import Path
import re
import unicodedata

LANGUAGES = ('en', 'ru')
SLOTS = {
    'scope', 'subject', 'predicate', 'phase', 'mode', 'value', 'typed_value',
    'unit', 'integer', 'polarity', 'preview', 'confirm', 'cancel', 'confirmed', 'cancelled',
}
MESSAGES = {
    'choose_scope', 'choose_subject', 'choose_predicate', 'choose_phase', 'choose_mode',
    'source_explanation', 'current_evidence_explanation', 'choose_value', 'choose_unit',
    'enter_integer', 'choose_polarity', 'preview', 'confirm', 'cancel', 'confirmed',
    'cancelled', 'invalid_choice', 'unknown_evidence',
}

def unique_object(items):
    out = {}
    for key, value in items:
        require(key not in out, f'duplicate JSON key {key!r}')
        out[key] = value
    return out


def require(condition, message):
    if not condition:
        raise ValueError(message)


def read_json(path):
    return json.loads(Path(path).read_text(encoding='utf-8'), object_pairs_hook=unique_object)


def display_normalized(text):
    return ' '.join(unicodedata.normalize('NFKC', text).casefold().split())


def check_translation(pair, location):
    require(isinstance(pair, dict) and set(pair) == set(LANGUAGES), f'bad translation keys: {location}')
    for lang in LANGUAGES:
        text = pair[lang]
        require(isinstance(text, str) and text.strip() == text and bool(text), f'blank display: {location}/{lang}')
        require(not any(unicodedata.category(c).startswith('C') for c in text), f'control/format char: {location}/{lang}')
    require(re.search(r'[A-Za-z]', pair['en']), f'missing English text: {location}')
    require(re.search(r'[А-Яа-яЁё]', pair['ru']), f'missing Russian text: {location}')


def exact_display(labels, kind, value, lang):
    """One-way rendering; only exact canonical value, type and language accepted."""
    if kind == 'bool':
        require(type(value) is bool, 'boolean choice requires a native bool')
        value = 'true' if value else 'false'
    else:
        require(type(value) is str, 'non-boolean choice requires a canonical string')
    require(kind in labels['choices'] and lang in LANGUAGES, 'unknown display kind or language')
    require(value in labels['choices'][kind], 'unknown canonical option')
    return labels['choices'][kind][value][lang]


def choice_values(kind, ids):
    return [s == 'true' for s in ids] if kind == 'bool' else list(ids)


def assert_menu(labels, kind, ids, lang):
    values = choice_values(kind, ids)
    rendered = [exact_display(labels, kind, value, lang) for value in values]
    require(len(set(map(display_normalized, rendered))) == len(rendered),
            f'ambiguous {kind}/{lang} candidate menu')
    return len(rendered)


def verify(labels, vocabulary):
    require(set(labels) == {'schema', 'languages', 'slots', 'choices', 'messages'}, 'unexpected label document fields')
    require(labels['schema'] == 1 and labels['languages'] == list(LANGUAGES), 'schema/language mismatch')
    require(len(vocabulary) == 16, 'wrong reviewed vocabulary length')
    keys = ('scope', 'subject', 'predicate', 'phase')
    require(len({tuple(row[k] for k in keys) for row in vocabulary}) == 16, 'duplicate vocabulary key')
    expected = {k: {row[k] for row in vocabulary} for k in (*keys, 'kind')}
    expected.update({
        'mode': {'source', 'current_evidence'},
        'unit': {u for row in vocabulary for u in row.get('units', [])},
        'enum': {e for row in vocabulary for e in row.get('options', [])},
        'bool': {'true', 'false'},
        'polarity': {'affirmed', 'negated'},
        'control': {'confirm', 'cancel', 'enter-integer'},
    })
    require(set(labels['slots']) == SLOTS, 'missing or unexpected stage labels')
    require(set(labels['messages']) == MESSAGES, 'missing or unexpected message labels')
    require(set(labels['choices']) == set(expected), 'missing or unexpected choice kind')
    localized = 0
    for section in ('slots', 'messages'):
        for name, pair in labels[section].items():
            check_translation(pair, f'{section}/{name}')
            localized += len(LANGUAGES)
    # Global uniqueness is stronger than per-session filtering; then explicitly check filtered menus.
    menus = 0
    for kind, ids in expected.items():
        require(set(labels['choices'][kind]) == ids, f'{kind} canonical coverage mismatch')
        for canonical, pair in labels['choices'][kind].items():
            check_translation(pair, f'{kind}/{canonical}')
            localized += len(LANGUAGES)
            for lang in LANGUAGES:
                visible = pair[lang]
                require(display_normalized(visible) not in set(map(display_normalized, ids)),
                        f'display text is also a canonical option: {kind}/{canonical}/{lang}')
                # Display text cannot be re-submitted as a canonical choice, even if translated uniquely.
                try:
                    exact_display(labels, kind, visible, lang)
                except ValueError:
                    pass
                else:
                    raise ValueError(f'presentation label accepted as ID: {kind}/{canonical}/{lang}')
        for lang in LANGUAGES:
            assert_menu(labels, kind, sorted(ids), lang)
            menus += 1
    for lang in LANGUAGES:
        for scope in sorted(expected['scope']):
            by_scope = [row for row in vocabulary if row['scope'] == scope]
            assert_menu(labels, 'subject', sorted({row['subject'] for row in by_scope}), lang)
            menus += 1
            for subject in sorted({row['subject'] for row in by_scope}):
                by_subject = [row for row in by_scope if row['subject'] == subject]
                assert_menu(labels, 'predicate', sorted({row['predicate'] for row in by_subject}), lang)
                menus += 1
                for predicate in sorted({row['predicate'] for row in by_subject}):
                    by_predicate = [row for row in by_subject if row['predicate'] == predicate]
                    assert_menu(labels, 'phase', sorted({row['phase'] for row in by_predicate}), lang)
                    menus += 1
        for row in vocabulary:
            # Every key has one exact phase and type; no fabricated competing alternatives.
            assert_menu(labels, 'kind', [row['kind']], lang)
            menus += 1
            if row['kind'] == 'enum':
                assert_menu(labels, 'enum', row['options'], lang)
                menus += 1
            elif row['kind'] == 'int':
                assert_menu(labels, 'unit', row['units'], lang)
                menus += 1
            elif row['kind'] == 'bool':
                assert_menu(labels, 'bool', ['true', 'false'], lang)
                menus += 1
            else:
                raise ValueError('unsupported value kind')
    return localized, menus


def expect_invalid(fn, description):
    try:
        fn()
    except (ValueError, KeyError):
        return
    raise ValueError('negative case accepted: ' + description)


def negatives(labels, vocabulary):
    changes = []
    for desc, change in (
        ('missing Russian translation', lambda d: d['slots']['scope'].pop('ru')),
        ('canonical enum omitted', lambda d: d['choices']['enum'].pop('execute')),
        ('duplicate display among enum alternatives', lambda d: d['choices']['enum']['ordinal-ignore-case'].update({'en': d['choices']['enum']['ordinal']['en']})),
        ('casefold collision among controls', lambda d: d['choices']['control']['cancel'].update({'en': d['choices']['control']['confirm']['en'].upper()})),
        ('label equal to canonical option', lambda d: d['choices']['mode']['source'].update({'en': 'SOURCE'})),
        ('unexpected default field', lambda d: d.update({'default': 'source'})),
        ('bidi-format control in translated text', lambda d: d['slots']['scope'].update({'ru': 'Область\u202e'})),
    ):
        broken = copy.deepcopy(labels)
        change(broken)
        expect_invalid(lambda: verify(broken, vocabulary), desc)
        changes.append(desc)
    for desc, fn in (
        ('duplicate JSON keys', lambda: json.loads('{"a":1,"a":2}', object_pairs_hook=unique_object)),
        ('translated Russian scope used as ID', lambda: exact_display(labels, 'scope', labels['choices']['scope']['bridge']['ru'], 'ru')),
        ('string used as native boolean', lambda: exact_display(labels, 'bool', 'true', 'en')),
        ('case-altered canonical ID', lambda: exact_display(labels, 'scope', 'Bridge', 'en')),
        ('unknown language', lambda: exact_display(labels, 'scope', 'bridge', 'de')),
    ):
        expect_invalid(fn, desc)
        changes.append(desc)
    return len(changes)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--labels', default='/tmp/zxc-guided-labels.json')
    parser.add_argument('--vocabulary', default='/tmp/zxc-nl-parser-vocab.json')
    opts = parser.parse_args()
    labels = read_json(opts.labels)
    vocabulary = read_json(opts.vocabulary)
    translations, menus = verify(labels, vocabulary)
    neg_count = negatives(labels, vocabulary)
    print(f'PASS: {len(vocabulary)} vocabulary keys, {translations} bilingual strings, {menus} candidate-menu checks, {neg_count} rejected malformed/ambiguous inputs')
    for path in (opts.labels, opts.vocabulary):
        print(f'{hashlib.sha256(Path(path).read_bytes()).hexdigest()}  {path}')
    print('Display-only validation; does not execute, parse natural language, evaluate claims or qualify session/step IDs.')


if __name__ == '__main__':
    main()
