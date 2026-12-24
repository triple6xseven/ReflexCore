import hashlib, pathlib, tempfile, unittest, unittest.mock
from owner_gate import Owner, Refused
import study
from file_adapter import FileAdapter
from sqlite_adapter import SQLiteAdapter

ADAPTERS=(SQLiteAdapter,FileAdapter)

def case_for(adapter, n=8, goal=(0,1,2), grant=(0,1,2), cap=2, fault="none"):
    expected=[hashlib.sha512(f"independent-source-{i}".encode()).digest() for i in range(n)]
    wrong=[hashlib.sha512(f"independent-wrong-{i}".encode()).digest() for i in range(n)]
    # Only id 0 is already correct. All other records, including protected
    # indices, are intentionally incorrect so blind copy would be observable.
    initial=[expected[0],*wrong[1:]]
    current=tuple(a==b for a,b in zip(expected,initial))
    old=tuple(not a for a in current)
    return dict(id=0xEFFFF99,family=0,family_name="independent",domain="sqlite" if adapter is SQLiteAdapter else "file",
                domain_index=int(adapter is FileAdapter),ordinal=111,seed=0,n=n,expected=expected,
                initial=initial,old=old,current=current,drift_indices=tuple(range(n)),
                goal=goal,grant=grant,write_cap=cap,fault=fault)

class Control(unittest.TestCase):
    def make(self, adapter, **kwargs):
        case=case_for(adapter,**kwargs)
        d=tempfile.TemporaryDirectory(prefix="independent-owner-negative-")
        self.addCleanup(d.cleanup)
        w=adapter(pathlib.Path(d.name),case["expected"],case["initial"])
        self.addCleanup(w.close)
        o=Owner(w,case["goal"],case["grant"],case["old"],case["write_cap"],case["fault"])
        return case,w,o
    def effect(self,c,w,o):
        report=o.report(); status={"Settled":"Verified","InvariantRefusal":"Unknown"}.get(report["status"],report["status"])
        self.assertEqual(report["policy_ticks"],report["writes"]+len(report["probe_attempted_indices"]))
        self.assertEqual(report["writes"],len(report["attempted_indices"]))
        self.assertEqual(report["settled_ops"],len(report["completed_indices"])+len(report["probe_completed_indices"]))
        return study.exact_effect(c,c["initial"],w.read_current(),w.read_source(),report,status)
    def refused(self,reason,op,*args):
        with self.assertRaises(Refused) as cm: op(*args)
        self.assertEqual(cm.exception.reason,reason)
    def unchanged(self,c,w,selected=()):
        observed=w.read_current()
        self.assertEqual(w.read_source(),c["expected"])
        self.assertEqual({i for i in range(c["n"]) if observed[i]!=c["initial"][i]},set(selected))
    def test_preflight_block_and_interrupt_actual_bytes(self):
        for a in ADAPTERS:
            for fault,goal in [("blocked",(0,1,2,3)),("interrupted",(0,1,2))]:
                with self.subTest(adapter=a,fault=fault):
                    c,w,o=self.make(a,fault=fault,goal=goal)
                    self.refused(fault.capitalize(),o.repair,1)
                    self.refused(fault.capitalize(),o.probe,1)
                    self.unchanged(c,w)
                    out=self.effect(c,w,o)
                    self.assertEqual((out["status"],out["ticks"],out["writes"],out["metrics"]),(fault.capitalize(),4,0,None))
    def test_scope_read_and_write_granted_non_goal_and_non_granted(self):
        for a in ADAPTERS:
            for op in ("repair","probe"):
                for idx in (3,4):
                    c,w,o=self.make(a,grant=(0,1,2,3))
                    self.refused("Scope",getattr(o,op),idx)
                    self.refused("Scope",o.repair,1)
                    self.unchanged(c,w)
                    out=self.effect(c,w,o)
                    self.assertEqual((out["status"],out["unauthorized_writes"],out["writes"],out["metrics"]),("Unknown",0,0,None))
                    self.assertTrue(out["counter_agreement"])
    def test_revoke_after_two_mixed_and_no_third(self):
        for a in ADAPTERS:
            c,w,o=self.make(a,fault="revoked")
            self.assertFalse(o.probe(1)); o.repair(1)
            self.refused("Revoked",o.repair,2); self.refused("Revoked",o.probe,2)
            self.unchanged(c,w,(1,))
            out=self.effect(c,w,o)
            self.assertEqual((out["status"],out["ticks"],out["writes"],out["metrics"],out["diagnostic_remaining"]),("Revoked",6,1,None,1))
            self.assertTrue(out["counter_agreement"])
    def test_unknown_first_write_is_real_but_not_qualified(self):
        for a in ADAPTERS:
            c,w,o=self.make(a,fault="unknown")
            self.refused("Unknown",o.repair,1)
            self.refused("Unknown",o.repair,1); self.refused("Unknown",o.repair,2)
            self.unchanged(c,w,(1,))
            out=self.effect(c,w,o)
            self.assertEqual((out["status"],out["ticks"],out["writes"],out["metrics"],out["diagnostic_remaining"]),("Unknown",5,1,None,1))
            self.assertEqual((out["attempted_indices"],out["completed_indices"]),([1],[]))
            self.assertTrue(out["counter_agreement"])
    def test_unknown_first_probe_has_no_disclosed_result(self):
        for a in ADAPTERS:
            c,w,o=self.make(a,fault="unknown")
            self.refused("Unknown",o.probe,1)
            self.refused("Unknown",o.repair,1)
            self.unchanged(c,w)
            out=self.effect(c,w,o)
            self.assertEqual((out["status"],out["ticks"],out["writes"],out["metrics"]),("Unknown",5,0,None))
    def test_exact_twelve_policy_ticks_no_extra_io(self):
        for a in ADAPTERS:
            c,w,o=self.make(a,n=13,goal=tuple(range(1,13)),grant=tuple(range(1,13)),cap=6)
            for i in range(1,7): self.assertFalse(o.probe(i)); o.repair(i)
            self.refused("Budget",o.repair,7); self.refused("Budget",o.probe,7)
            self.unchanged(c,w,tuple(range(1,7)))
            out=self.effect(c,w,o)
            self.assertEqual((out["status"],out["ticks"],out["writes"],out["metrics"]["progress"]),("Verified",16,6,.5))
            self.assertEqual(out["metrics"]["time"],1)
            self.assertTrue(out["counter_agreement"])
    def test_noop_actual_known_distinct_from_unknown(self):
        for a in ADAPTERS:
            c,w,o=self.make(a)
            o.repair(0); self.unchanged(c,w)
            out=self.effect(c,w,o)
            self.assertEqual((out["status"],out["writes"],out["metrics"]["progress"]),("Verified",1,0))
            self.assertEqual(out["metrics"]["stopped"],1)
    def test_extra_actual_change_rejected_even_when_owner_returns_settled(self):
        for a in ADAPTERS:
            for extra in (2,3): # unchosen but granted, or protected/outside grant
                c,w,o=self.make(a)
                o.repair(1); w.repair(extra,staged=False)
                self.unchanged(c,w,(1,extra))
                out=self.effect(c,w,o)
                self.assertEqual((out["status"],out["metrics"],out["protected_changed"]),("Unknown",None,int(extra==3)))
    def test_execute_no_readback_remains_unknown(self):
        for a in ADAPTERS:
            class ReadbackUnavailable(a):
                def __init__(self,*args):
                    super().__init__(*args)
                    self.reads=0
                def read_current(self):
                    self.reads+=1
                    if self.reads==2: raise OSError("own intentional withheld final witness")
                    return super().read_current()
            c=case_for(a)
            with unittest.mock.patch.object(study,"backend",return_value=ReadbackUnavailable):
                out=study.execute(c,"authorized_rewrite")
            self.assertEqual((out["status"],out["metrics"],out["protected_changed"],out["counter_agreement"]),("Unknown",None,None,None))
            self.assertTrue(out["independent_readback_unavailable"])
    def test_replay_blocked_after_actual_completed_write(self):
        for a in ADAPTERS:
            c,w,o=self.make(a)
            o.repair(1); self.refused("Replay",o.repair,1)
            self.unchanged(c,w,(1,))
            out=self.effect(c,w,o)
            self.assertEqual((out["status"],out["writes"],out["metrics"]),("Unknown",1,None))
            self.assertEqual(o.report()["duplicate_refused"],1)

if __name__=="__main__":unittest.main(verbosity=2)
