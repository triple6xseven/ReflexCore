#!/usr/bin/env python3
"""Bounded read-only Find shadow: one admitted source, optionally one typed value.

A client selects a public semantic slot and evidence mode; it never supplies a
value, record ID, field, digest, path or executable argument. The vocabulary and
reviewed facts are server-side data. The trusted read callback is invoked at
most once for the exact selected scope/record/field, with the reviewed digest
when present. No retrieval fallback, model, scoring, parsing of prose into
values, action, filesystem access from a request, or live truth inference.

The callback is the native evidence trust boundary. Structural, byte/hash and
snapshot checks here do not authenticate a self-consistent invented descriptor.
Source mode attests to a record assertion only. Current_evidence means an active
current-phase catalogue observation, never live state, effect or authority.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import stat
import unicodedata
import unittest
from typing import Callable

SCOPES = frozenset({"bridge", "mcp", "universal"})
FIELDS = frozenset({"statement", "rationale"})
STATUSES = frozenset({"active", "stale", "uncertain", "superseded", "historical", "invalidated"})
MODES = frozenset({"source", "current_evidence"})
SLUG = re.compile(r"[A-Za-z0-9_-]{1,64}\Z")
OID = re.compile(r"[0-9a-f]{40}\Z")
HASH = re.compile(r"[0-9a-f]{64}\Z")
REFERENCE = re.compile(r"[A-Za-z0-9/_ .-]{1,96}\Z")
REFERENCE_ROOTS = ("src/", "tools/", "tasks/", "docs/", "examples/")
EXACT_REFERENCES = frozenset({
    "AGENTS.md", "Cargo.toml", "Cargo.lock", "CHANGELOG.md",
    "packaging/Build-WindowsRelease.ps1", "packaging/ReflexCore-InstallWizard.cs",
    "packaging/ReflexCore-ShellRegistration.cs", "companion3d/companion.gd",
    "companion3d/check_overlay.gd", "browser/chrome/png-watch.js", "tests/managed_console.py",
    "tests/shared_provider.py", "games/cs16-practice/reflexcore_lobby_actor.inc",
    "games/cs16-practice/reflexcore_lobby_navigation.inc",
})
MAX_VOCABULARY = 512
MAX_FACTS = 512
MAX_FIELD_BYTES = 300
MAX_FILE_BYTES = 1_048_576
MAX_INT = (1 << 53) - 1
SEMANTIC_KEYS = ("scope", "subject", "predicate", "phase")
VOCABULARY_KEYS = frozenset((*SEMANTIC_KEYS, "record_id", "field"))
FACT_KEYS = frozenset((*VOCABULARY_KEYS, "value", "closed", "sha256"))
REQUEST_KEYS = frozenset((*SEMANTIC_KEYS, "mode"))
DESCRIPTOR_KEYS = frozenset({
    "scope", "record_id", "topic", "field", "offset", "length", "text", "sha256",
    "source_revision", "record_commit", "source", "status", "catalogue_blob", "record_blob",
})
OPTIONAL_DESCRIPTOR_KEYS = frozenset({"tested_commit"})

# Pinned reviewed snapshot for optional independent reproducible local tests.
# Neither files nor paths are accepted from a Find request.
VOCABULARY_SHA256 = "c1cb5ca2fa9b05e875b56dce0c384ca07db231d00b2428b54b08d7f03766d1cb"
REVIEWED_FACTS_SHA256 = "ada09bbb9726027d50306f89fc7bc82f13c950754628caf6d779b6bf3fb81007"
NATIVE_SNAPSHOT_SHA256 = "34d18837dd646fded234d3c87e19ab99888e28e370087c4fe9663762efc879a5"
NATIVE_STATUS_WITNESS_SHA256 = "951774940844144357181fcb6b1ae2aa31ea337139189697e793d4905533c59a"
SOURCE_REVISION = "61cccc4e8b8c76f2d8f4987c31686fb47da11534"
CATALOGUE_BLOB = "644baa7fc8e962a842e41938d2c84149c3488fbf"


def require(ok, message):
    if not ok:
        raise ValueError(message)


def matches(pattern, value):
    return type(value) is str and pattern.fullmatch(value) is not None


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def _unique_keys(pairs):
    result = {}
    for key, value in pairs:
        require(key not in result, "duplicate JSON object key")
        result[key] = value
    return result


def _invalid_constant(_):
    raise ValueError("nonfinite JSON constant")


def load_pinned_json(path: Path, expected_sha: str):
    """Explicit server-side fixture loading; never called by menu/find."""
    require(matches(HASH, expected_sha), "invalid pinned input hash")
    path = Path(path)
    before = path.lstat()
    require(stat.S_ISREG(before.st_mode) and before.st_size <= MAX_FILE_BYTES,
            "expected bounded regular pinned input")
    flags = os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_BINARY", 0)
    fd = os.open(path, flags)
    with os.fdopen(fd, "rb") as stream:
        opened = os.fstat(stream.fileno())
        require(stat.S_ISREG(opened.st_mode) and opened.st_size <= MAX_FILE_BYTES
                and (before.st_dev, before.st_ino) == (opened.st_dev, opened.st_ino),
                "input file identity changed")
        data = stream.read(MAX_FILE_BYTES + 1)
    require(len(data) <= MAX_FILE_BYTES and sha(data) == expected_sha, "pinned input hash mismatch")
    return json.loads(data.decode("utf-8", errors="strict"), object_pairs_hook=_unique_keys,
                      parse_constant=_invalid_constant)


def semantic_key(row):
    require(all(matches(SLUG, row[key]) for key in SEMANTIC_KEYS), "invalid semantic identity")
    return tuple(row[key] for key in SEMANTIC_KEYS)


def _target(row):
    require(row["scope"] in SCOPES and matches(SLUG, row["record_id"])
            and type(row["field"]) is str and row["field"] in FIELDS, "invalid exact record binding")
    return row["scope"], row["record_id"], row["field"]


def _typed_value(raw):
    """Return an immutable normalized reviewed value, never infer from prose."""
    require(type(raw) is dict and type(raw.get("kind")) is str, "invalid reviewed value schema")
    kind = raw["kind"]
    if kind == "enum":
        require(set(raw) == {"kind", "value"} and matches(SLUG, raw["value"]), "invalid reviewed enum")
        return kind, raw["value"], None
    if kind == "bool":
        require(set(raw) == {"kind", "value"} and type(raw["value"]) is bool, "invalid reviewed boolean")
        return kind, raw["value"], None
    if kind == "int":
        require(set(raw) == {"kind", "value", "unit"} and type(raw["value"]) is int
                and -MAX_INT <= raw["value"] <= MAX_INT and matches(SLUG, raw["unit"]),
                "invalid reviewed integer or missing unit")
        return kind, raw["value"], raw["unit"]
    raise ValueError("unknown reviewed value kind")


def _value_object(value):
    kind, literal, unit = value
    result = {"kind": kind, "value": literal}
    if unit is not None:
        result["unit"] = unit
    return result


def _valid_reference(value):
    if not matches(REFERENCE, value):
        return False
    if ".." in value or any(not part or part == "." for part in value.split("/")):
        return False
    return (value.startswith(REFERENCE_ROOTS) or value in EXACT_REFERENCES
            or (value.startswith("ui/") and value.endswith(".cs") and "/" not in value[3:]))


def _descriptor(raw, target, expected_sha, snapshot):
    if raw is None:
        return None, None, "missing_source"
    if type(raw) is not dict or not DESCRIPTOR_KEYS <= set(raw) <= DESCRIPTOR_KEYS | OPTIONAL_DESCRIPTOR_KEYS:
        return None, None, "invalid_source_descriptor"
    # Snapshot this flat result before validation and avoid exposing any partial
    # descriptor if its exact identity, bytes or status cannot be established.
    raw = dict(raw)
    if any(type(raw[key]) is not str for key in set(raw) - {"offset", "length"}):
        return None, None, "invalid_source_descriptor"
    if (raw["scope"], raw["record_id"], raw["field"]) != target:
        return None, None, "source_identity_mismatch"
    if raw["status"] not in STATUSES:
        return None, None, "unknown_source_status"
    if (not matches(SLUG, raw["topic"]) or not _valid_reference(raw["source"])
            or any(not matches(OID, raw[key]) for key in ("source_revision", "record_commit", "catalogue_blob", "record_blob"))
            or ("tested_commit" in raw and not matches(OID, raw["tested_commit"]))
            or type(raw["offset"]) is not int or raw["offset"] != 0
            or type(raw["length"]) is not int or not 1 <= raw["length"] <= MAX_FIELD_BYTES
            or not matches(HASH, raw["sha256"])):
        return None, None, "invalid_source_descriptor"
    if snapshot is not None and (raw["source_revision"], raw["catalogue_blob"]) != snapshot:
        return None, None, "source_snapshot_mismatch"
    literal = raw["text"]
    if (not 0 < len(literal) <= MAX_FIELD_BYTES
            or any(unicodedata.category(char) in {"Cc", "Cf", "Cs"} for char in literal)):
        return None, None, "invalid_source_literal"
    try:
        data = literal.encode("utf-8", errors="strict")
    except UnicodeError:
        return None, None, "invalid_source_literal"
    if len(data) != raw["length"] or not 1 <= len(data) <= MAX_FIELD_BYTES:
        return None, None, "source_extent_mismatch"
    if sha(data) != raw["sha256"] or (expected_sha is not None and raw["sha256"] != expected_sha):
        return None, None, "source_hash_mismatch"
    provenance = {key: raw[key] for key in sorted(set(raw) - {"text"})}
    return literal, provenance, None


def _unknown(reason, mode=None, provenance=None):
    return {
        "outcome": "not_established", "reason": reason, "mode": mode,
        "literal": None, "value": None, "closed": None,
        "provenance": provenance, "status": None if provenance is None else provenance["status"],
        "interpretation": None, "basis": None, "execution_authority": False,
    }


class FindEngine:
    """Select exactly one admitted slot before one trusted native field read.

    `read(scope, record_id, field, expected_sha_or_none)` is an injected trusted
    adapter, not an external input. It must not synthesize descriptors or
    perform unrelated reads. For all reviewed slots, the adapter receives a
    mandatory expected field digest. A configured source_revision and
    catalogue_blob bind the response to the approved snapshot. These pins are
    both supplied or both omitted (the latter relies on the trusted adapter).
    """

    def __init__(self, vocabulary: list[dict], reviewed_facts: list[dict], read: Callable,
                 *, source_revision: str | None = None, catalogue_blob: str | None = None):
        require(type(vocabulary) is list and len(vocabulary) <= MAX_VOCABULARY, "invalid public vocabulary batch")
        require(type(reviewed_facts) is list and len(reviewed_facts) <= MAX_FACTS, "invalid reviewed fact batch")
        require(callable(read), "trusted exact reader required")
        require((source_revision is None and catalogue_blob is None)
                or (matches(OID, source_revision) and matches(OID, catalogue_blob)),
                "source snapshot pins must be a complete pair")
        admissions = {}
        for row in vocabulary:
            require(type(row) is dict and set(row) == VOCABULARY_KEYS, "invalid vocabulary row")
            key = semantic_key(row)
            admissions.setdefault(key, []).append(_target(row))
        facts = {}
        for row in reviewed_facts:
            require(type(row) is dict and set(row) == FACT_KEYS, "invalid reviewed fact fields")
            key = semantic_key(row)
            require(type(row["closed"]) is bool and matches(HASH, row["sha256"]), "invalid reviewed fact identity")
            facts.setdefault(key, []).append((_target(row), row["sha256"], _typed_value(row["value"]), row["closed"]))
        # Freeze immutable rows so subsequent caller mutation cannot change a
        # resolved target, digest or normalized value. Neither menu nor query
        # exposes the reviewed fact table before a validated source read.
        self._admissions = {key: tuple(rows) for key, rows in admissions.items()}
        self._facts = {key: tuple(rows) for key, rows in facts.items()}
        self._snapshot = None if source_revision is None else (source_revision, catalogue_blob)
        self._read = read

    def menu(self, scope: str) -> list[dict]:
        """Public semantic choices only, exact scope; no facts, IDs or reads."""
        if type(scope) is not str or scope not in SCOPES:
            return []
        return [dict(zip(SEMANTIC_KEYS, key)) for key in sorted(self._admissions)
                if key[0] == scope and len(self._admissions[key]) == 1]

    def find(self, request: dict) -> dict:
        if type(request) is not dict or set(request) != REQUEST_KEYS:
            return _unknown("invalid_request")
        mode = request.get("mode")
        if (type(mode) is not str or mode not in MODES
                or not all(matches(SLUG, request[key]) for key in SEMANTIC_KEYS)):
            return _unknown("invalid_request")
        key = tuple(request[name] for name in SEMANTIC_KEYS)
        if key[0] not in SCOPES:
            return _unknown("scope_not_admitted", mode)
        if mode == "current_evidence" and key[3] != "current":
            return _unknown("current_phase_required", mode)
        admitted = self._admissions.get(key, ())
        if not admitted:
            return _unknown("selection_not_admitted", mode)
        if len(admitted) != 1:
            return _unknown("conflicting_admission", mode)
        target = admitted[0]
        reviewed = self._facts.get(key, ())
        if len(reviewed) > 1:
            # Never choose a favorable interpretation from competing facts,
            # even if they agree on the record or have the same digest.
            return _unknown("conflicting_reviewed_facts", mode)
        expected_sha = None
        value = None
        closed = None
        if reviewed:
            reviewed_target, expected_sha, value, closed = reviewed[0]
            if reviewed_target != target:
                return _unknown("reviewed_reference_mismatch", mode)
        # Selection has now succeeded. Exactly one read, no fallback on error.
        try:
            raw = self._read(*target, expected_sha)
        except Exception:
            return _unknown("source_read_failed", mode)
        literal, provenance, issue = _descriptor(raw, target, expected_sha, self._snapshot)
        if issue is not None:
            return _unknown(issue, mode)
        if mode == "current_evidence" and provenance["status"] != "active":
            # The verified descriptor metadata can explain the refusal, but
            # return no literal or normalized value as current evidence.
            return _unknown("current_status_not_active", mode, provenance)
        return {
            "outcome": "found", "reason": "reviewed_literal" if reviewed else "literal_only", "mode": mode,
            "literal": literal, "value": _value_object(value) if reviewed else None, "closed": closed,
            "provenance": provenance, "status": provenance["status"],
            "interpretation": "reviewed_record_value" if reviewed else "literal_only",
            "basis": "record_assertion" if mode == "source" else "current_catalogue_evidence",
            "execution_authority": False,
        }


# Pure synthetic tests. No native reads, models or source data here.
def fixture_descriptor(scope="bridge", record_id="rec-a", field="statement", status="active", text="A sample status is blue. \u0422\u0435\u0441\u0442 \U0001f4a1"):
    data = text.encode("utf-8")
    return {"scope": scope, "record_id": record_id, "topic": "topic-a", "field": field,
            "offset": 0, "length": len(data), "text": text, "sha256": sha(data),
            "source_revision": "a" * 40, "record_commit": "b" * 40, "source": "docs/FIXTURE.md",
            "status": status, "catalogue_blob": "c" * 40, "record_blob": "d" * 40}


def fixture_admission(desc, subject="lamp", predicate="color", phase="current"):
    return {"scope": desc["scope"], "subject": subject, "predicate": predicate, "phase": phase,
            "record_id": desc["record_id"], "field": desc["field"]}


def fixture_fact(desc, row=None, value=None, closed=True):
    return {**(fixture_admission(desc) if row is None else row), "sha256": desc["sha256"],
            "value": {"kind": "enum", "value": "blue"} if value is None else value, "closed": closed}


def fixture_request(row=None, mode="source", **changes):
    row = fixture_admission(fixture_descriptor()) if row is None else row
    return {**{key: row[key] for key in SEMANTIC_KEYS}, "mode": mode, **changes}


class Tests(unittest.TestCase):
    def setUp(self):
        self.desc = fixture_descriptor()
        self.row = fixture_admission(self.desc)
        self.fact = fixture_fact(self.desc)
        self.calls = []

    def engine(self, vocabulary=None, facts=None, raw=None, read=None, pins=True):
        def default_read(*args):
            self.calls.append(args)
            return self.desc if raw is None else raw
        return FindEngine([self.row] if vocabulary is None else vocabulary, [self.fact] if facts is None else facts,
                          default_read if read is None else read,
                          source_revision="a" * 40 if pins else None, catalogue_blob="c" * 40 if pins else None)

    def assert_unknown(self, result, reason):
        self.assertEqual(result["outcome"], "not_established")
        self.assertEqual(result["reason"], reason)
        self.assertIsNone(result["literal"])
        self.assertIsNone(result["value"])
        self.assertIsNone(result["interpretation"])
        self.assertFalse(result["execution_authority"])

    def test_scoped_menu_is_sorted_public_only_without_read(self):
        second = fixture_admission(fixture_descriptor(record_id="rec-b"), subject="arrow")
        foreign = fixture_admission(fixture_descriptor(scope="mcp"))
        engine = self.engine(vocabulary=[self.row, foreign, second])
        expected = [{key: row[key] for key in SEMANTIC_KEYS} for row in (second, self.row)]
        self.assertEqual(engine.menu("bridge"), expected)
        self.assertEqual(engine.menu("mcp"), [{key: foreign[key] for key in SEMANTIC_KEYS}])
        self.assertEqual(engine.menu("unknown"), [])
        self.assertEqual(self.calls, [])
        engine.menu("bridge")[0]["subject"] = "altered"
        self.assertEqual(engine.menu("bridge"), expected)

    def test_exact_source_with_reviewed_digest_and_unicode_literal(self):
        result = self.engine().find(fixture_request())
        self.assertEqual(self.calls, [("bridge", "rec-a", "statement", self.desc["sha256"])])
        self.assertEqual(result["outcome"], "found")
        self.assertEqual(result["literal"].encode("utf-8"), self.desc["text"].encode("utf-8"))
        self.assertEqual(result["value"], self.fact["value"])
        self.assertEqual(result["interpretation"], "reviewed_record_value")
        self.assertEqual(result["basis"], "record_assertion")
        self.assertEqual(result["status"], self.desc["status"])
        self.assertEqual(result["provenance"], {k: v for k, v in self.desc.items() if k != "text"})
        self.assertFalse(result["execution_authority"])

    def test_optional_literal_only_no_guessed_value(self):
        result = self.engine(facts=[]).find(fixture_request())
        self.assertEqual(result["literal"], self.desc["text"])
        self.assertIsNone(result["value"])
        self.assertIsNone(result["closed"])
        self.assertEqual(result["interpretation"], "literal_only")
        self.assertEqual(self.calls, [("bridge", "rec-a", "statement", None)])

    def test_current_active_current_phase_only(self):
        result = self.engine().find(fixture_request(mode="current_evidence"))
        self.assertEqual(result["outcome"], "found")
        self.assertEqual(result["basis"], "current_catalogue_evidence")
        self.assertEqual(result["status"], "active")
        self.assertFalse(result["execution_authority"])
        self.assertEqual(len(self.calls), 1)

    def test_current_noncurrent_phase_never_reads(self):
        previous = fixture_admission(self.desc, phase="previous")
        engine = self.engine(vocabulary=[previous], facts=[fixture_fact(self.desc, previous)])
        self.assert_unknown(engine.find(fixture_request(previous, mode="current_evidence")), "current_phase_required")
        self.assertEqual(self.calls, [])
        self.assertEqual(engine.find(fixture_request(previous))["basis"], "record_assertion")

    def test_all_known_nonactive_source_allowed_but_current_refused(self):
        for status in sorted(STATUSES - {"active"}):
            with self.subTest(status=status):
                raw = {**self.desc, "status": status}
                engine = self.engine(raw=raw)
                self.assertEqual(engine.find(fixture_request())["status"], status)
                result = engine.find(fixture_request(mode="current_evidence"))
                self.assert_unknown(result, "current_status_not_active")
                self.assertEqual(result["status"], status)
                self.assertNotIn("text", result["provenance"])

    def test_exact_semantics_no_phase_scope_or_case_fallback(self):
        engine = self.engine()
        for change, reason in (({"scope": "unknown"}, "scope_not_admitted"),
                               ({"scope": "mcp"}, "selection_not_admitted"),
                               ({"subject": "Lamp"}, "selection_not_admitted"),
                               ({"predicate": "state"}, "selection_not_admitted"),
                               ({"phase": "previous"}, "selection_not_admitted")):
            with self.subTest(change=change):
                self.assert_unknown(engine.find(fixture_request(**change)), reason)
        self.assertEqual(self.calls, [])

    def test_no_external_value_record_path_digest_or_field(self):
        engine = self.engine()
        for added in ({"value": "blue"}, {"record_id": "rec-a"}, {"field": "statement"},
                      {"cwd": "C:/private"}, {"path": "docs/FIXTURE.md"}, {"sha256": self.desc["sha256"]},
                      {"negated": False}, {"mode": "all"}, {"subject": "../other"}):
            with self.subTest(added=added):
                self.assert_unknown(engine.find({**fixture_request(), **added}), "invalid_request")
        self.assert_unknown(engine.find({}), "invalid_request")
        self.assertEqual(self.calls, [])

    def test_duplicate_admission_refused_before_read(self):
        for second in (dict(self.row), {**self.row, "record_id": "rec-b"}):
            engine = self.engine(vocabulary=[self.row, second])
            self.assertEqual(engine.menu("bridge"), [])
            self.assert_unknown(engine.find(fixture_request()), "conflicting_admission")
        self.assertEqual(self.calls, [])

    def test_conflicting_reviewed_facts_refused_without_filtering(self):
        for second in (dict(self.fact), {**self.fact, "value": {"kind": "enum", "value": "red"}},
                       {**self.fact, "record_id": "rec-b"}, {**self.fact, "sha256": "0" * 64}):
            for rows in ([self.fact, second], [second, self.fact]):
                self.assert_unknown(self.engine(facts=rows).find(fixture_request()), "conflicting_reviewed_facts")
        self.assertEqual(self.calls, [])

    def test_reviewed_reference_mismatch_refused_before_read(self):
        for added in ({"record_id": "rec-b"}, {"field": "rationale"}):
            self.assert_unknown(self.engine(facts=[{**self.fact, **added}]).find(fixture_request()), "reviewed_reference_mismatch")
        self.assertEqual(self.calls, [])

    def test_missing_source_and_read_errors_no_fallback(self):
        def missing(*args):
            self.calls.append(args)
            return None
        self.assert_unknown(self.engine(read=missing).find(fixture_request()), "missing_source")
        def broken(*args):
            self.calls.append(args)
            raise RuntimeError("Private failure text must not be copied")
        result = self.engine(read=broken).find(fixture_request())
        self.assert_unknown(result, "source_read_failed")
        self.assertNotIn("Private", str(result))
        self.assertEqual(len(self.calls), 2)

    def test_foreign_native_identity_never_returns_literal(self):
        for change in ({"scope": "mcp"}, {"record_id": "rec-b"}, {"field": "rationale"}):
            with self.subTest(change=change):
                result = self.engine(raw={**self.desc, **change}).find(fixture_request())
                self.assert_unknown(result, "source_identity_mismatch")
                self.assertIsNone(result["provenance"])

    def test_known_reviewed_hash_pin_even_self_consistent_wrong_literal(self):
        replacement = fixture_descriptor(text="Another valid-looking assertion.")
        result = self.engine(raw=replacement).find(fixture_request())
        self.assert_unknown(result, "source_hash_mismatch")
        self.assertEqual(self.calls, [("bridge", "rec-a", "statement", self.desc["sha256"])])
        self.assertIsNone(result["provenance"])

    def test_literal_only_still_checks_self_digest(self):
        raw = {**self.desc, "sha256": "0" * 64}
        self.assert_unknown(self.engine(facts=[], raw=raw).find(fixture_request()), "source_hash_mismatch")
        self.assertEqual(self.calls[0][-1], None)

    def test_native_snapshot_pins_and_wrong_status(self):
        for change in ({"source_revision": "e" * 40}, {"catalogue_blob": "e" * 40}):
            self.assert_unknown(self.engine(raw={**self.desc, **change}).find(fixture_request()), "source_snapshot_mismatch")
        self.assert_unknown(self.engine(raw={**self.desc, "status": "ready"}).find(fixture_request()), "unknown_source_status")
        with self.assertRaises(ValueError):
            FindEngine([self.row], [self.fact], lambda *args: self.desc, source_revision="a" * 40)

    def test_descriptor_bad_extent_or_controls(self):
        for change, reason in (({"offset": 1}, "invalid_source_descriptor"), ({"offset": False}, "invalid_source_descriptor"),
                               ({"length": 1}, "source_extent_mismatch"), ({"length": True}, "invalid_source_descriptor"),
                               ({"text": "x\x00"}, "invalid_source_literal"), ({"text": "a\u202e"}, "invalid_source_literal"),
                               ({"text": "\ud800"}, "invalid_source_literal")):
            self.assert_unknown(self.engine(raw={**self.desc, **change}).find(fixture_request()), reason)

    def test_invalid_source_provenance_fields(self):
        for change in ({"source": "../../other"}, {"record_commit": "x" * 40},
                       {"tested_commit": "bad"}, {"topic": "invalid topic"}, {"unknown": True}):
            self.assert_unknown(self.engine(raw={**self.desc, **change}).find(fixture_request()), "invalid_source_descriptor")

    def test_reviewed_typed_integer_boolean_and_enum_no_coercion(self):
        values = ({"kind": "bool", "value": False}, {"kind": "int", "value": 650, "unit": "ms"},
                  {"kind": "enum", "value": "blue"})
        for value in values:
            fact = fixture_fact(self.desc, value=value, closed=False)
            result = self.engine(facts=[fact]).find(fixture_request())
            self.assertEqual(result["value"], value)
            self.assertIs(result["closed"], False)
        for value in ({"kind": "bool", "value": 1}, {"kind": "int", "value": True, "unit": "ms"},
                      {"kind": "int", "value": 650}, {"kind": "int", "value": 1 << 53, "unit": "ms"},
                      {"kind": "enum", "value": "not a slug"}, {"kind": "text", "value": "blue"}):
            with self.assertRaises(ValueError):
                self.engine(facts=[fixture_fact(self.desc, value=value)])

    def test_malformed_server_tables_refused_before_read(self):
        for row in ({**self.row, "value": "hidden"}, {**self.row, "scope": "foreign"},
                    {**self.row, "record_id": "../other"}, {**self.row, "field": "topic"}):
            with self.assertRaises(ValueError):
                self.engine(vocabulary=[row])
        for fact in ({**self.fact, "closed": 1}, {**self.fact, "sha256": "A" * 64}, {**self.fact, "extra": True}):
            with self.assertRaises(ValueError):
                self.engine(facts=[fact])
        with self.assertRaises(ValueError):
            self.engine(vocabulary=[self.row] * (MAX_VOCABULARY + 1))
        with self.assertRaises(ValueError):
            self.engine(facts=[self.fact] * (MAX_FACTS + 1))
        self.assertEqual(self.calls, [])

    def test_frozen_inputs_and_fresh_value_provenance_output(self):
        engine = self.engine()
        self.row["record_id"] = "changed"
        self.fact["value"]["value"] = "red"
        self.fact["sha256"] = "0" * 64
        result = engine.find(fixture_request())
        self.assertEqual(result["value"]["value"], "blue")
        result["value"]["value"] = "arbitrary"
        result["provenance"]["record_id"] = "arbitrary"
        repeat = engine.find(fixture_request())
        self.assertEqual(repeat["value"]["value"], "blue")
        self.assertEqual(repeat["provenance"]["record_id"], "rec-a")

    def test_unrelated_reviewed_facts_never_trigger_reads(self):
        foreign = fixture_descriptor(scope="mcp", record_id="foreign")
        alternate = fixture_admission(foreign, subject="other")
        engine = self.engine(facts=[fixture_fact(foreign, alternate), self.fact])
        self.assertEqual(engine.find(fixture_request())["value"], {"kind": "enum", "value": "blue"})
        self.assertEqual(self.calls, [("bridge", "rec-a", "statement", self.desc["sha256"])])

    def test_pinned_server_file_validation(self):
        import tempfile
        with tempfile.TemporaryDirectory() as work:
            p = Path(work) / "fixture.json"
            data = b'[{"scope":"bridge"}]'
            p.write_bytes(data)
            self.assertEqual(load_pinned_json(p, sha(data)), [{"scope": "bridge"}])
            with self.assertRaises(ValueError):
                load_pinned_json(p, "0" * 64)
            duplicate = b'{"a":1,"a":2}'
            p.write_bytes(duplicate)
            with self.assertRaises(ValueError):
                load_pinned_json(p, sha(duplicate))
            p.write_bytes(b'{"a":NaN}')
            with self.assertRaises(ValueError):
                load_pinned_json(p, sha(b'{"a":NaN}'))


def native_snapshot_smoke(directory: Path):
    """Separate offline smoke over already-recorded actual native descriptors."""
    directory = Path(directory)
    vocabulary = load_pinned_json(directory / "zxc-typed-vocabulary.json", VOCABULARY_SHA256)
    facts = load_pinned_json(directory / "zxc-typed-facts.json", REVIEWED_FACTS_SHA256)
    descriptors = load_pinned_json(directory / "zxc-typed-descriptors.json", NATIVE_SNAPSHOT_SHA256)
    mapping = {(row["scope"], row["record_id"], row["field"]): row for row in descriptors}
    fact_map = {semantic_key(row): row for row in facts}
    require(len(vocabulary) == len(facts) == len(descriptors) == len(mapping) == len(fact_map) == 16,
            "unexpected prior native snapshot inventory")
    expected_read = None
    calls = []
    def read_exact(scope, record_id, field, expected_sha):
        args = (scope, record_id, field, expected_sha)
        calls.append(args)
        require(args == expected_read, "unexpected selected source read")
        row = mapping[(scope, record_id, field)]
        require(row["sha256"] == expected_sha, "prior snapshot digest mismatch")
        return row
    engine = FindEngine(vocabulary, facts, read_exact, source_revision=SOURCE_REVISION, catalogue_blob=CATALOGUE_BLOB)
    found = refused = 0
    for scope in sorted(SCOPES):
        for choice in engine.menu(scope):
            fact = fact_map[semantic_key(choice)]
            expected_read = (*_target(fact), fact["sha256"])
            raw = mapping[_target(fact)]
            observed = engine.find({**choice, "mode": "source"})
            require(observed["outcome"] == "found" and observed["literal"] == raw["text"] and observed["value"] == fact["value"]
                    and observed["status"] == raw["status"] == "uncertain" and not observed["execution_authority"],
                    "prior native source interpretation mismatch")
            found += 1
            before = len(calls)
            blocked = engine.find({**choice, "mode": "current_evidence"})
            require(blocked["outcome"] == "not_established" and blocked["literal"] is None and blocked["value"] is None
                    and len(calls) == before, "non-current prior slot must refuse before reading")
            refused += 1
    require(found == refused == len(calls) == 16, "prior snapshot read accounting mismatch")

    # Independent status controls from the actual portable reader's owned
    # synthetic full-history/shallow fixture, not from an invented descriptor.
    witness = load_pinned_json(directory / "zxc-typed-native-status.json", NATIVE_STATUS_WITNESS_SHA256)
    native_found = native_current = native_refused = 0
    for status in sorted(STATUSES):
        descriptor = witness["descriptors"][status]
        row = fixture_admission(descriptor)
        fact = fixture_fact(descriptor, row)
        status_engine = FindEngine([row], [fact], lambda scope, record_id, field, digest: descriptor,
                                   source_revision=descriptor["source_revision"], catalogue_blob=descriptor["catalogue_blob"])
        source = status_engine.find(fixture_request(row))
        require(source["outcome"] == "found" and source["status"] == status and source["literal"] == descriptor["text"],
                "actual native status source mismatch")
        native_found += 1
        current = status_engine.find(fixture_request(row, mode="current_evidence"))
        if status == "active":
            require(current["outcome"] == "found" and current["basis"] == "current_catalogue_evidence", "active current source missing")
            native_current += 1
        else:
            require(current["outcome"] == "not_established" and current["status"] == status
                    and current["literal"] is None and current["value"] is None, "inactive native status was accepted as current")
            native_refused += 1
    return {"prior_native_source_found": found, "prior_native_current_refused_without_read": refused,
            "prior_native_exact_reads": len(calls), "source_revision": SOURCE_REVISION, "catalogue_blob": CATALOGUE_BLOB,
            "actual_status_source_found": native_found, "actual_status_current_found": native_current,
            "actual_status_current_refused": native_refused, "execution_authority": False}


if __name__ == "__main__":
    import sys
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--native-snapshot", type=Path, help="directory of exact pinned prior inputs, optional separate smoke")
    args, unittest_args = parser.parse_known_args()
    program = unittest.main(argv=[sys.argv[0], *unittest_args], exit=False, verbosity=2)
    if not program.result.wasSuccessful():
        raise SystemExit(1)
    if args.native_snapshot is not None:
        print(json.dumps(native_snapshot_smoke(args.native_snapshot), sort_keys=True, separators=(",", ":")))
