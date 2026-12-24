#!/usr/bin/env python3
"""Blinded record-level cross-encoder shadow preparation.

No labels, thresholds, policy decisions, or topic pooling. Validate the
committed corpus and pinned catalogue, score every exact-scope record, and
report raw feature rows plus separate timing/truncation/rank observations.
"""
from __future__ import annotations

import argparse
import hashlib
import itertools
import json
import math
import numbers
import os
import re
import stat
import sys
import types
import unicodedata
import unittest
from pathlib import Path

REVISION = "fd2cfaea84ae6c16e0b7089b9d213d921c6a7760"
CORPUS_SHA256 = "7c3c2e48ed339ad06e299c9a9abaac70bd9c261f4fb9dd24078e4fa275ebfdb3"
CORPUS_LOADER_SHA256 = "784c5c26d781beda9226d7dbf6c765712dd955832af0815e8f791d0947cf515a"
CATALOGUE_SHA256 = "d319e139845a7b1ce739e0d6366e805e3d7b51ca1c4e77e2bd8eba5689b35415"
E5_ENCODER_SHA256 = "b15aa86d095fff29af1332a6ba93f7f3fd71909061b6b504b3e34977eb0ed148"
SCOPES = frozenset({"bridge", "mcp", "universal"})
IDENTITY = re.compile(r"[A-Za-z0-9._:/-]{1,128}\Z")
LEAF = re.compile(r"[A-Za-z0-9_-]{1,64}\Z")
HEX = re.compile(r"[0-9a-f]{64}\Z")
QUERY_GRAMMAR = re.compile(r"[A-Za-z0-9._/ А-Яа-яЁё-]+\Z")
DIM = 384
NORM_TOLERANCE = 1e-4
MAX_QUERY_BYTES = 128
MAX_QUERIES = 512
MAX_RECORDS = 1152
MAX_FILE_BYTES = 64 * 1024 * 1024
MAX_SOURCE_BYTES = 1024 * 1024


def require(condition: bool, message: str) -> None:
    if not condition:
        raise ValueError(message)


def canonical(value) -> bytes:
    return json.dumps(value, sort_keys=True, ensure_ascii=False, allow_nan=False,
                      separators=(",", ":")).encode("utf-8")


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def strict_keys(pairs):
    result = {}
    for key, value in pairs:
        require(key not in result, "duplicate JSON object key")
        result[key] = value
    return result


def no_constant(_):
    raise ValueError("nonfinite JSON value")


def read_regular(path: str | Path, limit: int, expected: str | None = None) -> bytes:
    path = Path(path)
    pre = path.lstat()
    require(stat.S_ISREG(pre.st_mode) and 0 < pre.st_size <= limit,
            "expected one bounded regular local file")
    flags = os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_BINARY", 0)
    with os.fdopen(os.open(path, flags), "rb") as stream:
        opened = os.fstat(stream.fileno())
        require(stat.S_ISREG(opened.st_mode)
                and (pre.st_dev, pre.st_ino, pre.st_size) == (opened.st_dev, opened.st_ino, opened.st_size),
                "local file identity changed")
        data = stream.read(pre.st_size + 1)
    require(len(data) == pre.st_size, "local file size changed")
    if expected is not None:
        require(sha(data) == expected, "pinned local file digest mismatch")
    return data


def decode(raw: bytes):
    return json.loads(raw.decode("utf-8"), object_pairs_hook=strict_keys, parse_constant=no_constant)


def trusted_module(path: str | Path, digest: str, name: str):
    """Execute only the explicitly pinned source bytes, not a mutable reread."""
    require(isinstance(digest, str) and HEX.fullmatch(digest) is not None, "invalid source pin")
    source = read_regular(path, MAX_SOURCE_BYTES, digest)
    module = types.ModuleType(name)
    module.__file__ = str(path)
    sys.modules[name] = module
    try:
        exec(compile(source, str(path), "exec"), module.__dict__)
    except BaseException:
        sys.modules.pop(name, None)
        raise
    return module


def plain(value, limit: int) -> bool:
    return (
        isinstance(value, str) and bool(value.strip())
        and len(value.encode("utf-8")) <= limit
        and not any(unicodedata.category(c) in {"Cc", "Cf", "Cs"} for c in value)
    )


def finite(value, label: str) -> float:
    require(isinstance(value, numbers.Real) and not isinstance(value, bool),
            f"invalid {label} number")
    try:
        number = float(value)
    except (OverflowError, ValueError) as error:
        raise ValueError(f"invalid {label} number") from error
    require(math.isfinite(number), f"nonfinite {label}")
    return 0.0 if number == 0.0 else number


def sequence(value, label: str):
    require(not isinstance(value, (str, bytes, dict)), f"invalid {label} sequence")
    try:
        result = list(itertools.islice(iter(value), MAX_RECORDS + 1))
    except TypeError as error:
        raise ValueError(f"invalid {label} sequence") from error
    require(len(result) <= MAX_RECORDS, f"{label} sequence too large")
    return result


def unit_vector(values):
    raw = tuple(finite(value, "embedding") for value in sequence(values, "embedding"))
    require(len(raw) == DIM, "wrong embedding dimensions")
    require(all(abs(v) <= 1.0 + NORM_TOLERANCE for v in raw), "embedding outside unit bounds")
    norm = math.sqrt(math.fsum(v * v for v in raw))
    require(norm > 0 and abs(norm - 1.0) <= NORM_TOLERANCE, "embedding not unit normalized")
    # Match the existing frozen E5 evaluation's readback normalization.
    return tuple(v / norm for v in raw)


def cosine(a, b) -> float:
    return max(-1.0, min(1.0, math.fsum(x * y for x, y in zip(a, b))))


def blind_queries(rows) -> list[dict]:
    require(isinstance(rows, list) and 0 < len(rows) <= MAX_QUERIES, "invalid blinded query count")
    ids = set()
    for row in rows:
        require(isinstance(row, dict) and set(row) == {"id", "scope", "query"},
                "blinded input must contain exactly id/scope/query")
        require(isinstance(row["id"], str) and IDENTITY.fullmatch(row["id"]) is not None,
                "invalid query identity")
        require(row["id"] not in ids, "duplicate query identity")
        ids.add(row["id"])
        require(isinstance(row["scope"], str) and row["scope"] in SCOPES, "invalid query scope")
        require(plain(row["query"], MAX_QUERY_BYTES)
                and QUERY_GRAMMAR.fullmatch(row["query"]) is not None, "invalid bounded query")
    return sorted(rows, key=lambda row: row["id"])


def record_key(row):
    require(isinstance(row, dict), "invalid record row")
    scope, topic, record_id = (row.get(k) for k in ("scope", "topic", "id"))
    require(isinstance(scope, str) and scope in SCOPES, "invalid record scope")
    require(isinstance(topic, str) and LEAF.fullmatch(topic) is not None
            and isinstance(record_id, str) and LEAF.fullmatch(record_id) is not None,
            "invalid record key")
    return scope, topic, record_id


def bind_catalogue(corpus, catalogue) -> dict[str, list[dict]]:
    require(isinstance(corpus, list) and 0 < len(corpus) <= MAX_RECORDS, "invalid corpus size")
    require(isinstance(catalogue, list) and len(catalogue) == len(corpus), "catalogue/corpus size mismatch")
    admitted = {}
    scope_ids = set()
    for row in corpus:
        scope, topic, record_id = record_key(row)
        require(row.get("component", scope) == scope, "foreign record scope")
        require((scope, record_id) not in scope_ids, "duplicate corpus record identity")
        scope_ids.add((scope, record_id))
        require(plain(row.get("statement"), 300) and plain(row.get("rationale"), 300),
                "invalid individual record prose")
        # No topic, route key, path, record ID or other record's prose enters
        # any cross-encoder document.
        admitted[(scope, topic, record_id)] = row["statement"] + "\n" + row["rationale"]
    vectors = {}
    for row in catalogue:
        require(isinstance(row, dict) and set(row) == {"scope", "topic", "id", "embedding"},
                "invalid pinned catalogue row fields")
        key = record_key(row)
        require(key in admitted and key not in vectors, "foreign or duplicate catalogue record")
        vectors[key] = unit_vector(row["embedding"])
    require(set(vectors) == set(admitted), "missing exact catalogue record")
    scoped: dict[str, list[dict]] = {scope: [] for scope in sorted(SCOPES)}
    for scope, topic, record_id in sorted(admitted):
        key = (scope, topic, record_id)
        scoped[scope].append({"topic": topic, "id": record_id,
                              "prose": admitted[key], "vector": vectors[key]})
    return scoped


def measurements(encoder, count: int, timing_attribute: str) -> tuple[float, list[int]]:
    flags = getattr(encoder, "last_truncated", None)
    counts = getattr(encoder, "last_token_counts", None)
    require(isinstance(flags, list) and len(flags) == count
            and all(type(flag) is bool for flag in flags), "truncation observations missing")
    require(not any(flags), "encoder truncated an input; no partial shadow result")
    require(getattr(encoder, "last_truncated_count", None) == 0, "truncation count mismatch")
    limit = getattr(encoder, "max_tokens", 512)
    require(type(limit) is int and 1 <= limit <= 512, "unexpected encoder token limit")
    require(isinstance(counts, list) and len(counts) == count
            and all(type(value) is int and 1 <= value <= limit for value in counts),
            "token-count observations missing or out of bounds")
    elapsed = finite(getattr(encoder, timing_attribute, None), "encoder duration")
    require(elapsed >= 0.0, "negative encoder duration")
    return elapsed, counts.copy()


def prepare(queries, corpus, catalogue, e5, cross) -> tuple[list[dict], dict]:
    """Pure orchestration with injected local encoders; no file/label reads."""
    ordered = blind_queries(queries)
    scoped = bind_catalogue(corpus, catalogue)
    # Check every requested component before any inference. Refuse a partial
    # run when a blind query has no exact component candidates.
    require(all(scoped[row["scope"]] for row in ordered), "requested scope has no exact candidates")
    rows = []
    query_metadata = []
    for query in ordered:
        candidates = scoped[query["scope"]]
        text = query["query"]
        vectors = sequence(e5.encode([text], "query"), "E5 batch")
        require(len(vectors) == 1, "wrong E5 query vector count")
        vector = unit_vector(vectors[0])
        e5_seconds, e5_counts = measurements(e5, 1, "last_encode_seconds")
        e5_scores = [cosine(vector, candidate["vector"]) for candidate in candidates]

        pairs = [(text, candidate["prose"]) for candidate in candidates]
        cross_scores = [finite(value, "cross score") for value in sequence(cross.score(pairs), "cross batch")]
        require(len(cross_scores) == len(candidates), "wrong cross score count")
        require(all(0.0 <= value <= 1.0 for value in cross_scores), "cross score outside [0,1]")
        cross_seconds, cross_counts = measurements(cross, len(candidates), "last_score_seconds")

        scores = [{"id": candidate["id"], "e5": e, "cross": c}
                  for candidate, e, c in zip(candidates, e5_scores, cross_scores)]
        rows.append({"id": query["id"], "scope": query["scope"], "original": text, "scores": scores})
        # Distinct diagnostic rank paths. All rank exact records, not pooled
        # topics. The rerank cannot introduce a record outside E5's top five.
        def order(values, indices):
            return sorted(indices, key=lambda i: (-values[i], candidates[i]["id"]))
        e5_top = order(e5_scores, range(len(candidates)))[:5]
        rerank = order(cross_scores, e5_top)
        all_cross = order(cross_scores, range(len(candidates)))[:5]
        query_metadata.append({
            "id": query["id"], "scope": query["scope"], "candidate_count": len(candidates),
            "e5_seconds": e5_seconds, "cross_seconds": cross_seconds,
            "e5_tokens": e5_counts[0], "cross_min_tokens": min(cross_counts),
            "cross_max_tokens": max(cross_counts), "e5_truncated": 0, "cross_truncated": 0,
            "e5_top5": [candidates[i]["id"] for i in e5_top],
            "cross_rerank_e5_top5": [candidates[i]["id"] for i in rerank],
            "cross_all_scope_top5": [candidates[i]["id"] for i in all_cross],
        })
    metadata = {
        "schema": "reflexcore.cross-shadow-prepare.v1", "query_count": len(rows),
        "canonical_blind_sha256": sha(canonical(ordered)),
        "corpus_count": len(corpus), "scoped_counts": {scope: len(group) for scope, group in scoped.items()},
        "e5_query_count": len(rows), "cross_pair_count": sum(row["candidate_count"] for row in query_metadata),
        "e5_truncated": 0, "cross_truncated": 0,
        "e5_seconds": math.fsum(row["e5_seconds"] for row in query_metadata),
        "cross_seconds": math.fsum(row["cross_seconds"] for row in query_metadata),
        "queries": query_metadata,
    }
    return rows, metadata


def encoder_pins(module, encoder) -> dict:
    load = finite(getattr(encoder, "load_seconds", None), "model load duration")
    require(load >= 0.0, "negative model load duration")
    result = {"load_seconds": load}
    for key, attr in (("revision", "REVISION"), ("model_sha256", "MODEL_SHA256"),
                      ("tokenizer_sha256", "TOKENIZER_SHA256")):
        value = getattr(module, attr, None)
        require(isinstance(value, str) and re.fullmatch(r"[0-9a-f]{40}" if key == "revision"
                else r"[0-9a-f]{64}", value) is not None, "missing local model pin")
        result[key] = value
    return result


def prepare_committed(
    queries, repo: str | Path, revision: str, corpus_path: str | Path,
    catalogue_path: str | Path, e5_encoder_path: str | Path, e5_model_dir: str | Path,
    cross_encoder_path: str | Path, cross_model_dir: str | Path, cross_encoder_sha256: str,
) -> tuple[list[dict], dict]:
    require(revision == REVISION, "shadow corpus revision mismatch")
    ordered = blind_queries(queries)
    corpus_loader = trusted_module(corpus_path, CORPUS_LOADER_SHA256, "_zxc_cross_corpus")
    corpus = corpus_loader.load_corpus(repo, revision)
    require(sha(canonical(corpus)) == CORPUS_SHA256, "exact committed corpus digest mismatch")
    catalogue = decode(read_regular(catalogue_path, MAX_FILE_BYTES, CATALOGUE_SHA256))
    # Bind identities before loading any native model.
    scoped = bind_catalogue(corpus, catalogue)
    require(all(scoped[row["scope"]] for row in ordered), "requested scope has no exact candidates")
    e5_source = trusted_module(e5_encoder_path, E5_ENCODER_SHA256, "_zxc_cross_e5")
    cross_source = trusted_module(cross_encoder_path, cross_encoder_sha256, "_zxc_cross_ce")
    e5 = e5_source.Encoder(e5_model_dir)
    cross = cross_source.CrossEncoder(cross_model_dir)
    e5_pins, cross_pins = encoder_pins(e5_source, e5), encoder_pins(cross_source, cross)
    rows, metadata = prepare(ordered, corpus, catalogue, e5, cross)
    metadata.update({
        "revision": revision, "corpus_sha256": CORPUS_SHA256, "catalogue_sha256": CATALOGUE_SHA256,
        "corpus_loader_sha256": CORPUS_LOADER_SHA256, "e5_encoder_sha256": E5_ENCODER_SHA256,
        "cross_encoder_sha256": cross_encoder_sha256, "e5_model": e5_pins, "cross_model": cross_pins,
    })
    return rows, metadata


def unit_with_first(value: float) -> list[float]:
    return [value, math.sqrt(max(0.0, 1.0 - value * value))] + [0.0] * (DIM - 2)


class FakeE5:
    max_tokens = 512
    def __init__(self, truncated: bool = False):
        self.calls = []
        self.truncated = truncated
    @property
    def last_truncated_count(self):
        return sum(self.last_truncated)
    def encode(self, texts, kind):
        self.calls.append((texts, kind))
        self.last_encode_seconds = 0.125
        self.last_token_counts = [4] * len(texts)
        self.last_truncated = [self.truncated] * len(texts)
        return [unit_with_first(1.0) for _ in texts]


class FakeCross:
    max_tokens = 512
    def __init__(self, values: dict[str, float], truncated: bool = False, override=None):
        self.values = values
        self.calls = []
        self.truncated = truncated
        self.override = override
    @property
    def last_truncated_count(self):
        return sum(self.last_truncated)
    def score(self, pairs):
        self.calls.append(pairs)
        self.last_score_seconds = 0.25
        self.last_token_counts = [12] * len(pairs)
        self.last_truncated = [self.truncated] * len(pairs)
        if self.override is not None:
            return self.override
        return [self.values[passage] for _, passage in pairs]


def examples():
    # Deliberately different siblings. Record F is outside E5's top five,
    # but has the highest independent all-scope cross score.
    scopes = [("bridge", "shared", char, 0.9 - i * 0.1) for i, char in enumerate("abcdef")]
    scopes.append(("mcp", "other", "a", 0.99))
    corpus = []
    catalogue = []
    values = {}
    for i, (scope, topic, record_id, e5_value) in enumerate(scopes):
        statement = f"Independent synthetic statement {i}."
        rationale = f"Individual synthetic rationale {i}."
        corpus.append({"scope": scope, "component": scope, "topic": topic, "id": record_id,
                       "statement": statement, "rationale": rationale, "text": "never sent to cross"})
        catalogue.append({"scope": scope, "topic": topic, "id": record_id,
                          "embedding": unit_with_first(e5_value)})
        values[statement + "\n" + rationale] = 0.1 + i * 0.1
    return corpus, catalogue, values


class PrepareTests(unittest.TestCase):
    def setUp(self):
        self.corpus, self.catalogue, self.values = examples()
        self.query = [{"id": "blind-01", "scope": "bridge", "query": "synthetic receipt"}]

    def test_exact_record_scores_and_three_independent_rank_paths(self):
        e5, cross = FakeE5(), FakeCross(self.values)
        rows, metadata = prepare(self.query, self.corpus, self.catalogue, e5, cross)
        self.assertEqual(len(rows), 1)
        self.assertEqual(set(rows[0]), {"id", "scope", "original", "scores"})
        self.assertEqual([row["id"] for row in rows[0]["scores"]], list("abcdef"))
        self.assertTrue(all(set(row) == {"id", "e5", "cross"} for row in rows[0]["scores"]))
        self.assertAlmostEqual(rows[0]["scores"][0]["e5"], 0.9)
        self.assertEqual(len(cross.calls), 1)
        self.assertEqual(len(cross.calls[0]), 6)
        self.assertEqual(cross.calls[0], [(self.query[0]["query"],
                         row["statement"] + "\n" + row["rationale"]) for row in self.corpus[:6]])
        self.assertEqual(metadata["queries"][0]["e5_top5"], list("abcde"))
        self.assertEqual(metadata["queries"][0]["cross_rerank_e5_top5"], list("edcba"))
        self.assertEqual(metadata["queries"][0]["cross_all_scope_top5"], list("fedcb"))
        self.assertEqual(metadata["cross_pair_count"], 6)
        self.assertEqual(metadata["e5_truncated"], 0)
        self.assertEqual(metadata["cross_truncated"], 0)

    def test_scope_and_order_are_deterministic(self):
        other = {"id": "blind-00", "scope": "mcp", "query": "synthetic mcp"}
        first = prepare(self.query + [other], self.corpus, self.catalogue,
                        FakeE5(), FakeCross(self.values))
        second = prepare([other] + self.query, list(reversed(self.corpus)), list(reversed(self.catalogue)),
                         FakeE5(), FakeCross(self.values))
        self.assertEqual(first, second)
        self.assertEqual([row["id"] for row in first[0]], ["blind-00", "blind-01"])
        self.assertEqual([score["id"] for score in first[0][0]["scores"]], ["a"])
        self.assertEqual(first[1]["cross_pair_count"], 7)
        with self.assertRaises(ValueError):
            prepare([dict(self.query[0], scope="universal")], self.corpus, self.catalogue,
                    FakeE5(), FakeCross(self.values))

    def test_blind_schema_and_duplicate_catalogue_are_rejected_before_inference(self):
        bad_queries = [
            [dict(self.query[0], gold=["a"])],
            [dict(self.query[0], scope="foreign")],
            [dict(self.query[0], query="control\0text")],
            [dict(self.query[0], query="a" * 129)],
            [dict(self.query[0], query="quoted \"query\"")],
            self.query * 2,
        ]
        for queries in bad_queries:
            e5, cross = FakeE5(), FakeCross(self.values)
            with self.assertRaises(ValueError):
                prepare(queries, self.corpus, self.catalogue, e5, cross)
            self.assertEqual(e5.calls, [])
            self.assertEqual(cross.calls, [])
        for bad in [
            self.catalogue[:-1] + [self.catalogue[0]],
            self.catalogue[:-1] + [dict(self.catalogue[-1], scope="universal")],
            self.catalogue[:-1] + [dict(self.catalogue[-1], embedding=[0.0] * DIM)],
        ]:
            e5, cross = FakeE5(), FakeCross(self.values)
            with self.assertRaises(ValueError):
                prepare(self.query, self.corpus, bad, e5, cross)
            self.assertEqual(e5.calls, [])
            self.assertEqual(cross.calls, [])

    def test_truncation_and_invalid_scores_never_return_partial_rows(self):
        cross = FakeCross(self.values)
        with self.assertRaises(ValueError):
            prepare(self.query, self.corpus, self.catalogue, FakeE5(truncated=True), cross)
        self.assertEqual(cross.calls, [])
        with self.assertRaises(ValueError):
            prepare(self.query, self.corpus, self.catalogue, FakeE5(), FakeCross(self.values, truncated=True))
        for bad in ([0.2], [1.01] * 6, [float("nan")] * 6, [[0.2]] * 6, [True] * 6):
            with self.assertRaises(ValueError):
                prepare(self.query, self.corpus, self.catalogue, FakeE5(), FakeCross(self.values, override=bad))

    def test_equal_record_scores_tie_by_id_not_topic(self):
        corpus = [dict(self.corpus[0], topic="z-topic"), dict(self.corpus[1], topic="a-topic")]
        catalogue = [dict(self.catalogue[0], topic="z-topic", embedding=unit_with_first(1.0)),
                     dict(self.catalogue[1], topic="a-topic", embedding=unit_with_first(1.0))]
        _, metadata = prepare(self.query, corpus, catalogue, FakeE5(), FakeCross(self.values, override=[0.5, 0.5]))
        self.assertEqual(metadata["queries"][0]["e5_top5"], ["a", "b"])
        self.assertEqual(metadata["queries"][0]["cross_rerank_e5_top5"], ["a", "b"])
        self.assertEqual(metadata["queries"][0]["cross_all_scope_top5"], ["a", "b"])


def write_new(path: str | Path, value) -> None:
    with Path(path).open("xb") as stream:
        stream.write(canonical(value) + b"\n")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("--queries", "--blind", dest="queries")
    parser.add_argument("--repo")
    parser.add_argument("--revision")
    parser.add_argument("--corpus-loader", "--corpus", dest="corpus_loader")
    parser.add_argument("--catalogue")
    parser.add_argument("--e5-encoder")
    parser.add_argument("--e5-model-dir", "--e5-model", dest="e5_model_dir")
    parser.add_argument("--cross-encoder")
    parser.add_argument("--cross-model-dir", "--cross-model", dest="cross_model_dir")
    parser.add_argument("--cross-encoder-sha256")
    parser.add_argument("--output", "--scores-out", dest="output")
    parser.add_argument("--metadata", "--metadata-out", dest="metadata")
    args = parser.parse_args()
    fields = ("queries", "repo", "revision", "corpus_loader", "catalogue", "e5_encoder",
              "e5_model_dir", "cross_encoder", "cross_model_dir", "cross_encoder_sha256", "output", "metadata")
    if args.self_test:
        require(all(getattr(args, field) is None for field in fields), "--self-test takes no inputs")
        result = unittest.TextTestRunner(verbosity=2).run(
            unittest.defaultTestLoader.loadTestsFromTestCase(PrepareTests))
        raise SystemExit(0 if result.wasSuccessful() else 1)
    if any(getattr(args, field) is None for field in fields):
        parser.error("all explicit input/model/source/output arguments are required")
    scores_path, meta_path = Path(args.output), Path(args.metadata)
    require(scores_path.resolve() != meta_path.resolve(), "score and metadata destinations must differ")
    require(not any(path.exists() or path.is_symlink() for path in (scores_path, meta_path)),
            "refuse to overwrite shadow output")
    blind_raw = read_regular(args.queries, MAX_FILE_BYTES)
    rows, metadata = prepare_committed(
        decode(blind_raw), args.repo, args.revision, args.corpus_loader, args.catalogue,
        args.e5_encoder, args.e5_model_dir, args.cross_encoder, args.cross_model_dir,
        args.cross_encoder_sha256,
    )
    metadata["blind_file_sha256"] = sha(blind_raw)
    write_new(scores_path, rows)
    write_new(meta_path, metadata)


if __name__ == "__main__":
    main()
