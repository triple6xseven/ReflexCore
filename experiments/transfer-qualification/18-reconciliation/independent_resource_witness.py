#!/usr/bin/env python3
"""Synthetic execution/receipt boundary: filesystem + SQLite vs one SQLite txn.
All data generated. Child self-exit models process interruption (not power loss).
No model, external files, live application, or production ACL involved.
"""
from __future__ import annotations
import hashlib,json,os,pathlib,sqlite3,stat,subprocess,sys,tempfile,unittest,uuid

PAYLOAD=hashlib.sha256(b"owned-fixture deterministic effect").digest()
EXPECTED=hashlib.sha256(PAYLOAD).hexdigest()
SCHEMA="""
CREATE TABLE reservation(
 id INTEGER PRIMARY KEY CHECK(id=1),
 token TEXT NOT NULL UNIQUE,
 state TEXT NOT NULL CHECK(state IN ('Reserved','Settled')),
 expected TEXT NOT NULL,
 file_dev INTEGER,
 file_ino INTEGER,
 receipt_owner TEXT,
 receipt_digest TEXT
);
CREATE TABLE artifact(
 id INTEGER PRIMARY KEY CHECK(id=1),
 owner TEXT NOT NULL,
 data BLOB NOT NULL
);
"""

def sha(data:bytes)->str:
    return hashlib.sha256(data).hexdigest()

def db_open(root:pathlib.Path)->sqlite3.Connection:
    conn=sqlite3.connect(root/"ledger.sqlite",isolation_level=None,timeout=2)
    conn.execute("PRAGMA busy_timeout=2000")
    conn.execute("PRAGMA synchronous=FULL")
    return conn

def fsync_dir(root:pathlib.Path):
    fd=os.open(root,os.O_RDONLY|os.O_DIRECTORY|os.O_NOFOLLOW)
    try:os.fsync(fd)
    finally:os.close(fd)

def init(root:pathlib.Path):
    root.mkdir(mode=0o700)
    conn=db_open(root)
    try:
        assert conn.execute("PRAGMA journal_mode=WAL").fetchone()[0]=="wal"
        conn.executescript(SCHEMA)
    finally:conn.close()
    fsync_dir(root)

def reserve(conn:sqlite3.Connection)->str:
    token=uuid.uuid4().hex
    conn.execute("BEGIN IMMEDIATE")
    conn.execute("INSERT INTO reservation(id,token,state,expected) VALUES(1,?,'Reserved',?)",(token,EXPECTED))
    conn.execute("COMMIT")
    return token

def publish(root:pathlib.Path,data:bytes):
    fd,temp=tempfile.mkstemp(prefix=".stage-",dir=root)
    try:
        with os.fdopen(fd,"wb") as file:
            file.write(data)
            file.flush()
            os.fsync(file.fileno())
        # Fresh generated output; refuse overwriting an existing object.
        os.link(temp,root/"artifact.bin",follow_symlinks=False)
        os.unlink(temp)
        fsync_dir(root)
    finally:
        if os.path.exists(temp):os.unlink(temp)

def read_file(root:pathlib.Path):
    try:
        fd=os.open(root/"artifact.bin",os.O_RDONLY|os.O_NOFOLLOW|os.O_NONBLOCK)
    except FileNotFoundError:
        return None
    with os.fdopen(fd,"rb") as f:
        first=os.fstat(f.fileno())
        if not stat.S_ISREG(first.st_mode) or first.st_nlink!=1:raise ValueError("not unique regular artifact")
        data=f.read(33)
        end=os.fstat(f.fileno())
    now=(root/"artifact.bin").lstat()
    def stamp(st):return st.st_dev,st.st_ino,st.st_size,st.st_mtime_ns,st.st_nlink
    if stamp(first)!=stamp(end) or stamp(end)!=stamp(now) or len(data)!=32:raise ValueError("unstable artifact")
    return {"dev":first.st_dev,"ino":first.st_ino,"sha":sha(data)}

def child_crash(wanted,phase):
    if wanted==phase:os._exit(73)

def dual_child(root:pathlib.Path,fault:str):
    c=db_open(root)
    token=reserve(c)
    child_crash(fault,"after-reserve")
    publish(root,PAYLOAD)
    child_crash(fault,"after-effect")
    proof=read_file(root)
    assert proof is not None and proof["sha"]==EXPECTED
    c.execute("BEGIN IMMEDIATE")
    change=c.execute("""UPDATE reservation SET state='Settled',
        file_dev=?,file_ino=?,receipt_owner=?,receipt_digest=?
        WHERE id=1 AND token=? AND state='Reserved'""",(proof["dev"],proof["ino"],token,proof["sha"],token))
    assert change.rowcount==1
    child_crash(fault,"before-commit")
    c.execute("COMMIT")
    child_crash(fault,"after-commit")
    c.close()

def atomic_child(root:pathlib.Path,fault:str):
    c=db_open(root)
    token=reserve(c)
    child_crash(fault,"after-reserve")
    # The effect itself is a row in the same SQLite resource as its receipt.
    c.execute("BEGIN IMMEDIATE")
    c.execute("INSERT INTO artifact VALUES(1,?,?)",(token,PAYLOAD))
    child_crash(fault,"after-artifact")
    if fault=="pause-after-artifact":
        print("uncommitted-artifact",flush=True)
        if sys.stdin.buffer.read(1)!=b"1":os._exit(73)
    observed=c.execute("SELECT owner,data FROM artifact WHERE id=1").fetchone()
    assert observed==(token,PAYLOAD)
    change=c.execute("""UPDATE reservation SET state='Settled',receipt_owner=?,receipt_digest=?
        WHERE id=1 AND token=? AND state='Reserved'""",(token,sha(observed[1]),token))
    assert change.rowcount==1
    child_crash(fault,"before-commit")
    c.execute("COMMIT")
    child_crash(fault,"after-commit")
    c.close()

def read_snapshot(root:pathlib.Path):
    c=db_open(root)
    try:
        c.execute("BEGIN")
        res=c.execute("""SELECT token,state,expected,file_dev,file_ino,receipt_owner,receipt_digest
                         FROM reservation WHERE id=1""").fetchone()
        art=c.execute("SELECT owner,data FROM artifact WHERE id=1").fetchone()
        mode=c.execute("PRAGMA journal_mode").fetchone()[0]
        sync=c.execute("PRAGMA synchronous").fetchone()[0]
        c.execute("COMMIT")
        assert res is not None
        return res,art,mode,sync
    finally:
        c.close()

def observe_dual(root:pathlib.Path):
    res,art,mode,sync=read_snapshot(root)
    token,state,want,dev,ino,owner,digest=res
    assert art is None
    seen=read_file(root)
    match=seen is not None and seen["sha"]==want
    # Deliberately wrong comparison method, never used to authorize an effect.
    naive="Verified" if match else "NoMatchingBytes"
    if state=="Reserved":
        actual="Unknown" # No committed ownership/effect receipt, irrespective of matching bytes.
    elif match and (dev,ino)==(seen["dev"],seen["ino"]) and owner==token and digest==want:
        actual="Verified"
    else:
        actual="Stale"
    return {"reservation":state,"matching_bytes":match,"naive_hash_only":naive,
            "receipt_status":actual,"observed_identity":seen,"receipt_identity":[dev,ino] if dev is not None else None,
            "wal":mode,"synchronous":sync,"replay_authorized":False}

def observe_atomic(root:pathlib.Path):
    res,art,mode,sync=read_snapshot(root)
    token,state,want,dev,ino,owner,digest=res
    match=art is not None and sha(art[1])==want
    if state=="Reserved" and art is None and owner is None and digest is None:
        actual="NoCommittedEffect"  # Not an authorization to automatically replay.
    elif state=="Settled" and match and art[0]==token==owner and digest==want:
        actual="Verified"
    else:
        actual="Inconsistent"
    return {"reservation":state,"artifact_row_present":art is not None,
            "matching_bytes":match,"receipt_owner_matches":owner==token,
            "artifact_owner_matches":art is not None and art[0]==token,
            "receipt_status":actual,"wal":mode,"synchronous":sync,"replay_authorized":False}

def invoke(root,kind,fault):
    cmd=[sys.executable,str(pathlib.Path(__file__).absolute()),"--child",kind,str(root),fault]
    outcome=subprocess.run(cmd,capture_output=True,text=True,timeout=5)
    want=0 if fault=="none" else 73
    assert outcome.returncode==want,(outcome.returncode,outcome.stdout,outcome.stderr)
    return outcome.returncode

def replace_with_same_bytes(root):
    p=root/"artifact.bin"
    before=read_file(root)
    p.rename(root/"original-retained.bin")
    publish(root,PAYLOAD)
    after=read_file(root)
    assert before["sha"]==after["sha"]==EXPECTED
    assert (before["dev"],before["ino"])!=(after["dev"],after["ino"])
    assert (root/"original-retained.bin").read_bytes()==PAYLOAD
    return before,after

def report(case,**value):
    print(json.dumps({"case":case,**value},sort_keys=True),flush=True)

class Witness(unittest.TestCase):
    def setUp(self):
        self.home=tempfile.TemporaryDirectory(prefix="dual-resource-witness-")
        self.base=pathlib.Path(self.home.name)
    def tearDown(self):
        self.home.cleanup()
    def root(self,name):
        root=self.base/name
        init(root)
        return root
    def test_dual_pending_same_bytes_substitution_cannot_bind_owner(self):
        root=self.root("dual-pending")
        rc=invoke(root,"dual","after-effect")
        original=observe_dual(root)
        ledger_before=read_snapshot(root)[0]
        before,after=replace_with_same_bytes(root)
        replaced=observe_dual(root)
        self.assertEqual(ledger_before,read_snapshot(root)[0])
        self.assertEqual(original["receipt_status"],"Unknown")
        self.assertEqual(replaced["receipt_status"],"Unknown")
        self.assertEqual(original["naive_hash_only"],"Verified")
        self.assertEqual(replaced["naive_hash_only"],"Verified")
        self.assertEqual(before["sha"],after["sha"])
        self.assertNotEqual(before["ino"],after["ino"])
        self.assertIsNone(original["receipt_identity"])
        self.assertIsNone(replaced["receipt_identity"])
        self.assertFalse(replaced["replay_authorized"])
        report("dual_pending_same_bytes",exit_code=rc,original=original,substituted=replaced,
               ledger_unchanged=True,original_inode_retained=True,
               oracle="first file was published by reserved executor; current identical bytes are a different physical object")
    def test_dual_matching_bytes_even_without_original_effect(self):
        root=self.root("dual-before-effect")
        rc=invoke(root,"dual","after-reserve")
        absent=observe_dual(root)
        self.assertFalse(absent["matching_bytes"])
        self.assertFalse((root/"artifact.bin").exists())
        # Independent generated-file producer, not the reserved effect runner.
        publish(root,PAYLOAD)
        independent=observe_dual(root)
        self.assertEqual(independent["receipt_status"],"Unknown")
        self.assertEqual(independent["naive_hash_only"],"Verified")
        self.assertIsNone(independent["receipt_identity"])
        report("dual_foreign_matching_bytes",exit_code=rc,before=absent,after=independent,
               oracle="reserved executor exited before any file effect; independent producer then published same bytes")
    def test_dual_receipt_commit_crash_leaves_matching_file_unsettled(self):
        root=self.root("dual-before-receipt-commit")
        rc=invoke(root,"dual","before-commit")
        result=observe_dual(root)
        self.assertEqual(result["reservation"],"Reserved")
        self.assertTrue(result["matching_bytes"])
        self.assertEqual(result["receipt_status"],"Unknown")
        report("dual_receipt_transaction_does_not_atomize_file",exit_code=rc,result=result)
    def test_dual_proven_settlement_and_same_bytes_substitution_negative(self):
        root=self.root("dual-settled")
        rc=invoke(root,"dual","after-commit")
        good=observe_dual(root)
        self.assertEqual(good["receipt_status"],"Verified")
        before,after=replace_with_same_bytes(root)
        stale=observe_dual(root)
        self.assertEqual(stale["naive_hash_only"],"Verified")
        self.assertEqual(stale["receipt_status"],"Stale")
        self.assertEqual(good["receipt_identity"],stale["receipt_identity"])
        self.assertNotEqual(before["ino"],after["ino"])
        report("dual_settled_identity_negative",exit_code=rc,before=good,after=stale)
    def test_atomic_before_commit_self_exit_rolls_back_both_rows(self):
        for fault in ("after-reserve","after-artifact","before-commit"):
            with self.subTest(fault=fault):
                root=self.root("atomic-"+fault)
                rc=invoke(root,"atomic",fault)
                result=observe_atomic(root)
                self.assertEqual(result["receipt_status"],"NoCommittedEffect")
                self.assertEqual(result["reservation"],"Reserved")
                self.assertFalse(result["artifact_row_present"])
                self.assertFalse(result["replay_authorized"])
                report("atomic_rollback",fault=fault,exit_code=rc,result=result)
    def test_atomic_commit_self_exit_committed_both_rows(self):
        root=self.root("atomic-committed")
        rc=invoke(root,"atomic","after-commit")
        result=observe_atomic(root)
        self.assertEqual(result["receipt_status"],"Verified")
        self.assertTrue(result["artifact_row_present"])
        self.assertTrue(result["receipt_owner_matches"])
        self.assertTrue(result["matching_bytes"])
        report("atomic_commit",exit_code=rc,result=result)
    def test_atomic_same_bytes_foreign_owner_is_inconsistent(self):
        root=self.root("atomic-owner")
        invoke(root,"atomic","none")
        good=observe_atomic(root)
        self.assertEqual(good["receipt_status"],"Verified")
        # Partial malformed-row injection, not a fully recomputed trusted database.
        c=db_open(root)
        try:c.execute("UPDATE artifact SET owner=? WHERE id=1",("unrelated synthetic owner",))
        finally:c.close()
        bad=observe_atomic(root)
        self.assertTrue(bad["matching_bytes"])
        self.assertEqual(bad["receipt_status"],"Inconsistent")
        self.assertTrue(bad["receipt_owner_matches"])
        self.assertFalse(bad["artifact_owner_matches"])
        report("atomic_same_bytes_wrong_owner",before=good,after=bad)
    def test_atomic_independent_reader_during_effect_transaction(self):
        root=self.root("atomic-barrier")
        cmd=[sys.executable,str(pathlib.Path(__file__).absolute()),"--child","atomic",str(root),"pause-after-artifact"]
        p=subprocess.Popen(cmd,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
        try:
            self.assertEqual(p.stdout.readline(),b"uncommitted-artifact\n")
            during=observe_atomic(root)
            self.assertEqual(during["receipt_status"],"NoCommittedEffect")
            self.assertFalse(during["artifact_row_present"])
        finally:
            # Release cooperating child; never terminate/kill a process.
            remaining,error=p.communicate(b"1",timeout=5)
        self.assertEqual(p.returncode,0,error.decode())
        after=observe_atomic(root)
        self.assertEqual(after["receipt_status"],"Verified")
        self.assertTrue(after["artifact_row_present"])
        report("atomic_reader_snapshot",during=during,after=after)
if __name__=="__main__":
    if len(sys.argv)>1 and sys.argv[1]=="--child":
        _,_,kind,path,fault=sys.argv
        root=pathlib.Path(path)
        {"dual":dual_child,"atomic":atomic_child}[kind](root,fault)
    else:
        unittest.main(verbosity=2)
