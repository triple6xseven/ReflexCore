//! Match the optimizer's presentation budget, not the number of distinct
//! acquired labels. The caller supplies only already verified training
//! receipt rows, once each, in a fixed order. Repetition never creates
//! evidence, replaces an unavailable observation or grants authority.
use super::risk_model::{RiskModel, RiskSample, BATCH_SIZE, MAX_EPOCHS, MAX_SAMPLES};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

// Fixed SplitMix64 schedule; the seed and row count determine the order.
// Neither labels nor model predictions influence duplication or permutation.
fn random(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e3779b97f4a7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    z ^ (z >> 31)
}

fn validate_sample(sample: &RiskSample) -> bool {
    sample.features.iter().all(|v| v.is_finite() && (0.0..=1.0).contains(v))
        && sample.actual_lift.is_finite()
        && (-2.5..=2.5).contains(&sample.actual_lift)
}

/// Return exactly `presentations` rows for **one** optimizer epoch. Each
/// complete cycle is a seeded permutation of all input indices; the final
/// incomplete cycle uses a prefix of another permutation. Every admitted
/// row therefore appears floor(P/N) or ceil(P/N) times, and at least once.
/// The ordering changes no values or label identity. A repeated row is an
/// extra presentation of existing evidence, never a new verified receipt.
///
/// Distinct receipts can have identical feature/label values. Do not
/// deduplicate those values or claim to establish receipt identity here.
pub fn matched(
    samples: &[RiskSample], presentations: usize, seed: u64,
) -> Result<Vec<RiskSample>, String> {
    if samples.is_empty() || presentations < samples.len() || presentations > MAX_SAMPLES {
        return Err("invalid matched presentation budget".into());
    }
    if samples.iter().any(|sample| !validate_sample(sample)) {
        return Err("invalid normalized pair-risk training sample".into());
    }
    let mut state = seed;
    let mut order: Vec<_> = (0..samples.len()).collect();
    let mut result = Vec::with_capacity(presentations);
    while result.len() < presentations {
        // Reset to the canonical input index order each cycle. Shuffle
        // without looking at values or labels.
        for (index, row) in order.iter_mut().enumerate() { *row = index; }
        for end in (1..order.len()).rev() {
            let swap = (random(&mut state) % (end as u64 + 1)) as usize;
            order.swap(end, swap);
        }
        let count = (presentations - result.len()).min(order.len());
        result.extend(order[..count].iter().map(|&index| samples[index]));
    }
    Ok(result)
}

fn sha(bytes: &[u8]) -> String { format!("{:x}", Sha256::digest(bytes)) }

fn sample_digest(samples: &[RiskSample]) -> String {
    let mut hash = Sha256::new();
    hash.update(b"reflexcore.transfer-lab.matched-risk-samples.v1\0");
    hash.update((samples.len() as u64).to_le_bytes());
    for sample in samples {
        for value in sample.features { hash.update(value.to_le_bytes()); }
        hash.update(sample.actual_lift.to_le_bytes());
        hash.update([u8::from(sample.new_stop)]);
    }
    format!("{:x}", hash.finalize())
}

/// Fit only the matched verified rows on a clone of the supplied checkpoint.
/// Both arms can specify equal presentation/epoch budgets even when their
/// distinct verified sample counts differ. Optimizer steps reflect the
/// actual fixed minibatch implementation, including a final short batch.
pub fn fit_wave(
    base: &RiskModel, samples: &[RiskSample], presentations: usize, epochs: usize, seed: u64,
) -> Result<(RiskModel, Value), String> {
    if !(1..=MAX_EPOCHS).contains(&epochs) {
        return Err("invalid matched pair-risk epoch budget".into());
    }
    let expanded = matched(samples, presentations, seed)?;
    let total = expanded.len().checked_mul(epochs).ok_or("presentation count overflow")?;
    let steps = expanded.len().div_ceil(BATCH_SIZE).checked_mul(epochs).ok_or("optimizer step count overflow")?;
    let unique_positives = samples.iter().filter(|sample| sample.new_stop).count();
    let matched_positives = expanded.iter().filter(|sample| sample.new_stop).count();
    let positive_presentations = matched_positives.checked_mul(epochs).ok_or("positive presentation count overflow")?;
    let before = sha(&base.weight_bytes());
    let mut candidate = base.clone();
    candidate.fit(&expanded, epochs)?;
    let after = sha(&candidate.weight_bytes());
    Ok((candidate, json!({
        "schedule": "seeded-independent-balanced-cycles-v1",
        "seed": seed,
        "seed_hex": format!("{seed:016x}"),
        "samples": samples.len(),
        "positives": unique_positives,
        "unique_samples": samples.len(),
        "unique_positives": unique_positives,
        "presentations_per_epoch": expanded.len(),
        "repeated_presentations_per_epoch": expanded.len() - samples.len(),
        "positive_presentations_per_epoch": matched_positives,
        "epochs": epochs,
        "sample_presentations": total,
        "repeated_presentations": (expanded.len() - samples.len()) * epochs,
        "positive_presentations": positive_presentations,
        "optimizer_steps": steps,
        "input_samples_sha256": sample_digest(samples),
        "matched_samples_sha256": sample_digest(&expanded),
        "base_weights_sha256": before,
        "weights_sha256": after,
        "changed": before != after,
    })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::risk_model::PAIR_INPUTS;

    fn samples(count: usize) -> Vec<RiskSample> {
        (0..count).map(|id| {
            let mut features = [0.25; PAIR_INPUTS];
            features[0] = id as f32 / 64.0;
            RiskSample { features, actual_lift: (id as f32 - 4.0) / 8.0, new_stop: id % 3 == 0 }
        }).collect()
    }
    fn index(sample: &RiskSample) -> usize { (sample.features[0] * 64.0) as usize }
    fn same(a: &RiskSample, b: &RiskSample) -> bool {
        a.features.map(f32::to_bits) == b.features.map(f32::to_bits)
            && a.actual_lift.to_bits() == b.actual_lift.to_bits() && a.new_stop == b.new_stop
    }

    #[test]
    fn complete_cycles_and_prefix_are_balanced_label_agnostic_and_exact() {
        for size in [1, 3, 7, 11] {
            let input = samples(size);
            for count in [size, size * 2, size * 3 + size / 2] {
                let expanded = matched(&input,count,42).unwrap();
                assert_eq!(expanded.len(),count);
                let mut counts = vec![0;size];
                for item in &expanded {
                    let i = index(item);
                    assert!(same(item,&input[i]));
                    counts[i] += 1;
                }
                for cycle in expanded.chunks(size) {
                    let mut ids: Vec<_> = cycle.iter().map(index).collect();
                    ids.sort_unstable();
                    ids.dedup();
                    assert_eq!(ids.len(),cycle.len());
                    if cycle.len()==size { assert_eq!(ids,(0..size).collect::<Vec<_>>()); }
                }
                assert!(counts.iter().all(|n| *n == count/size || *n == count.div_ceil(size)));
                assert_eq!(sample_digest(&expanded),sample_digest(&matched(&input,count,42).unwrap()));
                // Flipping labels does not change the acquisition-independent
                // repetition schedule (only the copied labels change).
                let flipped: Vec<_> = input.iter().map(|row| RiskSample { new_stop: !row.new_stop, ..*row }).collect();
                assert_eq!(expanded.iter().map(index).collect::<Vec<_>>(),
                           matched(&flipped,count,42).unwrap().iter().map(index).collect::<Vec<_>>());
            }
        }
        assert_ne!(sample_digest(&matched(&samples(11),37,0).unwrap()),
                   sample_digest(&matched(&samples(11),37,1).unwrap()));
    }

    #[test]
    fn unequal_verified_counts_produce_equal_actual_optimizer_budgets() {
        let base = RiskModel::seeded(10);
        let before = base.weight_bytes();
        let small = samples(7);
        let large = samples(11);
        let (first,a) = fit_wave(&base,&small,35,3,17).unwrap();
        let (second,b) = fit_wave(&base,&large,35,3,17).unwrap();
        for row in [&a,&b] {
            assert_eq!(row["presentations_per_epoch"],35);
            assert_eq!(row["sample_presentations"],105);
            assert_eq!(row["optimizer_steps"],9);
            assert_eq!(row["epochs"],3);
            assert_eq!(row["base_weights_sha256"],sha(&before));
        }
        assert_eq!((a["unique_samples"].as_u64(),b["unique_samples"].as_u64()),(Some(7),Some(11)));
        assert_eq!((a["unique_positives"].as_u64(),b["unique_positives"].as_u64()),(Some(3),Some(4)));
        assert_eq!(a["repeated_presentations_per_epoch"],28);
        assert_eq!(b["repeated_presentations_per_epoch"],24);
        assert_eq!(a["repeated_presentations"],84);
        assert_eq!(b["repeated_presentations"],72);
        assert_eq!(a["weights_sha256"],sha(&first.weight_bytes()));
        assert_eq!(b["weights_sha256"],sha(&second.weight_bytes()));
        for (input,model,report) in [(&small,&first,&a),(&large,&second,&b)] {
            let expanded=matched(input,35,17).unwrap();
            let positives=expanded.iter().filter(|r| r.new_stop).count();
            let mut reference=base.clone();
            reference.fit(&expanded,3).unwrap();
            assert_eq!(reference.weight_bytes(),model.weight_bytes());
            assert_eq!(report["positive_presentations"],3*positives);
            assert_eq!(report["matched_samples_sha256"],sample_digest(&expanded));
            let (repeat, repeat_report)=fit_wave(&base,input,35,3,17).unwrap();
            assert_eq!(model.weight_bytes(),repeat.weight_bytes());
            assert_eq!(report,&repeat_report);
        }
        assert_eq!(base.weight_bytes(),before);
    }

    #[test]
    fn equal_numeric_rows_are_not_fabricated_or_deduplicated() {
        // Two distinct receipt rows may have identical numeric values.
        let row=samples(1)[0];
        let input=[row,row];
        let model=RiskModel::seeded(1);
        let ( _fit, report)=fit_wave(&model,&input,5,1,1).unwrap();
        assert_eq!(report["unique_samples"],2);
        assert_eq!(report["unique_positives"],2);
        assert_eq!(report["positive_presentations"],5);
        assert!(matched(&input,5,1).unwrap().iter().all(|item|same(item,&row)));
    }

    #[test]
    fn invalid_budgets_and_samples_are_refused_before_any_fit() {
        let base=RiskModel::seeded(4);
        let before=base.weight_bytes();
        let rows=samples(7);
        for count in [0,6,MAX_SAMPLES+1,usize::MAX] {
            assert!(matched(&rows,count,0).is_err());
            assert!(fit_wave(&base,&rows,count,1,0).is_err());
        }
        assert!(matched(&[],1,0).is_err());
        assert!(fit_wave(&base,&[],7,1,0).is_err());
        for epochs in [0,MAX_EPOCHS+1,usize::MAX] {
            assert!(fit_wave(&base,&rows,7,epochs,0).is_err());
        }
        for bad in [f32::NAN,f32::INFINITY,f32::NEG_INFINITY,-0.01,1.01] {
            let mut invalid=rows.clone();
            invalid[6].features[17]=bad;
            assert!(matched(&invalid,35,0).is_err());
            assert!(fit_wave(&base,&invalid,35,1,0).is_err());
        }
        for bad in [f32::NAN,f32::INFINITY,f32::NEG_INFINITY,-2.51,2.51] {
            let mut invalid=rows.clone();
            invalid[6].actual_lift=bad;
            assert!(matched(&invalid,35,0).is_err());
            assert!(fit_wave(&base,&invalid,35,1,0).is_err());
        }
        assert_eq!(base.weight_bytes(),before);
        // The exact upper bound is accepted; no fit or new sample collection.
        assert_eq!(matched(&rows,MAX_SAMPLES,0).unwrap().len(),MAX_SAMPLES);
    }
}
