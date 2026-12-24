"""Owned session regression gates, no product database or private content."""
from contextlib import closing
import importlib.util
import os
from pathlib import Path
import sqlite3
import tempfile
import unittest

from sqlite_candidate import SQLiteAdapter


class SQLiteReaderTest(unittest.TestCase):
    def setUp(self):
        self.temp=tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root=Path(self.temp.name)
        self.expected=[bytes([i])*64 for i in range(8)]
        self.current=[bytes([i+8])*64 for i in range(8)]
        self.adapter=SQLiteAdapter(self.root,self.expected,self.current)
        self.addCleanup(self.adapter.close)

    def external(self):
        return sqlite3.connect(self.adapter.path,isolation_level=None)

    def test_idle_only_handle_no_result_cache_and_ro(self):
        a=self.adapter
        self.assertFalse(a.probe(0))
        reader=a._reader
        self.assertFalse(reader.in_transaction)
        self.assertFalse(a.probe(1))
        self.assertIs(a._reader,reader)
        with self.assertRaises(sqlite3.OperationalError):
            reader.execute("UPDATE current_output SET payload=? WHERE record_id=0",(self.expected[0],))
        a.repair(0,False)
        self.assertTrue(a.probe(0))
        self.assertIs(a._reader,reader)
        self.assertFalse(reader.in_transaction)
        with closing(self.external()) as x:
            x.execute("BEGIN")
            x.execute("UPDATE current_output SET payload=? WHERE record_id=1",(self.expected[1],))
            # Existing read-only connection starts a NEW snapshot, not writer's changes.
            self.assertFalse(a.probe(1))
            self.assertFalse(reader.in_transaction)
            x.execute("COMMIT")
        self.assertTrue(a.probe(1))
        self.assertIs(a._reader,reader)
        self.assertFalse(reader.in_transaction)

    def test_changed_schema_discarded_and_fresh_recovery(self):
        a=self.adapter;a.probe(0);first=a._reader
        with closing(self.external()) as x:
            x.execute("CREATE TABLE unexpected(x INTEGER)")
            with self.assertRaisesRegex(RuntimeError,'unexpected fixture schema'):
                a.probe(0)
            self.assertIsNone(a._reader)
            with self.assertRaises(sqlite3.ProgrammingError):first.execute("SELECT 1")
            x.execute("DROP TABLE unexpected")
        self.assertFalse(a.probe(0))
        self.assertIsNot(a._reader,first)
        self.assertFalse(a._reader.in_transaction)

    def test_retained_stage_discards_reader_and_is_not_removed(self):
        a=self.adapter;a.probe(0)
        with closing(self.external()) as x:
            x.execute("INSERT INTO staged_repair VALUES(?,?)",(7,self.expected[7]))
            with self.assertRaisesRegex(RuntimeError,'retained stage'):a.read_current()
            self.assertIsNone(a._reader)
            with self.assertRaisesRegex(RuntimeError,'retained stage'):a.repair(0,False)
            self.assertEqual(x.execute("SELECT * FROM staged_repair").fetchall(),[(7,self.expected[7])])
            x.execute("DELETE FROM staged_repair")
        self.assertEqual(a.read_current(),self.current)

    def test_closed_handle_on_failed_commit_then_recovery(self):
        a=self.adapter;real=a._read_connection;events=[]
        class Failed:
            def __init__(self):self.c=real()
            @property
            def in_transaction(self):return self.c.in_transaction
            def execute(self,sql,*params):
                events.append(sql)
                if sql=='COMMIT':raise sqlite3.OperationalError('injected read commit failure')
                return self.c.execute(sql,*params)
            def close(self):
                events.append('close');self.c.close()
        a._read_connection=Failed
        with self.assertRaisesRegex(sqlite3.OperationalError,'injected read commit'):
            a.probe(0)
        self.assertEqual(events[-3:],['COMMIT','ROLLBACK','close'])
        self.assertIsNone(a._reader)
        a._read_connection=real
        self.assertFalse(a.probe(0))

    def test_interrupted_read_error_discards_transaction_and_no_retry(self):
        a=self.adapter;real=a._read_connection;events=[]
        class Interrupted:
            def __init__(self):self.c=real()
            @property
            def in_transaction(self):return self.c.in_transaction
            def execute(self,sql,*args):
                events.append(sql)
                if "JOIN current_output" in sql:raise sqlite3.OperationalError('interrupted')
                return self.c.execute(sql,*args)
            def close(self):events.append('close');self.c.close()
        a._read_connection=Interrupted
        with self.assertRaisesRegex(sqlite3.OperationalError,'interrupted'):
            a.probe(0)
        self.assertEqual(sum('JOIN current_output' in x for x in events),1)
        self.assertEqual(events[-2:],['ROLLBACK','close'])
        self.assertIsNone(a._reader)
        a._read_connection=real
        self.assertFalse(a.probe(0))

    @unittest.skipIf(os.name=='nt','open-file rename requires POSIX fixture')
    def test_replaced_path_fail_closed_before_query_or_repair(self):
        a=self.adapter;a.probe(0);old=a._reader
        moved=a.path.with_suffix('.old')
        a.path.rename(moved)
        try:
            # Matching schema/content still must not be used by old reader.
            with tempfile.TemporaryDirectory(dir=self.root) as sibling:
                foreign=SQLiteAdapter(Path(sibling),self.expected,self.expected)
                foreign.close()
                Path(sibling,'source.sqlite3').rename(a.path)
                with self.assertRaisesRegex(RuntimeError,'path changed'):a.probe(0)
                self.assertIsNone(a._reader)
                with self.assertRaisesRegex(RuntimeError,'path changed'):a.repair(0,False)
                with closing(sqlite3.connect(a.path)) as x:
                    self.assertEqual(x.execute("SELECT payload FROM current_output WHERE record_id=0").fetchone()[0],self.expected[0])
            a.path.unlink()
        finally:moved.rename(a.path)
        with self.assertRaises(sqlite3.ProgrammingError):old.execute("SELECT 1")
        self.assertFalse(a.probe(0))

    @unittest.skipIf(os.name=='nt','open-file rename requires POSIX fixture')
    def test_missing_path_never_read_via_old_handle(self):
        a=self.adapter;a.probe(0);moved=a.path.with_suffix('.old')
        a.path.rename(moved)
        try:
            with self.assertRaises(FileNotFoundError):a.probe(0)
            self.assertIsNone(a._reader)
        finally:moved.rename(a.path)
        self.assertFalse(a.probe(0))

    def test_closed_adapter_cannot_reopen_reader(self):
        a=self.adapter;a.probe(0);reader=a._reader
        a.close();self.assertIsNone(a._reader)
        with self.assertRaises(RuntimeError):a.probe(0)
        with self.assertRaises(sqlite3.ProgrammingError):reader.execute("SELECT 1")
        a.close()


def load_tests(loader,tests,pattern):
    # Re-run the existing original independent SQLite adapter contract tests
    # directly, using the candidate via one isolated test module binding.
    root=Path(os.environ['SQLITE_STUDIES']) if 'SQLITE_STUDIES' in os.environ else next(
        p for p in Path(__file__).resolve().parents if (p/'10-cross-adapter-storage'/'test_sqlite_adapter.py').is_file())
    src=root/'10-cross-adapter-storage'/'test_sqlite_adapter.py'
    spec=importlib.util.spec_from_file_location('legacy_sqlite_tests',src)
    m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m);m.SQLiteAdapter=SQLiteAdapter
    tests.addTests(loader.loadTestsFromTestCase(m.AdapterTest));return tests

if __name__=='__main__':unittest.main()
