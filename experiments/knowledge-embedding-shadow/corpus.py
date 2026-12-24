#!/usr/bin/env python3
"""Build a read-only corpus from one exact committed ReflexCore directory.

Only repository knowledge JSON blobs explicitly named by the committed
schema-2 directory are read. The result is English passage text as recorded,
not live status, authorization, a translation, or an external service call.
"""
from __future__ import annotations

import argparse
import datetime
import json
import os
import re
import subprocess
import tempfile
import unicodedata
import unittest
from collections import defaultdict
from pathlib import Path
from typing import Callable

MAX_BLOB = 65_536
ROOT = "docs/engineering-knowledge.json"
SCOPES = frozenset({"bridge", "mcp", "universal"})
LEAF = re.compile(r"[A-Za-z0-9_-]{1,64}\Z")
OID = re.compile(r"[0-9a-f]{40}\Z")
PATH_CHARS = re.compile(r"[A-Za-z0-9/_ .-]{1,96}\Z")
KINDS = frozenset({
    "decision", "alternative", "defect", "regression", "experiment",
    "performance", "constraint", "contract", "compatibility", "milestone",
    "research", "unresolved", "invalidation",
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
RECORD_FIELDS = frozenset({
    "id", "component", "topic", "kind", "statement", "rationale",
    "reference", "commit", "dependencies", "created", "validated",
})
OPTIONAL_FIELDS = frozenset({"tested_commit", "supersedes"})


def require(condition: bool, message: str) -> None:
    if not condition:
        raise ValueError(message)


def matches(regex: re.Pattern, value: object) -> bool:
    return isinstance(value, str) and regex.fullmatch(value) is not None


def plain(value: object, limit: int) -> bool:
    return (
        isinstance(value, str)
        and 0 < len(value.encode("utf-8")) <= limit
        and not any(unicodedata.category(c) in {"Cc", "Cf", "Cs"} for c in value)
    )


def reference_path(value: object) -> bool:
    if not matches(PATH_CHARS, value):
        return False
    assert isinstance(value, str)
    if ".." in value or any(not part or part == "." for part in value.split("/")):
        return False
    # Match the checked-in catalogue source allowlist, not the filesystem.
    return (
        value.startswith(REFERENCE_ROOTS)
        or value in EXACT_REFERENCES
        or (value.startswith("ui/") and value.endswith(".cs") and "/" not in value[3:])
    )


def iso_date(value: object) -> bool:
    if not isinstance(value, str) or re.fullmatch(r"[0-9]{4}-[0-9]{2}-[0-9]{2}", value) is None:
        return False
    try:
        datetime.date.fromisoformat(value)
        return True
    except ValueError:
        return False


def strict_object(pairs: list[tuple[str, object]]) -> dict:
    obj = {}
    for key, value in pairs:
        require(key not in obj, "duplicate JSON object key")
        obj[key] = value
    return obj


def reject_constant(_: str) -> object:
    raise ValueError("nonfinite JSON value")


def decode(raw: bytes) -> dict:
    require(isinstance(raw, bytes) and 0 < len(raw) <= MAX_BLOB, "invalid catalogue blob size")
    value = json.loads(raw.decode("utf-8"), object_pairs_hook=strict_object, parse_constant=reject_constant)
    require(isinstance(value, dict), "catalogue is not an object")
    return value


def schema(value: dict, expected: int, list_name: str, limit: int) -> list:
    require(set(value) == {"schema", list_name}, "invalid catalogue fields")
    require(type(value["schema"]) is int and value["schema"] == expected, "invalid catalogue schema")
    rows = value[list_name]
    require(isinstance(rows, list) and 0 < len(rows) <= limit, "invalid catalogue row count")
    return rows


def valid_record(record: object) -> bool:
    if not isinstance(record, dict):
        return False
    fields = set(record)
    if not RECORD_FIELDS <= fields <= RECORD_FIELDS | OPTIONAL_FIELDS:
        return False
    if not (matches(LEAF, record["id"]) and matches(LEAF, record["topic"])):
        return False
    if not isinstance(record["component"], str) or record["component"] not in SCOPES:
        return False
    if not isinstance(record["kind"], str) or record["kind"] not in KINDS:
        return False
    if not (plain(record["statement"], 300) and plain(record["rationale"], 300)):
        return False
    if not (matches(OID, record["commit"]) and reference_path(record["reference"])):
        return False
    tested = record.get("tested_commit")
    if tested is not None and not matches(OID, tested):
        return False
    deps = record["dependencies"]
    if not isinstance(deps, list) or not (1 <= len(deps) <= 8) or not all(map(reference_path, deps)):
        return False
    if not (iso_date(record["created"]) and iso_date(record["validated"])):
        return False
    supersedes = record.get("supersedes")
    return supersedes is None or (
        matches(LEAF, supersedes) and supersedes != record["id"]
    )


def corpus_from_blobs(read: Callable[[str], bytes]) -> list[dict]:
    directory = schema(decode(read(ROOT)), 2, "routes", 512)
    routes: dict[tuple[str, str], dict] = {}
    admitted: dict[tuple[str, str, str], str] = {}
    scope_ids: set[tuple[str, str]] = set()
    component_shards: dict[str, set[str]] = defaultdict(set)
    for route in directory:
        require(isinstance(route, dict) and set(route) == {
            "component", "topic", "shard", "keys", "record_ids",
        }, "invalid route fields or missing explicit admission")
        component, topic, shard = route["component"], route["topic"], route["shard"]
        require(isinstance(component, str) and component in SCOPES, "invalid route scope")
        require(matches(LEAF, topic) and matches(LEAF, shard), "invalid route topic or shard leaf")
        scope = (component, topic)
        require(scope not in routes, "duplicate route scope")
        keys = route["keys"]
        require(isinstance(keys, list) and len(keys) <= 24 and all(plain(k, 128) for k in keys),
                "invalid route keys")
        ids = route["record_ids"]
        require(isinstance(ids, list) and 1 <= len(ids) <= 96 and all(matches(LEAF, x) for x in ids),
                "invalid explicit record admissions")
        routes[scope] = route
        component_shards[component].add(shard)
        require(len(component_shards[component]) <= 4, "component exceeds four named shards")
        for record_id in ids:
            identity = (component, record_id)
            require(identity not in scope_ids, "duplicate admitted record ID in component")
            scope_ids.add(identity)
            admitted[component, topic, record_id] = shard

    result = []
    observed: set[tuple[str, str, str]] = set()
    # Read each declared leaf at most once; no lookup by a record reference.
    for shard in sorted({shard for shards in component_shards.values() for shard in shards}):
        records = schema(decode(read(f"docs/knowledge/{shard}.json")), 1, "records", 96)
        prior_ids: dict[str, tuple[str, str]] = {}
        for record in records:
            require(valid_record(record), "invalid engineering record")
            component, topic, record_id = record["component"], record["topic"], record["id"]
            identity = (component, topic, record_id)
            scope = (component, topic)
            require(record_id not in prior_ids and identity not in observed, "duplicate shard record")
            supersedes = record.get("supersedes")
            require(supersedes is None or prior_ids.get(supersedes) == scope,
                    "stale or foreign supersedes link")
            prior_ids[record_id] = scope
            # A missing, foreign, or displaced admission is not a partial
            # corpus result; the complete snapshot is refused.
            require(admitted.get(identity) == shard, "foreign or unadmitted shard record")
            observed.add(identity)
            route = routes[scope]
            # One passage = route context + exactly one record. Other records'
            # prose, private inputs, and repository files are never appended.
            context = "; ".join(route["keys"])
            text = (f"Topic: {topic}. Keys: {context}. "
                    f"Statement: {record['statement']} Rationale: {record['rationale']}")
            result.append({
                "scope": component, "component": component, "topic": topic,
                "id": record_id, "text": text, "commit": record["commit"],
                "source": record["reference"], "statement": record["statement"],
                "rationale": record["rationale"],
            })
    require(observed == set(admitted), "stale or missing admitted record")
    return sorted(result, key=lambda row: (row["scope"], row["topic"], row["id"]))


def git_bytes(repo: str | Path, *args: str) -> bytes:
    # No shell, filters, worktree reads, revision expressions from user
    # input, replace refs, or network. All object names are constrained below.
    env = os.environ.copy()
    # Do not let a caller's other active worktree redirect this exact
    # snapshot, and do not fetch absent objects in a partial clone.
    for key in ("GIT_DIR", "GIT_WORK_TREE", "GIT_COMMON_DIR", "GIT_INDEX_FILE",
                "GIT_OBJECT_DIRECTORY", "GIT_ALTERNATE_OBJECT_DIRECTORIES",
                "GIT_NAMESPACE", "GIT_CONFIG_COUNT", "GIT_CONFIG_PARAMETERS"):
        env.pop(key, None)
    env.update(GIT_NO_LAZY_FETCH="1", GIT_OPTIONAL_LOCKS="0", GIT_TERMINAL_PROMPT="0")
    run = subprocess.run(
        ["git", "--no-replace-objects", "--literal-pathspecs", "-C", str(repo), *args],
        check=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=15, env=env,
    )
    return run.stdout


def load_corpus(repo: str | Path, revision: str) -> list[dict]:
    """Read exactly one immutable committed catalogue snapshot.

    `revision` must be a complete lowercase commit SHA, not a branch,
    tag, or expression. Record commit/reference are declared source metadata;
    no claim is made that their effects or ancestry are currently qualified.
    """
    require(matches(OID, revision), "revision must be one full lowercase commit SHA")
    require(git_bytes(repo, "cat-file", "-t", revision) == b"commit\n",
            "requested object is not a commit")

    def read(path: str) -> bytes:
        require(path == ROOT or re.fullmatch(r"docs/knowledge/[A-Za-z0-9_-]{1,64}\.json", path) is not None,
                "non-catalogue path refused")
        raw = git_bytes(repo, "ls-tree", "-z", revision, "--", path)
        require(raw.endswith(b"\0") and raw.count(b"\0") == 1, "missing or ambiguous committed blob")
        entry = raw[:-1].split(b"\t", 1)
        require(len(entry) == 2 and entry[1] == path.encode("ascii"), "unexpected committed blob path")
        fields = entry[0].decode("ascii").split()
        require(len(fields) == 3 and fields[0] in {"100644", "100755"}
                and fields[1] == "blob" and matches(OID, fields[2]), "not a regular committed file")
        blob = fields[2]
        size = int(git_bytes(repo, "cat-file", "-s", blob))
        require(0 < size <= MAX_BLOB, "committed catalogue blob exceeds size bound")
        data = git_bytes(repo, "cat-file", "blob", blob)
        require(len(data) == size, "committed blob size mismatch")
        return data

    return corpus_from_blobs(read)


def output(rows: list[dict]) -> str:
    return json.dumps(rows, ensure_ascii=False, sort_keys=True, separators=(",", ":"), allow_nan=False)


def example_record(record_id: str = "rec-a", topic: str = "topic-a",
                   component: str = "bridge", statement: str = "First evidence only.") -> dict:
    return {
        "id": record_id, "component": component, "topic": topic, "kind": "decision",
        "statement": statement, "rationale": "Independent receipt.",
        "reference": "docs/TEST.md", "commit": "a" * 40,
        "dependencies": ["src/test.rs"], "created": "2026-01-01", "validated": "2026-01-02",
    }


def example_route(record_ids: list[str] | None = None, topic: str = "topic-a",
                  component: str = "bridge", shard: str = "shard-a") -> dict:
    return {
        "component": component, "topic": topic, "shard": shard,
        "keys": ["exact test key"], "record_ids": record_ids or ["rec-a"],
    }


def example_blobs(routes: list[dict] | None = None, records: list[dict] | None = None) -> dict[str, bytes]:
    return {
        ROOT: json.dumps({"schema": 2, "routes": routes or [example_route()]}).encode(),
        "docs/knowledge/shard-a.json": json.dumps({"schema": 1, "records": records or [example_record()]}).encode(),
    }


class CorpusTests(unittest.TestCase):
    def test_passages_are_per_record_and_deterministic(self) -> None:
        route = example_route(["rec-a", "rec-b"])
        a = example_record(statement="Unique alpha evidence.")
        b = example_record("rec-b", statement="Unique beta evidence.")
        one = corpus_from_blobs(example_blobs([route], [a, b]).__getitem__)
        two = corpus_from_blobs(example_blobs([route], [b, a]).__getitem__)
        self.assertEqual(output(one), output(two))
        self.assertEqual([r["id"] for r in one], ["rec-a", "rec-b"])
        self.assertIn("topic-a", one[0]["text"])
        self.assertIn("exact test key", one[0]["text"])
        self.assertIn("Unique alpha evidence.", one[0]["text"])
        self.assertNotIn("Unique beta evidence.", one[0]["text"])
        self.assertNotIn("Unique alpha evidence.", one[1]["text"])
        self.assertEqual(one[0]["scope"], "bridge")
        self.assertEqual(one[0]["source"], "docs/TEST.md")

    def test_missing_stale_and_foreign_admissions_fail_closed(self) -> None:
        cases = [
            example_blobs([example_route(["rec-a", "absent"])]),
            example_blobs(records=[example_record("unadmitted")]),
            example_blobs(records=[example_record(component="mcp")]),
            example_blobs(records=[example_record(topic="other-topic")]),
            example_blobs(records=[example_record(), example_record("extra")]),
            example_blobs([example_route(shard="other-shard")]),
            example_blobs(records=[dict(example_record(), supersedes="absent")]),
        ]
        for blobs in cases:
            with self.subTest(blobs=list(blobs)):
                with self.assertRaises((ValueError, KeyError)):
                    corpus_from_blobs(blobs.__getitem__)

    def test_duplicate_keys_routes_and_ids_fail_closed(self) -> None:
        with self.assertRaises(ValueError):
            decode(b'{"schema":2,"schema":2,"routes":[]}')
        cases = [
            example_blobs([example_route(), example_route()]),
            example_blobs([example_route(["rec-a", "rec-a"])]),
            example_blobs([example_route(), example_route(topic="other")]),
            example_blobs(records=[example_record(), example_record()]),
            example_blobs([example_route(["rec-a", "rec-b"]), example_route(["rec-c"], topic="other")],
                          [example_record(), dict(example_record("rec-b"), supersedes="rec-c"),
                           example_record("rec-c", topic="other")]),
        ]
        for blobs in cases:
            with self.subTest():
                with self.assertRaises(ValueError):
                    corpus_from_blobs(blobs.__getitem__)

    def test_leaf_and_size_and_shard_bounds(self) -> None:
        invalid_records = [
            dict(example_record(), reference="docs/../private.txt"),
            dict(example_record(), reference="/tmp/private.txt"),
            dict(example_record(), commit="HEAD"),
            dict(example_record(), statement="control\0text"),
        ]
        for record in invalid_records:
            with self.assertRaises(ValueError):
                corpus_from_blobs(example_blobs(records=[record]).__getitem__)
        for routes in [
            [example_route(shard="../foreign")],
            [example_route(shard="x.json")],
            [example_route(component="foreign")],
            [example_route([f"rec-{i}"], topic=f"t-{i}", shard=f"sh-{i}") for i in range(5)],
        ]:
            with self.assertRaises(ValueError):
                corpus_from_blobs(example_blobs(routes).__getitem__)
        with self.assertRaises(ValueError):
            decode(b"x" * (MAX_BLOB + 1))

    def test_exact_commit_ignores_dirty_worktree_and_rejects_bad_new_commit(self) -> None:
        # Temporary owned fixtures only; no checkout of the user's project.
        with tempfile.TemporaryDirectory(prefix="zxc-e5-corpus-test-") as directory:
            repo = Path(directory)
            git_bytes(repo, "init", "-q", "--template=")
            for path, data in example_blobs().items():
                dest = repo / path
                dest.parent.mkdir(parents=True, exist_ok=True)
                dest.write_bytes(data)
            git_bytes(repo, "add", "docs")
            git_bytes(repo, "-c", "user.name=Corpus Fixture", "-c", "user.email=fixture@example.invalid",
                      "-c", "commit.gpgsign=false", "commit", "-qm", "owned synthetic catalogue")
            revision = git_bytes(repo, "rev-parse", "HEAD").decode().strip()
            first = output(load_corpus(repo, revision))
            # The changed worktree contains a record in a foreign scope.
            bad = example_blobs(records=[example_record(component="mcp")])
            (repo / "docs/knowledge/shard-a.json").write_bytes(bad["docs/knowledge/shard-a.json"])
            self.assertEqual(first, output(load_corpus(repo, revision)))
            git_bytes(repo, "add", "docs")
            git_bytes(repo, "-c", "user.name=Corpus Fixture", "-c", "user.email=fixture@example.invalid",
                      "-c", "commit.gpgsign=false", "commit", "-qm", "foreign synthetic record")
            bad_revision = git_bytes(repo, "rev-parse", "HEAD").decode().strip()
            self.assertNotEqual(revision, bad_revision)
            with self.assertRaises(ValueError):
                load_corpus(repo, bad_revision)
            with self.assertRaises(ValueError):
                load_corpus(repo, "HEAD")
            self.assertEqual(first, output(load_corpus(repo, revision)))

    def test_committed_link_is_not_read_as_catalogue(self) -> None:
        with tempfile.TemporaryDirectory(prefix="zxc-e5-corpus-link-") as directory:
            repo = Path(directory)
            git_bytes(repo, "init", "-q", "--template=")
            for path, data in example_blobs().items():
                dest = repo / path
                dest.parent.mkdir(parents=True, exist_ok=True)
                dest.write_bytes(data)
            shard = repo / "docs/knowledge/shard-a.json"
            target = shard.with_name("owned-target.json")
            shard.rename(target)
            shard.symlink_to(target.name)
            git_bytes(repo, "add", "docs")
            git_bytes(repo, "-c", "user.name=Corpus Fixture", "-c", "user.email=fixture@example.invalid",
                      "-c", "commit.gpgsign=false", "commit", "-qm", "owned symlink fixture")
            revision = git_bytes(repo, "rev-parse", "HEAD").decode().strip()
            with self.assertRaises(ValueError):
                load_corpus(repo, revision)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("repo", nargs="?")
    parser.add_argument("revision", nargs="?")
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.self_test:
        if args.repo is not None or args.revision is not None:
            parser.error("--self-test takes no repository or revision")
        suite = unittest.defaultTestLoader.loadTestsFromTestCase(CorpusTests)
        result = unittest.TextTestRunner(verbosity=2).run(suite)
        raise SystemExit(0 if result.wasSuccessful() else 1)
    if args.repo is None or args.revision is None:
        parser.error("repo and full revision are required")
    try:
        print(output(load_corpus(args.repo, args.revision)))
    except (ValueError, subprocess.CalledProcessError, subprocess.TimeoutExpired) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
