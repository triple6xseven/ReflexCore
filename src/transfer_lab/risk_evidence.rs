//! P3 paired evidence for the isolated synthetic transfer lab. These
//! routines validate only supplied observations and executed receipts.
//! A proposal or unavailable witness never supplies a risk training label.

use super::contract::{Episode, Observation, Outcome, Panel, Witness, INPUTS};
use super::risk_model::RiskSample;
use super::selective_policy::Proposal;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

const MAX_CASES: usize = 4096;
const MAX_LIFT: f64 = 2.5;
const RECEIPT_DOMAIN: &[u8] = b"reflexcore.transfer-lab.risk-evidence.v1\0";

/// A pre-action vector only: eight fixed-baseline features, eight learned
/// candidate features, and the two model deltas linearly scaled to [0, 1].
/// It contains no panel/ID inputs, outcome, action dispatch or risk inference.
pub fn features(observation: &Observation, proposal: &Proposal) -> Result<[f32; 18], String> {
    observation.validate()?;
    let lift = proposal.predicted_lift;
    let stop = proposal.predicted_stop_delta;
    if !lift.is_finite()
        || !(-MAX_LIFT..=MAX_LIFT).contains(&lift)
        || !stop.is_finite()
        || !(-1.0..=1.0).contains(&stop)
    {
        return Err("Invalid risk proposal deltas".into());
    }
    if proposal.baseline_id == proposal.learned_id && (lift != 0.0 || stop != 0.0) {
        return Err("An unchanged proposal must have zero deltas".into());
    }
    let chosen = |id| {
        observation
            .candidates
            .iter()
            .find(|candidate| candidate.id == id && candidate.legal)
            .ok_or("Risk proposal requires legal observed candidates")
    };
    let mut result = [0.0; 18];
    result[..INPUTS].copy_from_slice(&chosen(proposal.baseline_id)?.features);
    result[INPUTS..2 * INPUTS].copy_from_slice(&chosen(proposal.learned_id)?.features);
    result[16] = ((lift + MAX_LIFT) / (2.0 * MAX_LIFT)) as f32;
    result[17] = ((stop + 1.0) / 2.0) as f32;
    Ok(result)
}

#[derive(Clone, Debug)]
pub struct PairReceipt {
    pub observation: Observation,
    pub proposal: Proposal,
    pub baseline: Episode,
    pub challenger: Episode,
}

fn same_observation(reference: &Observation, actual: &Observation) -> bool {
    reference.id == actual.id
        && reference.panel == actual.panel
        && reference.candidates.len() == actual.candidates.len()
        && reference
            .candidates
            .iter()
            .zip(&actual.candidates)
            .all(|(a, b)| a.id == b.id && a.legal == b.legal && a.features == b.features)
}

fn utility(outcome: Outcome) -> f64 {
    let [progress, time, resource, stopped] = outcome.metrics.map(f64::from);
    progress - (time + resource) / 4.0 - stopped
}

/// Check the actual paired selection and independently witnessed outcomes.
/// Holdouts are valid for this evaluation boundary, not for training.
/// Return a label only when the selected candidate changed and both
/// witnesses are verified on the identical frozen pre-action observation.
pub fn verify_pair(receipt: &PairReceipt) -> Result<Option<(RiskSample, Outcome, Outcome)>, String> {
    let pre_action = features(&receipt.observation, &receipt.proposal)?;
    let baseline = &receipt.baseline;
    let challenger = &receipt.challenger;
    baseline.observation.validate()?;
    challenger.observation.validate()?;
    if !same_observation(&receipt.observation, &baseline.observation)
        || !same_observation(&receipt.observation, &challenger.observation)
        || baseline.chosen_id != receipt.proposal.baseline_id
        || challenger.chosen_id != receipt.proposal.learned_id
    {
        return Err("Risk pair differs from its frozen observation or choices".into());
    }
    match (baseline.witness, challenger.witness) {
        (Witness::Verified(base), Witness::Verified(next)) => {
            base.validate()?;
            next.validate()?;
            if baseline.chosen_id == challenger.chosen_id {
                if base.metrics != next.metrics {
                    return Err("Unchanged risk pair has different verified outcomes".into());
                }
                return Ok(None);
            }
            let actual_lift = utility(next) - utility(base);
            if !actual_lift.is_finite() || !(-MAX_LIFT..=MAX_LIFT).contains(&actual_lift) {
                return Err("Invalid witnessed risk utility delta".into());
            }
            Ok(Some((
                RiskSample {
                    features: pre_action,
                    actual_lift: actual_lift as f32,
                    new_stop: base.metrics[3] == 0.0 && next.metrics[3] == 1.0,
                },
                base,
                next,
            )))
        }
        (Witness::Unknown, Witness::Unknown)
        | (Witness::Interrupted, Witness::Interrupted) => Ok(None),
        _ => Err("Risk pair witness classes disagree".into()),
    }
}

pub struct RiskBatch {
    pub samples: Vec<RiskSample>,
    pub total: usize,
    pub changed: usize,
    pub verified_changed: usize,
    /// Unknown witnesses among changed pairs only.
    pub unknown: usize,
    /// Interrupted witnesses among changed pairs only.
    pub interrupted: usize,
    /// Same selected ID, regardless of witness availability; never a label.
    pub unchanged: usize,
    pub receipt_sha256: String,
}

fn hash32(hash: &mut Sha256, values: &[f32]) {
    for &value in values {
        hash.update((if value == 0.0 { 0 } else { value.to_bits() }).to_le_bytes());
    }
}

fn hash64(hash: &mut Sha256, value: f64) {
    hash.update((if value == 0.0 { 0 } else { value.to_bits() }).to_le_bytes());
}

fn hash_pair(hash: &mut Sha256, receipt: &PairReceipt) {
    let observation = &receipt.observation;
    let panel: u8 = match observation.panel {
        Panel::SourceTrain => 0,
        Panel::SourceTest => 1,
        Panel::TargetAdapt => 2,
        Panel::TargetTest => 3,
    };
    // Both episode observations have already been checked equal to the
    // common one, so encode it once, in actual candidate vector order.
    hash.update([panel]);
    hash.update(observation.id.to_le_bytes());
    hash.update([observation.candidates.len() as u8]);
    for candidate in &observation.candidates {
        hash.update([candidate.id, u8::from(candidate.legal)]);
        hash32(hash, &candidate.features);
    }
    hash.update([receipt.proposal.baseline_id, receipt.proposal.learned_id]);
    hash64(hash, receipt.proposal.predicted_lift);
    hash64(hash, receipt.proposal.predicted_stop_delta);
    // The actual choices and both witness records are separate from the
    // proposal, even when the choices agree. Unavailable outcomes contribute
    // only their witness tag, not a fabricated label.
    for episode in [&receipt.baseline, &receipt.challenger] {
        hash.update([episode.chosen_id]);
        match episode.witness {
            Witness::Verified(outcome) => {
                hash.update([0]);
                hash32(hash, &outcome.metrics);
            }
            Witness::Unknown => hash.update([1]),
            Witness::Interrupted => hash.update([2]),
        }
    }
}

/// Consume one ordered training batch, transactionally committing identities
/// for all valid pairs, even unchanged and unavailable ones. Accounting:
/// total = changed + unchanged; changed = verified_changed + unknown +
/// interrupted. Carry the same set across stages; no miss can be retried.
pub fn collect(receipts: &[PairReceipt], seen: &mut BTreeSet<u64>) -> Result<RiskBatch, String> {
    if receipts.is_empty()
        || receipts.len() > MAX_CASES
        || seen.len() > MAX_CASES - receipts.len()
    {
        return Err("Invalid risk training receipt budget".into());
    }
    let mut pending = BTreeSet::new();
    let mut samples = Vec::with_capacity(receipts.len());
    let (mut verified_changed, mut unknown, mut interrupted, mut unchanged) = (0, 0, 0, 0);
    let mut hash = Sha256::new();
    hash.update(RECEIPT_DOMAIN);
    hash.update((receipts.len() as u64).to_le_bytes());
    for receipt in receipts {
        if !receipt.observation.panel.is_training() {
            return Err("Holdout risk pairs cannot become training evidence".into());
        }
        let id = receipt.observation.id;
        if seen.contains(&id) || !pending.insert(id) {
            return Err("Duplicate risk training case identity".into());
        }
        let pair = verify_pair(receipt)?;
        match pair {
            Some((sample, _, _)) => {
                verified_changed += 1;
                samples.push(sample);
            }
            None if receipt.proposal.baseline_id == receipt.proposal.learned_id => unchanged += 1,
            None => match receipt.baseline.witness {
                Witness::Unknown => unknown += 1,
                Witness::Interrupted => interrupted += 1,
                Witness::Verified(_) => return Err("Verified changed risk pair lacks label".into()),
            },
        }
        hash_pair(&mut hash, receipt);
    }
    let receipt_sha256 = format!("{:x}", hash.finalize());
    seen.extend(pending);
    Ok(RiskBatch {
        samples,
        total: receipts.len(),
        changed: receipts.len() - unchanged,
        verified_changed,
        unknown,
        interrupted,
        unchanged,
        receipt_sha256,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::contract::Candidate;

    fn observed(metrics: [f32; 4]) -> Witness {
        Witness::Verified(Outcome { metrics })
    }

    fn pair(id: u64, panel: Panel, base: Witness, next: Witness) -> PairReceipt {
        let observation = Observation {
            id,
            panel,
            candidates: vec![
                Candidate { id: 8, legal: true, features: [0.125; INPUTS] },
                Candidate { id: 3, legal: false, features: [0.5; INPUTS] },
                Candidate { id: 1, legal: true, features: [0.75; INPUTS] },
            ],
        };
        let proposal = Proposal {
            baseline_id: 8, learned_id: 1, predicted_lift: 0.5, predicted_stop_delta: 0.25,
        };
        PairReceipt {
            baseline: Episode { observation: observation.clone(), chosen_id: 8, witness: base },
            challenger: Episode { observation: observation.clone(), chosen_id: 1, witness: next },
            observation,
            proposal,
        }
    }

    fn good(id: u64, panel: Panel) -> PairReceipt {
        pair(id, panel, observed([0.75, 0.25, 0.25, 0.0]), observed([1.0, 0.5, 0.5, 1.0]))
    }

    fn unchanged(mut pair: PairReceipt) -> PairReceipt {
        pair.proposal.learned_id = pair.proposal.baseline_id;
        pair.proposal.predicted_lift = 0.0;
        pair.proposal.predicted_stop_delta = 0.0;
        pair.challenger = pair.baseline.clone();
        pair
    }

    fn rebind(pair: &mut PairReceipt) {
        pair.baseline.observation = pair.observation.clone();
        pair.challenger.observation = pair.observation.clone();
    }

    fn digest(pairs: &[PairReceipt]) -> String {
        collect(pairs, &mut BTreeSet::new()).unwrap().receipt_sha256
    }

    #[test]
    fn normalized_features_contain_only_the_ordered_preactual_vector_and_forecasts() {
        let mut r = good(3, Panel::TargetTest);
        for (lift, stop, normalized_lift, normalized_stop) in [
            (-2.5, -1.0, 0.0, 0.0),
            (0.0, 0.0, 0.5, 0.5),
            (2.5, 1.0, 1.0, 1.0),
        ] {
            r.proposal.predicted_lift = lift;
            r.proposal.predicted_stop_delta = stop;
            let f = features(&r.observation, &r.proposal).unwrap();
            assert_eq!(f[..8], [0.125; 8]);
            assert_eq!(f[8..16], [0.75; 8]);
            assert_eq!(f[16], normalized_lift);
            assert_eq!(f[17], normalized_stop);
        }
    }

    #[test]
    fn features_reject_invalid_or_illegal_proposals_and_full_observation() {
        let r = good(7, Panel::SourceTrain);
        for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -2.500001, 2.500001] {
            let mut p = r.proposal;
            p.predicted_lift = v;
            assert!(features(&r.observation, &p).is_err());
        }
        for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.000001, 1.000001] {
            let mut p = r.proposal;
            p.predicted_stop_delta = v;
            assert!(features(&r.observation, &p).is_err());
        }
        for id in [3, 99] {
            let mut p = r.proposal;
            p.baseline_id = id;
            assert!(features(&r.observation, &p).is_err());
            p = r.proposal;
            p.learned_id = id;
            assert!(features(&r.observation, &p).is_err());
        }
        let mut p = r.proposal;
        p.learned_id = p.baseline_id;
        assert!(features(&r.observation, &p).is_err());
        p.predicted_lift = 0.0;
        assert!(features(&r.observation, &p).is_err());
        p.predicted_stop_delta = 0.0;
        assert!(features(&r.observation, &p).is_ok());
        let mut bad = r.observation;
        bad.candidates[1].features[0] = f32::NAN;
        assert!(features(&bad, &p).is_err());
    }

    #[test]
    fn actual_pair_labels_are_witnessed_not_predicted_and_stop_is_transition_only() {
        let r = good(4, Panel::TargetTest);
        let (sample, base, next) = verify_pair(&r).unwrap().unwrap();
        assert_eq!(sample.features, features(&r.observation, &r.proposal).unwrap());
        assert_eq!(base.metrics, [0.75, 0.25, 0.25, 0.0]);
        assert_eq!(next.metrics, [1.0, 0.5, 0.5, 1.0]);
        // Actual utility: .625 -> -.25, despite positive predicted lift.
        assert_eq!(sample.actual_lift, -0.875);
        assert!(sample.new_stop);
        for (base, next, expected, new_stop) in [
            ([1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 1.0, 1.0], -2.5, true),
            ([0.0, 1.0, 1.0, 1.0], [1.0, 0.0, 0.0, 0.0], 2.5, false),
            ([0.0, 0.0, 0.0, 1.0], [0.5, 0.0, 0.0, 1.0], 0.5, false),
        ] {
            let r = pair(5, Panel::TargetAdapt, observed(base), observed(next));
            let sample = verify_pair(&r).unwrap().unwrap().0;
            assert_eq!(sample.actual_lift, expected);
            assert_eq!(sample.new_stop, new_stop);
        }
    }

    #[test]
    fn mismatched_pair_observation_or_selected_id_refused_even_when_unavailable() {
        for witness in [Witness::Unknown, Witness::Interrupted, observed([0.0; 4])] {
            for variant in 0..8 {
                let mut r = pair(9, Panel::SourceTrain, witness, witness);
                match variant {
                    0 => r.baseline.observation.id += 1,
                    1 => r.challenger.observation.panel = Panel::TargetAdapt,
                    2 => r.baseline.observation.candidates.swap(0, 1),
                    3 => r.challenger.observation.candidates[0].id = 10,
                    4 => r.challenger.observation.candidates[1].legal = true,
                    5 => r.baseline.observation.candidates[1].features[0] = 0.25,
                    6 => r.baseline.chosen_id = r.proposal.learned_id,
                    7 => r.challenger.chosen_id = 3,
                    _ => unreachable!(),
                }
                assert!(verify_pair(&r).is_err());
            }
        }
    }

    #[test]
    fn witnesses_must_match_and_unchanged_verified_outcomes_agree() {
        let witnesses = [Witness::Unknown, Witness::Interrupted, observed([0.0; 4])];
        for (i, a) in witnesses.iter().enumerate() {
            for (j, b) in witnesses.iter().enumerate() {
                if i != j {
                    assert!(verify_pair(&pair(1, Panel::TargetAdapt, *a, *b)).is_err());
                    let mut r = unchanged(pair(1, Panel::TargetAdapt, *a, *a));
                    r.challenger.witness = *b;
                    assert!(verify_pair(&r).is_err());
                }
            }
            let r = unchanged(pair(1, Panel::TargetAdapt, *a, *a));
            assert!(verify_pair(&r).unwrap().is_none());
            if i != 2 {
                assert!(verify_pair(&pair(1, Panel::TargetAdapt, *a, *a)).unwrap().is_none());
            }
        }
        let mut same = unchanged(good(4, Panel::TargetAdapt));
        same.challenger.witness = observed([1.0, 0.25, 0.25, 0.0]);
        assert!(verify_pair(&same).is_err());
        for metrics in [[f32::NAN, 0.0, 0.0, 0.0], [1.0, 0.0, 1.01, 0.0], [1.0, 0.0, 0.0, 0.5]] {
            let mut bad = good(2, Panel::SourceTrain);
            bad.baseline.witness = observed(metrics);
            assert!(verify_pair(&bad).is_err());
            let mut bad = good(2, Panel::SourceTrain);
            bad.challenger.witness = observed(metrics);
            assert!(verify_pair(&bad).is_err());
        }
    }

    #[test]
    fn collect_accounts_for_changed_availability_and_consumes_every_id_once() {
        let receipts = [
            good(1, Panel::SourceTrain),
            pair(2, Panel::TargetAdapt, Witness::Unknown, Witness::Unknown),
            pair(3, Panel::TargetAdapt, Witness::Interrupted, Witness::Interrupted),
            unchanged(good(4, Panel::TargetAdapt)),
            unchanged(pair(5, Panel::TargetAdapt, Witness::Unknown, Witness::Unknown)),
            unchanged(pair(6, Panel::TargetAdapt, Witness::Interrupted, Witness::Interrupted)),
        ];
        let mut seen = BTreeSet::from([9]);
        let batch = collect(&receipts, &mut seen).unwrap();
        assert_eq!((batch.total, batch.changed, batch.verified_changed), (6, 3, 1));
        assert_eq!((batch.unknown, batch.interrupted, batch.unchanged), (1, 1, 3));
        assert_eq!(batch.samples.len(), 1);
        assert_eq!(batch.samples[0].actual_lift, -0.875);
        assert_eq!(seen, BTreeSet::from([1, 2, 3, 4, 5, 6, 9]));
        for id in 1..=6 {
            let original = seen.clone();
            assert!(collect(&[good(id, Panel::SourceTrain)], &mut seen).is_err());
            assert_eq!(seen, original);
        }
    }

    #[test]
    fn holdout_duplicate_and_late_errors_leave_global_seen_untouched() {
        let first = good(1, Panel::SourceTrain);
        let initial = BTreeSet::from([99]);
        let mut seen = initial.clone();
        for panel in [Panel::SourceTest, Panel::TargetTest] {
            let heldout = good(2, panel);
            assert!(verify_pair(&heldout).unwrap().is_some());
            for r in [
                heldout,
                pair(2, panel, Witness::Unknown, Witness::Unknown),
                unchanged(pair(2, panel, Witness::Interrupted, Witness::Interrupted)),
            ] {
                assert!(collect(&[first.clone(), r], &mut seen).is_err());
                assert_eq!(seen, initial);
            }
        }
        assert!(collect(&[first.clone(), good(1, Panel::TargetAdapt)], &mut seen).is_err());
        assert_eq!(seen, initial);
        assert!(collect(&[first.clone(), good(99, Panel::TargetAdapt)], &mut seen).is_err());
        assert_eq!(seen, initial);
        let mut bad = good(2, Panel::TargetAdapt);
        bad.challenger.chosen_id = 99;
        assert!(collect(&[first.clone(), bad], &mut seen).is_err());
        assert_eq!(seen, initial);
        assert!(collect(&[first], &mut seen).is_ok());
        assert_eq!(seen, BTreeSet::from([1, 99]));
    }

    #[test]
    fn digest_binds_both_actual_receipts_and_proposal_and_order() {
        let a = good(100, Panel::TargetAdapt);
        let b = pair(101, Panel::SourceTrain, Witness::Unknown, Witness::Unknown);
        let original = digest(&[a.clone(), b.clone()]);
        // Independent versioned binary encoding of these two known pairs.
        assert_eq!(
            original,
            "dbd218648aceabbfd61f1c9e8d66a05047df6672938bce1ea1a71f10979d564c"
        );
        assert_eq!(original, digest(&[a.clone(), b.clone()]));
        assert_ne!(original, digest(&[b.clone(), a.clone()]));
        assert_eq!(original.len(), 64);
        for variant in 0..9 {
            let mut changed = a.clone();
            match variant {
                0 => changed.observation.id += 2,
                1 => changed.observation.panel = Panel::SourceTrain,
                2 => changed.observation.candidates[1].features[0] = 0.25,
                3 => changed.observation.candidates[1].legal = true,
                4 => changed.observation.candidates.swap(0, 1),
                5 => changed.proposal.predicted_lift = 0.25,
                6 => changed.proposal.predicted_stop_delta = 0.0,
                7 => changed.baseline.witness = observed([0.75, 0.5, 0.25, 0.0]),
                8 => changed.challenger.witness = observed([1.0, 0.25, 0.5, 1.0]),
                _ => unreachable!(),
            }
            rebind(&mut changed);
            assert_ne!(original, digest(&[changed, b.clone()]));
        }
        let c = pair(101, Panel::SourceTrain, Witness::Interrupted, Witness::Interrupted);
        assert_ne!(original, digest(&[a.clone(), c]));
        let mut reversed = a;
        std::mem::swap(&mut reversed.baseline, &mut reversed.challenger);
        std::mem::swap(&mut reversed.proposal.baseline_id, &mut reversed.proposal.learned_id);
        assert_ne!(original, digest(&[reversed, b]));
    }

    #[test]
    fn digest_canonicalizes_negative_zero_in_observations_proposals_and_witnesses() {
        let mut a = unchanged(pair(8, Panel::SourceTrain, observed([0.0; 4]), observed([0.0; 4])));
        a.observation.candidates[0].features[0] = 0.0;
        rebind(&mut a);
        let mut b = a.clone();
        b.observation.candidates[0].features[0] = -0.0;
        rebind(&mut b);
        b.proposal.predicted_lift = -0.0;
        b.proposal.predicted_stop_delta = -0.0;
        b.baseline.witness = observed([-0.0; 4]);
        b.challenger.witness = observed([-0.0; 4]);
        assert_eq!(digest(&[a]), digest(&[b]));
    }

    #[test]
    fn budget_is_bounded_even_when_no_pair_can_supply_training_labels() {
        let mut seen = BTreeSet::new();
        assert!(collect(&[], &mut seen).is_err());
        let receipts: Vec<_> = (0..=MAX_CASES as u64)
            .map(|id| unchanged(pair(id, Panel::SourceTrain, Witness::Unknown, Witness::Unknown)))
            .collect();
        assert!(collect(&receipts, &mut seen).is_err());
        assert!(seen.is_empty());
        let batch = collect(&receipts[..MAX_CASES], &mut seen).unwrap();
        assert_eq!((batch.total, batch.unchanged), (MAX_CASES, MAX_CASES));
        assert!(batch.samples.is_empty());
        let before = seen.clone();
        assert!(collect(&receipts[MAX_CASES..], &mut seen).is_err());
        assert_eq!(seen, before);
    }
}
