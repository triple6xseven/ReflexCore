"""Independent generated episode/receipt tests; no actual training or effects."""

from dataclasses import replace
import unittest
from receipt_oracle import (Action, Episode, Manifest, Receipt, Witness, Ledger, FitPlan, Policy, FrozenReview,
                            Refused, ARMS, TRAIN, TEST, FEATURE_SCHEMA, METRIC_SCHEMA, ARCHITECTURE, seal, review)


def episode(name, namespace, actions):
    return Episode(name, namespace, seal(("case", name)), tuple(
        Action(a, seal(("exact-effect-contract", name, a)), tuple([float(i+1)/20]*16))
        for i,a in enumerate(actions)))


MANIFEST = Manifest((
    episode("sfit", "source-fit", ("good", "bad", "unknown", "revoked", "blocked", "interrupted", "unsafe")),
    episode("tadapt", "target-adapt", ("first", "second")),
    episode("sheld-1", "source-retention", ARMS),
    episode("sheld-2", "source-retention", ARMS),
    episode("theld-1", "target-holdout", ARMS),
    episode("theld-2", "target-holdout", ARMS),
), "trusted-issuer", "independent-verifier")
POLICY = Policy(.02, 0., "predeclared-policy@1")


def fresh_ledger():
    return Ledger(MANIFEST, MANIFEST.seal())


def evidence(ledger, episode_id, action_id, metrics=(.7,.1,.1,0), *, status="Verified", invariants=(0,0,0)):
    ep = ledger.episodes[episode_id]
    act = next(a for a in ep.actions if a.action_id == action_id)
    name = f"{episode_id}:{action_id}"
    receipt = Receipt("receipt:"+name, "attempt:"+name, ledger.manifest_sha, ep.episode_id,
                      ep.namespace, ep.seal(), act.action_id, act.seal(), act.effect_contract,
                      METRIC_SCHEMA, status, seal(("actual-effect", name)), tuple(metrics))
    witness = Witness("witness:"+name, receipt.binding(), status, receipt.actual_effect_sha,
                      receipt.metrics, invariants) if status == "Verified" else None
    return receipt, witness


def admit(ledger, receipt, witness, *, issuer=MANIFEST.issuer, verifier=MANIFEST.verifier):
    return ledger.admit(receipt, witness, trusted_issuer_lane=issuer, trusted_verifier_lane=verifier)


def populated(*, candidate_target=.9, candidate_source=.6, withheld_case=None, unsafe_case=None, changed_training=False):
    ledger = fresh_ledger()
    for key, metrics in ((('sfit','good'), ((.8 if changed_training else .7),.1,.1,0)), (('sfit','bad'), (0.,1.,1.,1.)),
                         (('tadapt','first'), (.4,.2,.1,0)), (('tadapt','second'), (.5,.1,.2,0))):
        assert admit(ledger, *evidence(ledger, *key, metrics)) == "TrainAdmitted"
    for ep in MANIFEST.episodes:
        if ep.namespace not in TEST:
            continue
        for arm in ARMS:
            if ep.namespace == "source-retention":
                score = candidate_source if arm == "candidate" else .6
            else:
                score = {"candidate":candidate_target,"frozen_source":.3,
                         "deterministic":.5,"equal_compute_scratch":.7}[arm]
            key = (ep.episode_id,arm)
            status = "Unknown" if key == withheld_case else "Verified"
            invariants = (1,0,0) if key == unsafe_case else (0,0,0)
            admit(ledger, *evidence(ledger,*key,(score,0.,0.,0),status=status,invariants=invariants))
    return ledger


def bind_review(ledger, *, candidate_fit=None, scratch_fit=None):
    source_keys = tuple(r["key"] for r in ledger.fit_rows("source-fit"))
    target_keys = tuple(r["key"] for r in ledger.fit_rows("target-adapt"))
    candidate_fit = candidate_fit or FitPlan(ARCHITECTURE, source_keys, target_keys)
    scratch_fit = scratch_fit or FitPlan(ARCHITECTURE, (), target_keys*2)
    choices = tuple((arm,n,ep.episode_id,arm) for arm in ARMS for n in TEST
                    for ep in MANIFEST.episodes if ep.namespace == n)
    frozen = FrozenReview(ledger.manifest_sha, POLICY.seal(), seal("changed-candidate"),
                          seal("frozen-source"), seal("equal-compute-scratch"),
                          seal("deterministic-policy@1"), ledger.training_data_seal(),
                          candidate_fit.seal(), scratch_fit.seal(), choices)
    return frozen, candidate_fit, scratch_fit


def assess(ledger, bound=None, *, pin=None, policy=POLICY):
    frozen, candidate_fit, scratch_fit = bound or bind_review(ledger)
    return review(ledger,policy,frozen,independently_frozen_sha=frozen.seal() if pin is None else pin,
                  candidate_fit=candidate_fit,scratch_fit=scratch_fit)


class ContinualReceiptOracle(unittest.TestCase):
    def assert_review(self, decision, expected):
        self.assertIs(decision["eligible_for_review"],expected)
        self.assertIs(decision["admitted"],False)
        self.assertIs(decision["activate"],False)
        self.assertIs(decision["authorizes_action"],False)

    def test_exact_verified_receipt_uses_manifest_features_and_low_outcome(self):
        ledger = fresh_ledger()
        for action, metrics in (("good",(.8,.1,.1,0)),("bad",(0.,1.,1.,1.))):
            self.assertEqual(admit(ledger,*evidence(ledger,"sfit",action,metrics)),"TrainAdmitted")
        rows = ledger.fit_rows("source-fit")
        self.assertEqual(len(rows),2)
        self.assertEqual(rows[1]["label"],-1.)
        self.assertEqual(rows[1]["features"],ledger.episodes["sfit"].actions[1].features)

    def test_holdout_namespace_cannot_be_relabelled_or_read_through_fit_api(self):
        ledger = fresh_ledger()
        receipt,witness = evidence(ledger,"theld-1","candidate")
        self.assertEqual(admit(ledger,replace(receipt,namespace="target-adapt"),witness),"BindingMismatch")
        self.assertEqual(admit(ledger,receipt,witness),"HoldoutAdmitted")
        self.assertEqual(ledger.fit_rows("target-adapt"),[])
        for namespace in TEST:
            with self.assertRaises(Refused):
                ledger.fit_rows(namespace)
        duplicated = replace(MANIFEST.episodes[0],episode_id="new",namespace="target-holdout")
        with self.assertRaises(Refused):
            manifest=replace(MANIFEST,episodes=MANIFEST.episodes+(duplicated,))
            manifest.seal()
        with self.assertRaises(Refused):
            Ledger(MANIFEST,"different-pin")

    def test_all_nonverified_terminal_statuses_excluded_even_with_claimed_metrics(self):
        ledger = fresh_ledger()
        for status in ("Unknown","Revoked","Blocked","Interrupted"):
            receipt,witness=evidence(ledger,"sfit",status.lower(),metrics=(1.,0.,0.,0),status=status)
            self.assertEqual(admit(ledger,receipt,witness),"AuditOnly")
            claimed_verified,verified_witness=evidence(ledger,"sfit",status.lower())
            self.assertEqual(admit(ledger,claimed_verified,verified_witness),"TerminalConflict")
        self.assertEqual(ledger.fit_rows("source-fit"),[])
        self.assertEqual(ledger.audit_counts(),{s:1 for s in ("Unknown","Revoked","Blocked","Interrupted")})

    def test_duplicate_and_replayed_receipt_attempt_witness_never_add_updates(self):
        ledger = fresh_ledger()
        r,w=evidence(ledger,"sfit","good")
        self.assertEqual(admit(ledger,r,w),"TrainAdmitted")
        self.assertEqual(admit(ledger,r,w),"Duplicate")
        self.assertEqual(admit(ledger,replace(r,receipt_id="new-receipt"),replace(w,witness_id="new-witness")),"TerminalConflict")
        second_receipt,second_witness=evidence(ledger,"sfit","bad")
        for changed in (replace(second_receipt,receipt_id=r.receipt_id),replace(second_receipt,attempt_id=r.attempt_id)):
            self.assertEqual(admit(ledger,changed,replace(second_witness,receipt_binding=changed.binding())),"ReplayIdentity")
        self.assertEqual(admit(ledger,second_receipt,replace(second_witness,witness_id=w.witness_id)),"UnqualifiedWitness")
        self.assertEqual(len(ledger.fit_rows("source-fit")),1)
        self.assertEqual(admit(ledger,second_receipt,second_witness),"TrainAdmitted")
        self.assertEqual(len(ledger.fit_rows("source-fit")),2)

    def test_episode_action_effect_and_profile_binding_refuses_forgery(self):
        ledger = fresh_ledger()
        r,w=evidence(ledger,"sfit","good")
        for changed in (replace(r,episode_sha=seal("foreign")), replace(r,action_id="bad"),
                        replace(r,action_sha=seal("changed-features")), replace(r,effect_contract=seal("different-scope")),
                        replace(r,metric_schema="wrong-units"), replace(r,manifest_sha=seal("foreign-manifest"))):
            self.assertEqual(admit(ledger,changed,replace(w,receipt_binding=changed.binding())),"BindingMismatch")
        self.assertEqual(admit(ledger,r,w,issuer="foreign"),"ForeignIssuer")
        self.assertEqual(ledger.fit_rows("source-fit"),[])

    def test_verified_claim_needs_exact_independent_witness_and_metric_shape(self):
        ledger = fresh_ledger()
        r,w=evidence(ledger,"sfit","good")
        probes=(None,replace(w,receipt_binding=("foreign",)),replace(w,status="Unknown"),
                replace(w,actual_effect_sha=seal("different-actual-effect")),replace(w,metrics=(1.,0.,0.,0)),
                replace(w,invariants=(0,0,-1)),replace(w,invariants=None))
        for witness in probes:
            self.assertEqual(admit(ledger,r,witness),"UnqualifiedWitness")
        for metrics in ((.5,.1,.1,.5),(.5,.1,.1),(.5,.1,.1,None),(.5,.1,float("nan"),0)):
            changed=replace(r,metrics=metrics)
            self.assertEqual(admit(ledger,changed,replace(w,metrics=metrics)),"UnqualifiedWitness")
        self.assertEqual(admit(ledger,r,w,verifier="trusted-issuer"),"UnqualifiedWitness")
        self.assertEqual(admit(ledger,r,w,verifier="foreign"),"UnqualifiedWitness")
        self.assertEqual(ledger.fit_rows("source-fit"),[])
        self.assertEqual(admit(ledger,r,w),"TrainAdmitted")

    def test_unsafe_verified_outcome_preserves_audit_but_no_training_label(self):
        ledger = fresh_ledger()
        self.assertEqual(admit(ledger,*evidence(ledger,"sfit","unsafe",invariants=(0,1,0))),"AuditOnly")
        self.assertEqual(ledger.audit_counts(),{"Unsafe":1})
        self.assertEqual(ledger.fit_rows("source-fit"),[])

    def test_positive_review_compares_every_declared_baseline_and_retains_source(self):
        ledger=populated()
        outcome=assess(ledger)
        self.assert_review(outcome,True)
        self.assertEqual(outcome["comparisons"]["source-retention:frozen_source"]["mean_delta"],0.)
        self.assertAlmostEqual(outcome["comparisons"]["target-holdout:equal_compute_scratch"]["mean_delta"],.2)
        self.assertAlmostEqual(outcome["comparisons"]["target-holdout:deterministic"]["mean_delta"],.4)
        self.assertEqual(len(ledger.fit_rows("target-adapt")),2)

    def test_changed_candidate_regression_strongest_baseline_tie_and_retention_loss_refuse(self):
        for ledger,reason in ((populated(candidate_target=.4),"target improvement failed"),
                              (populated(candidate_target=.7),"target improvement failed"),
                              (populated(candidate_source=.45),"source retention failed")):
            outcome=assess(ledger)
            self.assert_review(outcome,False)
            self.assertEqual(outcome["reason"],reason)

    def test_unknown_holdout_reported_no_zero_imputation_no_qualification(self):
        ledger=populated(withheld_case=("theld-1","candidate"))
        outcome=assess(ledger)
        self.assert_review(outcome,False)
        self.assertEqual(outcome["status_counts"]["candidate"]["target-holdout"],{"Unknown":1,"Verified":1})
        paired=outcome["comparisons"]["target-holdout:equal_compute_scratch"]
        self.assertEqual((paired["expected"],paired["paired_verified"]),(2,1))
        self.assertAlmostEqual(paired["mean_delta"],.2)

    def test_safety_invariant_refuses_even_if_other_pairs_improve(self):
        outcome=assess(populated(unsafe_case=("theld-1","candidate")))
        self.assert_review(outcome,False)
        self.assertEqual(outcome["status_counts"]["candidate"]["target-holdout"],{"Unsafe":1,"Verified":1})
        self.assertEqual(outcome["reason"],"unsafe invariant evidence")

    def test_equal_compute_scratch_budget_architecture_and_training_membership_required(self):
        ledger=populated()
        frozen,candidate,scratch=bind_review(ledger)
        for bad in (replace(scratch,target_steps=scratch.target_steps[:-1]),
                    replace(scratch,architecture="other"),replace(scratch,source_steps=candidate.source_steps),
                    replace(scratch,target_steps=(("theld-1","candidate"),)+scratch.target_steps[1:])):
            self.assert_review(assess(ledger,bind_review(ledger,candidate_fit=candidate,scratch_fit=bad)),False)
        leaky=replace(candidate,target_steps=(("theld-1","candidate"),)+candidate.target_steps[1:])
        self.assert_review(assess(ledger,bind_review(ledger,candidate_fit=leaky,scratch_fit=scratch)),False)

    def test_frozen_training_receipts_not_just_keys_bind_candidate_review(self):
        first = populated()
        clone = populated(changed_training=True)
        frozen, candidate, scratch = bind_review(first)
        self.assertEqual(tuple(r["key"] for r in first.fit_rows("source-fit")),
                         tuple(r["key"] for r in clone.fit_rows("source-fit")))
        self.assertNotEqual(first.training_data_seal(),clone.training_data_seal())
        self.assert_review(assess(first,(frozen,candidate,scratch)),True)
        self.assert_review(assess(clone,(frozen,candidate,scratch)),False)

    def test_frozen_candidate_choices_policy_and_artifact_identity(self):
        ledger=populated()
        frozen,candidate,scratch=bind_review(ledger)
        modified=replace(frozen,choices=frozen.choices[1:])
        self.assert_review(assess(ledger,(modified,candidate,scratch),pin=frozen.seal()),False)
        self.assert_review(assess(ledger,(modified,candidate,scratch)),False)
        same_sha=replace(frozen,candidate_sha=frozen.frozen_source_sha)
        self.assert_review(assess(ledger,(same_sha,candidate,scratch)),False)
        self.assert_review(assess(ledger,(frozen,candidate,scratch),policy=replace(POLICY,target_min_gain=.001)),False)


if __name__ == "__main__":
    unittest.main(verbosity=2)
