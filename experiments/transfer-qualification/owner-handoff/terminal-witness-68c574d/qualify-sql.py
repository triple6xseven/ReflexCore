"""Independent actual-SQL extraction witness; lifecycle model, not native Rust test."""
import hashlib, os, re, sqlite3, subprocess, sys, tempfile, unittest
from contextlib import contextmanager
from pathlib import Path

HERE=Path(__file__).parent
CANDIDATE=Path(os.environ['REFLEX_SOURCE_CANDIDATE']).read_bytes()
BASE=Path(os.environ['REFLEX_SOURCE_BASE']).read_bytes()
TEXT=CANDIDATE.decode('utf-8')

def git_blob(data):
    return hashlib.sha1(f'blob {len(data)}\0'.encode()+data).hexdigest()

def const(data,name):
    return re.search(rb'const '+name.encode()+rb': &str = "(.*?)";',data,re.S)[1]

def statement(prefix):
    candidates=[s for s in re.findall(r'"((?:[^"\\]|\\.)*)"', TEXT) if s.startswith(prefix)]
    if len(candidates)!=1:
        raise ValueError(f'{prefix}: expected one actual SQL statement, got {len(candidates)}')
    return candidates[0]

V1=const(CANDIDATE,'DDL').decode(); TERMINAL=const(CANDIDATE,'TERMINAL_DDL').decode(); TRIGGER=const(CANDIDATE,'TERMINAL_PRUNE').decode()
SQL_CHECK_V1=statement("SELECT sql FROM sqlite_schema WHERE name='skill_experience_v1'")
SQL_CHECK_TERM=statement('SELECT type,sql FROM sqlite_schema WHERE name=?1')
SQL_INTERRUPT=statement("UPDATE skill_experience_v1 SET execution='interrupted'")
SQL_BEGIN=statement('INSERT INTO skill_experience_v1')
SQL_PRIOR_WITNESS=statement('SELECT EXISTS(SELECT 1 FROM skill_terminal_v1')
SQL_PRUNE=statement('DELETE FROM skill_experience_v1 WHERE rowid IN (')
SQL_FINISH=statement('UPDATE skill_experience_v1 SET execution=?2')
SQL_PRIOR=statement('SELECT execution,effect,readback_us FROM skill_experience_v1')
SQL_SAVED=statement('SELECT outcome FROM skill_terminal_v1 WHERE run=?1')
SQL_WITNESS=statement('INSERT INTO skill_terminal_v1(run,outcome)')
SQL_TRUSTED=statement('PRAGMA trusted_schema=OFF;')
SQL_SYNC=statement('PRAGMA synchronous=FULL;')
RETAIN=int(re.search(r'const RETAIN: usize = (\d+);',TEXT)[1])
P='skill_experience_v1'; C='skill_terminal_v1'; TR='skill_terminal_v1_prune'
SUCCESS=('completed','verified_match',7); FAILURE=('failed','verified_mismatch',None)
UNKNOWN=('failed','unknown',None); CANCEL=('cancelled','unknown',None)

@contextmanager
def imm(db):
    db.execute('BEGIN IMMEDIATE')
    try:
        yield; db.execute('COMMIT')
    except BaseException:
        if db.in_transaction: db.execute('ROLLBACK')
        raise

def connect(path,readonly=False,foreign_keys=1):
    if readonly: db=sqlite3.connect(path.as_uri()+'?mode=ro',uri=True,isolation_level=None)
    else: db=sqlite3.connect(path,isolation_level=None)
    db.executescript(SQL_TRUSTED)
    if not readonly: db.execute(SQL_SYNC)
    # Default mirrors candidate; explicitly turn off for downgrade fixture.
    db.execute('PRAGMA foreign_keys=' + str(foreign_keys))
    return db

def check_v1(db):
    x=db.execute(SQL_CHECK_V1).fetchone()
    if x is None: return False
    if x==(V1,): return True
    raise ValueError('Incompatible experience table')

def check_terminal(db):
    table=db.execute(SQL_CHECK_TERM,(C,)).fetchone()
    trigger=db.execute(SQL_CHECK_TERM,(TR,)).fetchone()
    if (table,trigger)==(None,None): return False
    if (table,trigger)==(('table',TERMINAL),('trigger',TRIGGER)): return True
    raise ValueError('Incompatible terminal witness schema')

def read_open(db):
    if not check_v1(db): return False
    check_terminal(db); return True

def write_open(db,crash=None):
    with imm(db):
        if not check_v1(db): db.execute(V1)
        if not check_terminal(db):
            db.execute(TERMINAL)
            if crash=='migration': os._exit(93)
            db.execute(TRIGGER)

def run(i): return f'{i:056x}'

def begin(db,key,legacy=False):
    with imm(db):
        db.execute(SQL_INTERRUPT)
        if not legacy and check_terminal(db) and db.execute(SQL_PRIOR_WITNESS,(key,)).fetchone()[0]:
            raise ValueError('Terminal witness already exists for new run')
        db.execute(SQL_BEGIN,(key,'{}','0'*64,'1'*64,None))
        db.execute(SQL_PRUNE,(RETAIN,))

def recover(db):
    with imm(db): return db.execute(SQL_INTERRUPT).rowcount

def finish(db,key,parent,outcome,crash=None):
    if outcome is not None and (outcome,*parent[:2]) not in (('T','completed','verified_match'),('F','failed','verified_mismatch'),('U','failed','unknown')):
        raise ValueError('Inconsistent terminal witness')
    with imm(db):
        count=db.execute(SQL_FINISH,(key,*parent)).rowcount
        if crash=='parent': os._exit(91)
        if count==0:
            if db.execute(SQL_PRIOR,(key,)).fetchone()!=parent:
                raise ValueError('No matching pending or terminal experience')
            found=db.execute(SQL_SAVED,(key,)).fetchone()
            if (None if found is None else found[0])!=outcome: raise ValueError('No matching terminal witness')
        elif outcome is not None: db.execute(SQL_WITNESS,(key,outcome))
        if crash=='child': os._exit(92)

def lookup(db,key):
    parent=db.execute(SQL_PRIOR,(key,)).fetchone()
    terminal=db.execute(SQL_SAVED,(key,)).fetchone() if check_terminal(db) else None
    return parent,terminal

class Witness(unittest.TestCase):
    def setUp(self):
        self.tmp=tempfile.TemporaryDirectory(); self.path=Path(self.tmp.name)/'owned.sqlite'
        self.db=connect(self.path); self.db.execute(V1)
    def tearDown(self): self.db.close(); self.tmp.cleanup()
    def test_exact_v1_and_old_history_read_only(self):
        self.assertEqual(git_blob(BASE),'9f2ac732636c038e9b9b1c8e6a57274091d1fae8')
        self.assertEqual(const(CANDIDATE,'DDL'),const(BASE,'DDL'))
        for i,parent in enumerate((SUCCESS,FAILURE,UNKNOWN,CANCEL),1):
            begin(self.db,run(i)); self.db.execute(SQL_FINISH,(run(i),*parent))
        old_bytes=hashlib.sha256(self.path.read_bytes()).digest()
        ro=connect(self.path,readonly=True)
        try: self.assertTrue(read_open(ro)); self.assertFalse(check_terminal(ro))
        finally: ro.close()
        self.assertEqual(hashlib.sha256(self.path.read_bytes()).digest(),old_bytes)
        write_open(self.db); self.assertTrue(check_terminal(self.db)); self.assertEqual(self.db.execute(SQL_CHECK_V1).fetchone(),(V1,))
        for i,parent in enumerate((SUCCESS,FAILURE,UNKNOWN,CANCEL),1):
            self.assertEqual(lookup(self.db,run(i)),(parent,None))
            finish(self.db,run(i),parent,None)
        for i,parent,outcome in ((1,SUCCESS,'T'),(2,FAILURE,'F'),(3,UNKNOWN,'U')):
            with self.assertRaises(ValueError): finish(self.db,run(i),parent,outcome)
        self.assertEqual(self.db.execute(f'SELECT count(*) FROM {C}').fetchone()[0],0)
    def test_t_f_u_not_observed_and_cancel(self):
        write_open(self.db)
        for i,(parent,outcome) in enumerate(((SUCCESS,'T'),(FAILURE,'F'),(UNKNOWN,'U'),(UNKNOWN,None),(CANCEL,None)),1):
            begin(self.db,run(i)); self.assertEqual(lookup(self.db,run(i)),(('running','unknown',None),None))
            finish(self.db,run(i),parent,outcome)
            self.assertEqual(lookup(self.db,run(i)),(parent,None if outcome is None else (outcome,)))
        self.assertEqual(self.db.execute(f'SELECT count(*) FROM {C}').fetchone()[0],3)
    def test_conflict_idempotent_and_wrong_mapping(self):
        write_open(self.db); begin(self.db,run(1)); finish(self.db,run(1),UNKNOWN,'U'); finish(self.db,run(1),UNKNOWN,'U')
        for parent,outcome in ((UNKNOWN,None),(FAILURE,'F'),(SUCCESS,'T'),(CANCEL,'U')):
            with self.assertRaises(ValueError): finish(self.db,run(1),parent,outcome)
        self.assertEqual(lookup(self.db,run(1)),(UNKNOWN,('U',)))
        begin(self.db,run(2))
        with self.assertRaises(ValueError): begin(self.db,run(1))
        self.assertEqual(lookup(self.db,run(2)),(('running','unknown',None),None))
        for wrong in ('F','T','not-a-tag'):
            with self.assertRaises(ValueError): finish(self.db,run(2),UNKNOWN,wrong)
        self.assertEqual(lookup(self.db,run(2)),(('running','unknown',None),None))
    def test_interrupted_no_label_or_late_replay(self):
        write_open(self.db); begin(self.db,run(1)); self.assertEqual(recover(self.db),1); self.assertEqual(recover(self.db),0)
        self.assertEqual(lookup(self.db,run(1)),(('interrupted','unknown',None),None))
        with self.assertRaises(ValueError): finish(self.db,run(1),SUCCESS,'T')
        self.assertEqual(lookup(self.db,run(1)),(('interrupted','unknown',None),None))
        begin(self.db,run(2)); begin(self.db,run(3))
        self.assertEqual(lookup(self.db,run(2)),(('interrupted','unknown',None),None))
    def test_downgrade_fk_off_and_reuse(self):
        write_open(self.db); begin(self.db,run(0)); finish(self.db,run(0),SUCCESS,'T')
        old=connect(self.path,foreign_keys=0)
        try:
            for i in range(1,RETAIN+1): begin(old,run(i),legacy=True)
            self.assertEqual(old.execute(f'SELECT count(*) FROM {P}').fetchone()[0],RETAIN)
            self.assertEqual(old.execute(f'SELECT count(*) FROM {C}').fetchone()[0],0)
            self.assertEqual(lookup(old,run(0)),(None,None))
            with self.assertRaises(ValueError): finish(self.db,run(0),SUCCESS,'T')
            begin(old,run(0),legacy=True); old.execute(SQL_FINISH,(run(0),*SUCCESS))
            self.assertEqual(lookup(old,run(0)),(SUCCESS,None))
        finally: old.close()
    def test_new_retention_fk_on(self):
        db=connect(self.path,foreign_keys=1)
        try:
            write_open(db)
            for i in range(RETAIN+1): begin(db,run(i)); finish(db,run(i),SUCCESS,'T')
            self.assertEqual(db.execute(f'SELECT count(*) FROM {P}').fetchone()[0],RETAIN)
            self.assertEqual(db.execute(f'SELECT count(*) FROM {C}').fetchone()[0],RETAIN)
            self.assertEqual(lookup(db,run(0)),(None,None)); self.assertEqual(db.execute('PRAGMA foreign_key_check').fetchall(),[])
        finally: db.close()
    def test_crash_after_each_write(self):
        write_open(self.db)
        for i,phase,rc in [(1,'parent',91),(2,'child',92)]:
            begin(self.db,run(i))
            p=subprocess.run([sys.executable,__file__,'--crash',str(self.path),run(i),phase])
            self.assertEqual(p.returncode,rc)
            self.assertEqual(lookup(self.db,run(i)),(('running','unknown',None),None))
            recover(self.db); self.assertEqual(lookup(self.db,run(i)),(('interrupted','unknown',None),None))
    def test_migration_crash_atomic(self):
        begin(self.db,run(1)); self.db.execute(SQL_FINISH,(run(1),*SUCCESS))
        p=subprocess.run([sys.executable,__file__,'--crash',str(self.path),run(1),'migration'])
        self.assertEqual(p.returncode,93); self.assertFalse(check_terminal(self.db)); self.assertTrue(check_v1(self.db))
        write_open(self.db); self.assertEqual(lookup(self.db,run(1)),(SUCCESS,None))
    def test_wrong_table_or_trigger_and_values(self):
        write_open(self.db); begin(self.db,run(1))
        for wrong in (None,'false','X',1):
            with self.assertRaises(sqlite3.IntegrityError): self.db.execute(SQL_WITNESS,(run(1),wrong))
        self.db.execute(f'DROP TRIGGER {TR}')
        with self.assertRaises(ValueError): check_terminal(self.db)
        with self.assertRaises(ValueError): write_open(self.db)
        self.db.execute(f'CREATE TRIGGER {TR} AFTER DELETE ON {P} BEGIN SELECT 1; END')
        with self.assertRaises(ValueError): read_open(self.db)
        self.db.execute(f'DROP TRIGGER {TR}'); self.db.execute(f'DROP TABLE {C}'); self.db.execute(f'CREATE TABLE {C} (run TEXT,outcome TEXT)'); self.db.execute(TRIGGER)
        with self.assertRaises(ValueError): write_open(self.db)
    def test_wrong_kind_view_rejected(self):
        self.db.execute(f'CREATE VIEW {C} AS SELECT run,effect AS outcome FROM {P}')
        with self.assertRaises(ValueError): read_open(self.db)
        with self.assertRaises(ValueError): write_open(self.db)
    def test_conflicting_preexisting_sidecar_rolls_back_finish(self):
        write_open(self.db); begin(self.db,run(1)); self.db.execute(SQL_WITNESS,(run(1),'F'))
        with self.assertRaises(sqlite3.IntegrityError): finish(self.db,run(1),SUCCESS,'T')
        self.assertEqual(lookup(self.db,run(1)),(('running','unknown',None),('F',)))

    def test_external_orphan_cannot_attach_to_new_run(self):
        write_open(self.db)
        with self.assertRaises(sqlite3.IntegrityError):
            self.db.execute(SQL_WITNESS,(run(9),'T'))
        old=connect(self.path,foreign_keys=0)
        try:
            old.execute(SQL_WITNESS,(run(9),'F'))
            self.assertTrue(old.execute('PRAGMA foreign_key_check').fetchall())
        finally: old.close()
        with self.assertRaises(ValueError): begin(self.db,run(9))
        self.assertEqual(lookup(self.db,run(9)),(None,('F',)))

if __name__=='__main__':
    if len(sys.argv)>1 and sys.argv[1]=='--crash':
        db=connect(Path(sys.argv[2])); phase=sys.argv[4]
        if phase=='migration': write_open(db,phase)
        else: finish(db,sys.argv[3],SUCCESS,'T',phase)
        sys.exit(1)
    print('candidate sha256',hashlib.sha256(CANDIDATE).hexdigest(), 'git blob', git_blob(CANDIDATE))
    print('baseline git blob',git_blob(BASE),'v1 literal byte-equal',const(BASE,'DDL')==const(CANDIDATE,'DDL'))
    res=unittest.TextTestRunner(verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Witness))
    sys.exit(0 if res.wasSuccessful() else 1)
