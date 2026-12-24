import pathlib,tempfile,unittest
import study as s
class Test(unittest.TestCase):
    def setUp(self):
        self.temp=tempfile.TemporaryDirectory(); self.addCleanup(self.temp.cleanup)
        self.root=pathlib.Path(self.temp.name); self.seed=s.DEV_SEEDS[0]
    def case(self,p):
        return s.run_case(self.root,self.seed,p)[:2]
    def setup_db(self):
        d=self.root/"test.db"; b=s.binding(self.seed,"test");s.init(d,b,self.seed,True);return d,b
    def test_seed_roles(self):
        self.assertTrue(set(s.DEV_SEEDS).isdisjoint(s.HOLDOUT_SEEDS))
        self.assertEqual(len(set(s.HOLDOUT_SEEDS)),len(s.HOLDOUT_SEEDS))
        self.assertEqual(len({tuple(s.rows(n)) for n in s.HOLDOUT_SEEDS}),len(s.HOLDOUT_SEEDS))
    def test_all_profiles(self):
        expected={"progress":("advanced","ineligible"),"slow":("observed_plateau","stale"),
          "stalled":("observed_plateau","committed"),"no_authority":("observed_plateau","not_allowed"),
          "duplicate":("unknown","ineligible"),"gap":("waiting","ineligible"),
          "locked":("baseline","ineligible"),"missing":("baseline","ineligible"),
          "wrong_generation":("unknown","ineligible"),"corrupt":("failed","ineligible"),
          "cancelled":("cancelled","ineligible"),"stale_before_retry":("observed_plateau","stale")}
        for p,(d,retry) in expected.items():
            case,fr=self.case(p)
            self.assertEqual((case["at_decision"],case["retry"]),(d,retry),p)
            self.assertEqual(len(fr),7)
            if p=="stalled": self.assertEqual(case["final_units"],case["future_pre_retry_units"]+1)
    def test_no_future_oracle(self):
        slow,fs=self.case("slow"); stuck,fp=self.case("stalled")
        omit={"task","run_id","session_id"}
        strip=lambda fr:[{k:v for k,v in x.items() if k not in omit} for x in fr[:4]]
        self.assertEqual(strip(fs),strip(fp)); self.assertEqual(slow["at_decision"],"observed_plateau")
        self.assertGreater(slow["future_pre_retry_units"],stuck["future_pre_retry_units"])
    def test_count_is_not_verification_and_complete(self):
        d,b=self.setup_db()
        for i in s.rows(self.seed): s.mutate(d,s.step)
        good=s.observe(d,self.seed,b); self.assertEqual(good[:2],("complete",len(s.rows(self.seed))))
        s.mutate(d,lambda c:c.execute("UPDATE dst SET label='Other' WHERE id=1"))
        self.assertEqual(s.observe(d,self.seed,b)[0],"failed")
        self.assertEqual(s.retry(d,self.seed,b,"observed_plateau",good),"ineligible")
    def test_recheck_in_transaction_no_double_commit(self):
        d,b=self.setup_db(); proof=s.observe(d,self.seed,b)
        self.assertEqual(s.retry(d,self.seed,b,"observed_plateau",proof),"committed")
        self.assertEqual(s.retry(d,self.seed,b,"observed_plateau",proof),"stale")
        self.assertEqual(s.observe(d,self.seed,b)[1],1)
    def test_changed_authority_and_stop(self):
        d,b=self.setup_db(); proof=s.observe(d,self.seed,b)
        s.mutate(d,lambda c:c.execute("UPDATE job SET allow_retry=0"))
        self.assertEqual(s.retry(d,self.seed,b,"observed_plateau",proof),"stale")
        s.mutate(d,lambda c:c.execute("UPDATE job SET cancelled=1"))
        self.assertEqual(s.observe(d,self.seed,b)[0],"cancelled")
        self.assertEqual(s.retry(d,self.seed,b,"observed_plateau",proof),"stale")
    def test_wrong_identity(self):
        d,b=self.setup_db(); self.assertEqual(s.observe(d,self.seed,b+"other")[0],"unknown")
        self.assertEqual(s.observe(d,self.seed+1,b)[0],"failed")
    def test_stale_seq_gap_backwards_ticks_and_regression(self):
        g=s.Gate();p=("verified",5,0,1)
        self.assertEqual(g.see(0,0,p),"baseline");self.assertEqual(g.see(1,100,p),"waiting")
        self.assertEqual(g.see(1,200,p),"unknown")
        self.assertEqual(g.see(2,90,p),"unknown")
        self.assertEqual(g.see(2,200,p),"baseline")
        self.assertEqual(g.see(4,300,p),"baseline")
        self.assertEqual(g.see(5,400,("verified",4,1,1)),"unknown")
    def test_no_missing_or_corrupt_reused_as_zero(self):
        _,fr=self.case("corrupt"); self.assertEqual(fr[2]["receipt"],"failed")
        self.assertIsNone(fr[2]["completed"]);self.assertEqual(fr[2]["provenance"],"independent_readback")
        _,fr=self.case("locked"); self.assertIsNone(fr[2]["completed"])
        self.assertEqual(fr[2]["provenance"],"adapter_status")
    def test_uncommitted_writes_are_invisible(self):
        d,b=self.setup_db()
        with s.conn(d) as writer:
            writer.execute("BEGIN IMMEDIATE");s.step(writer)
            self.assertEqual(s.observe(d,self.seed,b)[1],0)
            writer.commit();self.assertEqual(s.observe(d,self.seed,b)[1],1)
if __name__=="__main__":unittest.main()
