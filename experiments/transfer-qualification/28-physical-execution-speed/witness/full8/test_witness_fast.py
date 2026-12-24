"""Fresh read snapshots, malformed boundaries and exact independent evidence."""
import hashlib
import itertools
import os
from pathlib import Path
import sqlite3
import tempfile
import unittest
from unittest.mock import patch
import witness_fast as fast
from fixtures import setup,cohort

class WitnessControls(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.s,cls.e,cls.session,cls.old,cls.new=setup(os.environ["STUDIES"])
        cls.cases=cohort(cls.s)

    def test_all_subset_orders_and_distinct_prior_current_payloads(self):
        for engine in ("sqlite","file"):
            c=next(c for c in self.cases if c['engine']==engine)
            for prior in (False,True):
                temp,w=self.e.materialize(c,old=prior)
                root=Path(temp.name)
                try:
                    for mask in range(256):
                        ids=[i for i in range(8) if mask>>i&1]
                        for view in (ids,ids[::-1]):
                            got=self.new.pairs(root,engine,view)
                            self.assertEqual(got,self.old.pairs(root,engine,view))
                            self.assertEqual(got,[(c['expected'][i],c['prior' if prior else 'initial'][i]) for i in view])
                finally:w.close();temp.cleanup()

    def malformed(self,root,outputs,src=None):
        db=sqlite3.connect(root/"source.sqlite3")
        try:
            db.execute("CREATE TABLE immutable_source(record_id INTEGER,payload BLOB)")
            db.execute("CREATE TABLE current_output(record_id INTEGER,payload BLOB)")
            db.executemany("INSERT INTO immutable_source VALUES(?,?)",[(i,bytes([i])*64) for i in range(8)] if src is None else src)
            db.executemany("INSERT INTO current_output VALUES(?,?)",outputs)
            db.commit()
        finally:db.close()

    def test_missing_and_malformed_selected_payloads_fail_both(self):
        for wrong in (None,"x"*64,b'x'*63,b'x'*65,4):
            with tempfile.TemporaryDirectory() as d:
                root=Path(d);self.malformed(root,[(i,wrong if i==1 else b'a'*64) for i in range(8)])
                for arm in (self.old,self.new):
                    self.assertRaises(ValueError,arm.pairs,root,'sqlite',[1,0])
                    self.assertRaises(ValueError,arm.pairs,root,'sqlite',range(8))
        with tempfile.TemporaryDirectory() as d:
            root=Path(d);self.malformed(root,[(0,b'a'*64)])
            for arm in (self.old,self.new):
                self.assertRaises(ValueError,arm.pairs,root,'sqlite',[0,1])
                self.assertRaises(ValueError,arm.pairs,root,'sqlite',range(8))

    def test_unselected_corruption_is_never_used(self):
        with tempfile.TemporaryDirectory() as d:
            root=Path(d);self.malformed(root,[(0,b'a'*64),(1,b'b'*64),(2,None),(99,b'x'*4096)])
            for arm in (self.old,self.new):
                self.assertEqual(arm.pairs(root,'sqlite',[1,0]),[(b'\1'*64,b'b'*64),(b'\0'*64,b'a'*64)])
                self.assertRaises(ValueError,arm.pairs,root,'sqlite',[0,2])
        with tempfile.TemporaryDirectory() as d:
            root=Path(d)
            self.malformed(root,[(i,b'a'*64) for i in range(8)]+[(99,b'x'*4096)],
                           src=[(i,bytes([i])*64) for i in range(8)]+[(99,None)])
            expected=[(bytes([i])*64,b'a'*64) for i in range(8)]
            self.assertEqual(self.old.pairs(root,'sqlite',range(8)),expected)
            self.assertEqual(self.new.pairs(root,'sqlite',range(8)),expected)

    def test_ambiguous_malformed_join_is_rejected(self):
        with tempfile.TemporaryDirectory() as d:
            root=Path(d);self.malformed(root,[(i,b'a'*64) for i in range(8)]+[(0,b'z'*64)])
            # Not a legal generated schema, but demonstrates the exact
            # old fetchone ambiguity and the candidate fail-closed behavior.
            self.assertEqual(len(self.old.pairs(root,"sqlite",range(8))),8)
            self.assertRaises(ValueError,self.new.pairs,root,'sqlite',range(8))
        with tempfile.TemporaryDirectory() as d:
            root=Path(d);self.malformed(root,[(i,b'a'*64) for i in range(8)],src=[(i,b'1'*64) for i in range(1,8)]+[(1,b'2'*64)])
            self.assertRaises(ValueError,self.new.pairs,root,'sqlite',range(8))

    def test_file_fallback_limits_and_odd_index_requests(self):
        c=next(c for c in self.cases if c['engine']=='file')
        temp,w=self.e.materialize(c)
        root=Path(temp.name)
        try:
            self.assertEqual(self.new.pairs(root,'file',[2,1,2]),self.old.pairs(root,'file',[2,1,2]))
            for wrong in (b'a'*63,b'a'*65):
                (root/"output-01.bin").write_bytes(wrong)
                for arm in (self.old,self.new):
                    self.assertRaises(ValueError,arm.pairs,root,'file',[1])
        finally:w.close();temp.cleanup()

    def test_sql_duplicate_and_lazy_index_fallback(self):
        c=next(c for c in self.cases if c['engine']=='sqlite')
        temp,w=self.e.materialize(c);root=Path(temp.name)
        try:
            for ids in ((1,0,1),(True,0),(7,),(),range(8)):
                self.assertEqual(self.old.pairs(root,'sqlite',ids),self.new.pairs(root,'sqlite',ids))
            self.assertEqual(self.old.pairs(root,'sqlite',iter((7,0))),self.new.pairs(root,'sqlite',iter((7,0))))
        finally:w.close();temp.cleanup()

    def test_readonly_connection_and_statements_per_phase(self):
        c=next(c for c in self.cases if c['engine']=='sqlite')
        temp,w=self.e.materialize(c);root=Path(temp.name)
        real=sqlite3.connect
        try:
            for arm,wanted in ((self.old,18),(self.new,4)):
                logs=[];closed=[]
                def connect(*a,**kw):
                    self.assertTrue(a[0].endswith('?mode=ro'));self.assertTrue(kw['uri'])
                    conn=real(*a,**kw);events=[];logs.append(events)
                    class Reader:
                        def execute(self,sql,*params):
                            events.append((sql,params))
                            return conn.execute(sql,*params)
                        def close(self):conn.close();closed.append(True)
                    return Reader()
                with patch.object(sqlite3,"connect",connect):
                    for ids in (range(8),(7,1),range(8)):
                        arm.pairs(root,'sqlite',ids)
                self.assertEqual(len(logs),3);self.assertEqual(closed,[True]*3)
                for events in logs:self.assertEqual(events[0],("BEGIN",()))
                self.assertEqual(sum(sum(sql.startswith("SELECT") for sql,_ in log) for log in logs),wanted)
        finally:w.close();temp.cleanup()

    def test_still_fresh_after_mutation_and_single_snapshot(self):
        for arm in (self.old,self.new):
            with tempfile.TemporaryDirectory() as d:
                root=Path(d);self.malformed(root,[(i,b'a'*64) for i in range(8)])
                writer=sqlite3.connect(root/'source.sqlite3',isolation_level=None)
                writer.execute('PRAGMA journal_mode=WAL')
                real=sqlite3.connect;mutated=[];closed=[]
                def connect(*a,**kw):
                    conn=real(*a,**kw)
                    class Reader:
                        def execute(self,sql,*args):
                            cursor=conn.execute(sql,*args)
                            if sql.startswith("SELECT") and not mutated:
                                writer.execute("UPDATE current_output SET payload=?",(b'b'*64,));mutated.append(True)
                            return cursor
                        def close(self):conn.close();closed.append(True)
                    return Reader()
                try:
                    with patch.object(sqlite3,"connect",connect):
                        before=arm.pairs(root,'sqlite',range(8))
                        after=arm.pairs(root,'sqlite',range(8))
                    self.assertEqual([x[1] for x in before],[b'a'*64]*8)
                    self.assertEqual([x[1] for x in after],[b'b'*64]*8)
                    self.assertEqual(closed,[True,True])
                finally:writer.close()

    def test_physical_receipts_faults_all_orders(self):
        # Repeated actual complete sessions on owned inputs; no training.
        for engine in ('file','sqlite'):
            for fault in ('none','unknown','revoked','blocked'):
                c=next(x for x in self.cases if x['engine']==engine and x['fault']==fault)
                for order in self.e.ORDERS:
                    for mode in ('stale','reuse','reread'):
                        out=[]
                        for arm in (self.old,self.new):
                            out.append(self.session.run(self.e,arm,c,tuple(c['old']),lambda _:order,mode))
                        self.assertEqual(*out)

    def test_failure_after_fresh_source_bytes_is_not_cached(self):
        c=next(c for c in self.cases if c['engine']=='sqlite')
        temp,w=self.e.materialize(c);root=Path(temp.name)
        try:
            self.new.pairs(root,'sqlite',range(8))
            writer=sqlite3.connect(root/'source.sqlite3')
            try:
                writer.execute('DELETE FROM current_output WHERE record_id=0');writer.commit()
            finally:writer.close()
            self.assertRaises(ValueError,self.new.pairs,root,'sqlite',range(8))
        finally:w.close();temp.cleanup()

    def test_unqualified_source_refused(self):
        import types
        self.assertRaises(ValueError,fast.bind,types.SimpleNamespace(__file__=__file__))

if __name__=="__main__":unittest.main()
