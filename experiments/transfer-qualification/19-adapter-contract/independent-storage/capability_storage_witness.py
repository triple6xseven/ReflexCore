#!/usr/bin/env python3
"""Independent synthetic capability gate with real SQLite and file storage.
No production authorization, model, UI, or external effects.
"""
from __future__ import annotations
from dataclasses import dataclass,replace,asdict
import hashlib,json,os,pathlib,sqlite3,tempfile,unittest,uuid

SOURCE=hashlib.sha256(b"generated owned source fixture").digest()
ACTION="generate_owned_copy"
READ_ACTION="inspect_owned_source"
SCOPE="fixture:source->derived"
READ="read_source";WRITE="write_owned_output";VERIFY="verify_exact";ATOMIC="atomic_effect_receipt"
REQUIRES={ACTION:frozenset({READ,WRITE,VERIFY,ATOMIC}),READ_ACTION:frozenset({READ,VERIFY})}
SPECS={
 "sqlite_transactional":frozenset({READ,WRITE,VERIFY,ATOMIC}),
 "sqlite_unqualified":frozenset({READ,WRITE,VERIFY}),
 "sqlite_read_only":frozenset({READ,VERIFY}),
 "external_file_journal":frozenset({READ,WRITE,VERIFY}),
}

def sha(data:bytes)->str:return hashlib.sha256(data).hexdigest()
def canonical(value)->bytes:return json.dumps(value,sort_keys=True,separators=(",",":")).encode()
def derive(source:bytes)->bytes:return hashlib.sha256(b"generated-copy-v1\0"+source).digest()

class Refused(Exception):pass

@dataclass(frozen=True)
class Descriptor:
 kind:str
 version:int
 caps:tuple[str,...]
 effect_domain:tuple
 receipt_domain:tuple
 def key(self)->str:return sha(canonical(asdict(self)))
 def valid(self)->bool:
    return self.kind in SPECS and frozenset(self.caps)==SPECS[self.kind] and len(self.caps)==len(set(self.caps)) and (
      ATOMIC not in self.caps or (self.effect_domain==self.receipt_domain and self.effect_domain[0]=="sqlite")
    )

@dataclass(frozen=True)
class SourceProof:
 identity:tuple
 digest:str

@dataclass(frozen=True)
class Plan:
 action:str
 scope:str
 contract_key:str
 grant_epoch:int
 source:SourceProof
 expected_digest:str|None

def file_id(path:pathlib.Path)->tuple:
 s=path.stat()
 return (int(s.st_dev),int(s.st_ino))

def db_connect(path:pathlib.Path,ro=False):
 if ro:c=sqlite3.connect(path.as_uri()+"?mode=ro",uri=True,isolation_level=None,timeout=2)
 else:c=sqlite3.connect(path,isolation_level=None,timeout=2)
 c.execute("PRAGMA busy_timeout=2000")
 c.execute("PRAGMA synchronous=FULL")
 return c

def fsync_dir(root):
 fd=os.open(root,os.O_RDONLY|os.O_DIRECTORY|os.O_NOFOLLOW)
 try:os.fsync(fd)
 finally:os.close(fd)

def publish(root:pathlib.Path,name:str,data:bytes):
 fd,temp=tempfile.mkstemp(prefix=".stage-",dir=root)
 try:
    with os.fdopen(fd,"wb") as file:
      file.write(data);file.flush();os.fsync(file.fileno())
    os.link(temp,root/name,follow_symlinks=False)
    os.unlink(temp);fsync_dir(root)
 finally:
    if os.path.exists(temp):os.unlink(temp)

def init_db(path:pathlib.Path):
 c=db_connect(path)
 try:
    c.execute("PRAGMA journal_mode=WAL")
    c.executescript("""
      CREATE TABLE source(id INTEGER PRIMARY KEY CHECK(id=1), incarnation TEXT NOT NULL, data BLOB NOT NULL);
      CREATE TABLE grant_state(id INTEGER PRIMARY KEY CHECK(id=1), scope TEXT NOT NULL, epoch INTEGER NOT NULL,
        allow_read INTEGER NOT NULL CHECK(allow_read IN (0,1)), allow_write INTEGER NOT NULL CHECK(allow_write IN (0,1)));
      CREATE TABLE derived(id INTEGER PRIMARY KEY CHECK(id=1), owner TEXT NOT NULL, data BLOB NOT NULL);
      CREATE TABLE receipt(id INTEGER PRIMARY KEY CHECK(id=1), owner TEXT NOT NULL, scope TEXT NOT NULL, grant_epoch INTEGER NOT NULL,
        source_identity TEXT NOT NULL, source_digest TEXT NOT NULL, result_digest TEXT NOT NULL, contract_key TEXT NOT NULL);
    """)
    c.execute("INSERT INTO source VALUES(1,?,?)",(uuid.uuid4().hex,SOURCE))
    c.execute("INSERT INTO grant_state VALUES(1,?,1,1,1)",(SCOPE,))
 finally:c.close()

class Adapter:
    def __init__(self,root:pathlib.Path):
       self.root=root
       self.db=root/"state.sqlite"
    def descriptor(self):raise NotImplementedError
    def connect(self,ro=False):return db_connect(self.db,ro)
    def source(self,c):raise NotImplementedError

class SqliteAdapter(Adapter):
    KIND="sqlite_transactional"
    def descriptor(self):
       domain=("sqlite",*file_id(self.db))
       return Descriptor(self.KIND,1,tuple(sorted(SPECS[self.KIND])),domain,domain)
    def source(self,c):
       key,data=c.execute("SELECT incarnation,data FROM source WHERE id=1").fetchone()
       return SourceProof(("sqlite_row",*file_id(self.db),1,key),sha(data)),data

class UnqualifiedSqliteAdapter(SqliteAdapter):
    KIND="sqlite_unqualified"

class ReadOnlySqliteAdapter(SqliteAdapter):
    KIND="sqlite_read_only"
    def connect(self,ro=False):return db_connect(self.db,True)

class ExternalFileAdapter(Adapter):
    KIND="external_file_journal"
    def descriptor(self):
       effect=("filesystem",*file_id(self.root))
       receipt=("sqlite",*file_id(self.db))
       return Descriptor(self.KIND,1,tuple(sorted(SPECS[self.KIND])),effect,receipt)
    def source(self,c):
       path=self.root/"source.bin"
       data=path.read_bytes()
       return SourceProof(("file",*file_id(path)),sha(data)),data

TRUSTED=(SqliteAdapter,UnqualifiedSqliteAdapter,ReadOnlySqliteAdapter,ExternalFileAdapter)

def contract(adapter:Adapter)->Descriptor:
    # Capability metadata is tied to known adapter class and actual resource
    # identities. This toy registry is trusted; not a signature/auth system.
    if type(adapter) not in TRUSTED:raise Refused("unregistered adapter")
    descriptor=adapter.descriptor()
    if not descriptor.valid() or descriptor.kind!=adapter.KIND:raise Refused("invalid adapter descriptor")
    return descriptor

def admit(adapter:Adapter,action:str)->Descriptor:
    if action not in REQUIRES:raise Refused("unknown action")
    descriptor=contract(adapter)
    if not REQUIRES[action]<=set(descriptor.caps):raise Refused("CapabilityMismatch")
    return descriptor

def grant(c,action:str):
    scope,epoch,allow_read,allow_write=c.execute("SELECT scope,epoch,allow_read,allow_write FROM grant_state WHERE id=1").fetchone()
    if scope!=SCOPE or allow_read!=1 or (action==ACTION and allow_write!=1):raise Refused("PermissionRevoked")
    return scope,epoch

def select(adapter:Adapter,action:str)->Plan:
    descriptor=admit(adapter,action)
    c=adapter.connect(ro=True)
    try:
       c.execute("BEGIN")
       scope,epoch=grant(c,action)
       proof,raw=adapter.source(c)
       expected=sha(derive(raw)) if action==ACTION else None
       c.execute("COMMIT")
       return Plan(action,scope,descriptor.key(),epoch,proof,expected)
    finally:c.close()

def update_grant(root:pathlib.Path,write:bool):
    c=db_connect(root/"state.sqlite")
    try:
       c.execute("BEGIN IMMEDIATE")
       c.execute("UPDATE grant_state SET allow_write=?,epoch=epoch+1 WHERE id=1",(int(write),))
       c.execute("COMMIT")
    finally:c.close()

def verify_current(adapter:Adapter):
    # Independent committed database read; evidence does not grant future
    # execution authority even if a prior grant has been revoked.
    c=adapter.connect(ro=True)
    try:
       c.execute("BEGIN")
       out=c.execute("SELECT owner,data FROM derived WHERE id=1").fetchone()
       receipt=c.execute("""SELECT owner,scope,grant_epoch,source_identity,source_digest,result_digest,contract_key
         FROM receipt WHERE id=1""").fetchone()
       proof,raw=adapter.source(c)
       ok=(out is not None and receipt is not None and out[0]==receipt[0] and receipt[1]==SCOPE and
           receipt[3]==canonical(proof.identity).decode() and receipt[4]==proof.digest and
           out[1]==derive(raw) and sha(out[1])==receipt[5] and receipt[6]==contract(adapter).key())
       c.execute("COMMIT")
       return bool(ok)
    finally:c.close()

def dispatch(adapter:Adapter,plan:Plan,fault=None):
    """Plan proposal alone is not consent or dispatch permission."""
    try:
       declared=admit(adapter,plan.action)
       if declared.key()!=plan.contract_key:raise Refused("AdapterChanged")
       if plan.scope!=SCOPE:raise Refused("ScopeChanged")
       if plan.action==READ_ACTION:
           c=adapter.connect(ro=True)
           try:
               c.execute("BEGIN")
               scope,epoch=grant(c,plan.action)
               proof,raw=adapter.source(c)
               if epoch!=plan.grant_epoch or scope!=plan.scope:raise Refused("GrantEpochChanged")
               if proof!=plan.source:raise Refused("SourceProofChanged")
               c.execute("COMMIT")
               return {"status":"Inspected","digest":proof.digest}
           finally:c.close()
       # Only an admitted single SQLite-resource adapter can reach write.
       c=adapter.connect()
       try:
           c.execute("BEGIN IMMEDIATE")
           scope,epoch=grant(c,plan.action)
           if scope!=plan.scope or epoch!=plan.grant_epoch:raise Refused("GrantEpochChanged")
           proof,raw=adapter.source(c)
           if proof!=plan.source:raise Refused("SourceProofChanged")
           value=derive(raw)
           if sha(value)!=plan.expected_digest:raise Refused("PlanEffectChanged")
           owner=uuid.uuid4().hex
           c.execute("INSERT INTO derived VALUES(1,?,?)",(owner,value))
           if fault=="after-output":raise OSError("injected late error")
           if fault=="wrong-readback":
               c.execute("UPDATE derived SET data=? WHERE id=1",(b"x"*32,))
           observed=c.execute("SELECT owner,data FROM derived WHERE id=1").fetchone()
           if observed!=(owner,value):raise Refused("EffectReadbackMismatch")
           c.execute("INSERT INTO receipt VALUES(1,?,?,?,?,?,?,?)",(
              owner,scope,epoch,canonical(proof.identity).decode(),proof.digest,sha(observed[1]),declared.key()))
           if fault=="after-receipt":raise OSError("injected terminal error")
           c.execute("COMMIT")
       except BaseException:
           if c.in_transaction:c.execute("ROLLBACK")
           raise
       finally:c.close()
       if not verify_current(adapter):return {"status":"Unknown","detail":"committed readback changed"}
       return {"status":"Verified","digest":sha(value)}
    except Refused as e:
       return {"status":"Refused","detail":str(e)}
    except (OSError,sqlite3.Error) as e:
       return {"status":"RolledBack","detail":str(e)}

def counts(root:pathlib.Path):
 c=db_connect(root/"state.sqlite",ro=True)
 try:
   return tuple(c.execute("SELECT count(*) FROM "+name).fetchone()[0] for name in ("derived","receipt"))
 finally:c.close()

def external_outside_contract_negative(adapter:ExternalFileAdapter):
    """Counterexample deliberately outside the admitted executor: trying to
    cover an external fs effect by a SQLite receipt transaction cannot atomize it."""
    c=adapter.connect()
    try:
       c.execute("BEGIN IMMEDIATE")
       proof,source=adapter.source(c)
       value=derive(source);owner=uuid.uuid4().hex
       publish(adapter.root,"derived.bin",value)
       c.execute("INSERT INTO receipt VALUES(1,?,?,?,?,?,?,?)",(
         owner,SCOPE,1,canonical(proof.identity).decode(),proof.digest,sha(value),contract(adapter).key()))
       # Simulate failure after real file publication and receipt write.
       raise OSError("terminal DB failure")
    except OSError:
       c.execute("ROLLBACK")
    finally:c.close()
    return {"file_exists":(adapter.root/"derived.bin").exists(),"file_hash":sha((adapter.root/"derived.bin").read_bytes()),
            "receipt_rows":counts(adapter.root)[1]}

def report(case,**value):
 print(json.dumps({"case":case,**value},sort_keys=True),flush=True)

class Witness(unittest.TestCase):
    def setUp(self):
       self.home=tempfile.TemporaryDirectory(prefix="capability-storage-")
       self.base=pathlib.Path(self.home.name)
    def tearDown(self):self.home.cleanup()
    def adapter(self,name,kind=SqliteAdapter):
       root=self.base/name;root.mkdir(mode=0o700)
       init_db(root/"state.sqlite")
       if kind is ExternalFileAdapter:publish(root,"source.bin",SOURCE)
       return kind(root)
    def assert_no_effect(self,adapter):
       self.assertEqual(counts(adapter.root),(0,0))
       self.assertFalse((adapter.root/"derived.bin").exists())
    def test_exact_declared_transactional_action_commits_effect_and_receipt(self):
       a=self.adapter("tx")
       plan=select(a,ACTION)
       result=dispatch(a,plan)
       self.assertEqual(result["status"],"Verified",result)
       self.assertEqual(counts(a.root),(1,1))
       self.assertTrue(verify_current(a))
       report("transactional_action",action=ACTION,declared_caps=a.descriptor().caps,
              same_resource=a.descriptor().effect_domain==a.descriptor().receipt_domain,
              result=result,counts=counts(a.root))
    def test_sqlite_without_declared_atomic_capability_refuses(self):
       a=self.adapter("unqualified",UnqualifiedSqliteAdapter)
       with self.assertRaisesRegex(Refused,"CapabilityMismatch"):select(a,ACTION)
       self.assert_no_effect(a)
       report("unqualified_same_sqlite_storage",declared_caps=a.descriptor().caps,counts=counts(a.root),status="Refused")
    def test_external_file_plus_db_capability_mismatch_real_storage_counterexample(self):
       a=self.adapter("external",ExternalFileAdapter)
       with self.assertRaisesRegex(Refused,"CapabilityMismatch"):select(a,ACTION)
       self.assert_no_effect(a)
       descriptor=a.descriptor()
       self.assertNotEqual(descriptor.effect_domain,descriptor.receipt_domain)
       # A self-asserted upgrade cannot pass the trusted registry contract.
       forged=replace(descriptor,caps=tuple(sorted(set(descriptor.caps)|{ATOMIC})))
       self.assertFalse(forged.valid())
       negative=external_outside_contract_negative(a)
       self.assertTrue(negative["file_exists"])
       self.assertEqual(negative["receipt_rows"],0)
       self.assertEqual(negative["file_hash"],sha(derive(SOURCE)))
       report("external_capability_mismatch",declared_caps=descriptor.caps,same_resource=False,
              admitted_dispatch="Refused",forged_descriptor_valid=False,outside_contract_negative=negative)
    def test_read_only_probe_succeeds_but_write_refuses(self):
       a=self.adapter("ro",ReadOnlySqliteAdapter)
       plan=select(a,READ_ACTION)
       result=dispatch(a,plan)
       self.assertEqual(result,{"status":"Inspected","digest":sha(SOURCE)})
       with self.assertRaisesRegex(Refused,"CapabilityMismatch"):select(a,ACTION)
       c=a.connect()
       try:
           with self.assertRaises(sqlite3.OperationalError):c.execute("UPDATE source SET data=? WHERE id=1",(b"attempt",))
       finally:c.close()
       self.assert_no_effect(a)
       report("read_only",inspection=result,atomic_action="Refused",direct_db_write="SQLite OperationalError",counts=counts(a.root))
    def test_adapter_swapped_between_selection_and_dispatch_refuses(self):
       a=self.adapter("chosen");other=self.adapter("external-swap",ExternalFileAdapter)
       plan=select(a,ACTION)
       result=dispatch(other,plan)
       self.assertEqual(result,{"status":"Refused","detail":"CapabilityMismatch"})
       self.assert_no_effect(a);self.assert_no_effect(other)
       report("adapter_swapped",result=result,original_counts=counts(a.root),new_counts=counts(other.root))
    def test_permission_revoked_after_selection_then_regranted_old_plan_stale(self):
       a=self.adapter("revocation");plan=select(a,ACTION)
       update_grant(a.root,False)
       denied=dispatch(a,plan);self.assertEqual(denied,{"status":"Refused","detail":"PermissionRevoked"})
       self.assert_no_effect(a)
       update_grant(a.root,True)
       stale=dispatch(a,plan);self.assertEqual(stale,{"status":"Refused","detail":"GrantEpochChanged"})
       self.assert_no_effect(a)
       current=select(a,ACTION);self.assertEqual(current.grant_epoch,plan.grant_epoch+2)
       accepted=dispatch(a,current);self.assertEqual(accepted["status"],"Verified")
       report("revocation_epoch",selected_epoch=plan.grant_epoch,regranted_epoch=current.grant_epoch,
              revoked=denied,old_plan_after_regrant=stale,fresh_plan=accepted,counts=counts(a.root))
    def test_source_same_bytes_substitution_after_selection_refuses(self):
       a=self.adapter("source-incarnation");plan=select(a,ACTION)
       c=a.connect()
       try:
           c.execute("BEGIN IMMEDIATE")
           c.execute("DELETE FROM source WHERE id=1")
           c.execute("INSERT INTO source VALUES(1,?,?)",(uuid.uuid4().hex,SOURCE))
           c.execute("COMMIT")
       finally:c.close()
       now=select(a,ACTION)
       self.assertEqual(plan.source.digest,now.source.digest)
       self.assertNotEqual(plan.source.identity,now.source.identity)
       denied=dispatch(a,plan)
       self.assertEqual(denied,{"status":"Refused","detail":"SourceProofChanged"})
       self.assert_no_effect(a)
       report("same_bytes_source_substitution",same_digest=True,same_identity=False,result=denied,counts=counts(a.root))
    def test_source_bytes_changed_same_identity_after_selection_refuses(self):
       a=self.adapter("source-content");plan=select(a,ACTION)
       c=a.connect()
       try:c.execute("UPDATE source SET data=? WHERE id=1",(b"y"*32,))
       finally:c.close()
       now=select(a,ACTION)
       self.assertEqual(plan.source.identity,now.source.identity)
       self.assertNotEqual(plan.source.digest,now.source.digest)
       denied=dispatch(a,plan)
       self.assertEqual(denied,{"status":"Refused","detail":"SourceProofChanged"})
       self.assert_no_effect(a)
       report("source_content_changed",same_identity=True,same_digest=False,result=denied,counts=counts(a.root))
    def test_atomic_effect_and_receipt_rollback_on_fault_and_readback_mismatch(self):
       for fault in ("after-output","wrong-readback","after-receipt"):
           with self.subTest(fault=fault):
               a=self.adapter("tx-"+fault)
               result=dispatch(a,select(a,ACTION),fault)
               self.assertEqual(result["status"],"Refused" if fault=="wrong-readback" else "RolledBack")
               self.assert_no_effect(a)
               self.assertFalse(verify_current(a))
               report("atomic_failure",fault=fault,result=result,counts=counts(a.root))
    def test_independent_committed_readback_rejects_wrong_owner_same_bytes(self):
       a=self.adapter("wrong-owner");self.assertEqual(dispatch(a,select(a,ACTION))["status"],"Verified")
       self.assertTrue(verify_current(a))
       c=a.connect()
       try:
           original=c.execute("SELECT data FROM derived").fetchone()[0]
           c.execute("UPDATE derived SET owner=? WHERE id=1",("unrelated fixture owner",))
           self.assertEqual(c.execute("SELECT data FROM derived").fetchone()[0],original)
       finally:c.close()
       self.assertFalse(verify_current(a))
       report("committed_readback_negative",same_bytes=True,owner_replaced=True,verified=False,counts=counts(a.root))

    def test_same_adapter_capability_different_resource_cannot_reuse_plan(self):
       a=self.adapter("original-tx");other=self.adapter("different-tx")
       plan=select(a,ACTION)
       self.assertEqual(contract(a).caps,contract(other).caps)
       self.assertNotEqual(contract(a).effect_domain,contract(other).effect_domain)
       result=dispatch(other,plan)
       self.assertEqual(result,{"status":"Refused","detail":"AdapterChanged"})
       self.assert_no_effect(a);self.assert_no_effect(other)
       report("same_capability_different_resource",result=result,same_capabilities=True,
              same_resource=False,original_counts=counts(a.root),new_counts=counts(other.root))
    def test_permission_scope_and_proposed_effect_must_match(self):
       a=self.adapter("scope");plan=select(a,ACTION)
       altered=replace(plan,scope="different:scope")
       self.assertEqual(dispatch(a,altered),{"status":"Refused","detail":"ScopeChanged"})
       wrong_effect=replace(plan,expected_digest="0"*64)
       self.assertEqual(dispatch(a,wrong_effect),{"status":"Refused","detail":"PlanEffectChanged"})
       c=a.connect()
       try:c.execute("UPDATE grant_state SET scope=? WHERE id=1",("different:scope",))
       finally:c.close()
       denied=dispatch(a,plan)
       self.assertEqual(denied,{"status":"Refused","detail":"PermissionRevoked"})
       self.assert_no_effect(a)
       report("exact_scope_and_proposal",changed_scope=denied,altered_plan_scope="Refused",
              altered_expected_effect="Refused",counts=counts(a.root))

if __name__=="__main__":unittest.main(verbosity=2)
