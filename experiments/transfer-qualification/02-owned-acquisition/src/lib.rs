//! Disposable in-process acquisition qualification sketch.
//! This is NOT a runtime authority, cryptographic proof, persistent store or adapter.
//! It demonstrates binding checks after a local trusted verifier has read a fixture.
//! The caller may not construct receipts in production; authority/ownership is out of scope.
#![allow(dead_code)]
mod contract;

use contract::{Episode, Observation, Panel, Sample, Witness};
use std::collections::{BTreeMap, BTreeSet};

type Result<T> = std::result::Result<T, &'static str>;

// This immutable owner-issued context is fixed before a case can be opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Context {
    run: u64,
    adapter: &'static str,
    feature_schema: u16,
    normalizer: u16,
    verifier: &'static str,
    verifier_version: u16,
    session: u64,
    generation: u64,
}

#[derive(Clone, Debug)]
struct Decision {
    context: Context,
    id: u64,
    pre_seq: u64,
    observation: Observation,
    candidate: u8,
}

fn exact_observation(a: &Observation, b: &Observation) -> bool {
    a.id == b.id
        && a.panel == b.panel
        && a.candidates.len() == b.candidates.len()
        && a.candidates.iter().zip(&b.candidates).all(|(a, b)| {
            a.id == b.id
                && a.legal == b.legal
                && a.features.map(f32::to_bits) == b.features.map(f32::to_bits)
        })
}

// A receipt carries the actual independent verifier's read-back identity, not
// a copied policy result. Tests may perturb its fields inside this module.
#[derive(Clone, Debug)]
struct Receipt {
    observed_decision: Decision,
    post_seq: Option<u64>,
    witness: Witness,
}

// Only a fixture verifier's owned, separately constructed read-back record is
// used to produce an envelope. This fixture does not establish real trust or
// independent truth: its known records stand in for that future authority.
struct FixtureVerifier {
    readbacks: Vec<Receipt>,
}
impl FixtureVerifier {
    fn read(&self, id: u64) -> Result<Receipt> {
        let mut matched = self
            .readbacks
            .iter()
            .filter(|r| r.observed_decision.id == id);
        let receipt = matched.next().ok_or("no independently observed record")?;
        if matched.next().is_some() {
            return Err("ambiguous read-back");
        }
        Ok(receipt.clone())
    }
}

#[derive(Debug)]
enum Closed {
    Training(Sample),
    VerifiedHoldout,
    Unknown,
    Interrupted,
}

// One owner, one context, one in-flight decision. No concurrency or store.
struct Gate {
    context: Context,
    panels: BTreeMap<u64, Panel>,
    started_cases: BTreeSet<u64>,
    started_decisions: BTreeSet<u64>,
    sequence: u64,
    pending: Option<Decision>,
}
impl Gate {
    fn new(context: Context, plan: &[(u64, Panel)]) -> Result<Self> {
        let mut panels = BTreeMap::new();
        for &(id, panel) in plan {
            if panels.insert(id, panel).is_some() {
                return Err("duplicate planned case");
            }
        }
        if panels.is_empty()
            || context.session == 0
            || context.generation == 0
            || context.run == 0
            || context.adapter.is_empty()
            || context.verifier.is_empty()
            || context.feature_schema == 0
            || context.normalizer == 0
            || context.verifier_version == 0
        {
            return Err("empty or invalid frozen plan");
        }
        Ok(Self {
            context,
            panels,
            started_cases: BTreeSet::new(),
            started_decisions: BTreeSet::new(),
            sequence: 0,
            pending: None,
        })
    }

    fn begin(&mut self, decision: Decision) -> Result<()> {
        if self.pending.is_some() {
            return Err("one pending decision allowed");
        }
        if decision.context != self.context {
            return Err("foreign context");
        }
        // Membership comes from a frozen case plan, not the episode enum.
        let panel = self
            .panels
            .get(&decision.observation.id)
            .ok_or("unplanned case")?;
        if *panel != decision.observation.panel {
            return Err("forged panel");
        }
        if decision.pre_seq <= self.sequence
            || decision.id == 0
            || self.started_cases.contains(&decision.observation.id)
            || self.started_decisions.contains(&decision.id)
        {
            return Err("stale or replayed decision");
        }
        decision
            .observation
            .validate()
            .map_err(|_| "invalid observation")?;
        if !decision
            .observation
            .candidates
            .iter()
            .any(|c| c.id == decision.candidate && c.legal)
        {
            return Err("selected candidate not legal in frozen observation");
        }
        self.sequence = decision.pre_seq;
        self.started_cases.insert(decision.observation.id);
        self.started_decisions.insert(decision.id);
        self.pending = Some(decision);
        Ok(())
    }

    fn finish(&mut self, receipt: Receipt) -> Result<Closed> {
        let pending = self.pending.as_ref().ok_or("no pending decision")?;
        let read = &receipt.observed_decision;
        if pending.context != read.context
            || pending.id != read.id
            || pending.pre_seq != read.pre_seq
            || pending.candidate != read.candidate
            || !exact_observation(&pending.observation, &read.observation)
        {
            return Err("receipt does not bind to pending observation");
        }
        if receipt.post_seq.is_some_and(|seq| seq <= self.sequence) {
            return Err("post-observation is not newer");
        }
        let closed = match receipt.witness {
            Witness::Unknown => Closed::Unknown,
            Witness::Interrupted => Closed::Interrupted,
            Witness::Verified(outcome) => {
                if receipt.post_seq.is_none() {
                    return Err("verified outcome requires newer observation");
                }
                outcome.validate().map_err(|_| "invalid effect metrics")?;
                if !self.panels[&pending.observation.id].is_training() {
                    Closed::VerifiedHoldout
                } else {
                    // P0 receives the originally frozen observation, never returned
                    // candidate features supplied by the verifier. Validate again.
                    let ep = Episode {
                        observation: pending.observation.clone(),
                        chosen_id: pending.candidate,
                        witness: receipt.witness,
                    };
                    Closed::Training(
                        ep.training_sample()
                            .map_err(|_| "invalid sample")?
                            .ok_or("verified episode had no sample")?,
                    )
                }
            }
        };
        // Failure above leaves the pending decision and counters untouched.
        // Honest Unknown/Interrupted consumes it, without a sample or fabricated
        // post-sequence. A replay may never reopen a closed decision or case.
        if let Some(seq) = receipt.post_seq {
            self.sequence = seq;
        }
        self.pending = None;
        Ok(closed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use contract::{Candidate, Outcome};

    const SOURCE_CASE: u64 = 4294967333;
    const TARGET_CASE: u64 = 12884901900;
    const NEXT_SOURCE_CASE: u64 = SOURCE_CASE + 1;
    const HOLDOUT_CASE: u64 = 8589934606;
    const SOURCE: Context = Context {
        run: 6,
        adapter: "source_fixture",
        feature_schema: 1,
        normalizer: 3,
        verifier: "independent_fixture_truth",
        verifier_version: 2,
        session: 8,
        generation: 4,
    };
    const SOURCE_FEATURES: [f32; 8] = [
        0.5625, 0.6666667, 0.375, 0.625, 0.6875, 0.22916667, 0.625, 1.0,
    ];
    const TARGET_FEATURES: [f32; 8] = [0.75, 0.5, 0.25, 0.75, 0.5625, 1.0, 0.875, 0.5];
    const SOURCE_OUTCOME: Witness = Witness::Verified(Outcome {
        metrics: [1.0, 0.6875, 0.22916667, 0.0],
    });
    const TARGET_OUTCOME: Witness = Witness::Verified(Outcome {
        metrics: [0.7222222, 0.5625, 1.0, 1.0],
    });
    fn ctx_target() -> Context {
        Context {
            run: 7,
            adapter: "target_fixture",
            session: 9,
            ..SOURCE
        }
    }
    fn gate() -> Gate {
        Gate::new(
            SOURCE,
            &[
                (SOURCE_CASE, Panel::SourceTrain),
                (NEXT_SOURCE_CASE, Panel::SourceTrain),
                (HOLDOUT_CASE, Panel::SourceTest),
            ],
        )
        .unwrap()
    }
    fn decision(
        id: u64,
        case: u64,
        panel: Panel,
        seq: u64,
        ctx: Context,
        features: [f32; 8],
    ) -> Decision {
        Decision {
            context: ctx,
            id,
            pre_seq: seq,
            candidate: 1,
            observation: Observation {
                id: case,
                panel,
                candidates: vec![
                    Candidate {
                        id: 1,
                        legal: true,
                        features,
                    },
                    Candidate {
                        id: 2,
                        legal: false,
                        features: [0.25; 8],
                    },
                ],
            },
        }
    }
    fn source() -> Decision {
        decision(
            1,
            SOURCE_CASE,
            Panel::SourceTrain,
            10,
            SOURCE,
            SOURCE_FEATURES,
        )
    }
    // The test fixture verifier has read an independently predetermined post-state.
    // It receives no policy metrics and indexes its own record, not a supplied decision.
    fn readback(d: Decision, post_seq: Option<u64>, witness: Witness) -> Receipt {
        let id = d.id;
        FixtureVerifier {
            readbacks: vec![Receipt {
                observed_decision: d,
                post_seq,
                witness,
            }],
        }
        .read(id)
        .unwrap()
    }
    fn source_receipt() -> Receipt {
        readback(source(), Some(11), SOURCE_OUTCOME)
    }

    #[test]
    fn exact_verified_source_binding_yields_frozen_features_and_effect() {
        let mut g = gate();
        g.begin(source()).unwrap();
        let Closed::Training(s) = g.finish(source_receipt()).unwrap() else {
            panic!()
        };
        assert_eq!(s.features, SOURCE_FEATURES);
        assert_eq!(s.metrics, [1.0, 0.6875, 0.22916667, 0.0]);
        assert_eq!(g.sequence, 11);
        assert!(g.pending.is_none());
    }

    #[test]
    fn frozen_membership_cannot_be_chosen_by_episode_labels() {
        assert!(Gate::new(SOURCE, &[(7, Panel::SourceTrain), (7, Panel::SourceTest)]).is_err());
        let mut g = gate();
        let mut wrong = source();
        wrong.observation.id = HOLDOUT_CASE;
        assert_eq!(g.begin(wrong), Err("forged panel"));
        let mut missing = source();
        missing.observation.id = 999_999;
        assert_eq!(g.begin(missing), Err("unplanned case"));
        let held = decision(
            3,
            HOLDOUT_CASE,
            Panel::SourceTest,
            10,
            SOURCE,
            SOURCE_FEATURES,
        );
        g.begin(held.clone()).unwrap();
        let mut relabel = readback(held.clone(), Some(11), SOURCE_OUTCOME);
        relabel.observed_decision.observation.panel = Panel::SourceTrain;
        assert!(g.finish(relabel).is_err());
        assert!(matches!(
            g.finish(readback(held, Some(11), SOURCE_OUTCOME)),
            Ok(Closed::VerifiedHoldout)
        ));
    }

    #[test]
    fn all_context_fields_bind_both_decision_and_receipt() {
        let variants = [
            Context { run: 99, ..SOURCE },
            Context {
                adapter: "foreign_adapter",
                ..SOURCE
            },
            Context {
                feature_schema: 99,
                ..SOURCE
            },
            Context {
                normalizer: 99,
                ..SOURCE
            },
            Context {
                verifier: "foreign_verifier",
                ..SOURCE
            },
            Context {
                verifier_version: 99,
                ..SOURCE
            },
            Context {
                session: 99,
                ..SOURCE
            },
            Context {
                generation: 99,
                ..SOURCE
            },
        ];
        for context in variants {
            let mut g = gate();
            let mut d = source();
            d.context = context;
            assert_eq!(g.begin(d), Err("foreign context"));
            g.begin(source()).unwrap();
            let mut receipt = source_receipt();
            receipt.observed_decision.context = context;
            assert!(g.finish(receipt).is_err());
            assert!(matches!(
                g.finish(source_receipt()),
                Ok(Closed::Training(_))
            ));
        }
    }

    #[test]
    fn exact_decision_case_pre_sequence_candidate_and_all_features_are_bound() {
        let mut g = gate();
        g.begin(source()).unwrap();
        let transforms: [fn(&mut Receipt); 9] = [
            |r| r.observed_decision.id += 1,
            |r| r.observed_decision.observation.id = TARGET_CASE,
            |r| r.observed_decision.pre_seq += 1,
            |r| r.observed_decision.candidate = 2,
            |r| r.observed_decision.observation.candidates[0].features[0] = 0.1,
            |r| r.observed_decision.observation.candidates[1].features[0] = 0.1,
            |r| r.observed_decision.observation.candidates[1].legal = true,
            |r| r.observed_decision.observation.candidates.reverse(),
            |r| r.observed_decision.observation.candidates[0].id = 5,
        ];
        for change in transforms {
            let mut changed = source_receipt();
            change(&mut changed);
            assert!(g.finish(changed).is_err());
        }
        assert!(matches!(
            g.finish(source_receipt()),
            Ok(Closed::Training(_))
        ));
    }

    #[test]
    fn foreign_verified_effect_with_same_local_candidate_is_refused() {
        let foreign = decision(
            1,
            TARGET_CASE,
            Panel::TargetAdapt,
            10,
            ctx_target(),
            TARGET_FEATURES,
        );
        let receipt = readback(foreign, Some(11), TARGET_OUTCOME);
        let mut g = gate();
        g.begin(source()).unwrap();
        assert_eq!(receipt.observed_decision.candidate, source().candidate);
        // The same independently observed target receipt is admissible only
        // inside its separately frozen owner context and training panel.
        let mut target = Gate::new(ctx_target(), &[(TARGET_CASE, Panel::TargetAdapt)]).unwrap();
        target.begin(receipt.observed_decision.clone()).unwrap();
        let Closed::Training(t) = target.finish(receipt.clone()).unwrap() else {
            panic!()
        };
        assert_eq!(t.metrics, [0.7222222, 0.5625, 1.0, 1.0]);
        assert!(g.finish(receipt).is_err());
        assert!(matches!(
            g.finish(source_receipt()),
            Ok(Closed::Training(_))
        ));
    }

    #[test]
    fn illegal_unknown_candidate_and_malformed_features_never_open_pending() {
        for chosen in [2, 3] {
            let mut g = gate();
            let mut d = source();
            d.candidate = chosen;
            assert!(g.begin(d).is_err());
            assert!(g.pending.is_none());
        }
        let mut g = gate();
        let mut d = source();
        d.observation.candidates[0].features[0] = f32::NAN;
        assert!(g.begin(d).is_err());
        assert!(g.pending.is_none());
    }

    #[test]
    fn verified_needs_new_post_sequence_and_finite_effect() {
        let mut g = gate();
        g.begin(source()).unwrap();
        for seq in [None, Some(0), Some(9), Some(10)] {
            let mut r = source_receipt();
            r.post_seq = seq;
            assert!(g.finish(r).is_err());
        }
        for metrics in [[f32::NAN, 0., 0., 0.], [1., 0., 0., 0.5]] {
            let mut r = source_receipt();
            r.witness = Witness::Verified(Outcome { metrics });
            assert!(g.finish(r).is_err());
        }
        assert!(matches!(
            g.finish(source_receipt()),
            Ok(Closed::Training(_))
        ));
    }

    #[test]
    fn settled_replay_duplicate_cases_and_nonmonotonic_observations_refused() {
        let mut g = gate();
        g.begin(source()).unwrap();
        let mut next = decision(
            2,
            NEXT_SOURCE_CASE,
            Panel::SourceTrain,
            12,
            SOURCE,
            TARGET_FEATURES,
        );
        assert_eq!(g.begin(next.clone()), Err("one pending decision allowed"));
        g.finish(source_receipt()).unwrap();
        assert!(g.finish(source_receipt()).is_err());
        let mut reused = source();
        reused.id = 3;
        reused.pre_seq = 12;
        assert!(g.begin(reused).is_err());
        let mut decision_replay = next.clone();
        decision_replay.id = 1;
        assert!(g.begin(decision_replay).is_err());
        next.pre_seq = 11;
        assert!(g.begin(next.clone()).is_err());
        next.pre_seq = 12;
        g.begin(next.clone()).unwrap();
        assert!(g.finish(source_receipt()).is_err());
        assert!(matches!(
            g.finish(readback(next, Some(13), TARGET_OUTCOME)),
            Ok(Closed::Training(_))
        ));
    }

    #[test]
    fn unknown_and_interrupted_close_without_post_or_sample_and_cannot_replay() {
        for (witness, interrupted) in [(Witness::Unknown, false), (Witness::Interrupted, true)] {
            for panel in [Panel::SourceTrain, Panel::SourceTest] {
                let case = if panel.is_training() {
                    SOURCE_CASE
                } else {
                    HOLDOUT_CASE
                };
                let d = decision(4, case, panel, 10, SOURCE, SOURCE_FEATURES);
                let mut g = gate();
                g.begin(d.clone()).unwrap();
                // Invalid stale pseudo-post cannot be used even for refusal.
                assert!(g.finish(readback(d.clone(), Some(10), witness)).is_err());
                let settled = g.finish(readback(d.clone(), None, witness)).unwrap();
                assert!(if interrupted {
                    matches!(settled, Closed::Interrupted)
                } else {
                    matches!(settled, Closed::Unknown)
                });
                assert_eq!(g.sequence, 10);
                assert!(g
                    .finish(readback(d.clone(), Some(11), SOURCE_OUTCOME))
                    .is_err());
                let mut reopened = d;
                reopened.pre_seq = 12;
                assert!(g.begin(reopened).is_err());
            }
        }
    }

    #[test]
    fn verifier_record_must_exist_and_be_unique() {
        let absent = FixtureVerifier { readbacks: vec![] };
        assert!(absent.read(1).is_err());
        let ambiguous = FixtureVerifier {
            readbacks: vec![source_receipt(), source_receipt()],
        };
        assert!(ambiguous.read(1).is_err());
    }
}

#[cfg(test)]
mod dense;
#[cfg(test)]
mod neural_runtime {
    pub(crate) use crate::dense;
}
#[cfg(test)]
mod model;
#[cfg(all(test, unix))]
mod owned_acquisition;
