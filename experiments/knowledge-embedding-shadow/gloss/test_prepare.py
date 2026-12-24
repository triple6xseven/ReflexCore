#!/usr/bin/env python3
"""Pure synthetic regression tests for blinded paired E5 preparation.

Run `python test_prepare.py` in the packaged gloss directory, or
`python /tmp/zxc-gloss-test-prepare.py` alongside the standalone source.
No model construction, downloads, evaluation labels or actual panel reads.
"""
from __future__ import annotations

import importlib.util
import math
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

HERE = Path(__file__).resolve().parent
PREPARE = HERE / "prepare.py"
if not PREPARE.is_file():
    PREPARE = Path("/tmp/zxc-gloss-prepare.py")
ENCODER = HERE.parent / "encoder.py"
if not ENCODER.is_file():
    ENCODER = Path("/tmp/zxc-e5-encoder.py")
SPEC = importlib.util.spec_from_file_location("gloss_prepare_under_test", PREPARE)
prepare = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(prepare)


def basis(index=0, amplitude=1.0):
    output = [0.0] * prepare.DIM
    output[index] = amplitude
    return output


def record(record_id, scope="bridge", topic="topic/one", embedding=None):
    return {"scope": scope, "topic": topic, "id": record_id,
            "embedding": basis() if embedding is None else embedding}


def row(query_id="q1", scope="bridge", query="запрос"):
    return {"id": query_id, "scope": scope, "query": query}


class FakeEncoder:
    def __init__(self):
        self.calls = []

    def encode(self, texts, kind):
        self.calls.append((tuple(texts), kind))
        self.last_truncated = [text == "long gloss" for text in texts]
        self.last_token_counts = [512 if flag else 7 for flag in self.last_truncated]
        return [basis(1) if text == "gloss" else basis() for text in texts]


class PrepareTests(unittest.TestCase):
    def setUp(self):
        self.records_raw = [record("bridge-z", embedding=basis(1)),
                            record("bridge-a"),
                            record("universal-u", "universal"),
                            record("mcp-m", "mcp")]
        self.records = prepare.validate_catalogue(self.records_raw)
        self.original = [row()]
        self.translations = {"q1": "gloss"}
        self.panel = prepare.validate_panel(self.original, self.translations, self.records)

    def validate(self, original=None, translations=None, records=None):
        return prepare.validate_panel(self.original if original is None else original,
                                      self.translations if translations is None else translations,
                                      self.records if records is None else records)

    # 1. Every same-scope record survives; equal topic is not collapsed.
    def test_exact_scope_without_topic_dedup(self):
        panel = self.validate([row("q3", "mcp"), row("q2", "universal"), row("q1")],
                              {"q1": "gloss", "q2": "gloss", "q3": "gloss"})
        prepared, _, _ = prepare.prepare_rows(panel, self.records, FakeEncoder())
        self.assertEqual(prepared, [
            {"id": "q1", "scope": "bridge", "original_scores": {"bridge-a": 1., "bridge-z": 0.},
             "gloss_scores": {"bridge-a": 0., "bridge-z": 1.}},
            {"id": "q2", "scope": "universal", "original_scores": {"universal-u": 1.},
             "gloss_scores": {"universal-u": 0.}},
            {"id": "q3", "scope": "mcp", "original_scores": {"mcp-m": 1.},
             "gloss_scores": {"mcp-m": 0.}},
        ])
        self.assertEqual(list(prepared[0]["original_scores"]), ["bridge-a", "bridge-z"])

    # 2. Identity/sorting are stable and each query view is encoded separately.
    def test_independent_original_and_gloss_views(self):
        inputs = [row("q2", query="запрос два"), row("q1", query="запрос один")]
        translations = {"q1": "gloss", "q2": "long gloss"}
        encoder = FakeEncoder()
        panel = self.validate(inputs, translations)
        records = prepare.validate_catalogue(list(reversed(self.records_raw)))
        actual, _, _ = prepare.prepare_rows(panel, records, encoder)
        other, _, _ = prepare.prepare_rows(self.validate(list(reversed(inputs)), translations),
                                           self.records, FakeEncoder())
        self.assertEqual(actual, other)
        self.assertEqual(encoder.calls, [(('запрос один', 'запрос два'), 'query'),
                                         (('gloss', 'long gloss'), 'query')])

    # 3. Cosine divides by measured norms, matching the pinned evaluator.
    def test_measured_denominator_not_raw_dot(self):
        raw_a = [0.6 * 1.00005, 0.8 * 1.00005] + [0.0] * (prepare.DIM - 2)
        raw_b = [0.8 * 0.99995, 0.6 * 0.99995] + [0.0] * (prepare.DIM - 2)
        norm_a = math.sqrt(math.fsum(x * x for x in raw_a))
        norm_b = math.sqrt(math.fsum(x * x for x in raw_b))
        expected = math.fsum((x / norm_a) * (y / norm_b) for x, y in zip(raw_a, raw_b))
        actual = prepare.cosine(prepare.vector(raw_a), prepare.vector(raw_b))
        self.assertEqual(actual, expected)
        self.assertNotEqual(actual, math.fsum(x * y for x, y in zip(raw_a, raw_b)))
        self.assertEqual(prepare.cosine(prepare.vector(basis()), prepare.vector(basis(amplitude=-1))), -1.0)

    # 4. Explicit truncation per view/per ID, separately from timings.
    def test_explicit_truncation_and_timings(self):
        panel = self.validate([row("q2"), row("q1")], {"q1": "gloss", "q2": "long gloss"})
        _, timings, truncation = prepare.prepare_rows(panel, self.records, FakeEncoder())
        self.assertEqual(truncation, {
            "original": {"count": 0, "rows": {"q1": {"token_count": 7, "truncated": False},
                                               "q2": {"token_count": 7, "truncated": False}}},
            "gloss": {"count": 1, "rows": {"q1": {"token_count": 7, "truncated": False},
                                            "q2": {"token_count": 512, "truncated": True}}},
        })
        self.assertEqual(set(timings), {"original_encode_seconds", "gloss_encode_seconds", "score_seconds"})
        self.assertTrue(all(math.isfinite(x) and x >= 0 for x in timings.values()))

    def test_wrong_embedding_dimension(self):
        for vector in (basis()[:-1], basis() + [0], tuple(basis())):
            with self.subTest(length=len(vector)), self.assertRaises(ValueError):
                prepare.vector(vector)

    def test_zero_embedding_rejected(self):
        with self.assertRaises(ValueError):
            prepare.vector([0.0] * prepare.DIM)

    def test_nonfinite_embedding_rejected(self):
        for value in (float("nan"), float("inf"), -float("inf"), 10 ** 400):
            with self.subTest(value=value), self.assertRaises(ValueError):
                prepare.vector(basis(amplitude=value))

    def test_boolean_and_string_embedding_rejected(self):
        for value in (True, False, "1.0", None):
            with self.subTest(value=value), self.assertRaises(ValueError):
                prepare.vector(basis(amplitude=value))

    def test_nonunit_embedding_rejected(self):
        for amplitude in (0.9998, 1.0002, -1.001):
            with self.subTest(amplitude=amplitude), self.assertRaises(ValueError):
                prepare.vector(basis(amplitude=amplitude))
        accepted = prepare.vector(basis(amplitude=1.00005))
        self.assertEqual(accepted[0], 1.0)
        negative_zero = basis()
        negative_zero[1] = -0.0
        self.assertEqual(math.copysign(1, prepare.vector(negative_zero)[1]), 1.0)

    def test_duplicate_json_and_constants_rejected(self):
        for value in (b'{"q1":"a","q1":"b"}', b'{"x":{"y":1,"y":2}}',
                      b'{"x":NaN}', b'{"x":Infinity}', b'{"x":-Infinity}'):
            with self.subTest(value=value), self.assertRaises(ValueError):
                prepare.parse_json(value)
        with self.assertRaises(ValueError):
            prepare.parse_json(b'\xff')

    def test_duplicate_catalogue_ids_rejected_across_scopes(self):
        with self.assertRaises(ValueError):
            prepare.validate_catalogue([record("same"), record("same", "universal")])

    def test_invalid_catalogue_record_schema(self):
        for candidate in ({**record("x"), "extra": 1}, record("x", "unknown"),
                          record("x", topic="bad topic"), [], None):
            with self.subTest(type=type(candidate)), self.assertRaises(ValueError):
                prepare.validate_catalogue([candidate])
        for raw in ([], {}, [record("x")] * (prepare.MAX_ROWS + 1)):
            with self.assertRaises(ValueError):
                prepare.validate_catalogue(raw)

    def test_duplicate_query_ids_rejected(self):
        with self.assertRaises(ValueError):
            self.validate([row(), row(scope="mcp")])

    def test_gold_bearing_panel_rejected(self):
        for field in ("expected", "gold", "accept", "relevant"):
            with self.subTest(field=field), self.assertRaises(ValueError):
                self.validate([{**row(), field: "topic/one"}])

    def test_missing_and_foreign_translation_ids_rejected(self):
        for translations in ({}, {"other": "gloss"}, {"q1": "gloss", "other": "other"}, ["gloss"]):
            with self.subTest(translations=translations), self.assertRaises(ValueError):
                self.validate(translations=translations)

    def test_unknown_and_empty_scope_rejected(self):
        with self.assertRaises(ValueError):
            self.validate([row(scope="unknown")])
        empty_mcp = prepare.validate_catalogue([record("bridge-only")])
        with self.assertRaises(ValueError):
            self.validate([row(scope="mcp")], records=empty_mcp)

    def test_original_utf8_boundary(self):
        exact = "я" * 64
        self.assertEqual(len(exact.encode("utf-8")), 128)
        self.assertEqual(self.validate([row(query=exact)])[0][2], exact)
        with self.assertRaises(ValueError):
            self.validate([row(query=exact + "a")])

    def test_gloss_utf8_boundary(self):
        exact = "é" * 256
        self.assertEqual(len(exact.encode("utf-8")), 512)
        self.assertEqual(self.validate(translations={"q1": exact})[0][3], exact)
        with self.assertRaises(ValueError):
            self.validate(translations={"q1": exact + "a"})

    def test_control_and_blank_text_rejected(self):
        for value in ("", " ", "x\x00", "x\n", "x\x7f", None):
            with self.subTest(value=value):
                with self.assertRaises(ValueError):
                    self.validate([row(query=value)])
                with self.assertRaises(ValueError):
                    self.validate(translations={"q1": value})

    def test_invalid_identity_rejected(self):
        for qid in ("", "foo bar", "я", "x\n", "x" * 129, 1):
            with self.subTest(qid=qid), self.assertRaises(ValueError):
                self.validate([row(query_id=qid)], {str(qid): "gloss"})

    def test_wrong_encoder_row_count_rejected(self):
        encoder = FakeEncoder()
        encoder.encode = lambda texts, kind: []
        with self.assertRaises(ValueError):
            prepare.encode_view(encoder, self.panel, 2)

    def test_wrong_encoder_metadata_shape_or_flag(self):
        for flags, counts in (([], []), ([False], []), ([1], [1]), ([False], [True])):
            encoder = FakeEncoder()
            encoder.last_truncated, encoder.last_token_counts = flags, counts
            encoder.encode = lambda texts, kind: [basis()]
            with self.subTest(flags=flags, counts=counts), self.assertRaises(ValueError):
                prepare.encode_view(encoder, self.panel, 2)

    def test_inconsistent_truncation_counts_rejected(self):
        for flag, count in ((True, 511), (False, 0), (False, 513)):
            encoder = FakeEncoder()
            encoder.last_truncated, encoder.last_token_counts = [flag], [count]
            encoder.encode = lambda texts, kind: [basis()]
            with self.subTest(flag=flag, count=count), self.assertRaises(ValueError):
                prepare.encode_view(encoder, self.panel, 2)

    def test_bounded_file_read(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            valid = root / "input.json"
            valid.write_bytes(b'{}')
            self.assertEqual(prepare.read_bounded(valid), b'{}')
            with self.assertRaises(ValueError):
                prepare.read_bounded(root)
            with patch.object(prepare, "MAX_FILE_BYTES", 1), self.assertRaises(ValueError):
                prepare.read_bounded(valid)
            redirected = root / "redirected.json"
            try:
                redirected.symlink_to(valid)
            except (OSError, NotImplementedError):
                pass  # Some Windows test users do not have symlink permission.
            else:
                with self.assertRaises(ValueError):
                    prepare.read_bounded(redirected)

    def test_exclusive_atomic_output(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            target = root / "result.json"
            prepare.write_new(target, {"result": "first"})
            saved = target.read_bytes()
            with self.assertRaises(FileExistsError):
                prepare.write_new(target, {"result": "second"})
            self.assertEqual(target.read_bytes(), saved)
            with self.assertRaises(ValueError):
                prepare.write_new(root / "bad.json", {"result": float("nan")})
            self.assertEqual(list(root.iterdir()), [target])

    def test_explicit_pinned_encoder_source_identity(self):
        # Loading the verified Python module does not instantiate the model.
        self.assertEqual(prepare.sha256(ENCODER.read_bytes()), prepare.ENCODER_SHA256)
        cls = prepare.load_pinned_encoder(ENCODER)
        self.assertEqual(cls.__name__, "Encoder")
        self.assertEqual(cls.__module__, "zxc_gloss_pinned_encoder")

    def test_modified_encoder_rejected_before_execution(self):
        with tempfile.TemporaryDirectory() as directory:
            candidate = Path(directory) / "encoder.py"
            candidate.write_text("raise AssertionError('must never execute')\n", encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "encoder hash mismatch"):
                prepare.load_pinned_encoder(candidate)

    def test_catalogue_inventory_and_pin_refusal(self):
        # Same inventory shape, locally synthesized vectors; no real corpus
        # provisioning needed. If the optional pinned catalogue already exists,
        # verify its exact bytes and inventory too (still no model or panels).
        synthesized = [record(f"bridge-{i}") for i in range(52)] + [
            record(f"universal-{i}", "universal") for i in range(52)] + [record("mcp-one", "mcp")]
        expected = {"bridge": 52, "universal": 52, "mcp": 1}
        self.assertEqual({key: len(value) for key, value in prepare.validate_catalogue(synthesized).items()}, expected)
        if prepare.CATALOGUE_PATH.is_file():
            raw = prepare.read_bounded(prepare.CATALOGUE_PATH)
            self.assertEqual(prepare.sha256(raw), prepare.CATALOGUE_SHA256)
            self.assertEqual({key: len(value) for key, value in prepare.validate_catalogue(prepare.parse_json(raw)).items()}, expected)
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            catalogue = root / "wrong-catalogue.json"
            catalogue.write_bytes(b'[]')
            # Wrong catalogue fails before opening even the panel arguments.
            args = ["prepare.py", "--catalogue", str(catalogue), "--panel", str(root / "not-read"),
                    "--translations", str(root / "not-read"), "--output", str(root / "not-created")]
            with patch.object(sys, "argv", args), self.assertRaisesRegex(ValueError, "catalogue hash mismatch"):
                prepare.main()
            self.assertEqual(list(root.iterdir()), [catalogue])

    def test_bounded_score_budget_rejected(self):
        with patch.object(prepare, "MAX_SCORE_ROWS", 1), self.assertRaises(ValueError):
            self.validate()  # The query has two in-scope bridge records.
        with patch.object(prepare, "MAX_ROWS", 1), self.assertRaises(ValueError):
            self.validate([row("q1"), row("q2")], {"q1": "a", "q2": "b"})


if __name__ == "__main__":
    unittest.main(verbosity=2)
