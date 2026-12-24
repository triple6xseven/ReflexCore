//! A bounded training receipt boundary for the synthetic transfer lab only.
//!
//! Case IDs are consumed exactly once, including missing and interrupted
//! outcomes. A receipt records actual pre-action observations and independent
//! witness status; only a verified observation supplies a training label.
//! Nothing here runs an action, consults a model, or persists experience.

use super::contract::{Episode, Outcome, Panel, Sample, Witness};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

const MAX_CASES: usize = 4096;
const MAX_FIT_SAMPLES: usize = 4096;
const RECEIPT_DOMAIN: &[u8] = b"reflexcore.transfer-lab.progression-receipts.v1\0";

#[derive(Debug)]
pub struct TrainingBatch {
    pub samples: Vec<Sample>,
    pub verified: usize,
    pub unknown: usize,
    pub interrupted: usize,
    pub receipt_sha256: String,
}

fn hash_values(hash: &mut Sha256, values: &[f32]) {
    for &value in values {
        // The contract validated finiteness and normalization. Negative
        // zero is numerically equivalent and has one canonical encoding.
        let bits = if value == 0.0 { 0 } else { value.to_bits() };
        hash.update(bits.to_le_bytes());
    }
}

fn hash_episode(hash: &mut Sha256, episode: &Episode) {
    let observation = &episode.observation;
    let panel: u8 = match observation.panel {
        Panel::SourceTrain => 0,
        Panel::SourceTest => 1,
        Panel::TargetAdapt => 2,
        Panel::TargetTest => 3,
    };
    hash.update([panel]);
    hash.update(observation.id.to_le_bytes());
    hash.update([observation.candidates.len() as u8]);
    // Keep the vector actually presented to the policy, including options
    // not selected, its order, and the environment's legality markers.
    for candidate in &observation.candidates {
        hash.update([candidate.id, u8::from(candidate.legal)]);
        hash_values(hash, &candidate.features);
    }
    hash.update([episode.chosen_id]);
    match episode.witness {
        Witness::Verified(outcome) => {
            hash.update([0]);
            hash_values(hash, &outcome.metrics);
        }
        Witness::Unknown => hash.update([1]),
        Witness::Interrupted => hash.update([2]),
    }
}

/// Validate and consume one ordered batch of observed training episodes.
/// The returned samples keep the input order, omitting unavailable labels.
/// All valid case IDs, not just verified samples, are entered into `seen`
/// atomically with respect to validation of the whole batch. Carry the same
/// set across stages; an unavailable outcome never permits another attempt.
pub fn collect(
    episodes: &[Episode],
    seen: &mut BTreeSet<u64>,
) -> Result<TrainingBatch, String> {
    if episodes.is_empty()
        || episodes.len() > MAX_CASES
        || seen.len() > MAX_CASES - episodes.len()
    {
        return Err("Invalid progression training receipt budget".into());
    }

    let mut pending = BTreeSet::new();
    let mut samples = Vec::with_capacity(episodes.len());
    let (mut verified, mut unknown, mut interrupted) = (0, 0, 0);
    let mut hash = Sha256::new();
    hash.update(RECEIPT_DOMAIN);
    hash.update((episodes.len() as u64).to_le_bytes());
    for episode in episodes {
        let id = episode.observation.id;
        if seen.contains(&id) || !pending.insert(id) {
            return Err("Duplicate progression training case identity".into());
        }
        // Reuse the contract's complete observation, legality, panel, and
        // witnessed metric checks for every episode, including unlabeled ones.
        let sample = episode.training_sample()?;
        match (episode.witness, sample) {
            (Witness::Verified(_), Some(sample)) => {
                verified += 1;
                samples.push(sample);
            }
            (Witness::Unknown, None) => unknown += 1,
            (Witness::Interrupted, None) => interrupted += 1,
            _ => return Err("Progression training receipt and label disagree".into()),
        }
        hash_episode(&mut hash, episode);
    }

    let receipt_sha256 = format!("{:x}", hash.finalize());
    seen.extend(pending);
    Ok(TrainingBatch {
        samples,
        verified,
        unknown,
        interrupted,
        receipt_sha256,
    })
}

fn validate_samples(samples: &[Sample]) -> Result<(), String> {
    for sample in samples {
        if !sample
            .features
            .iter()
            .all(|v| v.is_finite() && (0.0..=1.0).contains(v))
        {
            return Err("Invalid progression replay feature".into());
        }
        Outcome {
            metrics: sample.metrics,
        }
        .validate()?;
    }
    Ok(())
}

/// Interleave exactly one previously collected source sample after each
/// target sample, cycling through source order from `offset % source.len()`.
/// Both complete input slices must be valid and bounded. This is a fixed
/// in-memory schedule, not a resampling of actions or substitute for receipts.
pub fn interleave_replay(
    target: &[Sample],
    source: &[Sample],
    offset: usize,
) -> Result<Vec<Sample>, String> {
    if target.is_empty()
        || source.is_empty()
        || target.len() > MAX_FIT_SAMPLES / 2
        || source.len() > MAX_FIT_SAMPLES
    {
        return Err("Invalid progression replay sample budget".into());
    }
    validate_samples(target)?;
    validate_samples(source)?;

    let mut replay = Vec::with_capacity(target.len() * 2);
    let mut index = offset % source.len();
    for sample in target {
        replay.push(*sample);
        replay.push(source[index]);
        index = (index + 1) % source.len();
    }
    Ok(replay)
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::contract::{Candidate, Observation, INPUTS, OUTPUTS};

    fn episode(id: u64, panel: Panel, witness: Witness) -> Episode {
        Episode {
            observation: Observation {
                id,
                panel,
                candidates: vec![
                    Candidate { id: 3, legal: true, features: [0.125; INPUTS] },
                    Candidate { id: 4, legal: false, features: [0.5; INPUTS] },
                    Candidate { id: 1, legal: true, features: [0.25; INPUTS] },
                ],
            },
            chosen_id: 1,
            witness,
        }
    }

    fn verified() -> Witness {
        Witness::Verified(Outcome { metrics: [0.75, 0.5, 0.25, 1.0] })
    }

    fn digest(episodes: &[Episode]) -> String {
        collect(episodes, &mut BTreeSet::new()).unwrap().receipt_sha256
    }

    #[test]
    fn only_verified_chosen_pairs_become_samples_in_original_order() {
        let mut episodes = vec![
            episode(10, Panel::SourceTrain, verified()),
            episode(20, Panel::TargetAdapt, Witness::Unknown),
            episode(30, Panel::TargetAdapt, Witness::Interrupted),
            episode(40, Panel::TargetAdapt, verified()),
        ];
        episodes[3].chosen_id = 3;
        let mut seen = BTreeSet::from([5]);
        let batch = collect(&episodes, &mut seen).unwrap();
        assert_eq!((batch.verified, batch.unknown, batch.interrupted), (2, 1, 1));
        assert_eq!(batch.samples.len(), 2);
        assert_eq!(batch.samples[0].features, [0.25; INPUTS]);
        assert_eq!(batch.samples[1].features, [0.125; INPUTS]);
        assert_eq!(batch.samples[0].metrics, [0.75, 0.5, 0.25, 1.0]);
        assert_eq!(batch.samples[1].metrics, batch.samples[0].metrics);
        assert_eq!(seen, BTreeSet::from([5, 10, 20, 30, 40]));
        assert_eq!(batch.receipt_sha256.len(), 64);
        assert!(batch.receipt_sha256.bytes().all(|b| b.is_ascii_hexdigit()));
    }

    #[test]
    fn unavailable_batch_consumes_attempts_but_no_labels_and_cannot_retry() {
        let a = episode(1, Panel::TargetAdapt, Witness::Unknown);
        let b = episode(2, Panel::TargetAdapt, Witness::Interrupted);
        let mut seen = BTreeSet::new();
        let batch = collect(&[a.clone(), b.clone()], &mut seen).unwrap();
        assert_eq!((batch.verified, batch.unknown, batch.interrupted), (0, 1, 1));
        assert!(batch.samples.is_empty());
        assert_eq!(seen, BTreeSet::from([1, 2]));
        for mut retry in [a, b] {
            retry.witness = verified();
            retry.observation.panel = Panel::SourceTrain;
            assert!(collect(&[retry], &mut seen).is_err());
            assert_eq!(seen, BTreeSet::from([1, 2]));
        }
    }

    #[test]
    fn holdout_rejected_even_without_label_and_whole_batch_rolls_back() {
        for panel in [Panel::SourceTest, Panel::TargetTest] {
            for witness in [verified(), Witness::Unknown, Witness::Interrupted] {
                let mut seen = BTreeSet::from([9]);
                let batch = [
                    episode(1, Panel::SourceTrain, verified()),
                    episode(2, panel, witness),
                ];
                assert!(collect(&batch, &mut seen).is_err());
                assert_eq!(seen, BTreeSet::from([9]));
                assert!(collect(&batch[..1], &mut seen).is_ok());
            }
        }
    }

    #[test]
    fn duplicate_within_batch_or_across_stage_rolls_back_pending_ids() {
        let mut seen = BTreeSet::from([5]);
        let a = episode(1, Panel::SourceTrain, verified());
        let b = episode(1, Panel::TargetAdapt, Witness::Unknown);
        assert!(collect(&[a.clone(), b], &mut seen).is_err());
        assert_eq!(seen, BTreeSet::from([5]));
        let b = episode(5, Panel::TargetAdapt, Witness::Interrupted);
        assert!(collect(&[a.clone(), b], &mut seen).is_err());
        assert_eq!(seen, BTreeSet::from([5]));
        assert!(collect(&[a], &mut seen).is_ok());
        assert_eq!(seen, BTreeSet::from([1, 5]));
    }

    #[test]
    fn illegal_absent_ambiguous_and_invalid_numeric_attempts_roll_back() {
        let first = episode(1, Panel::SourceTrain, verified());
        let mut seen = BTreeSet::from([90]);
        for witness in [verified(), Witness::Unknown, Witness::Interrupted] {
            for chosen_id in [4, 17] {
                let mut bad = episode(2, Panel::TargetAdapt, witness);
                bad.chosen_id = chosen_id;
                assert!(collect(&[first.clone(), bad], &mut seen).is_err());
                assert_eq!(seen, BTreeSet::from([90]));
            }
            let mut bad = episode(2, Panel::TargetAdapt, witness);
            bad.observation.candidates[0].id = bad.chosen_id;
            assert!(collect(&[first.clone(), bad], &mut seen).is_err());
            let mut bad = episode(2, Panel::TargetAdapt, witness);
            // Even the unchosen pre-action evidence must be valid.
            bad.observation.candidates[1].features[0] = f32::NAN;
            assert!(collect(&[first.clone(), bad], &mut seen).is_err());
            assert_eq!(seen, BTreeSet::from([90]));
        }
        for metrics in [[1.0, 0.0, 1.01, 1.0], [1.0, 0.0, 0.0, 0.5], [f32::INFINITY, 0.0, 0.0, 0.0]] {
            let bad = episode(2, Panel::TargetAdapt, Witness::Verified(Outcome { metrics }));
            assert!(collect(&[first.clone(), bad], &mut seen).is_err());
            assert_eq!(seen, BTreeSet::from([90]));
        }
    }

    #[test]
    fn receipt_digest_binds_actual_decision_order_and_all_evidence() {
        let a = episode(100, Panel::SourceTrain, verified());
        let b = episode(101, Panel::TargetAdapt, Witness::Unknown);
        let baseline = digest(&[a.clone(), b.clone()]);
        // Independent versioned binary encoding of these two known receipts.
        assert_eq!(
            baseline,
            "c1be2af252a85637424115b0f474421d328fbbaee6fbb8617f80aa5772b01f77"
        );
        assert_eq!(baseline, digest(&[a.clone(), b.clone()]));
        assert_ne!(baseline, digest(&[b.clone(), a.clone()]));
        let mut changed = a.clone();
        changed.observation.id = 102;
        assert_ne!(baseline, digest(&[changed, b.clone()]));
        let mut changed = a.clone();
        changed.observation.panel = Panel::TargetAdapt;
        assert_ne!(baseline, digest(&[changed, b.clone()]));
        let mut changed = a.clone();
        changed.chosen_id = 3;
        assert_ne!(baseline, digest(&[changed, b.clone()]));
        let mut changed = a.clone();
        changed.observation.candidates[0].features[0] = 0.75;
        assert_ne!(baseline, digest(&[changed, b.clone()]));
        let mut changed = a.clone();
        changed.observation.candidates[1].legal = true;
        assert_ne!(baseline, digest(&[changed, b.clone()]));
        let mut changed = a.clone();
        changed.observation.candidates[1].id = 5;
        assert_ne!(baseline, digest(&[changed, b.clone()]));
        let mut changed = a.clone();
        changed.observation.candidates.swap(0, 1);
        assert_ne!(baseline, digest(&[changed, b.clone()]));
        let mut changed = a.clone();
        changed.witness = Witness::Verified(Outcome { metrics: [0.5, 0.5, 0.25, 1.0] });
        assert_ne!(baseline, digest(&[changed, b.clone()]));
        let mut changed = b;
        changed.witness = Witness::Interrupted;
        assert_ne!(baseline, digest(&[a, changed]));
    }

    #[test]
    fn hash_canonicalizes_negative_zero_without_manufacturing_labels() {
        let mut a = episode(1, Panel::SourceTrain, Witness::Verified(Outcome { metrics: [0.0; OUTPUTS] }));
        a.observation.candidates[2].features[0] = 0.0;
        let mut b = a.clone();
        b.observation.candidates[2].features[0] = -0.0;
        b.witness = Witness::Verified(Outcome { metrics: [-0.0; OUTPUTS] });
        assert_eq!(digest(&[a]), digest(&[b]));
    }

    #[test]
    fn batch_and_cumulative_budgets_are_exact_and_transactional() {
        let mut seen = BTreeSet::new();
        assert!(collect(&[], &mut seen).is_err());
        let all: Vec<_> = (0..=MAX_CASES as u64)
            .map(|id| episode(id, Panel::SourceTrain, Witness::Unknown))
            .collect();
        assert!(collect(&all, &mut seen).is_err());
        assert!(seen.is_empty());
        assert!(collect(&all[..MAX_CASES], &mut seen).is_ok());
        let before = seen.clone();
        assert!(collect(&all[MAX_CASES..], &mut seen).is_err());
        assert_eq!(seen, before);
    }

    fn sample(value: f32) -> Sample {
        Sample { features: [value; INPUTS], metrics: [value, 0.0, 0.5, 1.0] }
    }

    #[test]
    fn replay_uses_exact_one_for_one_cyclic_schedule_and_no_input_writes() {
        let target = [sample(0.1), sample(0.2), sample(0.3), sample(0.4)];
        let source = [sample(0.6), sample(0.7), sample(0.8)];
        let out = interleave_replay(&target, &source, 2).unwrap();
        assert_eq!(out.len(), 8);
        let values = |xs: &[Sample]| xs.iter().map(|s| s.features[0]).collect::<Vec<_>>();
        assert_eq!(values(&out), vec![0.1, 0.8, 0.2, 0.6, 0.3, 0.7, 0.4, 0.8]);
        assert_eq!(values(&target), vec![0.1, 0.2, 0.3, 0.4]);
        assert_eq!(values(&source), vec![0.6, 0.7, 0.8]);
        for (pair, expected) in out.chunks_exact(2).zip(&target) {
            assert_eq!(pair[0].metrics, expected.metrics);
            assert_eq!(pair[1].metrics[0], pair[1].features[0]);
        }
        assert_eq!(
            values(&interleave_replay(&target, &source, usize::MAX).unwrap()),
            values(&interleave_replay(&target, &source, usize::MAX % source.len()).unwrap())
        );
    }

    #[test]
    fn replay_refuses_empty_oversized_and_even_unused_malformed_inputs() {
        let one = [sample(0.5)];
        assert!(interleave_replay(&[], &one, 0).is_err());
        assert!(interleave_replay(&one, &[], 0).is_err());
        let max_target = vec![sample(0.5); MAX_FIT_SAMPLES / 2];
        let max_source = vec![sample(0.5); MAX_FIT_SAMPLES];
        assert_eq!(interleave_replay(&max_target, &max_source, 0).unwrap().len(), MAX_FIT_SAMPLES);
        assert!(interleave_replay(&vec![sample(0.5); MAX_FIT_SAMPLES / 2 + 1], &one, 0).is_err());
        assert!(interleave_replay(&one, &vec![sample(0.5); MAX_FIT_SAMPLES + 1], 0).is_err());
        let mut target = one;
        target[0].features[0] = f32::NAN;
        assert!(interleave_replay(&target, &one, 0).is_err());
        let mut source = [one[0], one[0]];
        source[1].metrics[3] = 0.5;
        assert!(interleave_replay(&one, &source, 0).is_err());
        source[1].metrics[3] = 1.0;
        source[1].features[0] = -0.1;
        assert!(interleave_replay(&one, &source, 0).is_err());
    }
}
