import os
from pathlib import Path
import tempfile
import unittest
from file_adapter_cached import FileAdapter


def records(n=8):
    expected = [bytes([index + 1]) * 64 for index in range(n)]
    current = [value if index % 2 == 0 else bytes([120 - index]) * 64
               for index, value in enumerate(expected)]
    return expected, current


class TestFileAdapter(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.base = Path(self.temp.name)
        self.root = self.base / "fixture"
        self.root.mkdir()
        self.expected, self.current = records()

    def tearDown(self):
        self.temp.cleanup()

    def adapter(self):
        instance = FileAdapter(self.root, self.expected, self.current)
        self.addCleanup(instance.close)
        return instance

    def test_real_direct_copy_and_unchosen_unchanged(self):
        adapter = self.adapter()
        self.assertEqual(adapter.read_source(), self.expected)
        self.assertEqual(adapter.read_current(), self.current)
        self.assertTrue(adapter.probe(0))
        self.assertFalse(adapter.probe(1))
        output = self.root / "output-01.bin"
        identity = output.stat().st_ino
        adapter.repair(1, staged=False)
        self.assertEqual(output.stat().st_ino, identity)
        self.assertEqual(output.read_bytes(), self.expected[1])
        self.assertTrue(adapter.probe(1))
        wanted = self.current.copy()
        wanted[1] = self.expected[1]
        self.assertEqual(adapter.read_current(), wanted)
        self.assertEqual(adapter.read_source(), self.expected)

    def test_staged_commit_and_unchosen_unchanged(self):
        adapter = self.adapter()
        output = self.root / "output-03.bin"
        identity = output.stat().st_ino
        adapter.repair(3, staged=True)
        self.assertNotEqual(output.stat().st_ino, identity)
        self.assertFalse((self.root / ".stage-03.tmp").exists())
        self.assertEqual(output.read_bytes(), self.expected[3])
        wanted = self.current.copy()
        wanted[3] = self.expected[3]
        self.assertEqual(adapter.read_current(), wanted)
        self.assertEqual(adapter.read_source(), self.expected)
        self.assertTrue(adapter.probe(3))
        # The new identity is recognized by a later direct repair.
        adapter.repair(3, staged=False)
        self.assertEqual(adapter.read_current(), wanted)

    def test_fresh_independent_byte_tamper_observations(self):
        adapter = self.adapter()
        output = self.root / "output-00.bin"
        output.write_bytes(b"tamper")
        self.assertEqual(adapter.read_current()[0], b"tamper")
        self.assertFalse(adapter.probe(0))
        source = self.root / "source-01.bin"
        source.write_bytes(b"Q" * 64)
        self.assertEqual(adapter.read_source()[1], b"Q" * 64)
        adapter.repair(1, staged=True)
        self.assertEqual(adapter.read_current()[1], b"Q" * 64)
        self.assertNotEqual(adapter.read_current()[1], self.expected[1])
        output.write_bytes(b"X" * 65)
        with self.assertRaises(ValueError):
            adapter.read_current()
        with self.assertRaises(ValueError):
            adapter.repair(0, staged=False)
        self.assertEqual(output.read_bytes(), b"X" * 65)

    def test_index_and_argument_bounds(self):
        for expected, current in [
            records(7), records(17),
            (self.expected[:-1], self.current),
            ([b"short"] * 8, self.current),
            (self.expected, [bytearray(64)] * 8),
        ]:
            with self.assertRaises(ValueError):
                FileAdapter(self.root, expected, current)
            self.assertEqual(list(self.root.iterdir()), [])
        adapter = self.adapter()
        for index in (-1, 8, True, 0.0, "0"):
            with self.assertRaises(ValueError):
                adapter.probe(index)
            with self.assertRaises(ValueError):
                adapter.repair(index, staged=True)
        with self.assertRaises(ValueError):
            adapter.repair(0, staged=1)
        adapter.close()
        adapter.close()
        with self.assertRaises(ValueError):
            adapter.read_current()

    def test_maximum_bound(self):
        e, c = records(16)
        adapter = FileAdapter(self.root, e, c)
        self.addCleanup(adapter.close)
        adapter.repair(15, staged=True)
        c[15] = e[15]
        self.assertEqual(adapter.read_current(), c)

    def test_nonempty_and_root_symlink_refusal(self):
        foreign = self.root / "do-not-read.txt"
        foreign.write_bytes(b"outside fixture")
        with self.assertRaises(ValueError):
            self.adapter()
        self.assertEqual(foreign.read_bytes(), b"outside fixture")
        foreign.unlink()
        alias = self.base / "alias"
        alias.symlink_to(self.root, target_is_directory=True)
        with self.assertRaises((ValueError, OSError)):
            FileAdapter(alias, self.expected, self.current)
        self.assertEqual(list(self.root.iterdir()), [])
        with self.assertRaises(ValueError):
            FileAdapter(self.base / ".." / self.root.name, self.expected, self.current)

    def test_leaf_symlink_hardlink_replacement_refusal(self):
        adapter = self.adapter()
        outside = self.base / "outside.bin"
        outside.write_bytes(b"V" * 64)
        output = self.root / "output-01.bin"
        # Keep the original inode alive while testing same-name replacements.
        saved = self.base / "saved-output.bin"
        output.rename(saved)
        output.symlink_to(outside)
        for staged in (False, True):
            with self.assertRaises((ValueError, OSError)):
                adapter.repair(1, staged)
        with self.assertRaises((ValueError, OSError)):
            adapter.read_current()
        output.unlink()
        os.link(outside, output)
        with self.assertRaises((ValueError, OSError)):
            adapter.probe(1)
        output.unlink()
        output.write_bytes(self.current[1])  # not the original identity
        with self.assertRaises(ValueError):
            adapter.read_current()
        self.assertEqual(outside.read_bytes(), b"V" * 64)
        self.assertEqual(saved.read_bytes(), self.current[1])

    def test_unexpected_path_and_root_identity_refusal(self):
        adapter = self.adapter()
        intruder = self.root / "foreign.txt"
        intruder.write_bytes(b"foreign")
        with self.assertRaises(ValueError):
            adapter.repair(1, staged=True)
        self.assertEqual(intruder.read_bytes(), b"foreign")
        intruder.unlink()
        old = self.base / "old-root"
        self.root.rename(old)
        self.root.mkdir()
        with self.assertRaises(ValueError):
            adapter.read_current()
        self.assertEqual(list(self.root.iterdir()), [])
        self.assertEqual((old / "output-01.bin").read_bytes(), self.current[1])


if __name__ == "__main__":
    unittest.main()
