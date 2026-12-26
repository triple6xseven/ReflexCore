#!/usr/bin/env python3
"""Literal engineering-catalogue evidence for a read-only shadow study.

A span is one entire decoded UTF-8 field (statement or rationale) of a
single admitted record, not a byte offset into its JSON file. The registry
does not summarize, concatenate records, interpret instructions, validate
live state, or claim that a record's declared commit/reference had an effect.
Use load_registry for the pinned, immutable source snapshot.
"""
from __future__ import annotations

import hashlib
import json
import os
import re
import stat
import tempfile
import types
import unicodedata
import unittest
from pathlib import Path
from types import MappingProxyType

REVISION = "fd2cfaea84ae6c16e0b7089b9d213d921c6a7760"
CORPUS_SHA256 = "7c3c2e48ed339ad06e299c9a9abaac70bd9c261f4fb9dd24078e4fa275ebfdb3"
CORPUS_LOADER_SHA256 = "784c5c26d781beda9226d7dbf6c765712dd955832af0815e8f791d0947cf515a"
SCOPES = frozenset({"bridge", "mcp", "universal"})
FIELDS = ("statement", "rationale")
LEAF = re.compile(r"[A-Za-z0-9_-]{1,64}\Z")
OID = re.compile(r"[0-9a-f]{40}\Z")
SHA256 = re.compile(r"[0-9a-f]{64}\Z")
PATH_CHARS = re.compile(r"[A-Za-z0-9/_ .-]{1,96}\Z")
ROW_FIELDS = frozenset({
    "scope", "component", "topic", "id", "text", "commit", "source", "statement", "rationale",
})
SPAN_FIELDS = frozenset({
    "scope", "record_id", "topic", "field", "offset", "length", "text",
    "sha256", "source_revision", "record_commit", "source",
})
REFERENCE_ROOTS = ("src/", "tools/", "tasks/", "docs/", "examples/")
EXACT_REFERENCES = frozenset({
    "AGENTS.md", "Cargo.toml", "Cargo.lock", "CHANGELOG.md",
    "packaging/Build-WindowsRelease.ps1",
    "packaging/ReflexCore-InstallWizard.cs",
    "packaging/ReflexCore-ShellRegistration.cs",
    "companion3d/companion.gd", "companion3d/check_overlay.gd",
    "browser/chrome/png-watch.js", "tests/managed_console.py",
    "tests/shared_provider.py",
    "games/cs16-practice/reflexcore_lobby_actor.inc",
    "games/cs16-practice/reflexcore_lobby_navigation.inc",
})
MAX_FIELD_BYTES = 300
MAX_SOURCE_BYTES = 1_048_576
MAX_SCOPE_RECORDS = 4 * 96
MAX_RECORDS = len(SCOPES) * MAX_SCOPE_RECORDS


def require(condition: bool, message: str) -> None:
    if not condition:
        raise ValueError(message)


def matches(regex: re.Pattern, value: object) -> bool:
    return type(value) is str and regex.fullmatch(value) is not None


def valid_scope(scope: object) -> bool:
    return type(scope) is str and scope in SCOPES


def valid_record_key(scope: object, record_id: object) -> bool:
    return valid_scope(scope) and matches(LEAF, record_id)


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def literal_bytes(value: object, limit: int = MAX_FIELD_BYTES) -> bytes:
    require(type(value) is str and 0 < len(value) <= limit,
            "empty, malformed, or oversized literal text")
    require(not any(unicodedata.category(c) in {"Cc", "Cf", "Cs"} for c in value),
            "literal contains a control or invalid Unicode")
    data = value.encode("utf-8")
    require(0 < len(data) <= limit, "literal exceeds UTF-8 byte limit")
    return data


def reference_path(value: object) -> bool:
    # Same lexical allowlist as the pinned corpus loader. No path is followed.
    if not matches(PATH_CHARS, value):
        return False
    if ".." in value or any(not part or part == "." for part in value.split("/")):
        return False
    return (value.startswith(REFERENCE_ROOTS) or value in EXACT_REFERENCES
            or (value.startswith("ui/") and value.endswith(".cs") and "/" not in value[3:]))


class SpanRegistry:
    """Immutable projection of supplied corpus rows.

    The constructor checks structure and preserves exact individual field
    bytes; it cannot establish that arbitrary caller-supplied rows came from
    Git. Only load_registry verifies the pinned committed provenance.
    """

    def __init__(self, rows: list[dict], source_revision: str):
        require(matches(OID, source_revision), "expected full lowercase source revision")
        require(type(rows) is list and 0 < len(rows) <= MAX_RECORDS, "invalid catalogue row count")
        records = {}
        scope_counts = dict.fromkeys(SCOPES, 0)
        for row in rows:
            require(type(row) is dict and set(row) == ROW_FIELDS, "invalid corpus row fields")
            scope, topic, record_id = row["scope"], row["topic"], row["id"]
            require(valid_record_key(scope, record_id), "invalid scoped record identity")
            require(type(row["component"]) is str and row["component"] == scope,
                    "component does not match record scope")
            require(matches(LEAF, topic), "invalid record topic")
            require(matches(OID, row["commit"]) and reference_path(row["source"]),
                    "invalid declared record commit or reference")
            key = (scope, record_id)
            require(key not in records, "duplicate scoped record ID")
            scope_counts[scope] += 1
            require(scope_counts[scope] <= MAX_SCOPE_RECORDS, "too many records in scope")
            statement, rationale = map(literal_bytes, (row["statement"], row["rationale"]))
            # The corpus passage's topic/key context is deliberately unused.
            # Check its structural type/bound, but never treat it as a span.
            literal_bytes(row["text"], 4_096)
            records[key] = (topic, row["commit"], row["source"], statement, rationale)
        self._records = MappingProxyType(records)
        self._source_revision = source_revision

    @property
    def source_revision(self) -> str:
        return self._source_revision

    def _record(self, scope: str, record_id: str) -> tuple:
        require(valid_record_key(scope, record_id), "invalid scoped record identity")
        key = (scope, record_id)
        require(key in self._records, "record outside registered scope")
        return self._records[key]

    def _descriptor(self, scope: str, record_id: str, field: str) -> dict:
        require(type(field) is str and field in FIELDS, "unknown literal field")
        topic, record_commit, source, statement, rationale = self._record(scope, record_id)
        raw = statement if field == "statement" else rationale
        return {
            "scope": scope, "record_id": record_id, "topic": topic, "field": field,
            "offset": 0, "length": len(raw), "text": raw.decode("utf-8"), "sha256": sha(raw),
            "source_revision": self.source_revision, "record_commit": record_commit, "source": source,
        }

    def spans(self, scope: str, record_id: str) -> list[dict]:
        """Fresh independent descriptors, statement first, rationale second."""
        return [self._descriptor(scope, record_id, field) for field in FIELDS]

    def verify(self, descriptor: object, scope: str, record_id: str) -> bool:
        """Check exact bytes and all provenance against the registered field.

        The requested scoped ID is independently bound by the caller.
        Self-consistent forged text/digest or other-record spans do not pass.
        """
        if not valid_record_key(scope, record_id) or (scope, record_id) not in self._records:
            return False
        if type(descriptor) is not dict or set(descriptor) != SPAN_FIELDS:
            return False
        if any(type(descriptor[key]) is not str for key in SPAN_FIELDS - {"offset", "length"}):
            return False
        if (type(descriptor["offset"]) is not int or descriptor["offset"] != 0
                or type(descriptor["length"]) is not int
                or not 1 <= descriptor["length"] <= MAX_FIELD_BYTES
                or descriptor["field"] not in FIELDS
                or not matches(SHA256, descriptor["sha256"])):
            return False
        try:
            # Reconstruct the owned immutable UTF-8 field independently.
            # Do not rely on the candidate digest or a shared string search.
            expected = self._descriptor(scope, record_id, descriptor["field"])
            supplied = literal_bytes(descriptor["text"])
            return (supplied == expected["text"].encode("utf-8")
                    and descriptor["length"] == len(supplied)
                    and descriptor["sha256"] == sha(supplied)
                    and descriptor == expected)
        except (ValueError, UnicodeError):
            return False


def canonical(value: object) -> bytes:
    return json.dumps(value, ensure_ascii=False, sort_keys=True,
                      separators=(",", ":"), allow_nan=False).encode("utf-8")


def pinned_loader(path: str | Path):
    # Verify exact regular local bytes before executing; no mutable reread.
    path = Path(path)
    before = path.lstat()
    require(stat.S_ISREG(before.st_mode) and 0 < before.st_size <= MAX_SOURCE_BYTES,
            "expected one bounded local corpus-loader file")
    flags = os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_BINARY", 0)
    with os.fdopen(os.open(path, flags), "rb") as stream:
        opened = os.fstat(stream.fileno())
        require(stat.S_ISREG(opened.st_mode)
                and (before.st_dev, before.st_ino, before.st_size)
                == (opened.st_dev, opened.st_ino, opened.st_size),
                "corpus-loader identity changed")
        source = stream.read(before.st_size + 1)
    require(len(source) == before.st_size and sha(source) == CORPUS_LOADER_SHA256,
            "pinned corpus-loader digest mismatch")
    module = types.ModuleType("_zxc_span_corpus")
    module.__file__ = str(path)
    exec(compile(source, str(path), "exec"), module.__dict__)
    return module


def load_registry(repo: str | Path, revision: str,
                  corpus_path: str | Path | None = None) -> SpanRegistry:
    """Bound to the exact fd2cfae committed catalogue and pinned loader.

    The loader reads immutable admitted Git blobs, never the dirty checkout.
    No source-code reference is opened or interpreted.
    """
    require(type(revision) is str and revision == REVISION, "shadow source revision mismatch")
    if corpus_path is None:
        here = Path(__file__).absolute().parent
        # Packaged sibling or parent corpus.py, and original standalone name.
        candidates = [here / "corpus.py", here.parent / "corpus.py", here / "zxc-e5-corpus.py"]
        corpus_path = next((path for path in candidates if path.is_file()), None)
        require(corpus_path is not None, "pinned corpus loader unavailable")
    loader = pinned_loader(corpus_path)
    rows = loader.load_corpus(repo, revision)
    require(sha(canonical(rows)) == CORPUS_SHA256, "committed catalogue digest mismatch")
    return SpanRegistry(rows, revision)


# Pure synthetic tests. No benchmark queries, model results, or live effects.
def row(record_id="rec-a", scope="bridge", topic="topic-a",
        statement="A literal statement.", rationale="Independent rationale."):
    return {
        "scope": scope, "component": scope, "id": record_id, "topic": topic,
        "statement": statement, "rationale": rationale, "commit": "a" * 40,
        "source": "docs/TEST.md",
        "text": f"Topic: {topic}. Keys: isolated. Statement: {statement} Rationale: {rationale}",
    }


class SpanTests(unittest.TestCase):
    def setUp(self):
        self.rows = [row(), row("rec-b"), row(scope="mcp")]
        self.registry = SpanRegistry(self.rows, REVISION)
        self.statement, self.rationale = self.registry.spans("bridge", "rec-a")

    def test_exact_individual_descriptors(self):
        for field, literal, desc in (("statement", self.rows[0]["statement"], self.statement),
                                     ("rationale", self.rows[0]["rationale"], self.rationale)):
            self.assertEqual(desc, {
                "scope": "bridge", "record_id": "rec-a", "topic": "topic-a", "field": field,
                "offset": 0, "length": len(literal.encode("utf-8")), "text": literal,
                "sha256": sha(literal.encode("utf-8")), "source_revision": REVISION,
                "record_commit": "a" * 40, "source": "docs/TEST.md",
            })
            self.assertTrue(self.registry.verify(desc, "bridge", "rec-a"))
            self.assertNotIn("isolated", desc["text"])
        self.assertNotEqual(self.statement["sha256"], self.rationale["sha256"])

    def test_utf8_extent_not_character_count_and_no_normalization(self):
        text = "Ж" * 148 + "😀"
        self.assertEqual(len(text.encode("utf-8")), MAX_FIELD_BYTES)
        registry = SpanRegistry([row(statement=text, rationale="е\u0308")], REVISION)
        statement, rationale = registry.spans("bridge", "rec-a")
        self.assertEqual(statement["length"], 300)
        self.assertEqual(rationale["length"], 4)
        self.assertTrue(registry.verify(statement, "bridge", "rec-a"))
        self.assertFalse(registry.verify(dict(statement, length=len(text)), "bridge", "rec-a"))
        composed = "ё".encode("utf-8")
        self.assertFalse(registry.verify(dict(rationale, text=composed.decode("utf-8"),
                                              length=len(composed), sha256=sha(composed)),
                                         "bridge", "rec-a"))

    def test_every_field_is_bound_and_extra_or_missing_fields_refused(self):
        mutations = {
            "scope": "mcp", "record_id": "rec-b", "topic": "topic-b", "field": "rationale",
            "offset": 1, "length": self.statement["length"] + 1, "text": "Forged text.",
            "sha256": "0" * 64, "source_revision": "b" * 40, "record_commit": "c" * 40,
            "source": "docs/OTHER.md",
        }
        for key, value in mutations.items():
            with self.subTest(key=key):
                self.assertFalse(self.registry.verify(dict(self.statement, **{key: value}), "bridge", "rec-a"))
                missing = dict(self.statement)
                del missing[key]
                self.assertFalse(self.registry.verify(missing, "bridge", "rec-a"))
        self.assertFalse(self.registry.verify(dict(self.statement, verified=True), "bridge", "rec-a"))

    def test_self_consistent_forged_bytes_and_partial_span_refused(self):
        for data in (b"Forged text.", b"literal", b"A literal statement. Independent rationale."):
            desc = dict(self.statement, text=data.decode(), sha256=sha(data), length=len(data))
            self.assertFalse(self.registry.verify(desc, "bridge", "rec-a"))
        self.assertFalse(self.registry.verify(dict(self.statement, offset=2), "bridge", "rec-a"))

    def test_same_prose_in_siblings_and_other_scope_not_transferable(self):
        # Both siblings deliberately have identical bytes/digests.
        sibling = self.registry.spans("bridge", "rec-b")[0]
        foreign = self.registry.spans("mcp", "rec-a")[0]
        self.assertEqual(sibling["sha256"], self.statement["sha256"])
        self.assertEqual(foreign["sha256"], self.statement["sha256"])
        self.assertFalse(self.registry.verify(sibling, "bridge", "rec-a"))
        self.assertFalse(self.registry.verify(foreign, "bridge", "rec-a"))
        self.assertFalse(self.registry.verify(self.statement, "bridge", "rec-b"))
        self.assertFalse(self.registry.verify(self.statement, "universal", "rec-a"))
        for key in (("bridge", "missing"), ("foreign", "rec-a"), (None, "rec-a"), ("bridge", [])):
            with self.assertRaises(ValueError):
                self.registry.spans(*key)
            self.assertFalse(self.registry.verify(self.statement, *key))

    def test_revisions_and_declared_metadata_are_distinct(self):
        stale = SpanRegistry(self.rows, "d" * 40)
        self.assertFalse(stale.verify(self.statement, "bridge", "rec-a"))
        new_record = [dict(self.rows[0], commit="d" * 40)]
        self.assertFalse(SpanRegistry(new_record, REVISION).verify(self.statement, "bridge", "rec-a"))
        with self.assertRaises(ValueError):
            SpanRegistry(self.rows, "main")
        with self.assertRaises(ValueError):
            load_registry("unused", "d" * 40)

    def test_invalid_rows_and_duplicate_identity_refused(self):
        bad_rows = [
            [row(), row()], [row(), row(topic="topic-b")], [dict(row(), component="mcp")],
            [dict(row(), scope="unknown")], [dict(row(), id="../rec")],
            [dict(row(), topic="a/b")], [dict(row(), commit="HEAD")], [dict(row(), unexpected=True)],
            [dict(row(), statement="")], [dict(row(), rationale="Ж" * 151)],
            [dict(row(), statement="x" * 301)], [dict(row(), statement="x\0y")],
            [dict(row(), statement="x\u202ey")], [dict(row(), statement="\ud800")],
            [dict(row(), text=None)], [],
        ]
        for rows in bad_rows:
            with self.subTest(rows=repr(rows)[:120]):
                with self.assertRaises(ValueError):
                    SpanRegistry(rows, REVISION)
        too_many = [row(f"r{i}") for i in range(MAX_SCOPE_RECORDS + 1)]
        with self.assertRaises(ValueError):
            SpanRegistry(too_many, REVISION)

    def test_invalid_links_rejected_without_accessing_them(self):
        for source in ("../docs/x.md", "docs/../x", "docs//x", "docs/./x", "docs/x..md",
                       "/docs/x", "https://example.test/x", "docs\\x", "etc/passwd",
                       "docs/x?query", "docs/x\0", "ui/nested/x.cs", "docs/"):
            with self.subTest(source=source):
                with self.assertRaises(ValueError):
                    SpanRegistry([dict(row(), source=source)], REVISION)
        allowed = [dict(row(), source="src/nonexistent_fixture.rs")]
        registry = SpanRegistry(allowed, REVISION)
        self.assertEqual(registry.spans("bridge", "rec-a")[0]["source"], allowed[0]["source"])

    def test_nonliteral_types_and_malformed_descriptors_refused(self):
        for desc in (None, [], self.statement["text"], dict(self.statement, offset=False),
                     dict(self.statement, offset=0.0), dict(self.statement, length=True),
                     dict(self.statement, length=float(self.statement["length"])),
                     dict(self.statement, field=[]), dict(self.statement, text="\ud800"),
                     dict(self.statement, sha256=self.statement["sha256"].upper())):
            with self.subTest(desc=repr(desc)[:120]):
                self.assertFalse(self.registry.verify(desc, "bridge", "rec-a"))

    def test_registry_uses_owned_bytes_and_returns_fresh_descriptors(self):
        expected = dict(self.statement)
        self.rows[0]["statement"] = "Modified later."
        self.rows[0]["rationale"] = "Modified later."
        self.rows[0]["source"] = "docs/OTHER.md"
        self.statement["text"] = "Modified descriptor."
        self.assertEqual(self.registry.spans("bridge", "rec-a")[0], expected)
        self.assertTrue(self.registry.verify(expected, "bridge", "rec-a"))
        self.assertFalse(self.registry.verify(self.statement, "bridge", "rec-a"))

    def test_invalid_loader_bytes_not_executed(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            marker = folder / "executed"
            script = folder / "untrusted.py"
            script.write_text(f"open({str(marker)!r}, 'w').close()\n", encoding="utf-8")
            with self.assertRaises(ValueError):
                load_registry(folder, REVISION, script)
            self.assertFalse(marker.exists())
            alias = folder / "alias.py"
            if hasattr(os, "symlink"):
                try:
                    alias.symlink_to(script)
                except OSError:
                    return
                with self.assertRaises(ValueError):
                    load_registry(folder, REVISION, alias)
            self.assertFalse(marker.exists())


if __name__ == "__main__":
    unittest.main()
