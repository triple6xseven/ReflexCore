#!/usr/bin/env python3
"""Immutable guided typed-query session research prototype.

Menus expose only explicit canonical choices from the reviewed public label/
type vocabulary. A confirmed claim is a read-only query, not permission,
evidence, live state, an effect, or a request to execute anything.

The caller supplies a unique fresh session ID and owns the latest immutable
State. Choice digests bind this session, vocabulary, stage, revision and
selection history; they are not signatures or authentication. There is no
clock, expiry service, persistence or global replay registry. Cancel a
session when an external deadline expires. Old valid immutable snapshots can
be viewed (and replayed against themselves): prevention of that misuse
requires caller ownership of the latest authoritative State. Never restore
an older snapshot or reuse a session ID as an authorization mechanism.
"""
from __future__ import annotations

import hashlib
import json
import re
import unittest
from pathlib import Path
from types import MappingProxyType
from typing import NamedTuple

SCHEMA = "reflexcore.guided-query.v1"
KEYS = ("scope", "subject", "predicate", "phase")
SCOPES = frozenset({"bridge", "universal", "mcp"})
FIELDS = ("statement", "rationale")
MODES = ("source", "current_evidence")
POLARITIES = ("affirmed", "negated")
TERMINALS = frozenset({"confirmed", "cancelled"})
STAGES = frozenset((*KEYS, "mode", "typed_value", "unit", "integer", "polarity", "preview", *TERMINALS))
SLUG = re.compile(r"[A-Za-z0-9_-]{1,64}\Z")
SESSION = re.compile(r"(?:[0-9a-f]{32}|[0-9a-f]{64})\Z")
SHA256 = re.compile(r"[0-9a-f]{64}\Z")
DECIMAL = re.compile(r"(?:0|-?[1-9][0-9]{0,15})\Z")
MAX_INT = (1 << 53) - 1
MAX_ROWS = 128
MAX_OPTIONS = 32
MAX_REVISION = 10
MAX_VOCAB_BYTES = 65_536
VOCAB_SHA256 = "c1cb5ca2fa9b05e875b56dce0c384ca07db231d00b2428b54b08d7f03766d1cb"
TYPE_VOCAB_SHA256 = "550eb8b8ce5d03628dfc0dfa00430f9a3b9ea74ac02b7530a2c61df52d4f65f2"
REQUEST_KEYS = frozenset({"session_id", "vocab_revision", "stage", "revision", "choice_id"})


class State(NamedTuple):
    session_id: str
    vocab_revision: str
    stage: str
    revision: int
    # History entries are exactly (stage, chosen primitive value). No nested
    # dict/list or references to a mutable view. Integer input is stored as int.
    selections: tuple[tuple[str, str | bool | int], ...]


def need(ok, message):
    if not ok:
        raise ValueError(message)


def matches(regex, value):
    return type(value) is str and regex.fullmatch(value) is not None


def slug(value):
    return matches(SLUG, value)


def selectable(value):
    # Cancel is present on every active menu. No vocabulary label may
    # masquerade as that same choice value.
    return slug(value) and value != "cancel"


def canonical(value):
    return json.dumps(value, ensure_ascii=True, sort_keys=True,
                      separators=(",", ":"), allow_nan=False).encode("utf-8")


def sha(value):
    return hashlib.sha256(value).hexdigest()


def exact_equal(left, right):
    # Never confuse a JSON boolean with an integer.
    return type(left) is type(right) and left == right


def row_key(row):
    need(all(selectable(row[k]) for k in KEYS), "invalid vocabulary identity")
    need(row["scope"] in SCOPES, "invalid vocabulary scope")
    return tuple(row[k] for k in KEYS)


def validated_vocabulary(vocabulary_rows, type_rows):
    need(type(vocabulary_rows) is list and 0 < len(vocabulary_rows) <= MAX_ROWS,
         "invalid admitted vocabulary")
    need(type(type_rows) is list and 0 < len(type_rows) <= MAX_ROWS, "invalid type vocabulary")
    admitted = {}
    keys = set()
    for row in vocabulary_rows:
        need(type(row) is dict and set(row) == {*KEYS, "record_id", "field"}, "invalid vocabulary row")
        key = row_key(row)
        need(slug(row["record_id"]) and type(row["field"]) is str and row["field"] in FIELDS,
             "invalid source label")
        identity = (*key, row["record_id"], row["field"])
        need(identity not in admitted, "duplicate admitted vocabulary row")
        admitted[identity] = dict(row)
        keys.add(key)
    specs = {}
    canonical_types = {}
    for row in type_rows:
        need(type(row) is dict and set(KEYS) <= set(row) and "kind" in row, "invalid type vocabulary row")
        key = row_key(row)
        need(key not in specs and key in keys, "duplicate or foreign type vocabulary")
        kind = row["kind"]
        need(type(kind) is str and kind in ("bool", "int", "enum"), "invalid value kind")
        options = ()
        copy = dict(zip(KEYS, key), kind=kind)
        if kind == "bool":
            need(set(row) == {*KEYS, "kind"}, "unexpected boolean vocabulary fields")
        else:
            option_key = "units" if kind == "int" else "options"
            need(set(row) == {*KEYS, "kind", option_key}, "unexpected typed vocabulary fields")
            domain = row[option_key]
            need(type(domain) is list and 0 < len(domain) <= MAX_OPTIONS
                 and all(selectable(v) for v in domain) and len(set(domain)) == len(domain),
                 "invalid allowed value vocabulary")
            options = tuple(sorted(domain))
            copy[option_key] = list(options)
        specs[key] = (kind, options)
        canonical_types[key] = copy
    need(set(specs) == keys, "missing admitted type vocabulary")
    revision = sha(canonical({
        "schema": SCHEMA,
        "vocabulary": [admitted[k] for k in sorted(admitted)],
        "types": [canonical_types[k] for k in sorted(canonical_types)],
    }))
    return tuple(sorted(keys)), MappingProxyType(specs), revision


class GuidedQuery:
    def __init__(self, vocabulary_rows, type_rows):
        self._keys, self._types, self._vocab_revision = validated_vocabulary(vocabulary_rows, type_rows)

    @property
    def vocab_revision(self):
        return self._vocab_revision

    def start(self, session_id):
        need(matches(SESSION, session_id), "invalid session ID")
        return State(session_id, self.vocab_revision, "scope", 0, ())

    def _spec(self, selected):
        key = tuple(selected.get(k) for k in KEYS)
        need(key in self._types, "unadmitted typed condition identity")
        return self._types[key]

    def _values(self, stage, selected):
        if stage in TERMINALS:
            return []
        if stage in KEYS:
            idx = KEYS.index(stage)
            prefix = tuple(selected[k] for k in KEYS[:idx])
            values = sorted({key[idx] for key in self._keys if key[:idx] == prefix})
            need(bool(values), "empty admitted vocabulary branch")
        elif stage == "mode":
            values = list(MODES)
        elif stage == "typed_value":
            kind, options = self._spec(selected)
            values = [False, True] if kind == "bool" else (["int"] if kind == "int" else list(options))
        elif stage == "unit":
            kind, options = self._spec(selected)
            need(kind == "int", "unit stage only for integer values")
            values = list(options)
        elif stage == "integer":
            need(self._spec(selected)[0] == "int" and "unit" in selected, "missing explicit integer unit")
            values = ["enter-integer"]
        elif stage == "polarity":
            values = list(POLARITIES)
        elif stage == "preview":
            values = ["confirm"]
        else:
            raise ValueError("unknown guided stage")
        return [*values, "cancel"]

    def _claim(self, selected):
        kind, _ = self._spec(selected)
        if kind == "int":
            value = {"kind": "int", "value": selected["integer"], "unit": selected["unit"]}
        else:
            value = {"kind": kind, "value": selected["typed_value"]}
        claim = {k: selected[k] for k in KEYS}
        claim.update(value=value, negated=selected["polarity"] == "negated", mode=selected["mode"])
        return claim

    def _advance(self, stage, selected, choice):
        """Apply one accepted primitive choice to a private local context."""
        need(stage not in TERMINALS, "terminal guided session")
        if exact_equal(choice, "cancel"):
            return "cancelled"
        if stage == "integer":
            need(type(choice) is int and -MAX_INT <= choice <= MAX_INT, "invalid integer history")
        else:
            need(any(exact_equal(choice, offered) for offered in self._values(stage, selected)),
                 "choice not admitted in this stage")
        if stage == "preview":
            need(exact_equal(choice, "confirm"), "preview requires explicit confirmation")
            return "confirmed"
        selected[stage] = choice
        if stage in KEYS:
            idx = KEYS.index(stage)
            return KEYS[idx + 1] if idx + 1 < len(KEYS) else "mode"
        if stage == "mode":
            return "typed_value"
        if stage == "typed_value":
            return "unit" if self._spec(selected)[0] == "int" else "polarity"
        if stage == "unit":
            return "integer"
        if stage == "integer":
            return "polarity"
        if stage == "polarity":
            return "preview"
        raise ValueError("unknown guided transition")

    def _context(self, state):
        """Validate even externally reconstructed states by full history replay.

        This validation establishes shape and grammar only, not whether an
        external caller actually made these choices or owns its session.
        """
        need(type(state) is State and matches(SESSION, state.session_id)
             and type(state.vocab_revision) is str and state.vocab_revision == self.vocab_revision
             and type(state.stage) is str and state.stage in STAGES
             and type(state.revision) is int and 0 <= state.revision <= MAX_REVISION
             and type(state.selections) is tuple and len(state.selections) == state.revision,
             "invalid or foreign guided state")
        selected = {}
        stage = "scope"
        for entry in state.selections:
            need(type(entry) is tuple and len(entry) == 2 and type(entry[0]) is str
                 and entry[0] == stage and type(entry[1]) in (str, bool, int),
                 "invalid guided selection history")
            stage = self._advance(stage, selected, entry[1])
        need(stage == state.stage, "guided stage does not match history")
        return selected

    def _choice_id(self, state, selected, value):
        binding = {
            "schema": SCHEMA, "session_id": state.session_id, "vocab_revision": state.vocab_revision,
            "stage": state.stage, "revision": state.revision, "selections": state.selections,
            "value": value,
        }
        if state.stage == "preview" and exact_equal(value, "confirm"):
            # Bind the entire exact proposed claim including mode, polarity,
            # selected unit and typed value, not just the word "confirm".
            binding["claim"] = self._claim(selected)
        return sha(canonical(binding))

    def view(self, state):
        selected = self._context(state)
        result = {
            "session_id": state.session_id, "vocab_revision": self.vocab_revision,
            "stage": state.stage, "revision": state.revision,
            "choices": [{"id": self._choice_id(state, selected, value), "value": value}
                        for value in self._values(state.stage, selected)],
        }
        if state.stage == "integer":
            result["input"] = {
                "kind": "canonical_integer", "min": -MAX_INT, "max": MAX_INT, "unit": selected["unit"],
            }
        if state.stage == "preview":
            result["preview"] = self._claim(selected)
        return result

    def transition(self, state, request):
        selected = self._context(state)
        need(state.stage not in TERMINALS, "terminal guided session")
        need(type(request) is dict and set(request) in (REQUEST_KEYS, REQUEST_KEYS | {"value"}),
             "invalid guided request fields")
        need(type(request["session_id"]) is str and request["session_id"] == state.session_id
             and type(request["vocab_revision"]) is str and request["vocab_revision"] == self.vocab_revision
             and type(request["stage"]) is str and request["stage"] == state.stage
             and type(request["revision"]) is int and request["revision"] == state.revision
             and matches(SHA256, request["choice_id"]),
             "stale or foreign guided request")
        # Hash match is a scoped selector, never an authorization token.
        matched = [value for value in self._values(state.stage, selected)
                   if self._choice_id(state, selected, value) == request["choice_id"]]
        need(len(matched) == 1, "stale, foreign, or unknown guided choice")
        value = matched[0]
        if state.stage == "integer" and exact_equal(value, "enter-integer"):
            need(set(request) == REQUEST_KEYS | {"value"} and matches(DECIMAL, request["value"]),
                 "integer stage requires canonical decimal string")
            value = int(request["value"])
            need(-MAX_INT <= value <= MAX_INT, "integer outside exact value domain")
        else:
            need(set(request) == REQUEST_KEYS, "unexpected caller value")
        claim = self._claim(selected) if state.stage == "preview" and exact_equal(value, "confirm") else None
        next_stage = self._advance(state.stage, selected, value)
        next_state = State(state.session_id, self.vocab_revision, next_stage, state.revision + 1,
                           (*state.selections, (state.stage, value)))
        return {"state": next_state, "next_view": self.view(next_state), "query": claim}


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
    need(0 < len(raw) <= MAX_VOCAB_BYTES and sha(raw) == expected, "frozen vocabulary digest mismatch")
    return json.loads(raw.decode("utf-8"), object_pairs_hook=strict_object, parse_constant=reject_constant)


def load_guided(vocabulary_path, type_vocab_path):
    return GuidedQuery(read_vocab(vocabulary_path, VOCAB_SHA256),
                       read_vocab(type_vocab_path, TYPE_VOCAB_SHA256))


# Synthetic tests use only the public grammar, never reviewed truth values.
def fixture_vocab():
    identities = [
        ("bridge", "alpha", "state", "current", "bool", ()),
        ("bridge", "alpha", "state", "review", "enum", ("one", "two")),
        ("bridge", "alpha", "count", "current", "int", ("bytes", "items")),
        ("bridge", "beta", "state", "current", "bool", ()),
        ("universal", "alpha", "state", "current", "bool", ()),
    ]
    vocabulary, types = [], []
    for i, (scope, subject, predicate, phase, kind, options) in enumerate(identities):
        row = dict(zip(KEYS, (scope, subject, predicate, phase)))
        vocabulary.append(dict(row, record_id=f"id-{i}", field="statement"))
        spec = dict(row, kind=kind)
        if kind != "bool":
            spec["units" if kind == "int" else "options"] = list(options)
        types.append(spec)
    return vocabulary, types


def request_for(view, choice_value, **extra):
    choices = [c for c in view["choices"] if exact_equal(c["value"], choice_value)]
    if len(choices) != 1:
        raise AssertionError(f"fixture choice not found: {view['stage']} {choice_value!r}")
    request = {k: view[k] for k in ("session_id", "vocab_revision", "stage", "revision")}
    return dict(request, choice_id=choices[0]["id"], **extra)


class Tests(unittest.TestCase):
    def setUp(self):
        self.rows, self.types = fixture_vocab()
        self.engine = GuidedQuery(self.rows, self.types)
        self.initial = self.engine.start("a" * 32)

    def advance(self, choices, state=None):
        state = self.initial if state is None else state
        for item in choices:
            value, extra = item if type(item) is tuple else (item, {})
            old = state
            result = self.engine.transition(old, request_for(self.engine.view(old), value, **extra))
            self.assertEqual(result["query"], None)
            state = result["state"]
            self.assertEqual(state.revision, old.revision + 1)
            self.assertEqual(result["next_view"], self.engine.view(state))
        return state

    def boolean_preview(self, value=True, polarity="affirmed", mode="source"):
        return self.advance(["bridge", "alpha", "state", "current", mode, value, polarity])

    def integer_input(self):
        return self.advance(["bridge", "alpha", "count", "current", "source", "int", "bytes"])

    def test_explicit_every_boolean_stage_and_confirmation(self):
        wanted = ["scope", "subject", "predicate", "phase", "mode", "typed_value", "polarity", "preview"]
        selections = ["bridge", "alpha", "state", "current", "current_evidence", False, "negated"]
        state = self.initial
        for stage, value in zip(wanted, selections):
            view = self.engine.view(state)
            self.assertEqual(view["stage"], stage)
            self.assertNotIn("preview", view)
            self.assertEqual(view["choices"][-1]["value"], "cancel")
            state = self.advance([value], state)
        preview = self.engine.view(state)
        self.assertEqual(state.stage, "preview")
        self.assertEqual(state.revision, 7)
        expected = dict(scope="bridge", subject="alpha", predicate="state", phase="current",
                        mode="current_evidence", value={"kind": "bool", "value": False}, negated=True)
        self.assertEqual(preview["preview"], expected)
        req = request_for(preview, "confirm")
        result = self.engine.transition(state, req)
        self.assertEqual(result["query"], expected)
        self.assertEqual(result["state"].revision, 8)
        self.assertEqual(result["next_view"]["stage"], "confirmed")
        self.assertEqual(result["next_view"]["choices"], [])
        self.assertNotIn("preview", result["next_view"])
        with self.assertRaises(ValueError):
            self.engine.transition(result["state"], req)

    def test_enum_mode_is_explicit_and_never_converts_to_source(self):
        state = self.advance(["bridge", "alpha", "state", "review", "current_evidence", "two", "affirmed"])
        claim = self.engine.view(state)["preview"]
        self.assertEqual(claim["mode"], "current_evidence")
        self.assertEqual(claim["phase"], "review")
        self.assertEqual(claim["value"], {"kind": "enum", "value": "two"})
        # The downstream evidence engine, not this query, decides whether a
        # non-current phase is valid current evidence.
        self.assertEqual(self.engine.transition(state, request_for(self.engine.view(state), "confirm"))["query"], claim)

    def test_integer_requires_explicit_kind_unit_and_canonical_value(self):
        state = self.integer_input()
        view = self.engine.view(state)
        self.assertEqual(state.stage, "integer")
        self.assertEqual(view["input"], dict(kind="canonical_integer", min=-MAX_INT, max=MAX_INT, unit="bytes"))
        for raw in (str(MAX_INT), str(-MAX_INT), "0", "19"):
            polarity = self.advance([("enter-integer", {"value": raw})], state)
            preview = self.advance(["affirmed"], polarity)
            self.assertEqual(preview.revision, 9)
            got = self.engine.view(preview)["preview"]
            self.assertEqual(got["value"], {"kind": "int", "value": int(raw), "unit": "bytes"})
            self.assertEqual(self.engine.transition(preview, request_for(self.engine.view(preview), "confirm"))["state"].revision, 10)
        before = self.engine.view(state)
        base = request_for(before, "enter-integer")
        for raw in (None, 1, True, 1.0, "", "-0", "+1", "01", " 1", "1 ", "1.0",
                    "1e2", "١", "１", "1 000", str(MAX_INT+1), str(-MAX_INT-1), "9"*100):
            with self.subTest(raw=raw):
                with self.assertRaises(ValueError):
                    self.engine.transition(state, dict(base, value=raw))
                self.assertEqual(self.engine.view(state), before)
        with self.assertRaises(ValueError):
            self.engine.transition(state, base)

    def test_every_active_stage_can_cancel_and_terminal_does_not_resume(self):
        sequence = ["bridge", "alpha", "count", "current", "source", "int", "items",
                    ("enter-integer", {"value": "5"}), "negated"]
        state = self.initial
        for i in range(len(sequence)+1):
            view = self.engine.view(state)
            cancel = request_for(view, "cancel")
            result = self.engine.transition(state, cancel)
            self.assertIsNone(result["query"])
            self.assertEqual(result["state"].revision, state.revision + 1)
            self.assertEqual(result["next_view"]["stage"], "cancelled")
            self.assertEqual(result["next_view"]["choices"], [])
            self.assertNotIn("preview", result["next_view"])
            with self.assertRaises(ValueError):
                self.engine.transition(result["state"], cancel)
            if i < len(sequence):
                item = sequence[i]
                value, extra = item if type(item) is tuple else (item, {})
                later = request_for(view, value, **extra)
                with self.assertRaises(ValueError):
                    self.engine.transition(result["state"], later)
                state = self.advance([item], state)
            else:
                late_confirm = request_for(view, "confirm")
                with self.assertRaises(ValueError):
                    self.engine.transition(result["state"], late_confirm)

    def test_foreign_session_stale_revision_stage_and_choice_ids(self):
        original = self.engine.view(self.initial)
        req = request_for(original, "bridge")
        current = self.advance(["bridge"])
        current_view = self.engine.view(current)
        with self.assertRaises(ValueError):
            self.engine.transition(current, req)
        # Rewriting stage/revision without the scoped choice ID does not help.
        forged = dict(req, stage=current.stage, revision=current.revision)
        with self.assertRaises(ValueError):
            self.engine.transition(current, forged)
        foreign = self.engine.start("b" * 32)
        foreign_req = request_for(self.engine.view(foreign), "bridge")
        with self.assertRaises(ValueError):
            self.engine.transition(self.initial, foreign_req)
        with self.assertRaises(ValueError):
            self.engine.transition(self.initial, dict(foreign_req, session_id=self.initial.session_id))
        self.assertNotEqual(request_for(original, "cancel")["choice_id"],
                            request_for(current_view, "cancel")["choice_id"])
        self.assertNotEqual(request_for(original, "cancel")["choice_id"],
                            request_for(self.engine.view(foreign), "cancel")["choice_id"])

    def test_confirm_binds_full_claim_and_preview_copies(self):
        a = self.boolean_preview(True, "affirmed", "source")
        b = self.boolean_preview(False, "affirmed", "source")
        c = self.boolean_preview(True, "negated", "source")
        d = self.boolean_preview(True, "affirmed", "current_evidence")
        states = [a,b,c,d]
        ids = [request_for(self.engine.view(s), "confirm")["choice_id"] for s in states]
        self.assertEqual(len(set(ids)), len(states))
        req = request_for(self.engine.view(a), "confirm")
        for candidate in states[1:]:
            with self.assertRaises(ValueError):
                self.engine.transition(candidate, req)
        view = self.engine.view(a)
        view["preview"]["value"]["value"] = False
        view["choices"][0]["id"] = "0"*64
        result = self.engine.transition(a, req)
        self.assertEqual(result["query"]["value"]["value"], True)
        result["query"]["value"]["value"] = False
        self.assertEqual(self.engine.view(a)["preview"]["value"]["value"], True)

    def test_snapshot_replay_limitation_is_explicit(self):
        old = self.boolean_preview()
        req = request_for(self.engine.view(old), "confirm")
        first = self.engine.transition(old, req)
        # Pure immutable machine has no external clock/registry. Supplying
        # the same old snapshot is intentionally deterministic. The owner
        # must retain only latest authoritative state for actual transition.
        self.assertEqual(self.engine.transition(old, req), first)
        with self.assertRaises(ValueError):
            self.engine.transition(first["state"], req)

    def test_request_schema_and_immutable_state_validation(self):
        req = request_for(self.engine.view(self.initial), "bridge")
        for changed in (
            dict(req, revision=False), dict(req, revision=1.0), dict(req, choice_id="A"*64),
            dict(req, extra=True), dict(req, value="bridge"), dict(req, stage="subject"),
            dict(req, vocab_revision="0"*64), {k:v for k,v in req.items() if k != "choice_id"},
        ):
            with self.assertRaises(ValueError):
                self.engine.transition(self.initial, changed)
        for malformed in (
            self.initial._replace(revision=False),
            self.initial._replace(stage="preview"),
            self.initial._replace(revision=1, selections=(("scope", "unknown"),)),
            self.initial._replace(revision=1, stage="subject", selections=(("scope", True),)),
            self.initial._replace(revision=1, stage="subject", selections=[("scope", "bridge")]),
            self.initial._replace(vocab_revision="0"*64),
        ):
            with self.assertRaises(ValueError):
                self.engine.view(malformed)
        with self.assertRaises(AttributeError):
            self.initial.stage = "confirmed"
        for invalid in ("s", "A"*32, "a"*31, 123, ""):
            with self.assertRaises(ValueError):
                self.engine.start(invalid)

    def test_revision_and_choice_order_canonical_and_owned(self):
        a = GuidedQuery(self.rows, self.types)
        reverse_types = [
            dict(row, **({"options": list(reversed(row["options"]))} if "options" in row else
                         {"units": list(reversed(row["units"]))} if "units" in row else {}))
            for row in reversed(self.types)
        ]
        b = GuidedQuery(list(reversed(self.rows)), reverse_types)
        self.assertEqual(a.vocab_revision, b.vocab_revision)
        self.assertEqual(a.view(a.start("c"*64)), b.view(b.start("c"*64)))
        changed = [dict(row) for row in self.rows]
        changed[0]["record_id"] = "new-source-id"
        c = GuidedQuery(changed, self.types)
        self.assertNotEqual(c.vocab_revision, a.vocab_revision)
        with self.assertRaises(ValueError):
            c.view(a.start("c"*64))
        self.rows[0]["subject"] = "modified"
        before = a.view(a.start("c"*64))
        self.assertEqual(before, b.view(b.start("c"*64)))

    def test_invalid_or_colliding_vocabulary_never_builds_menu(self):
        with self.assertRaises(ValueError):
            GuidedQuery(self.rows + [self.rows[0]], self.types)
        with self.assertRaises(ValueError):
            GuidedQuery(self.rows, self.types + [self.types[0]])
        with self.assertRaises(ValueError):
            GuidedQuery(self.rows, self.types[:-1])
        altered = [dict(row) for row in self.types]
        altered[1]["options"] = ["cancel", "one"]
        with self.assertRaises(ValueError):
            GuidedQuery(self.rows, altered)
        altered[1]["options"] = ["one", "one"]
        with self.assertRaises(ValueError):
            GuidedQuery(self.rows, altered)


if __name__ == "__main__":
    unittest.main()
