#!/usr/bin/env python3
"""Synthetic cross-encoder regression and optional public pinned-model smoke.

Use the isolated benchmark dependencies (NumPy, ONNX Runtime, tokenizers).
Run `python test_encoder.py`, plus optional `--smoke-model LOCAL_DIRECTORY`.
Synthetic unit tests never load the model. The opt-in smoke uses only ordinary
public spider/plant/weather examples, not any benchmark panel or labels file.
"""
from __future__ import annotations

import argparse
import hashlib
import importlib.util
import math
from pathlib import Path
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import numpy as np

HERE = Path(__file__).resolve().parent
if Path(__file__).name.startswith("zxc-cross-test-"):
    ENCODER_PATH = HERE / "zxc-cross-encoder.py"
else:
    ENCODER_PATH = HERE / "encoder.py"
    if not ENCODER_PATH.is_file():
        ENCODER_PATH = HERE / "cross_encoder.py"
SPEC = importlib.util.spec_from_file_location("cross_encoder_under_test", ENCODER_PATH)
encoder = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(encoder)


def encoded(query="q", passage="p", count=6):
    if count < 6:
        raise AssertionError("need two component and four special tokens")
    q = (sum(query.encode("utf-8")) % 100) + 10
    p = (sum(passage.encode("utf-8")) % 100) + 10
    ids = [0, q, 2, 2] + [p] * (count - 5) + [2]
    return SimpleNamespace(
        ids=ids,
        attention_mask=[1] * count,
        special_tokens_mask=[1, 0, 1, 1] + [0] * (count - 5) + [1],
        sequence_ids=[None, 0, None, None] + [1] * (count - 5) + [None],
        type_ids=[0] * count,
        overflowing=[],
    )


class FakeTokenizer:
    def __init__(self):
        self.calls = []
        self.make_encoding = encoded

    def encode(self, text, pair=None, add_special_tokens=False):
        self.calls.append((text, pair, add_special_tokens))
        return self.make_encoding(text, pair)


class FakeSession:
    def __init__(self):
        self.calls = []
        self.make_output = lambda feed: [np.array([[(int(feed["input_ids"].sum()) % 41 - 20) / 4]], dtype=np.float32)]

    def run(self, names, feed):
        self.calls.append((names, {key: array.copy() for key, array in feed.items()}))
        return self.make_output(feed)


def mock_encoder(with_types=False, dtype=np.int64):
    instance = object.__new__(encoder.CrossEncoder)
    instance._np = np
    instance._pair_special_tokens = 4
    instance._tokenizer = FakeTokenizer()
    instance._session = FakeSession()
    instance._inputs = {"input_ids": dtype, "attention_mask": dtype}
    if with_types:
        instance._inputs["token_type_ids"] = dtype
    return instance


class CrossEncoderTests(unittest.TestCase):
    def setUp(self):
        self.encoder = mock_encoder()
        self.pair = ("cat", "dog")

    def assert_cleared(self, instance=None):
        instance = self.encoder if instance is None else instance
        self.assertIsNone(instance.last_score_seconds)
        self.assertEqual(instance.last_token_counts, [])
        self.assertEqual(instance.last_truncated, [])
        self.assertEqual(instance.last_truncated_count, 0)

    def mutate_encoding(self, **overrides):
        def make(q, p):
            value = encoded(q, p)
            for k, v in overrides.items():
                setattr(value, k, v)
            return value
        self.encoder._tokenizer.make_encoding = make

    def test_stable_sigmoid_and_extremes(self):
        self.assertEqual(encoder._sigmoid(0.0), 0.5)
        self.assertAlmostEqual(encoder._sigmoid(3.0), 1 / (1 + math.exp(-3.0)))
        self.assertAlmostEqual(encoder._sigmoid(-3.0), 1 / (1 + math.exp(3.0)))
        self.assertEqual(encoder._sigmoid(1000.0), 1.0)
        self.assertEqual(encoder._sigmoid(-1000.0), 0.0)
        for value in (float("nan"), float("inf"), -float("inf")):
            with self.subTest(value=value), self.assertRaises(ValueError):
                encoder._sigmoid(value)

    def test_complete_pair_validation_preserves_text(self):
        raw = [("  query ", " passage\ntext "), ("кот", "собака")]
        checked = encoder._validated_pairs(raw)
        self.assertEqual(raw, checked)
        self.assertIsNot(raw, checked)

    def test_request_requires_bounded_list(self):
        for value in (self.pair, "cat", None, iter([self.pair]), [self.pair] * (encoder.MAX_PAIRS + 1)):
            with self.subTest(kind=type(value)), self.assertRaises(ValueError):
                self.encoder.score(value)
            self.assert_cleared()
        self.assertEqual(self.encoder._session.calls, [])

    def test_malformed_and_empty_pair_components(self):
        for pair in (("only",), ("one", "two", "three"), ["q", "p"], (" ", "p"),
                     ("q", ""), ("q", None), (True, "p"), ("\ud800", "p")):
            with self.subTest(pair=pair), self.assertRaises(ValueError):
                self.encoder.score([pair])
            self.assert_cleared()
        self.assertEqual(self.encoder._session.calls, [])

    def test_utf8_component_and_total_byte_bounds(self):
        with patch.object(encoder, "MAX_TEXT_BYTES", 4):
            pair = ("яя", "abcd")
            self.assertEqual(encoder._validated_pairs([pair]), [pair])
            with self.assertRaises(ValueError):
                encoder._validated_pairs([("яяa", "abcd")])
        with patch.object(encoder, "MAX_TOTAL_BYTES", 3):
            self.assertEqual(encoder._validated_pairs([("a", "bc")]), [("a", "bc")])
            with self.assertRaises(ValueError):
                encoder._validated_pairs([("a", "b"), ("c", "d")])

    def test_exact_pinned_regular_file_bytes(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            data = b"test model fixture"
            (root / "fixture").write_bytes(data)
            sha = hashlib.sha256(data).hexdigest()
            self.assertEqual(encoder._read_pinned(root, "fixture", len(data), sha), data)
            with self.assertRaises(ValueError):
                encoder._read_pinned(root, "fixture", len(data) - 1, sha)
            with self.assertRaises(ValueError):
                encoder._read_pinned(root, "fixture", len(data), "0" * 64)

    def test_pinned_file_rejects_directory_or_symlink(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            data = b"x"
            target = root / "target"
            target.write_bytes(data)
            expected = hashlib.sha256(data).hexdigest()
            (root / "folder").mkdir()
            with self.assertRaises(ValueError):
                encoder._read_pinned(root, "folder", len(data), expected)
            redirect = root / "redirect"
            try:
                redirect.symlink_to(target)
            except (OSError, NotImplementedError):
                return  # Some Windows test users lack symlink permission.
            with self.assertRaises(ValueError):
                encoder._read_pinned(root, "redirect", len(data), expected)

    def test_raw_pair_and_unpadded_batch_one_feed(self):
        scores = self.encoder.score([("кот", "dog")])
        self.assertEqual(len(scores), 1)
        self.assertEqual(self.encoder._tokenizer.calls, [("кот", "dog", True)])
        calls = self.encoder._session.calls
        self.assertEqual(len(calls), 1)
        names, feed = calls[0]
        self.assertEqual(names, ["logits"])
        self.assertEqual(set(feed), {"input_ids", "attention_mask"})
        self.assertEqual(feed["input_ids"].shape, (1, 6))
        self.assertEqual(feed["input_ids"].dtype, np.int64)
        self.assertTrue(np.all(feed["attention_mask"] == 1))
        self.assertEqual(scores[0], encoder._sigmoid(float(self.encoder._session.make_output(feed)[0][0, 0])))

    def test_optional_token_types_and_int32_feed(self):
        instance = mock_encoder(with_types=True, dtype=np.int32)
        instance.score([self.pair])
        _, feed = instance._session.calls[0]
        self.assertEqual(set(feed), {"input_ids", "attention_mask", "token_type_ids"})
        self.assertTrue(all(value.dtype == np.int32 for value in feed.values()))
        self.assertTrue(np.all(feed["token_type_ids"] == 0))

    def test_repeat_and_order_invariant_metadata(self):
        pairs = [("alpha", "one"), ("beta", "two"), ("gamma", "three")]
        first = self.encoder.score(pairs)
        self.assertEqual(len(self.encoder._session.calls), 3)
        self.assertEqual(first[::-1], self.encoder.score(list(reversed(pairs))))
        self.assertEqual(first[0], self.encoder.score([pairs[0]])[0])
        self.assertEqual(self.encoder.last_token_counts, [6])
        self.assertEqual(self.encoder.last_truncated, [False])
        self.assertEqual(self.encoder.last_truncated_count, 0)
        self.assertTrue(math.isfinite(self.encoder.last_score_seconds) and self.encoder.last_score_seconds >= 0)
        self.assertTrue(all(feed["input_ids"].shape[0] == 1 for _, feed in self.encoder._session.calls))

    def test_empty_request_no_inference(self):
        self.assertEqual(self.encoder.score([]), [])
        self.assertEqual(self.encoder.last_token_counts, [])
        self.assertEqual(self.encoder.last_truncated, [])
        self.assertTrue(math.isfinite(self.encoder.last_score_seconds))
        self.assertEqual(self.encoder._session.calls, [])

    def test_exact_512_tokens_accepted(self):
        self.encoder._tokenizer.make_encoding = lambda q, p: encoded(q, p, count=512)
        self.assertEqual(len(self.encoder.score([self.pair])), 1)
        self.assertEqual(self.encoder.last_token_counts, [512])
        self.assertEqual(self.encoder.last_truncated, [False])
        self.assertEqual(self.encoder._session.calls[0][1]["input_ids"].shape, (1, 512))

    def test_513_actual_tokens_refused_not_clipped(self):
        self.encoder._tokenizer.make_encoding = lambda q, p: encoded(q, p, count=513)
        with self.assertRaisesRegex(ValueError, "exceeds 512"):
            self.encoder.score([self.pair])
        self.assertEqual(self.encoder._session.calls, [])
        self.assert_cleared()

    def test_tokenizer_overflow_even_under_512_refused(self):
        self.mutate_encoding(overflowing=[object()])
        with self.assertRaisesRegex(ValueError, "tokenizer truncated"):
            self.encoder.score([self.pair])
        self.assertEqual(self.encoder._session.calls, [])
        self.assert_cleared()

    def test_both_components_required(self):
        self.mutate_encoding(sequence_ids=[None, 0, None, None, 0, None])
        with self.assertRaises(ValueError):
            self.encoder.score([self.pair])
        self.assertEqual(self.encoder._session.calls, [])

    def test_padding_and_bad_attention_mask_refused(self):
        for mask in ([1, 1, 1, 1, 1, 0], [1] * 5, [1, 1, 1, 1, 1, 2]):
            self.mutate_encoding(attention_mask=mask)
            with self.subTest(mask=mask), self.assertRaises(ValueError):
                self.encoder.score([self.pair])
        self.assertEqual(self.encoder._session.calls, [])

    def test_missing_or_malformed_special_token_identity_refused(self):
        for special in ([0] * 6, [1, 0, 1, 1, 0, 2], [1] * 5):
            self.mutate_encoding(special_tokens_mask=special)
            with self.subTest(special=special), self.assertRaises(ValueError):
                self.encoder.score([self.pair])
        self.assertEqual(self.encoder._session.calls, [])

    def test_negative_token_ids_refused(self):
        ids = encoded().ids
        ids[1] = -1
        self.mutate_encoding(ids=ids)
        with self.assertRaises(ValueError):
            self.encoder.score([self.pair])
        self.assertEqual(self.encoder._session.calls, [])

    def test_wrong_token_type_ids_refused(self):
        self.encoder._inputs["token_type_ids"] = np.int64
        for types in ([0] * 5, [0, 0, 0, 0, 0, 2], [0, 0, 0, 0, 0, -1]):
            self.mutate_encoding(type_ids=types)
            with self.subTest(types=types), self.assertRaises(ValueError):
                self.encoder.score([self.pair])
        self.assertEqual(self.encoder._session.calls, [])

    def test_int32_narrowing_overflow_refused(self):
        self.encoder._inputs["input_ids"] = np.int32
        ids = encoded().ids
        ids[1] = 2 ** 31
        self.mutate_encoding(ids=ids)
        with self.assertRaises(ValueError):
            self.encoder.score([self.pair])
        self.assertEqual(self.encoder._session.calls, [])

    def test_single_rank_two_float32_logit_required(self):
        bad = (np.array([1.0], np.float32), np.array([[1.0, 2.0]], np.float32),
               np.array([[1.0], [2.0]], np.float32), np.array([[1.0]], np.float64),
               np.array([[1]], np.int32), np.array([[float("nan")]], np.float32),
               np.array([[float("inf")]], np.float32))
        for output in bad:
            self.encoder._session.make_output = lambda feed: [output]
            with self.subTest(shape=output.shape, dtype=output.dtype), self.assertRaises(ValueError):
                self.encoder.score([self.pair])
            self.assert_cleared()

    def test_exactly_one_output_array_required(self):
        for output in ([], [1.0], [np.zeros((1, 1), np.float32)] * 2):
            self.encoder._session.make_output = lambda feed: output
            with self.subTest(length=len(output)), self.assertRaises(ValueError):
                self.encoder.score([self.pair])
            self.assert_cleared()

    def test_later_pair_failure_clears_previous_result(self):
        self.encoder.score([self.pair])
        self.assertEqual(self.encoder.last_token_counts, [6])
        self.encoder._tokenizer.make_encoding = lambda q, p: encoded(q, p, count=513 if q == "bad" else 6)
        with self.assertRaises(ValueError):
            self.encoder.score([self.pair, ("bad", "pair")])
        self.assert_cleared()
        self.assertEqual(len(self.encoder._session.calls), 2)  # Previous success + first in failing request.

    def test_all_raw_pairs_validated_before_inference(self):
        with self.assertRaises(ValueError):
            self.encoder.score([self.pair, ("bad", " ")])
        self.assertEqual(self.encoder._tokenizer.calls, [])
        self.assertEqual(self.encoder._session.calls, [])
        self.assert_cleared()


def public_smoke(model_directory):
    """Independent public examples and length probes; never read a panel."""
    import json

    actual = encoder.CrossEncoder(model_directory)
    examples = [
        ("How many legs does a spider have?", "A spider has eight legs."),
        ("How many legs does a spider have?", "Plants use sunlight for photosynthesis."),
        ("Сколько ног у паука?", "У паука восемь ног."),
        ("Сколько ног у паука?", "Plants use sunlight for photosynthesis."),
    ]
    scores = actual.score(examples)
    tokens = actual.last_token_counts.copy()
    initial_time = actual.last_score_seconds
    reversed_scores = actual.score(list(reversed(examples)))
    warm_time = actual.last_score_seconds
    assert scores == reversed_scores[::-1] and tokens == actual.last_token_counts[::-1]
    assert scores[0] > scores[1] and scores[2] > scores[3]
    assert actual.last_truncated == [False] * len(examples)
    # The same short pair next to a much longer public example must match
    # exactly, not merely within a tolerance. Also time the larger pair.
    paragraph = ("Rain forms when water droplets grow in a cloud. Wind may move the cloud over dry land. "
                 "Weather changes with air pressure and temperature. ")
    longer = ("Why does rain fall?", paragraph * 8)
    together = actual.score([examples[0], longer, examples[0]])
    mixed_time = actual.last_score_seconds
    mixed_tokens = actual.last_token_counts.copy()
    assert together[0] == scores[0] == together[2]
    longer_score = actual.score([longer])
    longer_time = actual.last_score_seconds
    assert longer_score[0] == together[1]
    assert actual.last_token_counts == [mixed_tokens[1]]
    try:
        actual.score([("cat", "dog " * 1024)])
    except ValueError as exc:
        assert "exceeds 512" in str(exc)
    else:
        raise AssertionError("oversize actual pair was not refused")
    assert actual.last_score_seconds is None and not actual.last_token_counts and not actual.last_truncated
    print(json.dumps({
        "public_smoke": "passed", "model_revision": encoder.REVISION,
        "load_seconds": actual.load_seconds, "scores": scores, "tokens": tokens,
        "first_four_seconds": initial_time, "warm_reversed_four_seconds": warm_time,
        "mixed_seconds": mixed_time, "mixed_tokens": mixed_tokens,
        "longer_alone_seconds": longer_time, "repeat_and_order_exact": True,
        "oversize_refused": True,
    }, ensure_ascii=True))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--smoke-model", type=Path)
    args, unittest_args = parser.parse_known_args()
    program = unittest.main(argv=[sys.argv[0], *unittest_args], exit=False, verbosity=2)
    if not program.result.wasSuccessful():
        raise SystemExit(1)
    if args.smoke_model is not None:
        public_smoke(args.smoke_model)
