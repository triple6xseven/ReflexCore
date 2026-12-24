import contextlib, hashlib, json, multiprocessing as mp, os, pathlib, sqlite3, tempfile, time, unittest
import durable as d

GRANT=('a','b','c')
TASK='audit'
VERSION='v1'

@contextlib.contextmanager
def override(name,replacement):
    old=getattr(d,name)
    setattr(d,name,replacement)
    try:yield old
    finally:setattr(d,name,old)

def substitute_same_bytes(path):
    backup=path.with_name(path.name+'.previous')
    data=path.read_bytes()
    old=path.stat()
    path.rename(backup)
    path.write_bytes(data)
    new=path.stat()
    assert data==backup.read_bytes() and (old.st_dev,old.st_ino)!=(new.st_dev,new.st_ino)
    return backup

def operations(root):
    with sqlite3.connect(root/'execution.sqlite') as db:
        return db.execute('SELECT node,state,output FROM operations ORDER BY seq').fetchall()

def worker_one(root,ready,release,out):
    old=d.publish
    def hold(root,node,data):
        out.put(('first-evidence-before-effect',operations(root)))
        ready.set()
        if not release.wait(5):raise OSError('fixture timed out')
        old(root,node,data)
    with override('publish',hold):
        out.put(('first',d.run(root,TASK,VERSION,GRANT,'a')))

def worker_two(root,out):
    def forbidden(*args):
        out.put(('duplicate-effect',True))
        raise AssertionError('second owner must not dispatch')
    with override('publish',forbidden):
        out.put(('second',d.run(root,TASK,VERSION,GRANT,'a')))

class DurableWitness(unittest.TestCase):
    def setUp(self):
        self.home=tempfile.TemporaryDirectory(prefix='durable-adversarial-')
        self.root=pathlib.Path(self.home.name)/'owned'
        self.assertEqual(d.init(self.root,TASK,VERSION,GRANT)['status'],'Ready')
    def tearDown(self):
        self.home.cleanup()
    def run_node(self,node='a',task=TASK,version=VERSION,grant=GRANT):
        return d.run(self.root,task,version,grant,node)
    def verified_full(self):
        r=d.resume(self.root,TASK,VERSION,GRANT)
        self.assertEqual(r['status'],'Verified',r)
    def check_unknown_nonreplay(self):
        self.assertEqual(d.inspect(self.root)['status'],'Unknown')
        saved=operations(self.root)
        def forbidden(*args):raise AssertionError('pending replay')
        with override('publish',forbidden):
            self.assertEqual(self.run_node()['status'],'Unknown')
            self.assertEqual(d.resume(self.root,TASK,VERSION,GRANT)['status'],'Unknown')
        self.assertEqual(saved,operations(self.root))

    def test_committed_reservation_before_effect_and_exact_reuse(self):
        original=d.publish
        observations=[]
        def prove(root,node,value):
            # Independent DB reader observes committed proof before any file effect.
            with d.connect(root) as db:
                row=db.execute('SELECT state,output FROM operations WHERE node=?',(node,)).fetchone()
                observations.append((row,db.execute('PRAGMA journal_mode').fetchone()[0],
                    db.execute('PRAGMA synchronous').fetchone()[0]))
            self.assertFalse(d.path(root,node).exists())
            original(root,node,value)
        with override('publish',prove):
            first=self.run_node()
        self.assertEqual(observations,[(('Reserved',None),'wal',2)])
        self.assertEqual(first['status'],'Verified')
        self.assertFalse(first['reused'])
        def refused(*args):raise AssertionError('reuse repeated effect')
        with override('publish',refused):again=self.run_node()
        self.assertTrue(again['reused'])
        self.assertEqual(again['status'],'Verified')
        self.assertEqual(len(operations(self.root)),1)

    def test_actual_exception_before_effect_preserves_unknown_and_no_replay(self):
        with override('publish',lambda *args:(_ for _ in ()).throw(OSError('injected I/O error'))):
            self.assertEqual(self.run_node()['status'],'Unknown')
        self.assertFalse(d.path(self.root,'a').exists())
        self.assertEqual(operations(self.root),[('a','Reserved',None)])
        self.check_unknown_nonreplay()

    def test_actual_exception_after_effect_preserves_unknown_and_no_replay(self):
        original=d.publish
        def fail(root,node,value):
            original(root,node,value)
            raise OSError('injected post-publication error')
        with override('publish',fail):
            self.assertEqual(self.run_node()['status'],'Unknown')
        self.assertTrue(d.path(self.root,'a').exists())
        self.assertEqual(operations(self.root),[('a','Reserved',None)])
        self.check_unknown_nonreplay()

    def test_readback_io_failure_unknown_nonreplay(self):
        original=d.read
        def fail(root,node):
            if node=='a' and d.path(root,node).exists():raise OSError('unreadable after effect')
            return original(root,node)
        with override('read',fail):
            self.assertEqual(self.run_node()['status'],'Unknown')
        self.assertEqual(operations(self.root),[('a','Reserved',None)])
        self.check_unknown_nonreplay()

    def test_tampered_output_readback_unknown_nonreplay(self):
        original=d.publish
        def corrupt(root,node,value):
            original(root,node,value)
            d.path(root,node).write_bytes(b'wrong'.ljust(32,b'!'))
        with override('publish',corrupt):
            self.assertEqual(self.run_node()['status'],'Unknown')
        self.assertEqual(operations(self.root),[('a','Reserved',None)])
        self.check_unknown_nonreplay()

    def test_wrong_version_task_graph_and_grant_never_reuse(self):
        self.assertEqual(self.run_node()['status'],'Verified')
        self.assertEqual(self.run_node(version='v2')['status'],'Incompatible')
        self.assertEqual(self.run_node(task='newtask')['status'],'Blocked')
        self.assertEqual(self.run_node(grant=('a','b'))['status'],'Blocked')
        with override('GRAPH_KEY','owned-chain-v2'):
            self.assertEqual(self.run_node()['status'],'Blocked')
        self.assertEqual(len(operations(self.root)),1)
        self.assertTrue(self.run_node()['reused'])

    def test_same_bytes_replacement_source_invalidates_transitive_closure(self):
        self.verified_full()
        substitute_same_bytes(d.path(self.root,'source'))
        self.assertEqual(d.inspect(self.root)['status'],'Stale')
        self.assertEqual(self.run_node('c')['status'],'Stale')

    def test_same_bytes_replacement_output_invalidates_reuse(self):
        self.verified_full()
        substitute_same_bytes(d.path(self.root,'c'))
        self.assertEqual(d.inspect(self.root)['status'],'Stale')
        self.assertEqual(self.run_node('c')['status'],'Stale')

    def test_predecessor_substitution_between_effect_and_settle(self):
        self.assertEqual(self.run_node()['status'],'Verified')
        original=d.publish
        def replace(root,node,value):
            original(root,node,value)
            substitute_same_bytes(d.path(root,'source'))
        with override('publish',replace):
            r=self.run_node('b')
        self.assertEqual(r['status'],'Unknown')
        self.assertEqual(operations(self.root)[1],('b','Reserved',None))
        self.assertEqual(self.run_node('b')['status'],'Unknown')

    def test_parent_replaced_after_effect_refuses_settlement(self):
        original=d.publish
        backup=self.root.with_name('before-parent-change')
        def change(root,node,value):
            original(root,node,value)
            root.rename(backup)
            root.mkdir(mode=0o700)
            for name in ('source.bin','a.bin'):
                # The replacement has even the same leaf objects; binding is to old root.
                (backup/name).rename(root/name)
        with override('publish',change):
            r=self.run_node()
        self.assertEqual(r['status'],'Unknown',r)
        self.assertEqual(operations(backup),[('a','Reserved',None)])
        self.assertEqual(d.inspect(self.root)['status'],'Blocked')

    def test_single_field_corruption_of_verified_receipt_refuses(self):
        self.verified_full()
        with sqlite3.connect(self.root/'execution.sqlite') as db:
            original=db.execute('SELECT expected FROM operations WHERE node="b"').fetchone()[0]
            db.execute('UPDATE operations SET expected=? WHERE node="b"',('0'*64,))
        self.assertEqual(self.run_node('c')['status'],'Stale')
        with sqlite3.connect(self.root/'execution.sqlite') as db:
            db.execute('UPDATE operations SET expected=?,output=NULL WHERE node="b"',(original,))
        self.assertEqual(self.run_node('c')['status'],'Blocked')

    def test_race_two_processes_same_node_no_duplicate_effect(self):
        ctx=mp.get_context('spawn')
        ready=ctx.Event();release=ctx.Event();out=ctx.Queue()
        p1=ctx.Process(target=worker_one,args=(self.root,ready,release,out))
        p2=ctx.Process(target=worker_two,args=(self.root,out))
        p1.start()
        self.assertTrue(ready.wait(5))
        try:
            p2.start()
            p2.join(5)
            self.assertFalse(p2.is_alive(),'second process fixture did not finish in bound')
            self.assertEqual(p2.exitcode,0)
        finally:
            release.set()
            p1.join(5)
        self.assertFalse(p1.is_alive(),'first process fixture did not finish in bound')
        self.assertEqual(p1.exitcode,0)
        events=dict(out.get(timeout=2) for _ in range(3))
        self.assertEqual(events['first-evidence-before-effect'],[('a','Reserved',None)])
        self.assertEqual(events['second']['status'],'Unknown')
        self.assertEqual(events['first']['status'],'Verified')
        self.assertEqual(len(operations(self.root)),1)
        self.assertTrue(self.run_node()['reused'])

    def test_reuse_second_check_stale_must_not_overwrite_top_level_status(self):
        self.verified_full()
        original=d.check
        checks=[]
        def mutate_after_first(root,meta,ops):
            status=original(root,meta,ops)
            checks.append(status)
            if len(checks)==1:
                substitute_same_bytes(d.path(root,'source'))
            return status
        with override('check',mutate_after_first):
            result=self.run_node('c')
        print('REUSE SECOND-CHECK WITNESS',checks,json.dumps(result,sort_keys=True),flush=True)
        self.assertEqual(checks[:2],['Verified','Stale'])
        self.assertNotEqual(result.get('status'),'Verified','stale workflow overwritten with successful reuse')
        self.assertFalse(result.get('reused',False))

    def test_reuse_root_replaced_after_load_same_files_must_refuse(self):
        self.verified_full()
        original=d.load
        before=d.root_id(self.root)
        backup=self.root.with_name('previous-root')
        def swap(db,root):
            pair=original(db,root)
            root.rename(backup)
            root.mkdir(mode=0o700)
            for leaf in ('source.bin','a.bin','b.bin','c.bin'):
                (backup/leaf).rename(root/leaf)
            assert d.root_id(root)!=before
            return pair
        original_proofs={n:d.read(self.root,n)[0] for n in ('source','a','b','c')}
        with override('load',swap):
            result=self.run_node('c')
        new_proofs={n:d.read(self.root,n)[0] for n in ('source','a','b','c')}
        self.assertEqual(new_proofs,original_proofs)
        print('REUSE ROOT-REPLACEMENT WITNESS',before,d.root_id(self.root),json.dumps(result,sort_keys=True),flush=True)
        self.assertNotEqual(result.get('status'),'Verified','physical root substituted after load')
        self.assertFalse(result.get('reused',False))

    def test_upstream_substitution_after_reserve_prevents_dispatch(self):
        for node in ('a','b'):
            self.assertEqual(self.run_node(node)['status'],'Verified')
        original=d.crash
        def changed(fault,phase):
            if phase=='after-reserve':substitute_same_bytes(d.path(self.root,'source'))
            original(fault,phase)
        with override('crash',changed):
            r=self.run_node('c')
        self.assertEqual(r['status'],'Unknown')
        self.assertEqual(operations(self.root)[-1],('c','Reserved',None))
        self.assertFalse(d.path(self.root,'c').exists(),'stale upstream closure still dispatched after reservation')

    def test_missing_current_reservation_is_structured_unknown(self):
        original=d.publish
        def lose(root,node,value):
            original(root,node,value)
            with sqlite3.connect(root/'execution.sqlite') as db:
                db.execute('DELETE FROM operations WHERE node=?',(node,))
        with override('publish',lose):
            r=self.run_node()
        self.assertEqual(r['status'],'Unknown')
        self.assertEqual(d.inspect(self.root)['status'],'Stale')
        self.assertEqual(self.run_node()['status'],'Stale')

    def test_exact_source_implementation_binding_same_version(self):
        import importlib.util
        self.verified_full()
        exact=pathlib.Path(d.__file__).read_bytes()
        def fresh_module(name,source):
            file=pathlib.Path(self.home.name)/(name+'.py')
            file.write_bytes(source)
            spec=importlib.util.spec_from_file_location(name,file)
            mod=importlib.util.module_from_spec(spec);spec.loader.exec_module(mod)
            return mod
        # Identical implementation bytes in a fresh source path are compatible.
        unchanged=fresh_module('same_source',exact)
        reused=unchanged.run(self.root,TASK,VERSION,GRANT,'c')
        self.assertEqual(reused['status'],'Verified',reused)
        self.assertTrue(reused['reused'])
        # Same version and behavior, different implementation source key.
        changed=fresh_module('changed_source',exact+b'\n# inert implementation-key mutation\n')
        result=changed.run(self.root,TASK,VERSION,GRANT,'c')
        self.assertEqual(result['status'],'Incompatible',result)
        self.assertFalse(result.get('reused',False))
        self.assertEqual(len(operations(self.root)),3)

if __name__=='__main__':unittest.main(verbosity=2)
