"""Private owner verification fixture. Only reads operator-created temporary SQLite DBs.
Input file arguments are Rust source, not a database or user profile.
"""
import contextlib, hashlib, json, re, sqlite3, sys, tempfile, unittest
from pathlib import Path
C=Path(sys.argv.pop(1)).read_bytes()
B=Path(sys.argv.pop(1)).read_bytes()
def blob(b): return hashlib.sha1(f'blob {len(b)}\0'.encode()+b).hexdigest()
assert blob(B)=='9f2ac732636c038e9b9b1c8e6a57274091d1fae8'
assert blob(C)=='3c5d7c71b9ee39570eab77a0099d30796916fec3'
def const(b,k): return re.search(rb'const '+k.encode()+rb': &str = "(.*?)";',b,re.S)[1].decode()
P='skill_experience_v1'; S='skill_terminal_v1'; K='skill_terminal_v1_prune'
DDL=const(C,'DDL'); SIDE=const(C,'TERMINAL_DDL'); TRIGGER=const(C,'TERMINAL_PRUNE')
assert DDL==const(B,'DDL')
F='d'*64
E=dict(profile='owned_nonactivating_winforms_v1',windows=[10,0,12345],architecture='x86_64',storage='system_volume_ntfs')
I=dict(binding_id='fixed.private-test',operation='owned.save',version=1,implementation='a'*64,adapter='winforms',adapter_version=1,capability_contract_version=1,capabilities=['write'],verifier='owned.readback',verifier_version=1,contract_sha256='e'*64,environment=E)
MATCH=('completed','verified_match',7); BAD=('failed','verified_mismatch',None); UNC=('failed','unknown',None)
MAP={'T':MATCH[:2],'F':BAD[:2],'U':UNC[:2]}
NAMES=('T','F','U','stale','prior_proposal','unadmitted','running','cancelled','interrupted','unwitnessed')
def same(a,b):
    # Source Rust deserializes Identity with deny_unknown_fields and compares typed fields.
    # This fixture uses canonical synthetic data/strict equality only, not a substitute for compare().
    return a.get('environment') is not None and b.get('environment') is not None and json.dumps(a,sort_keys=True)==json.dumps(b,sort_keys=True)
def must(v):
    if not v: raise ValueError('invalid receipt store')
def source(db,k): return db.execute('select type,sql from sqlite_schema where name=?',(k,)).fetchone()
JOIN=f"""SELECT e.identity, e.proposal, e.execution, e.effect, t.outcome,
    typeof(e.run)='text' AND length(e.run)=56 AND e.run NOT GLOB '*[^0-9a-f]*',
    typeof(e.proposal)='text' AND length(e.proposal)=64 AND e.proposal NOT GLOB '*[^0-9a-f]*'
    FROM {P} e LEFT JOIN {S} t ON t.run=e.run ORDER BY e.rowid DESC LIMIT 257"""
LEGACY=JOIN.replace('t.outcome','NULL').replace(f' LEFT JOIN {S} t ON t.run=e.run','')
def report(file,active):
    # active: trusted same-snapshot result of active_for, entry.valid/current and operator seal;
    # caller-selected keys are NEVER acceptable as proof. None means no claim to current admission.
    with contextlib.closing(sqlite3.connect(file.as_uri()+'?mode=ro',uri=True,isolation_level=None)) as db:
        db.execute('pragma trusted_schema=off'); db.execute('pragma query_only=on'); db.execute('begin')
        must(source(db,P)==('table',DDL))
        s,k=source(db,S),source(db,K)
        legacy=s is None and k is None
        must(legacy or (s,k)==(('table',SIDE),('trigger',TRIGGER)))
        if not legacy:
            must(not db.execute(f'SELECT 1 FROM {S} LIMIT 1 OFFSET 256').fetchone())
            must(not db.execute(f'PRAGMA foreign_key_check({S})').fetchone())
        result=dict.fromkeys(NAMES,0)
        for i,(ident,fp,execution,effect,witness,valid_run,valid_fp) in enumerate(db.execute(LEGACY if legacy else JOIN)):
            must(i<256 and valid_run and valid_fp)
            must(witness is None or MAP.get(witness)==(execution,effect))
            if active is None: cat='unadmitted'
            elif not same(json.loads(ident),active[0]): cat='stale'
            elif fp!=active[1]: cat='prior_proposal'
            elif execution in ('running','interrupted','cancelled'): cat=execution
            elif witness is None: cat='unwitnessed'
            else: cat=witness
            result[cat]+=1
        db.execute('commit')
        return dict(schema='legacy' if legacy else 'typed',counts=result)
class Probe(unittest.TestCase):
    def setUp(self):
        self.temp=tempfile.TemporaryDirectory(); self.file=Path(self.temp.name)/'private.db'
        self.db=sqlite3.connect(self.file,isolation_level=None); self.db.execute(DDL); self.a=(I,F); self.n=0
    def tearDown(self):
        self.db.close();self.temp.cleanup()
    def typed(self): self.db.execute(SIDE);self.db.execute(TRIGGER)
    def row(self,res,tag=None,identity=I,proposal=F):
        self.n+=1; run=f'{self.n:056x}'
        self.db.execute(f'INSERT INTO {P} VALUES(?,?,?,?,?,?,?,?)',(run,json.dumps(identity),proposal,'b'*64,'c'*40,*res))
        if tag: self.db.execute(f'INSERT INTO {S} VALUES(?,?)',(run,tag))
        return run
    def query(self): return report(self.file,self.a)['counts']
    def test_matched_lifecycle_and_dedup(self):
        self.typed()
        for row,tag in [(MATCH,'T'),(BAD,'F'),(UNC,'U'),(MATCH,None),(BAD,None),(UNC,None)]+[((s,'unknown',None),None) for s in ('running','interrupted','cancelled')]:
            self.row(row,tag)
        self.assertEqual(self.query(),dict(T=1,F=1,U=1,stale=0,prior_proposal=0,unadmitted=0,running=1,cancelled=1,interrupted=1,unwitnessed=3))
    def test_legacy_is_not_witness(self):
        self.row(BAD); self.row(MATCH)
        before=self.file.read_bytes()
        self.assertEqual(report(self.file,self.a)['schema'],'legacy')
        self.assertEqual(self.query()['unwitnessed'],2);self.assertEqual(self.query()['F'],0)
        self.assertEqual(self.file.read_bytes(),before)
    def test_prior_proposal_same_identity_and_revoke(self):
        self.typed();self.row(MATCH,'T',proposal='e'*64)
        self.assertEqual(self.query()['prior_proposal'],1)
        self.assertEqual(report(self.file,None)['counts']['unadmitted'],1)
    def test_each_scope_boundary_and_order(self):
        self.typed(); self.row(MATCH,'T',identity=dict(reversed(list(I.items()))))
        changes=dict(verifier='v2',verifier_version=2,adapter='new',adapter_version=2,binding_id='new',operation='new',version=2,capabilities=[],capability_contract_version=2,contract_sha256='a'*64,implementation='b'*64,environment=None)
        for k,v in changes.items(): self.row(MATCH,'T',identity={**I,k:v})
        self.row(MATCH,'T',identity={**I,'environment':{**E,'windows':[11,0,1]}})
        self.assertEqual(self.query()['T'],1);self.assertEqual(self.query()['stale'],len(changes)+1)
    def test_unavailable_environment_never_eligible(self):
        self.typed();unknown={**I,'environment':None}; self.row(BAD,'F',identity=unknown)
        self.assertEqual(report(self.file,(unknown,F))['counts']['stale'],1)
    def test_forged_label_on_cancelled_or_invalid_run(self):
        self.typed(); run=self.row(('cancelled','unknown',None),'F')
        with self.assertRaises(ValueError): self.query()
        self.db.execute(f'DELETE FROM {S}');self.db.execute(f'UPDATE {P} SET run=NULL WHERE run=?',(run,))
        with self.assertRaises(ValueError): self.query()
    def test_orphan_and_partial_schema(self):
        self.typed(); self.db.execute(f'insert into {S} values(?,?)',('b'*56,'T'))
        with self.assertRaises(ValueError): self.query()
        self.db.execute(f'delete from {S}');self.db.execute(f'drop trigger {K}')
        with self.assertRaises(ValueError): self.query()
    def test_no_sensitive_output_and_queryplan(self):
        self.typed();r=self.row(MATCH,'T')
        out=json.dumps(report(self.file,self.a));self.assertFalse(any(x in out for x in (r,F,I['binding_id'],I['contract_sha256'],I['implementation'],'b'*64,'c'*40)))
        plan=' '.join(x[-1] for x in self.db.execute('EXPLAIN QUERY PLAN '+JOIN))
        self.assertIn('INDEX',plan);self.assertNotIn('TEMP B-TREE',plan)
    def test_retain_boundary(self):
        self.typed()
        for _ in range(256): self.row(MATCH,'T')
        self.assertEqual(self.query()['T'],256);self.row(MATCH,'T')
        with self.assertRaises(ValueError): self.query()
if __name__=='__main__': unittest.main()
