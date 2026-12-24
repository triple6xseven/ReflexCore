import sqlite3,unittest,tempfile,pathlib
from contextlib import closing
from sqlite_adapter import SQLiteAdapter
class IndependentReadback(unittest.TestCase):
 def test_committed_unexpected_stage_and_schema_are_inconclusive(self):
  with tempfile.TemporaryDirectory() as d:
   w=SQLiteAdapter(pathlib.Path(d),[b'A'*64,b'B'*64],[b'0'*64,b'0'*64]);self.addCleanup(w.close)
   w.repair(0,True)
   with closing(sqlite3.connect(w.path,isolation_level=None)) as other:other.execute('INSERT INTO staged_repair VALUES(?, ?)',(1,b'B'*64))
   with self.assertRaises(RuntimeError):w.read_current()
   with self.assertRaises(RuntimeError):w.read_source()
   with closing(sqlite3.connect(w.path,isolation_level=None)) as other:other.execute('DELETE FROM staged_repair');other.execute('CREATE TABLE unexpected(value BLOB)')
   with self.assertRaises(RuntimeError):w.read_current()
   with closing(sqlite3.connect(w.path,isolation_level=None)) as other:other.execute('DROP TABLE unexpected')
   self.assertEqual(w.read_current(),[b'A'*64,b'0'*64]);self.assertEqual(w.read_source(),[b'A'*64,b'B'*64])
   with closing(sqlite3.connect(w.path,isolation_level=None)) as other:other.execute('CREATE TABLE sqliteXunexpected(value BLOB)')
   with self.assertRaises(RuntimeError):w.read_current()
   with closing(sqlite3.connect(w.path,isolation_level=None)) as other:other.execute('DROP TABLE sqliteXunexpected')
   self.assertEqual(w.read_current(),[b'A'*64,b'0'*64])
   w.close()
