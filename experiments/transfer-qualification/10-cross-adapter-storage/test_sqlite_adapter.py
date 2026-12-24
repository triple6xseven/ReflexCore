"""Unit tests confined to unique, automatically cleaned temporary roots."""
from contextlib import closing
from pathlib import Path
from tempfile import TemporaryDirectory
import hashlib
import sqlite3
import unittest

from sqlite_adapter import SQLiteAdapter


def record(index: int, label: str) -> bytes:
    return hashlib.sha512(f"adapter-unit-fixture:{label}:{index}".encode()).digest()


class AdapterTest(unittest.TestCase):
    def setUp(self):
        self.temp = TemporaryDirectory(prefix="reflex-sqlite-adapter-unit-")
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.expected = [record(i, "source") for i in range(6)]
        self.current = [record(i, "different") if i in (0, 2, 4) else self.expected[i]
                        for i in range(6)]
        self.adapter = SQLiteAdapter(self.root, self.expected, self.current)
        self.addCleanup(self.adapter.close)

    def external(self):
        return sqlite3.connect(self.adapter.path, isolation_level=None, timeout=1.0)

    def rows(self, table: str):
        with closing(self.external()) as reader:
            return reader.execute(f"SELECT record_id,payload FROM {table} ORDER BY record_id").fetchall()

    def external_sql(self, script: str):
        with closing(self.external()) as writer:
            writer.executescript(script)

    def witness_stage(self):
        # A separate, test-only SQL trigger independently demonstrates
        # that the stage row was written and that it follows commit/rollback.
        self.external_sql("""
            CREATE TABLE stage_witness(record_id INTEGER, payload BLOB);
            CREATE TRIGGER record_stage AFTER INSERT ON staged_repair BEGIN
                INSERT INTO stage_witness VALUES (NEW.record_id, NEW.payload);
            END;
        """)

    def test_exact_fresh_read_direct_and_only_one_record_changes(self):
        self.assertEqual(self.adapter.read_source(), self.expected)
        self.assertEqual(self.adapter.read_current(), self.current)
        self.assertEqual([self.adapter.probe(i) for i in range(6)],
                         [False, True, False, True, False, True])
        self.assertIsNone(self.adapter.repair(2, False))
        changed = list(self.current)
        changed[2] = self.expected[2]
        self.assertEqual(self.adapter.read_current(), changed)
        self.assertEqual(self.rows("current_output"), list(enumerate(changed)))
        self.assertEqual(self.rows("immutable_source"), list(enumerate(self.expected)))
        self.assertEqual(self.rows("staged_repair"), [])
        self.assertTrue(self.adapter.probe(2))
        # Already complete repair remains exactly the same bytes.
        self.adapter.repair(1, False)
        self.assertEqual(self.adapter.read_current(), changed)

    def test_stage_really_written_then_cleared_on_visible_commit(self):
        self.witness_stage()
        self.adapter.repair(0, True)
        changed = list(self.current)
        changed[0] = self.expected[0]
        self.assertEqual(self.rows("current_output"), list(enumerate(changed)))
        self.assertEqual(self.rows("stage_witness"), [(0, self.expected[0])])
        self.assertEqual(self.rows("staged_repair"), [])
        # Test-only extra table/trigger is itself outside the closed layout.
        with self.assertRaisesRegex(RuntimeError, "unexpected fixture schema"):
            self.adapter.read_source()
        # Direct repair must not touch the actual stage table.
        self.adapter.repair(4, False)
        changed[4] = self.expected[4]
        self.assertEqual(self.rows("stage_witness"), [(0, self.expected[0])])
        self.external_sql("DROP TRIGGER record_stage; DROP TABLE stage_witness;")
        self.assertEqual(self.adapter.read_source(), self.expected)
        self.assertEqual(self.adapter.read_current(), changed)

    def test_failure_after_output_update_rolls_back_both_modes_and_stage(self):
        self.witness_stage()
        self.external_sql("""
            CREATE TRIGGER reject_update AFTER UPDATE ON current_output
            WHEN NEW.record_id=0 BEGIN SELECT RAISE(ABORT, 'fixture failure'); END;
        """)
        for staged in (False, True):
            with self.subTest(staged=staged):
                with self.assertRaisesRegex(sqlite3.IntegrityError, "fixture failure"):
                    self.adapter.repair(0, staged)
                self.assertEqual(self.rows("current_output"), list(enumerate(self.current)))
                self.assertEqual(self.rows("immutable_source"), list(enumerate(self.expected)))
                with self.assertRaisesRegex(RuntimeError, "unexpected fixture schema"):
                    self.adapter.read_current()
                self.assertEqual(self.rows("staged_repair"), [])
                self.assertEqual(self.rows("stage_witness"), [])
        # Writer remains usable after the failed transactions.
        self.external_sql("DROP TRIGGER reject_update;")
        self.adapter.repair(0, True)
        changed = list(self.current)
        changed[0] = self.expected[0]
        self.assertEqual(self.rows("stage_witness"), [(0, self.expected[0])])
        self.external_sql("DROP TRIGGER record_stage; DROP TABLE stage_witness;")
        self.assertEqual(self.adapter.read_current(), changed)

    def test_fresh_reader_does_not_observe_uncommitted_external_change(self):
        with closing(self.external()) as external:
            external.execute("BEGIN IMMEDIATE")
            external.execute("UPDATE current_output SET payload=? WHERE record_id=0",
                             (self.expected[0],))
            # Separate read-only connection sees the old commit, not the
            # external writer's uncommitted update.
            self.assertFalse(self.adapter.probe(0))
            self.assertEqual(self.adapter.read_current(), self.current)
            external.execute("COMMIT")
        self.assertTrue(self.adapter.probe(0))
        changed = list(self.current)
        changed[0] = self.expected[0]
        self.assertEqual(self.adapter.read_current(), changed)

    def test_foreign_stage_is_refused_not_cleared(self):
        with closing(self.external()) as external:
            external.execute("INSERT INTO staged_repair VALUES(?, ?)", (5, self.expected[5]))
        for staged in (False, True):
            with self.assertRaisesRegex(RuntimeError, "retained stage"):
                self.adapter.repair(0, staged)
            with self.assertRaisesRegex(RuntimeError, "retained stage"):
                self.adapter.read_current()
            self.assertEqual(self.rows("current_output"), list(enumerate(self.current)))
            self.assertEqual(self.rows("staged_repair"), [(5, self.expected[5])])

    def test_bounds_and_types_do_not_modify_records(self):
        for invalid in (-1, 6, 1000000):
            with self.assertRaises(IndexError):
                self.adapter.probe(invalid)
            with self.assertRaises(IndexError):
                self.adapter.repair(invalid, True)
        for invalid in (False, True, "0", 0.0, None):
            with self.assertRaises(TypeError):
                self.adapter.probe(invalid)
            with self.assertRaises(TypeError):
                self.adapter.repair(invalid, True)
        for invalid in (1, 0, "yes", None):
            with self.assertRaises(TypeError):
                self.adapter.repair(0, invalid)
        self.assertEqual(self.adapter.read_current(), self.current)
        self.assertEqual(self.adapter.read_source(), self.expected)
        self.assertEqual(self.rows("staged_repair"), [])

    def test_missing_and_foreign_record_is_not_silently_complete_or_repaired(self):
        # Explicit test-only fault injected in this owned database.
        self.external_sql("DELETE FROM current_output WHERE record_id=0;")
        with self.assertRaisesRegex(RuntimeError, "missing"):
            self.adapter.probe(0)
        with self.assertRaisesRegex(RuntimeError, "missing"):
            self.adapter.repair(0, True)
        with self.assertRaisesRegex(RuntimeError, "missing"):
            self.adapter.read_current()
        self.assertEqual(self.rows("staged_repair"), [])
        self.assertEqual(self.rows("immutable_source"), list(enumerate(self.expected)))
        self.assertEqual(len(self.rows("current_output")), 5)

    def test_close_leaves_commit_and_refuses_reuse_of_existing_path(self):
        self.adapter.repair(0, True)
        self.adapter.close()
        self.adapter.close()
        with self.assertRaises(RuntimeError):
            self.adapter.probe(0)
        with self.assertRaises(RuntimeError):
            self.adapter.read_current()
        with self.assertRaises(RuntimeError):
            self.adapter.repair(0, False)
        committed = self.rows("current_output")
        with self.assertRaises(FileExistsError):
            SQLiteAdapter(self.root, self.expected, self.current)
        self.assertEqual(self.rows("current_output"), committed)

    def test_constructor_rejects_bad_fixture_without_creating_db(self):
        with TemporaryDirectory(prefix="reflex-sqlite-adapter-invalid-") as path:
            root = Path(path)
            for exp, cur in [
                ([], []), (self.expected, self.current[:-1]),
                ([b"short"], [b"short"]),
                ([bytearray(64)], [bytes(64)]),
                ([bytes(64)] * 14, [bytes(64)] * 14),
            ]:
                with self.assertRaises(ValueError):
                    SQLiteAdapter(root, exp, cur)
                self.assertEqual(list(root.iterdir()), [])


if __name__ == "__main__":
    unittest.main()
