"""Mutation and paper counterexamples for the research auditor, without running a game."""
import copy
from pathlib import Path
import unittest
from audit import check_cases, check_plan, check_receipt, check_acquisition, check_partition, check_frozen, panel_check, replay_row, run

D=Path(__file__).parent
def case(split='train'):
    return {'id':'file-'+split+'-000','split':split,'domain':'file','seed':1,
            'routes':[{'hint':0,'coherence':1,'facts':[{'kind':i,'hint':0,'cost':1} for i in range(3 if split=='test' else 2)]} for _ in range(2)]}
def query(r,i,y):return {'route':r,'fact':i,'outcome':y}
def tcase(c):
    return [{'case_id':c['id'],'route':r,'order':list(o),'steps':[query(r,i,'T') for i in o],
             'terminal':('F' if r==0 else 'U') if o==(0,1) else None} for r in range(2) for o in ((0,1),(1,0))]
def row(c):
    return {'case_id':c['id'],'arm':'warm','plan':[[0,[0,1]],[1,[0,1]]],'budget':4,'spent':2,
            'steps':[query(0,0,'T'),query(0,1,'T')],'verdicts':[{'route':0,'outcome':'F'}],'terminal':'F'}
class AuditTests(unittest.TestCase):
    def setUp(self):self.c=case();self.reg={self.c['id']:self.c};self.tr=tcase(self.c);self.r=row(self.c)
    def test_completed_route_is_not_terminal_success(self):
        check_receipt(self.c,self.r);self.r['terminal']='T'
        with self.assertRaises(ValueError):check_receipt(self.c,self.r)
    def test_completion_may_be_unknown(self):
        self.r['terminal']=self.r['verdicts'][0]['outcome']='U';check_receipt(self.c,self.r)
    def test_no_fallback_after_verifier_failure(self):
        self.r['steps'].append(query(1,0,'F'));self.r['spent']=3
        with self.assertRaises(ValueError):check_receipt(self.c,self.r)
    def test_no_charge_for_unfunded_route(self):
        self.r.update(budget=1,spent=0,steps=[],verdicts=[]);check_receipt(self.c,self.r)
        self.r.update(steps=[query(0,0,'T')],spent=1)
        with self.assertRaises(ValueError):check_receipt(self.c,self.r)
    def test_charge_failed_prefix_only(self):
        self.r.update(steps=[query(0,0,'F'),query(1,0,'F')],verdicts=[]);check_receipt(self.c,self.r)
        self.r['spent']=4
        with self.assertRaises(ValueError):check_receipt(self.c,self.r)
    def test_unknown_not_failure_even_if_second_read_fails(self):
        self.r.update(steps=[query(0,0,'U'),query(1,0,'F')],verdicts=[],terminal='U');check_receipt(self.c,self.r)
        self.r['terminal']='F'
        with self.assertRaises(ValueError):check_receipt(self.c,self.r)
    def test_unwitnessed_local_accepted_never_verifies(self):
        self.r.update(steps=[query(0,0,'F'),query(1,0,'F')])
        with self.assertRaises(ValueError):check_receipt(self.c,self.r)
    def test_canonical_settlement_required(self):
        self.assertEqual(len(check_acquisition(self.reg,self.tr)[0]),2)
        self.tr[0]['terminal']=None
        with self.assertRaises(ValueError):check_acquisition(self.reg,self.tr)
    def test_repeated_settlement_not_an_independent_sample(self):
        self.tr[1]['terminal']='F'
        with self.assertRaises(ValueError):check_acquisition(self.reg,self.tr)
    def test_duplicate_trace_does_not_replace_missing_order(self):
        self.tr[1]=copy.deepcopy(self.tr[0])
        with self.assertRaises(ValueError):check_acquisition(self.reg,self.tr)
    def test_repeated_fact_must_match(self):
        self.tr[1]['steps']=[query(0,1,'F')]
        with self.assertRaises(ValueError):check_acquisition(self.reg,self.tr)
    def test_acquisition_must_exclude_test_split(self):
        c=case('test')
        with self.assertRaises(ValueError):check_acquisition({c['id']:c},tcase(c))
    def test_train_width_not_transportable_to_test_family(self):
        self.c['split']='test'
        with self.assertRaises(ValueError):check_cases([self.c])
    def test_duplicate_fact_kind_invalid(self):
        self.c['routes'][0]['facts'][1]['kind']=0
        with self.assertRaises(ValueError):check_cases([self.c])
    def test_broken_partition_is_not_counterbalanced(self):
        reg,n=check_cases([self.c])
        with self.assertRaises(ValueError):check_partition(reg,n)
    def test_changed_frozen_choice_fails(self):
        z=copy.deepcopy(self.r);z['plan']=[]
        with self.assertRaises(ValueError):panel_check(self.reg,[z],[self.r],[4],['warm'],'train')
    def test_missing_arms_not_absorbable_into_denominator(self):
        with self.assertRaises(ValueError):panel_check(self.reg,[self.r],[self.r],[4],['warm','scratch'],'train')
    def test_incomplete_or_repeated_plan_invalid(self):
        for p in ([[0,[0]]],[[0,[0,1]],[0,[1,0]]]):
            with self.assertRaises(ValueError):check_plan(self.c,p)
    def test_frozen_hash_map_rejects_missing_input(self):
        with self.assertRaises(ValueError):check_frozen(D,['nonexistent'])
    def test_roundoff_requires_explicit_portable_replay(self):
        import math
        nearby=[math.nextafter(0.5,1.0)]
        with self.assertRaises(ValueError):replay_row([0.5],nearby,"strict")
        self.assertGreater(replay_row([0.5],nearby,"portable",True),0)

    def test_portable_rejects_mismatch_or_missing_values(self):
        for changed in ([0.50000000000001],[],[0.5,0.5],[float('nan')],[float('inf')]):
            with self.assertRaises(ValueError):replay_row([0.5],changed,"portable",True)

    def test_real_result_mutation_controls(self):
        r=run(D,portable=True)
        self.assertEqual(r['plans_rescored'],3456)
        self.assertEqual(r['test_replays'],3456)
        self.assertEqual(r['census']['routes'],384)
        self.assertEqual(r['registration'],672)

if __name__=='__main__':unittest.main()
