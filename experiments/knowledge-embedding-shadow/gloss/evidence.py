#!/usr/bin/env python3
"""Model-free record-level lexical feature for a separate shadow selector.

A score measures normalized exact-term overlap, not verified evidence,
authority, semantic entailment, or a recommendation to act.
"""
from __future__ import annotations

import argparse
import collections
import math
import re
import runpy
import unicodedata
import unittest
from pathlib import Path

SCOPES = frozenset({"bridge", "mcp", "universal"})
MAX_QUERY_BYTES = 512
MAX_QUERY_TERMS = 32
MAX_RECORD_BYTES = 8192
MAX_RECORD_TERMS = 1024
MAX_RECORDS = 1152
LEAF = re.compile(r"[A-Za-z0-9_-]{1,64}\Z")
WORD = re.compile(r"[A-Za-z0-9]+")
CAMEL = re.compile(r"(?<=[a-z0-9])(?=[A-Z])|(?<=[A-Z])(?=[A-Z][a-z])")
# Request glue, not domain actions or negative/state words. Negation remains
# an ordinary term; lexical overlap does not infer a record's position.
STOP = frozenset(
    "a an the and of for to in about me please show tell find where what how "
    "is are was were do does did can could would should which this that these those".split()
)
# Explicit regular/plural engineering noun spellings only. Do not stem
# predicates or collapse stopped/cancelled, verified/checked or on/off.
FORMS = {
    "queues": "queue", "tasks": "task", "frames": "frame", "records": "record",
    "receipts": "receipt", "models": "model", "files": "file", "states": "state",
    "branches": "branch", "versions": "version", "plugins": "plugin",
    "sources": "source", "revisions": "revision", "caches": "cache",
    "identities": "identity", "identifiers": "identifier", "sessions": "session",
    "workers": "worker", "processes": "process", "commits": "commit",
    "folders": "folder", "repositories": "repository", "worktrees": "worktree",
    "artifacts": "artifact", "observations": "observation", "witnesses": "witness",
    "checks": "check", "approvals": "approval", "cancellations": "cancellation",
    "stops": "stop", "checkpoints": "checkpoint", "rollbacks": "rollback",
    "installations": "installation", "installers": "installer",
    "deployments": "deployment", "releases": "release", "updates": "update",
    "errors": "error", "hashes": "hash", "descriptors": "descriptor",
    "schemas": "schema", "servers": "server", "clients": "client",
    "limits": "limit", "experiments": "experiment", "tests": "test",
}
# Simple explicit negative contractions, never drop or treat as permission.
NEGATIVE = re.compile(
    r"\b(?:don't|doesn't|didn't|can't|cannot|won't|isn't|aren't|wasn't|weren't|"
    r"shouldn't|wouldn't|couldn't|mustn't)\b", re.IGNORECASE | re.ASCII
)


def require(condition: bool, message: str) -> None:
    if not condition:
        raise ValueError(message)


def terms(text: str, *, query: bool = False) -> tuple[str, ...]:
    require(isinstance(text, str), "lexical text must be a string")
    limit = MAX_QUERY_BYTES if query else MAX_RECORD_BYTES
    require(0 < len(text.encode("utf-8")) <= limit, "lexical byte bound exceeded")
    require(not any(unicodedata.category(c) in {"Cc", "Cf", "Cs"} for c in text),
            "control or formatting character refused")
    if query:
        require(text.isascii(), "gloss must be English ASCII")
    # Split punctuation and source identifiers; preserve digits inside names.
    tokens = set()
    for word in WORD.findall(NEGATIVE.sub("not", text)):
        for raw in CAMEL.split(word):
            term = raw.lower()
            if term and term not in STOP:
                tokens.add(FORMS.get(term, term))
    require(len(tokens) <= (MAX_QUERY_TERMS if query else MAX_RECORD_TERMS),
            "lexical unique term bound exceeded; query was not truncated")
    return tuple(sorted(tokens))


def valid_leaf(value: object) -> bool:
    return isinstance(value, str) and LEAF.fullmatch(value) is not None


def record_terms(row: dict) -> tuple[frozenset[str], frozenset[str]]:
    topic, statement, rationale, text = (row.get(k) for k in ("topic", "statement", "rationale", "text"))
    require(valid_leaf(topic) and all(isinstance(s, str) and s for s in (statement, rationale, text)),
            "record passage fields missing")
    # This is the committed corpus loader's exact per-record passage format.
    # Route keys may be shared by sibling records; their prose may not.
    header = f"Topic: {topic}. Keys: "
    suffix = f". Statement: {statement} Rationale: {rationale}"
    require(text.startswith(header) and text.endswith(suffix)
            and len(text) >= len(header) + len(suffix), "unexpected committed passage shape")
    require(len(text.encode("utf-8")) <= MAX_RECORD_BYTES, "record passage too long")
    context = text[len(header):-len(suffix)]
    prose = frozenset(terms(statement)) | frozenset(terms(rationale))
    all_terms = frozenset(terms(f"{topic} {context}")) | prose
    require(len(all_terms) <= MAX_RECORD_TERMS, "record unique term bound exceeded")
    return all_terms, prose


class LexicalEvidence:
    """Fixed deterministic per-scope IDF and overlap features.

    Let q be distinct gloss terms, C the weighted fraction present in the
    individual passage, and P the weighted fraction present in that record's
    own statement/rationale. The fixed score is C² × P. Missing terms have
    positive IDF including absent vocabulary, so incomplete support loses
    weight. Context-only matches score zero; siblings never pool prose.
    A supported flag means all (at least two) terms occur in this passage
    with some own-prose overlap, not that any claim is independently true.
    """

    def __init__(self, corpus_rows: list[dict]):
        require(isinstance(corpus_rows, list) and 0 < len(corpus_rows) <= MAX_RECORDS,
                "invalid corpus record count")
        self._rows: dict[str, list[dict]] = {scope: [] for scope in sorted(SCOPES)}
        self._df: dict[str, collections.Counter] = {scope: collections.Counter() for scope in sorted(SCOPES)}
        seen = set()
        for row in corpus_rows:
            require(isinstance(row, dict), "corpus row must be an object")
            scope, topic, record_id = (row.get(k) for k in ("scope", "topic", "id"))
            require(isinstance(scope, str) and scope in SCOPES
                    and row.get("component", scope) == scope, "foreign or ambiguous record scope")
            require(valid_leaf(topic) and valid_leaf(record_id), "invalid corpus record identity")
            require((scope, record_id) not in seen, "duplicate record identity in scope")
            seen.add((scope, record_id))
            complete, prose = record_terms(row)
            self._rows[scope].append({
                "scope": scope, "topic": topic, "id": record_id,
                "terms": complete, "prose": prose,
            })
            self._df[scope].update(complete)
        for group in self._rows.values():
            group.sort(key=lambda row: (row["topic"], row["id"]))

    def score(self, scope: str, gloss: str) -> list[dict]:
        """Return ranked features for this exact component only.

        Invalid input raises ValueError. Zero/one informative term produces
        only weak unsupported scores (zero), without guessing a destination.
        Ties retain deterministic identity order; the caller handles margin,
        ambiguity, evidence requirements and its separate calibration.
        """
        require(isinstance(scope, str) and scope in SCOPES, "invalid query scope")
        query_terms = terms(gloss, query=True)
        n = len(self._rows[scope])
        if n == 0:
            return []
        # Smooth IDF over all passages in the requested scope only, with one
        # key per record. Absent terms remain costly; never ignore them.
        weights = {
            term: 1.0 + math.log((n + 1.0) / (self._df[scope][term] + 1.0))
            for term in query_terms
        }
        total = math.fsum(weights.values())
        result = []
        for record in self._rows[scope]:
            matched = tuple(term for term in query_terms if term in record["terms"])
            missing = tuple(term for term in query_terms if term not in record["terms"])
            prose = tuple(term for term in query_terms if term in record["prose"])
            coverage = math.fsum(weights[term] for term in matched) / total if total else 0.0
            prose_coverage = math.fsum(weights[term] for term in prose) / total if total else 0.0
            # At least two distinct terms for meaningful support; no
            # positive features for all-glue/single-word cases.
            score = coverage * coverage * prose_coverage if len(query_terms) >= 2 else 0.0
            score = min(1.0, max(0.0, score))
            require(math.isfinite(score), "nonfinite lexical feature")
            result.append({
                "scope": scope, "topic": record["topic"], "id": record["id"],
                "score": score,
                "supported": len(query_terms) >= 2 and not missing and bool(prose),
                "coverage": min(1.0, max(0.0, coverage)),
                "prose_coverage": min(1.0, max(0.0, prose_coverage)),
                "matched_terms": list(matched), "query_terms": list(query_terms),
                "missing_terms": list(missing), "prose_terms": list(prose),
            })
        return sorted(result, key=lambda row: (-row["score"], row["topic"], row["id"]))


def load_scorer(repo: str | Path, revision: str,
                corpus_path: str | Path | None = None) -> LexicalEvidence:
    """Reuse the trusted local, strict committed blob loader.

    An explicit corpus_path is for the benchmark integrator's source code,
    not user/query input. In the packaged layout gloss/evidence.py uses
    ../corpus.py; the standalone scratch script uses zxc-e5-corpus.py.
    """
    own = Path(__file__).resolve()
    if corpus_path is None:
        loader = own.parent.parent / "corpus.py" if own.name == "evidence.py" else own.with_name("zxc-e5-corpus.py")
    else:
        loader = Path(corpus_path)
    require(loader.name in {"corpus.py", "zxc-e5-corpus.py"}, "unexpected corpus loader filename")
    module = runpy.run_path(str(loader))
    require(callable(module.get("load_corpus")), "corpus loader entry point missing")
    return LexicalEvidence(module["load_corpus"](repo, revision))


def example(record_id: str, statement: str, rationale: str, *,
            scope: str = "bridge", topic: str = "typed-queue", keys: str = "queue review") -> dict:
    """Owned test passage in the committed loader's shape."""
    return {
        "scope": scope, "component": scope, "topic": topic, "id": record_id,
        "statement": statement, "rationale": rationale,
        "text": f"Topic: {topic}. Keys: {keys}. Statement: {statement} Rationale: {rationale}",
    }


class EvidenceTests(unittest.TestCase):
    def setUp(self) -> None:
        self.a = example("record-a", "Cancellation request records a stop marker.",
                         "Terminal receipt requires independent readback.")
        self.b = example("record-b", "Approval requires operator review.",
                         "A pending submission has an exact identity.")
        self.index = LexicalEvidence([self.a, self.b])

    def test_exact_record_support_distinguishes_siblings(self) -> None:
        scores = self.index.score("bridge", "terminal receipt")
        self.assertEqual(scores[0]["id"], "record-a")
        self.assertTrue(scores[0]["supported"])
        self.assertEqual(scores[0]["score"], 1.0)
        self.assertFalse(scores[1]["supported"])
        self.assertEqual(set(scores[1]["missing_terms"]), {"terminal", "receipt"})
        self.assertEqual(scores[1]["score"], 0.0)

    def test_never_union_siblings_or_promote_context_only(self) -> None:
        # Topic-level keywords are shared, individual evidence isn't.
        for row in self.index.score("bridge", "cancellation approval"):
            self.assertFalse(row["supported"])
            self.assertTrue(row["missing_terms"])
            self.assertTrue(math.isfinite(row["score"]))
            self.assertIs(type(row["supported"]), bool)
            self.assertGreaterEqual(row["score"], 0.0)
            self.assertLess(row["score"], 1.0)
        for row in self.index.score("bridge", "typed queue"):
            self.assertEqual(row["coverage"], 1.0)
            self.assertEqual(row["prose_coverage"], 0.0)
            self.assertEqual(row["score"], 0.0)
            self.assertFalse(row["supported"])

    def test_missing_terms_and_negation_stay_costly(self) -> None:
        exact = self.index.score("bridge", "terminal receipt")[0]
        weak = next(row for row in self.index.score("bridge", "terminal receipt nonexistent")
                    if row["id"] == exact["id"])
        self.assertFalse(weak["supported"])
        self.assertLess(weak["score"], exact["score"])
        negative = next(row for row in self.index.score("bridge", "without approval")
                        if row["id"] == "record-b")
        self.assertIn("without", negative["missing_terms"])
        self.assertFalse(negative["supported"])
        self.assertEqual(terms("don't approve", query=True), ("approve", "not"))
        self.assertEqual(terms("MCP ON off", query=True), ("mcp", "off", "on"))
        self.assertNotEqual(terms("cancelled task"), terms("cancel task"))

    def test_ambiguity_is_a_tie_not_an_authority_decision(self) -> None:
        a = example("a", "Record receipt is checked.", "Local proof.")
        b = example("b", "Record receipt is checked.", "Independent output.")
        rows = LexicalEvidence([b, a]).score("bridge", "record receipt")
        self.assertEqual([row["id"] for row in rows], ["a", "b"])
        self.assertTrue(all(row["supported"] for row in rows))
        self.assertEqual(rows[0]["score"], rows[1]["score"])
        self.assertEqual(rows, LexicalEvidence([a, b]).score("bridge", "receipt record"))

    def test_scope_and_idf_are_isolated(self) -> None:
        base = self.index.score("bridge", "terminal receipt")
        foreign = example("record-a", "Terminal receipt identifies a result.",
                          "Independent local evidence.", scope="mcp")
        mixed = LexicalEvidence([self.a, foreign, self.b])
        self.assertEqual(base, mixed.score("bridge", "terminal receipt"))
        rows = mixed.score("mcp", "terminal receipt")
        self.assertEqual(len(rows), 1)
        self.assertEqual(rows[0]["scope"], "mcp")
        self.assertEqual(mixed.score("universal", "terminal receipt"), [])
        with self.assertRaises(ValueError):
            mixed.score("unknown", "terminal receipt")

    def test_weak_and_invalid_inputs_are_bounded(self) -> None:
        for query in ("the please", "receipt"):
            for row in self.index.score("bridge", query):
                self.assertEqual(row["score"], 0.0)
                self.assertFalse(row["supported"])
        for query in ("terminal\nreceipt", "terminal\u202ereceipt", "квитанция",
                      "a" * 513, " ".join(f"word{i}" for i in range(33))):
            with self.assertRaises(ValueError):
                self.index.score("bridge", query)
        with self.assertRaises(ValueError):
            LexicalEvidence([self.a, self.a])
        with self.assertRaises(ValueError):
            LexicalEvidence([dict(self.a, component="mcp")])
        with self.assertRaises(ValueError):
            LexicalEvidence([dict(self.a, text=self.a["text"] + " foreign sibling prose")])
        # Exact token normalization does not erase the distinctions that
        # can matter for this catalogue's operational evidence.
        self.assertEqual(terms("MCPTaskReceipts", query=True), ("mcp", "receipt", "task"))
        self.assertNotEqual(terms("Windows"), terms("Window"))


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("repo", nargs="?")
    parser.add_argument("revision", nargs="?")
    parser.add_argument("scope", nargs="?")
    parser.add_argument("gloss", nargs="?")
    args = parser.parse_args()
    if args.self_test:
        if any(value is not None for value in (args.repo, args.revision, args.scope, args.gloss)):
            parser.error("--self-test takes no corpus arguments")
        suite = unittest.defaultTestLoader.loadTestsFromTestCase(EvidenceTests)
        result = unittest.TextTestRunner(verbosity=2).run(suite)
        raise SystemExit(0 if result.wasSuccessful() else 1)
    if any(value is None for value in (args.repo, args.revision, args.scope, args.gloss)):
        parser.error("repo, exact revision, scope and gloss are required")
    import json
    print(json.dumps(load_scorer(args.repo, args.revision).score(args.scope, args.gloss),
                     sort_keys=True, ensure_ascii=False, allow_nan=False, separators=(",", ":")))


if __name__ == "__main__":
    main()
