#!/usr/bin/env python3
"""Deterministic, read-only shadow evaluator for reviewed typed conditions.

Each reviewed fact points to one literal field from an exact native evidence
read. No natural-language extraction, model, scoring, action resolver, unit
conversion, field union, file access or current-state observation occurs here.
"source" means only a record assertion. "current_evidence" means current-phase
active *catalogue evidence*, never confirmation of a live action or effect.

The caller supplies fresh native descriptors from the exact evidence reader.
We check literal bytes and metadata, not signatures or an independent Git
read: a self-consistent invented descriptor is not authenticated by this API.
"""
from __future__ import annotations

import hashlib
import re
import unicodedata
import unittest
from typing import Any

SCOPES = frozenset({"bridge", "mcp", "universal"})
FIELDS = ("statement", "rationale")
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
MAX_FACTS = 512
MAX_DESCRIPTORS = 2 * 3 * 4 * 96
MAX_FIELD_BYTES = 300
# Preserve exact JSON/other-runtime integer semantics for all accepted values.
MAX_INT = (1 << 53) - 1
SEMANTIC_KEYS = ("scope", "subject", "predicate", "phase")
FACT_KEYS = frozenset((*SEMANTIC_KEYS, "value", "closed", "record_id", "field", "sha256"))
CLAIM_KEYS = frozenset((*SEMANTIC_KEYS, "value", "negated", "mode"))
DESCRIPTOR_KEYS = frozenset({
    "scope", "record_id", "topic", "field", "offset", "length", "text", "sha256",
    "source_revision", "record_commit", "source", "status", "catalogue_blob", "record_blob",
})
OPTIONAL_DESCRIPTOR_KEYS = frozenset({"tested_commit"})


def require(ok: bool, message: str) -> None:
    if not ok:
        raise ValueError(message)


def matches(pattern: re.Pattern, value: object) -> bool:
    return type(value) is str and pattern.fullmatch(value) is not None


def valid_reference(value: object) -> bool:
    if not matches(REFERENCE, value):
        return False
    # Match the approved catalogue source families; never open a reference.
    if ".." in value or any(not part or part == "." for part in value.split("/")):
        return False
    return (value.startswith(REFERENCE_ROOTS) or value in EXACT_REFERENCES
            or (value.startswith("ui/") and value.endswith(".cs") and "/" not in value[3:]))


def typed_value(raw: object) -> tuple[str, str | bool | int, str | None]:
    require(type(raw) is dict, "typed value must be an object")
    require("kind" in raw and type(raw["kind"]) is str, "typed value requires kind")
    kind = raw["kind"]
    if kind == "enum":
        require(set(raw) == {"kind", "value"} and matches(SLUG, raw["value"]),
                "invalid enum value")
        return kind, raw["value"], None
    if kind == "bool":
        require(set(raw) == {"kind", "value"} and type(raw["value"]) is bool,
                "invalid boolean value")
        return kind, raw["value"], None
    if kind == "int":
        require(set(raw) in ({"kind", "value", "unit"}, {"kind", "value"})
                and type(raw["value"]) is int and -MAX_INT <= raw["value"] <= MAX_INT,
                "invalid integer value")
        unit = raw.get("unit")
        # A missing/empty unit is explicitly incomplete, not a dimensionless
        # number or a wildcard. Other malformed types remain input errors.
        if unit is None or unit == "":
            require(unit is None or type(unit) is str, "invalid unit")
            return kind, raw["value"], None
        require(matches(SLUG, unit), "invalid unit")
        return kind, raw["value"], unit
    raise ValueError("unknown typed value kind")


def semantic_key(row: dict) -> tuple[str, ...]:
    require(all(matches(SLUG, row[key]) for key in SEMANTIC_KEYS),
            "invalid condition identity")
    return tuple(row[key] for key in SEMANTIC_KEYS)


def fact_shape(row: object):
    require(type(row) is dict and set(row) == FACT_KEYS, "invalid reviewed fact fields")
    key = semantic_key(row)
    require(row["scope"] in SCOPES, "reviewed fact outside admitted scope")
    require(type(row["closed"]) is bool, "invalid fact closure")
    require(matches(SLUG, row["record_id"]) and type(row["field"]) is str
            and row["field"] in FIELDS and matches(HASH, row["sha256"]),
            "invalid fact literal reference")
    return key, typed_value(row["value"]), row


def claim_shape(row: object):
    require(type(row) is dict and set(row) == CLAIM_KEYS, "invalid claim fields")
    key = semantic_key(row)
    require(type(row["negated"]) is bool, "invalid claim polarity")
    require(type(row["mode"]) is str and row["mode"] in MODES, "invalid evidence mode")
    return key, typed_value(row["value"])


def descriptor_key(value: object) -> bool:
    return (type(value) is tuple and len(value) == 3 and type(value[0]) is str
            and value[0] in SCOPES and matches(SLUG, value[1])
            and type(value[2]) is str and value[2] in FIELDS)


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def read_ref(raw: object, key: tuple[str, str, str], expected_sha: str) -> tuple[dict | None, str | None]:
    """Strictly validate one native descriptor against one reviewed fact."""
    if type(raw) is not dict or not DESCRIPTOR_KEYS <= set(raw) <= DESCRIPTOR_KEYS | OPTIONAL_DESCRIPTOR_KEYS:
        return None, "invalid_source_descriptor"
    if any(type(raw[k]) is not str for k in set(raw) - {"offset", "length"}):
        return None, "invalid_source_descriptor"
    if (raw["scope"], raw["record_id"], raw["field"]) != key:
        return None, "source_identity_mismatch"
    if raw["status"] not in STATUSES:
        return None, "unknown_source_status"
    if (not matches(SLUG, raw["topic"]) or not valid_reference(raw["source"])
            or any(not matches(OID, raw[k]) for k in (
                "source_revision", "record_commit", "catalogue_blob", "record_blob"))
            or ("tested_commit" in raw and not matches(OID, raw["tested_commit"]))
            or type(raw["offset"]) is not int or raw["offset"] != 0
            or type(raw["length"]) is not int or not 1 <= raw["length"] <= MAX_FIELD_BYTES
            or not matches(HASH, raw["sha256"])):
        return None, "invalid_source_descriptor"
    text = raw["text"]
    if (not 0 < len(text) <= MAX_FIELD_BYTES
            or any(unicodedata.category(c) in {"Cc", "Cf", "Cs"} for c in text)):
        return None, "invalid_source_literal"
    try:
        data = text.encode("utf-8")
    except UnicodeError:
        return None, "invalid_source_literal"
    if len(data) != raw["length"] or not 1 <= len(data) <= MAX_FIELD_BYTES:
        return None, "source_extent_mismatch"
    if sha(data) != raw["sha256"] or raw["sha256"] != expected_sha:
        return None, "source_hash_mismatch"
    # Provenance and status of this individual field, not its prose or any
    # generated/pooled summary. Fresh flat dict; no caller-owned mutable data.
    return {name: raw[name] for name in sorted(set(raw) - {"text"})}, None


def result(outcome: str, reason: str, refs=()) -> dict:
    return {"outcome": outcome, "reason": reason, "source_refs": list(refs)}


def unknown(reason: str, refs=()) -> dict:
    return result("not_established", reason, refs)


def evaluate(facts: list[dict], descriptors: dict[tuple[str, str, str], dict], claim: dict) -> dict:
    """Evaluate one typed claim using exact individually reviewed assertions.

    Invalid schemas/types raise ValueError. Valid but insufficient/conflicting
    evidence never silently supports a claim. Descriptor uncertainty is
    reported as not_established with no partial supporting references.
    """
    require(type(facts) is list and len(facts) <= MAX_FACTS, "invalid reviewed fact batch")
    require(type(descriptors) is dict and len(descriptors) <= MAX_DESCRIPTORS
            and all(descriptor_key(key) for key in descriptors), "invalid source descriptor map")
    claim_key, target = claim_shape(claim)
    validated = [fact_shape(row) for row in facts]
    if claim["scope"] not in SCOPES:
        return unknown("scope_not_admitted")
    if claim["mode"] == "current_evidence" and claim["phase"] != "current":
        return unknown("current_phase_required")
    if target[0] == "int" and target[2] is None:
        return unknown("missing_unit")

    # Exact semantic and typed dimensions only. No fallback or links across
    # scopes or phases, no permissive coercion of bool -> int, no conversion.
    matching = [(value, row) for key, value, row in validated if key == claim_key]
    if not matching:
        if any(key[0] == claim_key[0] and key[1:3] == claim_key[1:3] for key, _, _ in validated):
            return unknown("phase_mismatch")
        if any(key[1:] == claim_key[1:] and key[0] != claim_key[0] for key, _, _ in validated):
            return unknown("scope_mismatch")
        return unknown("no_matching_fact")
    # A semantic key denotes one typed value dimension. Refuse mixed kinds
    # or mixed integer units *before* selecting against the claim. Filtering
    # to its favorable kind/unit would hide conflicting reviewed assertions.
    kinds = {value[0] for value, _ in matching}
    if len(kinds) != 1:
        return unknown("conflicting_fact_types")
    kind = next(iter(kinds))
    units = {value[2] for value, _ in matching}
    if kind == "int":
        if None in units:
            return unknown("missing_unit")
        if len(units) != 1:
            return unknown("conflicting_fact_units")
    if kind != target[0]:
        return unknown("value_type_mismatch")
    if units != {target[2]}:
        return unknown("unit_mismatch")
    candidates = matching

    # Collect separate proofs in a deterministic order, never selecting a
    # favorable record by score, source status, or value polarity.
    refs: dict[tuple[str, str, str], dict] = {}
    errors: set[str] = set()
    for _, row in candidates:
        key = (row["scope"], row["record_id"], row["field"])
        if key not in descriptors:
            errors.add("missing_source")
            continue
        ref, issue = read_ref(descriptors[key], key, row["sha256"])
        if issue is not None:
            errors.add(issue)
            continue
        assert ref is not None
        refs[key] = ref
    if errors:
        # Never pass a partial validated reference list off as support. The
        # fixed priority makes different fact orders yield the same reason.
        for reason in ("source_identity_mismatch", "source_hash_mismatch",
                       "source_extent_mismatch", "invalid_source_descriptor",
                       "invalid_source_literal", "unknown_source_status", "missing_source"):
            if reason in errors:
                return unknown(reason)
        raise AssertionError("unrecognized descriptor validation error")

    ordered_refs = [refs[key] for key in sorted(refs)]
    # An evaluation uses one committed catalogue snapshot, even in source
    # mode. Different fields of a record must share its declared provenance.
    if len({(ref["source_revision"], ref["catalogue_blob"]) for ref in ordered_refs}) != 1:
        return unknown("mixed_source_revision")
    record_metadata = {}
    for ref in ordered_refs:
        rec_key = (ref["scope"], ref["record_id"])
        provenance = tuple(ref.get(k) for k in (
            "topic", "source", "record_commit", "record_blob", "tested_commit", "status",
        ))
        if rec_key in record_metadata and record_metadata[rec_key] != provenance:
            return unknown("inconsistent_record_provenance")
        record_metadata[rec_key] = provenance
    values = {v for v, _ in candidates}
    closures = {row["closed"] for _, row in candidates}
    if len(values) != 1:
        return unknown("conflicting_fact_values", ordered_refs)
    if len(closures) != 1:
        return unknown("conflicting_fact_closure", ordered_refs)
    if claim["mode"] == "current_evidence" and any(ref["status"] != "active" for ref in ordered_refs):
        return unknown("current_status_not_active", ordered_refs)

    value = next(iter(values))
    closed = next(iter(closures))
    negated = claim["negated"]
    equal = target == value
    if equal:
        return result("contradicted" if negated else "supported",
                      "negated_value_equal" if negated else "value_equal", ordered_refs)
    if not closed:
        return unknown("open_value_inequality", ordered_refs)
    return result("supported" if negated else "contradicted",
                  "closed_value_differs", ordered_refs)


# Independent synthetic tests only: no product, catalogue, panels or models.
def fixture_value(kind="enum", value="ready", unit=None):
    raw = {"kind": kind, "value": value}
    if unit is not None:
        raw["unit"] = unit
    return raw


def fixture_descriptor(record_id="rec-a", field="statement", scope="bridge",
                       text="A literal fixture assertion.", status="active"):
    raw = text.encode("utf-8")
    return {
        "scope": scope, "record_id": record_id, "topic": "topic-a", "field": field,
        "offset": 0, "length": len(raw), "text": text, "sha256": sha(raw),
        "source_revision": "a" * 40, "record_commit": "b" * 40, "source": "docs/TEST.md",
        "status": status, "catalogue_blob": "c" * 40, "record_blob": "d" * 40,
    }


def fixture_fact(desc=None, value=None, closed=True, subject="receiver", predicate="state", phase="current"):
    desc = desc if desc is not None else fixture_descriptor()
    return {
        "scope": desc["scope"], "subject": subject, "predicate": predicate, "phase": phase,
        "value": value if value is not None else fixture_value(), "closed": closed,
        "record_id": desc["record_id"], "field": desc["field"], "sha256": desc["sha256"],
    }


def fixture_claim(value=None, **kwargs):
    return {
        "scope": "bridge", "subject": "receiver", "predicate": "state", "phase": "current",
        "value": value if value is not None else fixture_value(), "negated": False,
        "mode": "source", **kwargs,
    }


def fixture_map(*descriptors):
    return {(d["scope"], d["record_id"], d["field"]): d for d in descriptors}


class Tests(unittest.TestCase):
    def setUp(self):
        self.desc = fixture_descriptor()
        self.fact = fixture_fact(self.desc)
        self.refs = fixture_map(self.desc)

    def test_equal_and_unequal_polarities(self):
        for value, negated, expected in (
            ("ready", False, "supported"), ("ready", True, "contradicted"),
            ("waiting", False, "contradicted"), ("waiting", True, "supported"),
        ):
            with self.subTest(value=value, negated=negated):
                out = evaluate([self.fact], self.refs, fixture_claim(fixture_value(value=value), negated=negated))
                self.assertEqual(out["outcome"], expected)
                self.assertEqual(out["source_refs"][0]["status"], "active")
                self.assertNotIn("text", out["source_refs"][0])

    def test_open_not_closed_on_inequality(self):
        fact = dict(self.fact, closed=False)
        for negated in (True, False):
            out = evaluate([fact], self.refs, fixture_claim(fixture_value(value="other"), negated=negated))
            self.assertEqual((out["outcome"], out["reason"]), ("not_established", "open_value_inequality"))
        self.assertEqual(evaluate([fact], self.refs, fixture_claim())["outcome"], "supported")
        self.assertEqual(evaluate([fact], self.refs, fixture_claim(negated=True))["outcome"], "contradicted")

    def test_scope_phase_subject_predicate_exact_and_no_fallback(self):
        for change, reason in (
            ({"scope": "mcp"}, "scope_mismatch"), ({"scope": "unknown"}, "scope_not_admitted"),
            ({"subject": "Receiver"}, "no_matching_fact"), ({"predicate": "status"}, "no_matching_fact"),
            ({"phase": "previous"}, "phase_mismatch"),
        ):
            with self.subTest(change=change):
                out = evaluate([self.fact], self.refs, fixture_claim(**change))
                self.assertEqual(out, unknown(reason))
        self.assertEqual(evaluate([], {}, fixture_claim()), unknown("no_matching_fact"))

    def test_bool_and_int_remain_different_and_units_exact(self):
        bool_fact = fixture_fact(self.desc, fixture_value("bool", True))
        int_fact = fixture_fact(self.desc, fixture_value("int", 1, "ms"))
        self.assertEqual(evaluate([bool_fact], self.refs, fixture_claim(fixture_value("bool", True)))["outcome"], "supported")
        self.assertEqual(evaluate([bool_fact], self.refs, fixture_claim(fixture_value("int", 1, "ms")))["reason"], "value_type_mismatch")
        self.assertEqual(evaluate([int_fact], self.refs, fixture_claim(fixture_value("int", 1, "ms")))["outcome"], "supported")
        self.assertEqual(evaluate([int_fact], self.refs, fixture_claim(fixture_value("int", 1, "s")))["reason"], "unit_mismatch")
        self.assertEqual(evaluate([int_fact], self.refs, fixture_claim(fixture_value("int", 1, "MS")))["reason"], "unit_mismatch")
        self.assertEqual(evaluate([int_fact], self.refs, fixture_claim(fixture_value("int", 2, "ms")))["outcome"], "contradicted")

    def test_mixed_fact_types_cannot_hide_behind_favorable_claim(self):
        sibling = fixture_descriptor("rec-b")
        refs = fixture_map(self.desc, sibling)
        for b in (fixture_value("bool", True), fixture_value("int", 1, "ms")):
            other = fixture_fact(sibling, b)
            for facts in ([self.fact, other], [other, self.fact]):
                for target in (self.fact["value"], b):
                    for negated in (False, True):
                        out = evaluate(facts, refs, fixture_claim(target, negated=negated))
                        self.assertEqual(out, unknown("conflicting_fact_types"))
        # Different semantic scopes/phases remain genuinely independent.
        foreign = fixture_descriptor("rec-c", scope="mcp")
        lapsed = fixture_fact(sibling, fixture_value("int", 1, "ms"), phase="previous")
        self.assertEqual(evaluate([self.fact, lapsed, fixture_fact(foreign, b)],
                                  fixture_map(self.desc, sibling, foreign), fixture_claim())["outcome"],
                         "supported")

    def test_mixed_fact_units_cannot_hide_behind_favorable_claim(self):
        sibling = fixture_descriptor("rec-b")
        refs = fixture_map(self.desc, sibling)
        milliseconds = fixture_value("int", 5, "ms")
        seconds = fixture_value("int", 5, "s")
        a, b = fixture_fact(self.desc, milliseconds), fixture_fact(sibling, seconds)
        for facts in ([a, b], [b, a]):
            for target in (milliseconds, seconds):
                for negated in (False, True):
                    out = evaluate(facts, refs, fixture_claim(target, negated=negated))
                    self.assertEqual(out, unknown("conflicting_fact_units"))
        incomplete = fixture_fact(sibling, fixture_value("int", 5))
        self.assertEqual(evaluate([a, incomplete], refs, fixture_claim(milliseconds)),
                         unknown("missing_unit"))

    def test_missing_units_are_not_dimensionless(self):
        missing = fixture_value("int", 2)
        fact = fixture_fact(self.desc, missing)
        target = fixture_value("int", 2, "ms")
        self.assertEqual(evaluate([fact], self.refs, fixture_claim(target)), unknown("missing_unit"))
        self.assertEqual(evaluate([fixture_fact(self.desc, target)], self.refs, fixture_claim(missing)), unknown("missing_unit"))
        self.assertEqual(evaluate([fact], self.refs, fixture_claim(dict(missing, unit=""))), unknown("missing_unit"))

    def test_current_mode_requires_current_phase_and_active_status(self):
        for status in sorted(STATUSES):
            desc = fixture_descriptor(status=status)
            fact = fixture_fact(desc)
            out = evaluate([fact], fixture_map(desc), fixture_claim(mode="current_evidence"))
            self.assertEqual(out["outcome"], "supported" if status == "active" else "not_established")
            self.assertEqual(out["source_refs"][0]["status"], status)
            source_result = evaluate([fact], fixture_map(desc), fixture_claim())
            self.assertEqual(source_result["outcome"], "supported")
            self.assertEqual(source_result["source_refs"][0]["status"], status)
        previous = fixture_fact(self.desc, phase="previous")
        self.assertEqual(evaluate([previous], self.refs, fixture_claim(phase="previous", mode="current_evidence")),
                         unknown("current_phase_required"))
        self.assertEqual(evaluate([previous], self.refs, fixture_claim(phase="previous"))["outcome"], "supported")

    def test_conflicting_value_and_closure_never_select_a_winner(self):
        sibling = fixture_descriptor("rec-b", text="Independent reviewed statement.")
        refs = fixture_map(self.desc, sibling)
        for fact, reason in (
            (fixture_fact(sibling, fixture_value(value="waiting")), "conflicting_fact_values"),
            (fixture_fact(sibling, closed=False), "conflicting_fact_closure"),
        ):
            for order in ([self.fact, fact], [fact, self.fact]):
                out = evaluate(order, refs, fixture_claim())
                self.assertEqual((out["outcome"], out["reason"]), ("not_established", reason))
                self.assertEqual(len(out["source_refs"]), 2)
        same_value = fixture_fact(sibling)
        a = evaluate([self.fact, same_value], refs, fixture_claim())
        b = evaluate([same_value, self.fact, same_value], refs, fixture_claim())
        self.assertEqual(a, b)
        self.assertEqual(a["outcome"], "supported")
        self.assertEqual([x["record_id"] for x in a["source_refs"]], ["rec-a", "rec-b"])

    def test_missing_and_foreign_source_not_masked_by_another_valid_fact(self):
        sibling = fixture_descriptor("rec-b")
        sibling_fact = fixture_fact(sibling)
        self.assertEqual(evaluate([self.fact, sibling_fact], self.refs, fixture_claim()), unknown("missing_source"))
        foreign = dict(sibling, scope="mcp")
        refs = {**self.refs, ("bridge", "rec-b", "statement"): foreign}
        self.assertEqual(evaluate([self.fact, sibling_fact], refs, fixture_claim()), unknown("source_identity_mismatch"))
        # Same bytes in another field are not this field.
        field = dict(self.desc, field="rationale")
        self.assertEqual(evaluate([self.fact], fixture_map(field), fixture_claim()), unknown("missing_source"))

    def test_tampered_extent_hash_and_full_metadata(self):
        raw = "Changed assertion".encode("utf-8")
        changes = (
            ({"text": raw.decode(), "length": len(raw), "sha256": sha(raw)}, "source_hash_mismatch"),
            ({"sha256": "0"*64}, "source_hash_mismatch"),
            ({"length": self.desc["length"] - 1}, "source_extent_mismatch"),
            ({"offset": False}, "invalid_source_descriptor"),
            ({"offset": 1}, "invalid_source_descriptor"),
            ({"source_revision": "HEAD"}, "invalid_source_descriptor"),
            ({"catalogue_blob": "0"*63}, "invalid_source_descriptor"),
            ({"topic": "../topic"}, "invalid_source_descriptor"),
            ({"source": "../docs/TEST.md"}, "invalid_source_descriptor"),
            ({"source": "https://example.invalid"}, "invalid_source_descriptor"),
            ({"status": "proved"}, "unknown_source_status"),
            ({"authority": True}, "invalid_source_descriptor"),
        )
        for mutation, why in changes:
            with self.subTest(mutation=mutation):
                invalid = dict(self.desc, **mutation)
                self.assertEqual(evaluate([self.fact], fixture_map(invalid), fixture_claim()), unknown(why))

    def test_unicode_literal_extent_and_no_normalization(self):
        desc = fixture_descriptor(text="Ж"*148 + "😀")
        self.assertEqual(desc["length"], 300)
        self.assertEqual(evaluate([fixture_fact(desc)], fixture_map(desc), fixture_claim())["outcome"], "supported")
        desc = fixture_descriptor(text="е\u0308")
        composed = "ё".encode()
        forged = dict(desc, text=composed.decode(), length=len(composed), sha256=sha(composed))
        self.assertEqual(evaluate([fixture_fact(desc)], fixture_map(forged), fixture_claim()), unknown("source_hash_mismatch"))
        for text in ("a\0b", "a\u202eb", "Ж"*151):
            invalid = fixture_descriptor(text=text)
            out = evaluate([fixture_fact(invalid)], fixture_map(invalid), fixture_claim())
            self.assertEqual(out["outcome"], "not_established")

    def test_no_cross_revision_or_inconsistent_record_metadata(self):
        other = dict(fixture_descriptor("rec-b"), source_revision="e"*40)
        out = evaluate([self.fact, fixture_fact(other)], fixture_map(self.desc, other), fixture_claim())
        self.assertEqual(out, unknown("mixed_source_revision"))
        other = dict(fixture_descriptor(field="rationale"), record_blob="f"*40)
        out = evaluate([self.fact, fixture_fact(other)], fixture_map(self.desc, other), fixture_claim())
        self.assertEqual(out, unknown("inconsistent_record_provenance"))

    def test_no_cached_decision_and_output_does_not_mutate_input(self):
        first = evaluate([self.fact], self.refs, fixture_claim(mode="current_evidence"))
        self.assertEqual(first["outcome"], "supported")
        first["source_refs"][0]["status"] = "stale"
        self.assertEqual(self.desc["status"], "active")
        self.desc["status"] = "stale"
        second = evaluate([self.fact], self.refs, fixture_claim(mode="current_evidence"))
        self.assertEqual(second["outcome"], "not_established")
        self.desc["text"] = "Cache replacement"
        third = evaluate([self.fact], self.refs, fixture_claim())
        self.assertEqual(third["outcome"], "not_established")
        self.assertEqual(third["source_refs"], [])

    def test_invalid_input_schema_and_bounds_raises(self):
        for claim in (
            {}, dict(fixture_claim(), mode="live_action"), dict(fixture_claim(), negated=0),
            dict(fixture_claim(), scope="bridge/us"), dict(fixture_claim(), extra=True),
            fixture_claim({"kind": "bool", "value": 1}), fixture_claim({"kind": "int", "value": True}),
            fixture_claim({"kind": "int", "value": MAX_INT + 1, "unit": "ms"}),
            fixture_claim({"kind": "enum", "value": "../ready"}),
            fixture_claim({"kind": "int", "value": 1, "unit": "m/s"}),
        ):
            with self.subTest(claim=claim):
                with self.assertRaises(ValueError):
                    evaluate([self.fact], self.refs, claim)
        invalid_facts = [dict(self.fact, closed=1), dict(self.fact, sha256="F"*64), dict(self.fact, field="both")]
        for fact in invalid_facts:
            with self.assertRaises(ValueError):
                evaluate([fact], self.refs, fixture_claim())
        with self.assertRaises(ValueError):
            evaluate([self.fact]*(MAX_FACTS+1), self.refs, fixture_claim())
        with self.assertRaises(ValueError):
            evaluate([self.fact], {"rec-a": self.desc}, fixture_claim())


if __name__ == "__main__":
    unittest.main()
