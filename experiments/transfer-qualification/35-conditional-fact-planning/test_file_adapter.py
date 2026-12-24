"""Adapter contract tests: only private unit-test seed fixtures, no study cases."""
import copy
import json
from pathlib import Path
import unittest
from unittest.mock import patch

from file_adapter import open_case


def local_case(offset=3, split="test", kinds=(2, 0, 1)):
    return {
        "id": f"file35-adapter-unit-only-{offset}",
        "seed": 0xF35D0000 + offset,
        "domain": "file",
        "split": split,
        "routes": [
            {
                "hint": 1,
                "facts": [{"kind": kind, "hint": 1, "cost": 1} for kind in kinds],
            }
            for _ in range(2)
        ],
    }


class PhysicalFileAdapterTests(unittest.TestCase):
    def test_fresh_state_and_reordered_requested_facts_are_deterministic(self):
        def read(case, order):
            with open_case(case) as adapter:
                return (
                    {(route, fact): adapter.query(route, fact) for route, fact in order},
                    tuple(adapter.verify(route) for route in (0, 1)),
                )
        case = local_case(8)
        order = [(r, f) for r in range(2) for f in range(3)]
        self.assertEqual(read(case, order), read(copy.deepcopy(case), reversed(order)))
        self.assertEqual(read(case, order)[0][0, 0], "T")
        self.assertEqual(read(case, order)[0][0, 1], "F")

    def test_two_kind_source_and_three_kind_shift_are_physical(self):
        for split in ("train", "adapt", "cal"):
            for kinds, absent in (((0, 1), "content.bin"), ((2, 1), "identity.json")):
                with self.subTest(split=split, kinds=kinds):
                    with open_case(local_case(split=split, kinds=kinds)) as adapter:
                        self.assertFalse((adapter._root / "0" / absent).exists())
                        with self.assertRaises(IndexError):
                            adapter.query(0, 2)
        with open_case(local_case()) as adapter:
            self.assertEqual([adapter.query(0, f) for f in range(3)], ["T", "T", "T"])
            self.assertEqual(adapter.verify(0), "T")
            path = adapter._root / "0" / "content.bin"
            data = path.read_bytes()
            path.write_bytes(data[:-1] + bytes([data[-1] ^ 1]))
            self.assertEqual(adapter.query(0, 0), "F")   # kind 2, actual changed bytes
            self.assertEqual(adapter.query(0, 1), "T")   # kind 0, identity unchanged
            self.assertEqual(adapter.query(0, 2), "T")   # kind 1, scope unchanged

    def test_early_false_unknown_read_only_requested_artifact(self):
        for offset, result in ((0, "F"), (1, "U")):
            with self.subTest(result=result), open_case(local_case(offset)) as adapter:
                paths = []
                real_read = Path.read_bytes

                def tracked_read(path):
                    paths.append(path.name)
                    return real_read(path)

                with patch.object(Path, "read_bytes", tracked_read):
                    self.assertEqual(adapter.query(0, 0), result)
                self.assertEqual(paths, ["content.bin"])

    def test_all_queries_true_but_incoherent_target_is_false(self):
        with open_case(local_case(0)) as adapter:
            self.assertEqual([adapter.query(1, f) for f in range(3)], ["T", "T", "T"])
            receipt = json.loads((adapter._root / "1" / "destination.json").read_bytes())
            self.assertTrue(any(record["revision"] != receipt["revision"] for record in receipt["records"]))
            self.assertEqual(adapter.verify(1), "F")

    def test_all_queries_true_but_destination_unknown(self):
        with open_case(local_case(19)) as adapter:
            self.assertEqual([adapter.query(1, f) for f in range(3)], ["T", "T", "T"])
            self.assertEqual(adapter.verify(1), "U")

    def test_verifier_reopens_separate_evidence_and_never_uses_queries(self):
        with open_case(local_case()) as adapter:
            root = adapter._root / "0"
            observation = root / "content.bin"
            original = observation.read_bytes()
            receipt_path = root / "destination.json"
            receipt = json.loads(receipt_path.read_bytes())
            observation.write_bytes(original[:-1] + bytes([original[-1] ^ 1]))
            self.assertEqual(adapter.query(0, 0), "F")
            with patch.object(type(adapter), "query", side_effect=AssertionError("query invoked by verifier")):
                self.assertEqual(adapter.verify(0), "T")
            observation.write_bytes(original)
            next(record for record in receipt["records"] if record["kind"] == 2)["payload"] = "00"
            receipt_path.write_text(json.dumps(receipt), encoding="ascii")
            self.assertEqual(adapter.verify(0), "F")
            self.assertEqual(adapter.query(0, 0), "T")
            receipt_path.unlink()
            self.assertEqual(adapter.verify(0), "U")

    def test_each_artifact_distinguishes_false_from_unavailable(self):
        with open_case(local_case()) as adapter:
            root = adapter._root / "0"
            # Identity: structurally valid but wrong generation, then malformed.
            identity_path = root / "identity.json"
            identity = json.loads(identity_path.read_bytes())
            identity["generation"] += 1
            identity_path.write_text(json.dumps(identity), encoding="ascii")
            self.assertEqual(adapter.query(0, 1), "F")
            identity_path.write_bytes(b'{"source":')
            self.assertEqual(adapter.query(0, 1), "U")
            # Scope: valid partial manifest, then missing.
            scope = root / "coverage.txt"
            rows = scope.read_text(encoding="ascii").splitlines()
            scope.write_text("\n".join(rows[:-1]) + "\n", encoding="ascii")
            self.assertEqual(adapter.query(0, 2), "F")
            scope.unlink()
            self.assertEqual(adapter.query(0, 2), "U")
            # Content: actual corrupted bytes, then malformed framing.
            content = root / "content.bin"
            original = content.read_bytes()
            content.write_bytes(original[:-1] + bytes([original[-1] ^ 1]))
            self.assertEqual(adapter.query(0, 0), "F")
            content.write_bytes(b"truncated")
            self.assertEqual(adapter.query(0, 0), "U")
            self.assertEqual(adapter.verify(0), "T")

    def test_context_cleanup_and_index_validation(self):
        with open_case(local_case()) as adapter:
            directory = adapter._root
            self.assertTrue(directory.is_dir())
            for route, fact in ((-1, 0), (2, 0), (0, -1), (0, 3), (False, 0), (0, True)):
                with self.subTest(route=route, fact=fact), self.assertRaises(IndexError):
                    adapter.query(route, fact)
            with self.assertRaises(IndexError):
                adapter.verify(-1)
        self.assertFalse(directory.exists())
        self.assertEqual(adapter.query(0, 0), "U")
        self.assertEqual(adapter.verify(0), "U")

    def test_rejects_wrong_family_or_duplicate_fact(self):
        for case in (
            local_case(split="cal"),
            local_case(kinds=(1, 1, 2)),
            local_case(split="test", kinds=(0, 1)),
        ):
            with self.subTest(case=case), self.assertRaises(ValueError):
                with open_case(case):
                    self.fail("invalid case was accepted")


if __name__ == "__main__":
    unittest.main()
