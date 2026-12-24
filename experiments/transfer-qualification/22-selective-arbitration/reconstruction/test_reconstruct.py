"""Run: STUDIES=<transfer-qualification-dir> python -B -m unittest -v test_reconstruct."""
from pathlib import Path
import json
import os
import subprocess
import sys
import tempfile
import unittest

import reconstruct as r


class Reconstruction(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.root = Path(os.environ["STUDIES"]) if "STUDIES" in os.environ else Path(__file__).resolve().parent.parent
        cls.tmp = tempfile.TemporaryDirectory()
        cls.addClassCleanup(cls.tmp.cleanup)
        cls.minimal = Path(cls.tmp.name)
        for key in r.PINS:
            p = cls.minimal / key
            p.parent.mkdir(parents=True, exist_ok=True)
            p.write_bytes((cls.root / key).read_bytes())
        cls.result = r.rebuild(cls.minimal)

    def test_exact_hashes_and_shape(self):
        m = self.result["model"]
        self.assertEqual(len(m["input_weights"]), 8)
        self.assertTrue(all(len(row) == 13 for row in m["input_weights"]))
        self.assertEqual(sum(map(len, m["input_weights"])) + len(m["hidden_bias"]) + len(m["output_weights"]) + 1, 121)
        self.assertEqual(r.sha(r.canonical(m)), r.CANDIDATE)
        self.assertEqual(r.sha(r.canonical(self.result) + b"\n"), r.ENVELOPE)
        self.assertNotEqual(r.sha(r.canonical(m)), r.INCUMBENT)

    def test_fit_does_not_need_holdout_outputs(self):
        self.assertEqual({str(p.relative_to(self.minimal)) for p in self.minimal.rglob("*") if p.is_file()},
                         set(r.PINS))
        self.assertFalse(any("holdout" in k for k in r.PINS))
        self.assertEqual(r.canonical(self.result), r.canonical(r.rebuild(self.root)))

    def test_tampering_with_verified_training_data_fails_closed(self):
        for key in (r.V21 + "/compact/compact-train-receipts.json",
                    r.V21 + "/compact/training-labels.json",
                    r.V16 + "/compact/observed-priors.json", r.V16 + "/model.py"):
            with self.subTest(key=key):
                path = self.minimal / key
                original = path.read_bytes()
                try:
                    path.write_bytes(original + b" ")
                    proc = subprocess.run([sys.executable, "-IB", str(Path(r.__file__).resolve()),
                                           "--studies", str(self.minimal), "--worker"], capture_output=True)
                    self.assertNotEqual(proc.returncode, 0)
                    self.assertIn(b"input changed: ", proc.stderr)
                    self.assertFalse(proc.stdout)
                finally:
                    path.write_bytes(original)

    def test_output_is_new_only(self):
        with tempfile.TemporaryDirectory() as d:
            sentinel = Path(d) / "existing.json"
            sentinel.write_bytes(b"untouched")
            proc = subprocess.run([sys.executable, "-IB", str(Path(r.__file__).resolve()), "--studies",
                                   str(self.minimal), "--out", str(sentinel)], capture_output=True)
            self.assertNotEqual(proc.returncode, 0)
            self.assertEqual(sentinel.read_bytes(), b"untouched")

    def test_oversize_input_rejected(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            key = r.V21 + "/compact/training-labels.json"
            p = root / key
            p.parent.mkdir(parents=True)
            p.write_bytes(b" " * 135000)
            with self.assertRaisesRegex(ValueError, "input changed"):
                r.pinned(root, key)


if __name__ == "__main__":
    unittest.main()
