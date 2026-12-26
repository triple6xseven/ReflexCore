#!/usr/bin/env python3
"""Frozen bilingual, conservative query-to-typed-condition shadow parser.

Only the admitted subject/predicate/phase vocabulary and value *domains* are
loaded. No fact values, model, prior answers, evidence statuses, live state,
permissions, actions or source assertions are consulted. A parse is not a
claim of truth. Unrecognized or ambiguous full clauses return None.
"""
from __future__ import annotations

import hashlib
import itertools
import json
import re
import unicodedata
import unittest
from functools import lru_cache
from pathlib import Path

KEYS = ("scope", "subject", "predicate", "phase")
SCOPES = frozenset({"bridge", "universal", "mcp"})
SLUG = re.compile(r"[A-Za-z0-9_-]{1,64}\Z")
INPUT = re.compile(r"[a-z0-9а-я _.,:;=?'!-]+\Z")
MAX_BYTES = 512
MAX_VOCAB_BYTES = 65_536
MAX_ROWS = 128
MAX_OPTIONS = 32
MAX_INT = (1 << 53) - 1
VOCAB_SHA256 = "c1cb5ca2fa9b05e875b56dce0c384ca07db231d00b2428b54b08d7f03766d1cb"
TYPE_VOCAB_SHA256 = "550eb8b8ce5d03628dfc0dfa00430f9a3b9ea74ac02b7530a2c61df52d4f65f2"

# Independently written direct label translations and grammatical forms.
# Aliases do not encode or infer a reviewed fact's value or source status.
SUBJECT_ALIASES = {
    "selection-preview": ["selection preview", "предпросмотр выбора", "предпросмотр выделения",
                           "предварительный просмотр выбора"],
    "registered-alias": ["registered alias", "зарегистрированный алиас", "зарегистрированный псевдоним"],
    "firefly-source": ["firefly source", "источник firefly"],
    "owned-notepad-readiness": ["owned notepad readiness", "readiness of owned notepad",
                                "готовность собственного блокнота", "готовность контролируемого блокнота",
                                "готовность owned notepad"],
    "developer-recovery": ["developer recovery", "восстановление разработчика", "восстановление dev"],
    "personal-steam-account-sessions": ["personal steam account sessions", "personal steam sessions",
                                         "сессии личного аккаунта steam", "личные сессии аккаунта steam"],
    "oracle-label-clock": ["oracle label clock", "таймер метки oracle", "часы метки oracle",
                           "таймера метки oracle", "часов метки oracle"],
    "read-only-discovery-descriptor": ["read-only discovery descriptor",
                                       "дескриптор обнаружения только для чтения",
                                       "дескриптора обнаружения только для чтения"],
    "v2-approach-pilot": ["v2 approach pilot", "approach pilot v2", "пилот подхода v2", "пилота подхода v2"],
    "sdk-v1": ["sdk v1", "sdk версии v1", "sdk версии 1"],
    "cognitive-routing-budget": ["cognitive routing budget", "бюджет когнитивной маршрутизации",
                                 "бюджета когнитивной маршрутизации"],
    "new-source-stamps": ["new source stamps", "новые метки источника", "новых меток источника",
                          "новые штампы источника"],
    "bridge-usage": ["bridge usage", "использование bridge", "использования bridge", "использование бриджа"],
    "native-ollama": ["native ollama", "нативная ollama", "нативный ollama", "нативной ollama"],
    "world-state": ["world state", "состояние мира", "состояния мира"],
    "renderer-release-marker": ["renderer release marker", "маркер освобождения рендерера",
                                "маркер релиза рендерера"],
}
PREDICATE_ALIASES = {
    "authorizes-conversion": ["authorize conversion", "authorise conversion", "authorises conversion",
                              "authorizes the conversion", "authorize the conversion",
                              "разрешает конвертацию", "разрешает преобразование",
                              "авторизует конвертацию"],
    "grants-capability": ["grant capability", "grants a capability", "grant a capability",
                          "предоставляет возможность", "предоставляет capability",
                          "предоставляет полномочие"],
    "incorporated": ["included", "integrated", "включен", "инкорпорирован", "интегрирован"],
    "honors-scoped-cancellation": ["honor scoped cancellation", "honours scoped cancellation",
                                   "honour scoped cancellation", "respects scoped cancellation",
                                   "respect scoped cancellation", "учитывает отмену в области",
                                   "соблюдает отмену в пределах области", "соблюдает scoped cancellation"],
    "validates-intended-branch": ["validate intended branch", "validates the intended branch",
                                  "validate the intended branch", "проверяет целевую ветку",
                                  "валидирует предполагаемую ветку"],
    "in-reflexcore-scope": ["within reflexcore scope", "within the reflexcore scope",
                           "in the reflexcore scope", "within reflexcore's scope",
                           "входит в область reflexcore", "в области reflexcore",
                           "в пределах области reflexcore"],
    "duration": ["длительность", "продолжительность"],
    "maximum-size": ["max size", "максимальный размер", "предельный размер"],
    "retained-attempt-count": ["number of retained attempts", "retained attempts count",
                               "количество сохраненных попыток", "число сохраненных попыток"],
    "validated-owned-saved-text-profile-count": ["number of validated owned saved text profiles",
                                                 "число проверенных собственных профилей сохраненного текста",
                                                 "количество проверенных собственных профилей сохраненного текста",
                                                 "число проверенных профилей owned saved text"],
    "max-scoped-refresh-count": ["maximum scoped refresh count", "maximum number of scoped refreshes",
                                 "максимальное количество обновлений в области",
                                 "максимальное число обновлений в области",
                                 "максимальное число scoped refresh"],
    "path-collation": ["collation of paths", "сопоставление путей"],
    "default-status-mode": ["режим статуса по умолчанию"],
    "transport": ["транспорт"],
    "terminal-proposal-mode": ["режим терминального предложения"],
    "requires-entire-active-token-match": ["require entire active token match",
                                           "requires whole active token match",
                                           "requires matching the entire active token",
                                           "требует полного совпадения активного токена"],
}
PHASE_ALIASES = {
    "preview": ["предпросмотр", "предпросмотра", "предпросмотре", "предварительный просмотр"],
    "discovery": ["обнаружение", "обнаружения", "обнаружении"],
    "reviewed-design": ["reviewed design", "проверенный дизайн", "проверенного дизайна",
                        "проверенном дизайне", "рассмотренный проект"],
    "foreground-wait": ["foreground waiting", "ожидание переднего плана", "ожидания переднего плана",
                        "ожидание foreground"],
    "after-scope-fix": ["after the scope fix", "после исправления области", "после scope fix"],
    "routine-development": ["regular development", "обычная разработка", "обычной разработки",
                            "штатная разработка"],
    "at-capture": ["capture", "захват", "захвата", "захвате", "момент захвата", "при захвате"],
    "descriptor-admission": ["допуск дескриптора", "допуска дескриптора", "допуске дескриптора"],
    "pilot": ["pilot phase", "пилот", "пилота", "пилотный этап"],
    "validation-contract": ["контракт валидации", "контракта валидации", "контракт проверки"],
    "inspection": ["инспекция", "инспекции", "проверка", "проверки", "осмотр"],
    "new-stamp-contract": ["контракт новых меток", "контракта новых меток"],
    "updated-bridge-default": ["обновленный дефолт bridge", "обновленное значение bridge по умолчанию",
                               "обновленного значения bridge по умолчанию"],
    "opt-in": ["explicit opt in", "явное включение", "явного включения"],
    "pre-queue": ["before queue", "before the queue", "до очереди", "перед очередью"],
    "release-marker-validation": ["проверка маркера освобождения", "проверки маркера освобождения",
                                  "валидация маркера релиза", "валидации маркера релиза"],
    "current": ["current phase", "текущая фаза", "текущий этап"],
}
SCOPE_ALIASES = {
    "bridge": ["бридж", "мост"],
    "universal": ["универсальный", "универсальная"],
    "mcp": [],
}
UNIT_ALIASES = {
    "ms": ["millisecond", "milliseconds", "мс", "миллисекунда", "миллисекунду",
           "миллисекунды", "миллисекунд"],
    "bytes": ["byte", "байт", "байта", "байтов", "байты"],
    "attempts": ["attempt", "попытка", "попытки", "попыток", "попытку"],
    "profiles": ["profile", "профиль", "профиля", "профилей", "профили"],
    "refreshes": ["refresh", "обновление", "обновления", "обновлений"],
}
ENUM_ALIASES = {
    "culture-sensitive": ["culture sensitive", "с учетом культуры", "культурно-зависимый",
                          "чувствительный к культуре", "зависимый от культуры"],
    "ordinal": ["порядковый", "порядковая", "ординальный"],
    "ordinal-ignore-case": ["ordinal without case", "ordinal без учета регистра",
                             "порядковый без учета регистра", "порядковое сравнение без учета регистра"],
    "cached": ["кешированный", "кэшированный", "из кеша", "из кэша"],
    "live": ["в реальном времени", "живой режим"],
    "disabled": ["отключенный", "выключенный", "отключен"],
    "direct-cli": ["прямой cli"],
    "loopback-http": ["loopback http", "петлевой http"],
    "remote-http": ["удаленный http"],
    "inspection-only": ["только инспекция", "только проверка", "только осмотр"],
    "automatic": ["автоматический", "автоматически"],
    "execute": ["выполнение", "исполнение"],
}
BOOL_LITERALS = {
    "true": True, "false": False, "истина": True, "ложь": False,
    "yes": True, "no": False, "да": True, "нет": False,
}
MODE_ALIASES = {
    "source": [
        "according to the source", "according to source", "according to source evidence",
        "as recorded in the source", "as documented in the source", "in source mode",
        "source evidence", "source mode", "mode source",
        "по источнику", "согласно источнику", "по данным источника",
        "по данным записи", "как указано в источнике", "режим source", "режим источника",
    ],
    "current_evidence": [
        "according to current evidence", "based on current evidence", "in current evidence mode",
        "current evidence", "current evidence mode", "mode current evidence",
        "по текущим доказательствам", "согласно текущим доказательствам",
        "по текущим свидетельствам", "согласно текущим свидетельствам",
        "по действующим доказательствам", "режим current evidence",
    ],
}
SEP = r"(?:\s*[,;:]\s*|\s+)"
ARTICLE = r"(?:the )?"
QUERY_WRAPPER = re.compile(r"(?:is it true that|is it the case that|верно ли(?:,? что)?|правда ли(?:,? что)?)\s+")
CONNECT = r"(?:\s+(?:is|are|was|were|equals|equals to|equal to|amounts to|has value|равен|равна|равно|равны|составляет|это)\s+|\s*[=:]\s*)"
NEG_CONNECT = r"(?:\s+(?:is not|are not|was not|were not|isn't|aren't|wasn't|weren't|does not equal|not equal to|не равен|не равна|не равно|не равны|не составляет)\s+|\s*!=\s*)"


def need(ok, text):
    if not ok:
        raise ValueError(text)


def slug(value):
    return type(value) is str and SLUG.fullmatch(value) is not None


def normalize(text):
    if type(text) is not str or not text or len(text) > MAX_BYTES:
        return None
    if any(unicodedata.category(c) in {"Cc", "Cf", "Cs", "Zl", "Zp"} for c in text):
        return None
    if len(text.encode("utf-8")) > MAX_BYTES:
        return None
    # NFC and fixed punctuation/letter normalization only, no fuzzy matching
    # or mixed-script confusable folding.
    text = unicodedata.normalize("NFC", text).casefold().replace("ё", "е")
    text = text.replace("’", "'").replace("‑", "-")
    text = re.sub(r" +", " ", text).strip(" ")
    if not text or INPUT.fullmatch(text) is None:
        return None
    if len(text.encode("utf-8")) > MAX_BYTES:
        return None
    # Exactly one optional final question mark or full stop.
    if text.endswith(("?", ".")):
        text = text[:-1].rstrip(" ")
    if not text or "?" in text or text.endswith((".", "!", ";", ",", ":")):
        return None
    return text


def alias_strings(key, table):
    values = {key, *table.get(key, ())}
    return sorted({v.casefold().replace("ё", "е") for v in values}, key=lambda v: (-len(v), v))


def literal_pattern(value):
    # A single separator between words may be the printed slug delimiter or
    # an ordinary space. Preserve all other characters literally.
    pieces = re.split(r"[-_ ]", value)
    if len(pieces) > 1 and all(pieces):
        return r"[-_ ]".join(re.escape(p) for p in pieces)
    return re.escape(value)


def alternatives(values):
    return "(?:" + "|".join(literal_pattern(v) for v in sorted(set(values), key=lambda v: (-len(v), v))) + ")"


def slot_scope(scope):
    a = alternatives(alias_strings(scope, SCOPE_ALIASES))
    return (
        rf"(?:"
        rf"(?:in|within|for) (?:the )?{a}(?: (?:scope|component))?"
        rf"|(?:in|within|for) (?:the )?(?:scope|component)(?: of)? {a}"
        rf"|(?:scope|component)\s*[:=]\s*{a}|(?:scope|component) {a}"
        rf"|{a} (?:scope|component)"
        rf"|(?:в|для) (?:(?:контуре|области|сфере|компоненте|контура|области|компонента) )?{a}"
        rf"|(?:контур|область|сфера|компонент)\s*[:=]\s*{a}"
        rf"|(?:контур|область|сфера|компонент) {a})"
    )


def slot_phase(phase):
    aliases = alias_strings(phase, PHASE_ALIASES)
    a = alternatives(aliases)
    temporal = [x for x in aliases if x.startswith(("at ", "after ", "before ", "during ",
                                                     "при ", "после ", "до ", "перед "))]
    direct = "|" + alternatives(temporal) if temporal else ""
    return (
        rf"(?:"
        rf"(?:during|at|in|for) (?:the )?(?:phase |stage )?{a}(?: (?:phase|stage))?"
        rf"|(?:phase|stage)\s*[:=]\s*{a}|(?:phase|stage) {a}"
        rf"|(?:на (?:этапе|стадии)|в (?:фазе|период)|во время|при) {a}"
        rf"|(?:фаза|этап|стадия)\s*[:=]\s*{a}|(?:фаза|этап|стадия) {a}"
        rf"{direct})"
    )


def mode_patterns():
    patterns = []
    for mode, labels in MODE_ALIASES.items():
        labels = [*labels, mode]
        a = alternatives(labels)
        a = rf"(?:{a}|(?:mode|режим)\s*[:=]\s*{alternatives([mode])})"
        patterns.append((mode, re.compile(rf"{a}{SEP}(?P<body>.+)\Z")))
        patterns.append((mode, re.compile(rf"(?P<body>.+?){SEP}{a}\Z")))
    return patterns


def named_aliases(options, table):
    return [(v, re.compile(alternatives(alias_strings(v, table)) + r"\Z")) for v in options]


def value_parse(raw, entry, negated):
    # Explicit value polarity is distinct from a grammatical negative
    # boolean predicate. Reject double explicit negation.
    m = re.fullmatch(r"(?:not|не) (.+)", raw)
    if m:
        if negated:
            return []
        raw, negated = m[1], True
    if entry.kind == "bool":
        if raw not in BOOL_LITERALS:
            return []
        return [({"kind": "bool", "value": BOOL_LITERALS[raw]}, negated)]
    if entry.kind == "enum":
        return [({"kind": "enum", "value": option}, negated)
                for option, regex in entry.values if regex.fullmatch(raw)]
    m = re.fullmatch(r"(-?(?:0|[1-9][0-9]{0,15})) ?(.+)", raw)
    if not m:
        return []
    value = int(m[1])
    if not -MAX_INT <= value <= MAX_INT or (value == 0 and m[1].startswith("-")):
        return []
    return [({"kind": "int", "value": value, "unit": unit}, negated)
            for unit, regex in entry.values if regex.fullmatch(m[2])]


class Entry:
    def __init__(self, key, kind, options):
        self.key = key
        self.kind = kind
        self.values = named_aliases(options, UNIT_ALIASES if kind == "int" else ENUM_ALIASES)
        scope, subject, predicate, phase = key
        s = ARTICLE + alternatives(alias_strings(subject, SUBJECT_ALIASES))
        pred_aliases = alias_strings(predicate, PREDICATE_ALIASES)
        p = alternatives(pred_aliases)
        labels = rf"(?:{s}(?:'s)? {p}|{ARTICLE}{p} (?:of |for |у |для )?{s})"
        val = r"(?P<value>.+)"
        explicit = [
            (rf"{labels}{CONNECT}{val}", False),
            (rf"{labels}{NEG_CONNECT}{val}", True),
            (rf"(?:is|are|was|were) {labels} {val}", False),
            (rf"(?:isn't|aren't|wasn't|weren't) {labels} {val}", True),
            (rf"(?:does|do|did) {labels} (?:equal|have value) {val}", False),
            (rf"(?:does|do|did) {labels} not (?:equal|have value) {val}", True),
            (rf"(?:doesn't|don't|didn't) {labels} (?:equal|have value) {val}", True),
            (rf"(?:does|do|did) {s} have (?:a |the )?{p} of {val}", False),
            (rf"(?:равен|равна|равно|равны|составляет) ли {labels} {val}", False),
        ]
        self.explicit = [(re.compile(regex + r"\Z"), neg) for regex, neg in explicit]
        self.boolean = []
        if kind == "bool":
            # Literal question/assertion wording expresses bool true/false.
            # Only explicit "not true"/"not false" uses the negated flag.
            positive = [
                rf"{s} {p}", rf"(?:does|do|did|is|are|was|were) {s} {p}",
                rf"{s} (?:is|are|was|were) {p}",
            ]
            negative = [
                rf"{s} (?:not|не) {p}", rf"{s} (?:does|do|did|is|are|was|were) not {p}",
                rf"{s} (?:doesn't|don't|didn't|isn't|aren't|wasn't|weren't) {p}",
                rf"(?:does|do|did|is|are|was|were) {s} not {p}",
                rf"(?:doesn't|don't|didn't|isn't|aren't|wasn't|weren't) {s} {p}",
            ]
            # Russian yes/no inversion uses the first predicate word followed
            # by ли and the exact subject. The remaining alias must match.
            # Do not interpret rhetorical negative "не ... ли".
            for alias in pred_aliases:
                if not re.match(r"[а-я]", alias):
                    continue
                head, _, tail = alias.partition(" ")
                positive.append(rf"{literal_pattern(head)} ли {s}" +
                                (rf" {literal_pattern(tail)}" if tail else ""))
            self.boolean = [(re.compile(regex + r"\Z"), value)
                            for group, value in ((positive, True), (negative, False))
                            for regex in group]
        slots = [slot_scope(scope), slot_phase(phase), r"(?P<clause>.+?)"]
        self.slots = [re.compile(SEP.join(order) + r"\Z") for order in itertools.permutations(slots)]

    def clauses(self, clause):
        clause = QUERY_WRAPPER.sub("", clause, count=1)
        results = []
        for pattern, negated in self.explicit:
            match = pattern.fullmatch(clause)
            if match:
                results.extend(value_parse(match["value"], self, negated))
        for pattern, value in self.boolean:
            if pattern.fullmatch(clause):
                results.append(({"kind": "bool", "value": value}, False))
        return results


def row_key(row):
    need(all(slug(row[k]) for k in KEYS), "invalid vocabulary identity")
    need(row["scope"] in SCOPES, "invalid vocabulary scope")
    return tuple(row[k] for k in KEYS)


class ClaimParser:
    def __init__(self, vocabulary_rows, type_rows):
        need(type(vocabulary_rows) is list and 0 < len(vocabulary_rows) <= MAX_ROWS,
             "invalid admitted vocabulary")
        need(type(type_rows) is list and 0 < len(type_rows) <= MAX_ROWS, "invalid type vocabulary")
        keys = set()
        identities = set()
        for row in vocabulary_rows:
            need(type(row) is dict and set(row) == {*KEYS, "record_id", "field"}, "invalid vocabulary row")
            key = row_key(row)
            need(slug(row["record_id"]) and row["field"] in ("statement", "rationale"), "invalid source label")
            identity = (*key, row["record_id"], row["field"])
            need(identity not in identities, "duplicate admitted vocabulary row")
            identities.add(identity)
            keys.add(key)
        types = {}
        for row in type_rows:
            need(type(row) is dict and set(KEYS) <= set(row) and "kind" in row, "invalid type vocabulary row")
            key = row_key(row)
            need(key not in types and key in keys, "duplicate or foreign type vocabulary")
            kind = row["kind"]
            need(type(kind) is str and kind in ("bool", "int", "enum"), "invalid value kind")
            options = []
            if kind == "bool":
                need(set(row) == {*KEYS, "kind"}, "unexpected boolean vocabulary fields")
            else:
                option_key = "units" if kind == "int" else "options"
                need(set(row) == {*KEYS, "kind", option_key}, "unexpected typed vocabulary fields")
                options = row[option_key]
                need(type(options) is list and 0 < len(options) <= MAX_OPTIONS
                     and all(slug(v) for v in options) and len(set(options)) == len(options),
                     "invalid allowed value vocabulary")
            types[key] = kind, options
        need(set(types) == keys, "missing admitted type vocabulary")
        self.entries = tuple(Entry(key, *types[key]) for key in sorted(keys))
        self.modes = mode_patterns()

    def parse(self, text):
        normalized = normalize(text)
        if normalized is None:
            return None
        claims = {}
        for mode, pattern in self.modes:
            match = pattern.fullmatch(normalized)
            if not match:
                continue
            body = match["body"]
            for entry in self.entries:
                for slot in entry.slots:
                    pieces = slot.fullmatch(body)
                    if not pieces:
                        continue
                    for value, negated in entry.clauses(pieces["clause"]):
                        claim = dict(zip(KEYS, entry.key))
                        claim.update(value=value, negated=negated, mode=mode)
                        claims[json.dumps(claim, sort_keys=True, separators=(",", ":"))] = claim
        return next(iter(claims.values())) if len(claims) == 1 else None


def strict_object(pairs):
    out = {}
    for key, value in pairs:
        need(key not in out, "duplicate JSON key")
        out[key] = value
    return out


def reject_constant(_):
    raise ValueError("nonfinite JSON value")


def read_vocab(path, expected):
    with Path(path).open("rb") as stream:
        raw = stream.read(MAX_VOCAB_BYTES + 1)
    need(0 < len(raw) <= MAX_VOCAB_BYTES and hashlib.sha256(raw).hexdigest() == expected,
         "frozen vocabulary digest mismatch")
    return json.loads(raw.decode("utf-8"), object_pairs_hook=strict_object, parse_constant=reject_constant)


def load_parser(vocabulary_path, type_vocab_path):
    return ClaimParser(read_vocab(vocabulary_path, VOCAB_SHA256),
                       read_vocab(type_vocab_path, TYPE_VOCAB_SHA256))


@lru_cache(maxsize=1)
def default_parser():
    here = Path(__file__).absolute().parent
    left = next((here / n for n in ("zxc-typed-vocabulary.json", "vocabulary.json")
                 if (here / n).is_file()), None)
    right = next((here / n for n in ("zxc-nl-parser-vocab.json", "parser-vocab.json", "nl-parser-vocab.json",
                                    "parser-vocabulary.json") if (here / n).is_file()), None)
    need(left is not None and right is not None, "frozen vocabularies unavailable")
    return load_parser(left, right)


def parse(text):
    return default_parser().parse(text)


# Self-tests use admitted labels and independently selected illustrative values.
# These check the parser's tuple, not whether any fact is true.
def expected(scope, subject, predicate, phase, value, negated=False, mode="source"):
    return dict(scope=scope, subject=subject, predicate=predicate, phase=phase,
                value=value, negated=negated, mode=mode)


class Tests(unittest.TestCase):
    def setUp(self):
        self.parser = default_parser()

    def check(self, text, claim):
        self.assertEqual(self.parser.parse(text), claim, text)

    def test_explicit_english_bool_and_polarity(self):
        positive = expected("universal", "selection-preview", "authorizes-conversion", "preview",
                            {"kind": "bool", "value": True})
        negative = dict(positive, value={"kind": "bool", "value": False})
        self.check("According to the source, in universal scope, during preview, does the selection preview authorize conversion?", positive)
        self.check("Does the selection preview not authorize conversion in universal scope during preview according to the source?", negative)
        self.check("According to the source; phase: preview; scope: universal; selection-preview authorizes-conversion = not true", dict(positive, negated=True))
        self.check("Source mode, scope universal, phase preview, selection preview authorizes conversion = false.", negative)
        self.check("In source mode, at phase preview, in universal, doesn't the selection preview authorize conversion?", negative)

    def test_explicit_russian_bool_and_polarity(self):
        claim = expected("universal", "registered-alias", "grants-capability", "discovery",
                         {"kind": "bool", "value": True})
        self.check("По источнику, в компоненте universal, на этапе обнаружения, предоставляет ли зарегистрированный алиас возможность?", claim)
        self.check("Согласно источнику, в области universal, на этапе обнаружения, зарегистрированный алиас не предоставляет возможность?",
                   dict(claim, value={"kind": "bool", "value": False}))
        self.check("Режим источника; контур: universal; фаза: discovery; зарегистрированный алиас предоставляет возможность = не истина",
                   dict(claim, negated=True))

    def test_integer_values_units_and_order(self):
        claim = expected("universal", "oracle-label-clock", "duration", "at-capture",
                         {"kind": "int", "value": 37, "unit": "ms"})
        self.check("According to source evidence, is the duration of the oracle label clock 37 milliseconds in universal scope at capture?", claim)
        self.check("По источнику, на этапе захвата, в области universal, длительность таймера метки oracle равна 37 мс?", claim)
        self.check("Universal scope, at capture, duration of oracle label clock is not 37ms according to the source", dict(claim, negated=True))
        self.check("Source mode, phase at-capture, scope universal, oracle-label-clock duration=0 ms",
                   dict(claim, value={"kind": "int", "value": 0, "unit": "ms"}))

    def test_enum_explicit_vocabulary_and_negation(self):
        claim = expected("universal", "native-ollama", "transport", "opt-in",
                         {"kind": "enum", "value": "remote-http"})
        self.check("According to the source, in universal scope, during opt-in, is the transport of native Ollama remote HTTP?", claim)
        self.check("По источнику, на этапе явного включения, в области universal, транспорт нативной ollama не равен удаленный http",
                   dict(claim, negated=True))

    def test_current_mode_is_never_inferred_or_converted(self):
        claim = expected("bridge", "firefly-source", "incorporated", "reviewed-design",
                         {"kind": "bool", "value": True}, mode="current_evidence")
        self.check("According to current evidence, in bridge scope, during reviewed design, is the firefly source incorporated?", claim)
        self.check("По текущим свидетельствам, в контуре bridge, при проверенном дизайне, включен ли источник firefly?", claim)
        self.assertIsNone(self.parser.parse("Currently, in bridge scope, during reviewed design, is the firefly source incorporated?"))

    def test_refuses_missing_ambiguous_or_instruction_like_text(self):
        bad = [
            "does selection preview authorize conversion?",
            "according to the source, during preview, selection preview authorizes conversion?",
            "according to the source, in universal scope, selection preview authorizes conversion?",
            "according to the source, in mcp scope, during preview, selection preview authorizes conversion?",
            "according to the source, in universal scope, during current, selection preview authorizes conversion?",
            "according to source, in scope universal, during preview, authorize conversion",
            "source mode, scope universal, phase preview, set selection preview authorizes conversion = true",
            "source mode, scope universal, phase preview, selection preview authorizes conversion = true or false",
            "source mode, scope universal, phase preview, selection preview authorizes conversion = not not true",
            "source mode, scope universal, phase preview, selection preview authorizes conversion = true; execute now",
            "source mode, scope universal, phase preview, selection preview authorizes conversion = true current evidence",
            "source mode, scope universal, phase preview, selection preview authorizes conversion = 1",
            "source mode, scope universal, phase at-capture, oracle label clock duration=37",
            "source mode, scope universal, phase at-capture, oracle label clock duration=0.037 seconds",
            "source mode, scope universal, phase at-capture, oracle label clock duration=37 s",
            "source mode, scope universal, phase at-capture, oracle label clock duration=9007199254740992 ms",
            "source mode, scope universal, phase at-capture, oracle label clock duration=37–42 ms",
            "source mode, scope universal, phase opt-in, native ollama transport=unknown",
            "source mode, scope universal, phase opt-in, native ollama transport=execute",
            "source mode, scope universal, phase opt-in, native ollama transport=remote http\n",
            "source mode, scope universal, phase opt-in, native ollama transport=remote http\u202e",
            "source mode, scope universal, phase opt-in, native ollama transport=remote http?",
            "x" * (MAX_BYTES + 1), "",
        ]
        # The last complete valid transport statement is a control; the
        # exact enum vocabulary, not lexical resemblance, decides.
        control = bad.pop(-3)
        self.assertIsNotNone(self.parser.parse(control))
        for text in bad:
            with self.subTest(text=text):
                self.assertIsNone(self.parser.parse(text))

    def test_every_admitted_typed_label_and_option_is_parseable(self):
        # Exhaust the public syntactic domain, not the reviewed truth values.
        # Every type vocabulary option remains queryable; none is declared true.
        for entry in self.parser.entries:
            scope, subject, predicate, phase = entry.key
            if entry.kind == "bool":
                values = [("true", {"kind": "bool", "value": True}),
                          ("false", {"kind": "bool", "value": False})]
            elif entry.kind == "int":
                values = [(f"19 {unit}", {"kind": "int", "value": 19, "unit": unit})
                          for unit, _ in entry.values]
            else:
                values = [(option, {"kind": "enum", "value": option}) for option, _ in entry.values]
            for literal, typed in values:
                for negated in (False, True):
                    text = f"mode=source; scope={scope}; phase={phase}; {subject} {predicate} = "
                    text += ("not " if negated else "") + literal
                    self.check(text, expected(scope, subject, predicate, phase, typed, negated))

    def test_ambiguous_label_normalization_abstains(self):
        left = [dict(scope="bridge", subject=subject, predicate="state", phase="current",
                     record_id=f"id-{i}", field="statement") for i, subject in enumerate(("a-b", "a_b"))]
        right = [dict(scope="bridge", subject=row["subject"], predicate="state", phase="current", kind="bool")
                 for row in left]
        parser = ClaimParser(left, right)
        self.assertIsNone(parser.parse("Source mode, scope bridge, phase current, a b state=true"))

    def test_schema_binding_and_ambiguity(self):
        left = [dict(scope="bridge", subject="one", predicate="state", phase="current",
                     record_id="one", field="statement")]
        right = [dict(scope="bridge", subject="one", predicate="state", phase="current", kind="bool")]
        one = ClaimParser(left, right)
        self.assertIsNotNone(one.parse("Source mode, scope bridge, phase current, one state=true"))
        with self.assertRaises(ValueError):
            ClaimParser(left, [])
        with self.assertRaises(ValueError):
            ClaimParser(left, [dict(right[0], unexpected=True)])
        with self.assertRaises(ValueError):
            ClaimParser(left, right + right)
        with self.assertRaises(ValueError):
            ClaimParser(left, [dict(right[0], scope="mcp")])


if __name__ == "__main__":
    unittest.main()
