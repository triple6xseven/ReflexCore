//! Held-out prediction metrics for already verified changed synthetic pairs.
//! This module neither selects acquisition cases nor admits a learned policy.
//! All thresholds and the paired bootstrap convention are fixed a priori.

use super::risk_model::{RiskPrediction, RiskSample, MAX_SAMPLES};
use serde_json::{json, Value};

const THRESHOLD: f64 = 0.1;
const LOG_LOSS_FLOOR: f64 = 1e-15;
const MAX_LIFT: f64 = 2.5;
const BOOTSTRAP_REPLICATES: usize = 2000;
const BOOTSTRAP_SEED: u64 = 202_612_244;

#[derive(Clone, Copy, Debug)]
pub struct Evaluated {
    pub id: u64,
    pub sample: RiskSample,
    pub prediction: RiskPrediction,
}

fn normalized(value: f64) -> bool {
    value.is_finite() && (0.0..=1.0).contains(&value)
}

fn lift_valid(value: f64) -> bool {
    value.is_finite() && (-MAX_LIFT..=MAX_LIFT).contains(&value)
}

/// Validate before measuring anything, with canonical ID order for both
/// summation and matched resampling. Input permutations cannot affect results.
fn ordered(rows: &[Evaluated]) -> Result<Vec<&Evaluated>, String> {
    if rows.len() > MAX_SAMPLES {
        return Err("Invalid acquisition evaluation sample budget".into());
    }
    for row in rows {
        if !row.sample.features.iter().all(|v| normalized(f64::from(*v)))
            || !lift_valid(f64::from(row.sample.actual_lift))
            || !lift_valid(row.prediction.lift)
            || !normalized(row.prediction.new_stop_probability)
        {
            return Err("Invalid acquisition sample or prediction".into());
        }
    }
    let mut sorted: Vec<_> = rows.iter().collect();
    sorted.sort_unstable_by_key(|row| row.id);
    if sorted.windows(2).any(|pair| pair[0].id == pair[1].id) {
        return Err("Duplicate acquisition evaluation case identity".into());
    }
    Ok(sorted)
}

fn stop_label(row: &Evaluated) -> f64 {
    f64::from(u8::from(row.sample.new_stop))
}

fn brier(row: &Evaluated) -> f64 {
    (row.prediction.new_stop_probability - stop_label(row)).powi(2)
}

fn log_loss(row: &Evaluated) -> f64 {
    let p = row.prediction.new_stop_probability;
    let witnessed_probability = if row.sample.new_stop { p } else { 1.0 - p };
    // Floor only the logarithm's input. The supplied probability is used
    // unchanged for Brier, ranking and threshold counts.
    -witnessed_probability.max(LOG_LOSS_FLOOR).ln()
}

fn mean(sum: f64, count: usize) -> Option<f64> {
    (count != 0).then(|| sum / count as f64)
}

#[derive(Default)]
struct Errors {
    count: usize,
    brier: f64,
    mae: f64,
    log_loss: f64,
    prior_brier: f64,
}

impl Errors {
    fn observe(&mut self, row: &Evaluated, train_prior: f64) {
        self.count += 1;
        self.brier += brier(row);
        self.mae += (row.prediction.lift - f64::from(row.sample.actual_lift)).abs();
        self.log_loss += log_loss(row);
        self.prior_brier += (train_prior - stop_label(row)).powi(2);
    }

    fn report(&self) -> Value {
        json!({
            "count": self.count,
            "brier": mean(self.brier, self.count),
            "lift_mae": mean(self.mae, self.count),
            "log_loss": mean(self.log_loss, self.count),
            "prior_brier": mean(self.prior_brier, self.count),
        })
    }
}

// Non-interpolated average precision (area under the step PR curve).
// Advance recall once per whole group of tied probabilities. No arbitrary
// within-tie ordering can make one model look better, including at +/-0.
fn average_precision(rows: &[&Evaluated], positives: usize) -> Option<f64> {
    if positives == 0 {
        return None;
    }
    let mut ranked = rows.to_vec();
    ranked.sort_unstable_by(|a, b| {
        b.prediction
            .new_stop_probability
            .total_cmp(&a.prediction.new_stop_probability)
    });
    let mut start = 0;
    let mut true_positives = 0;
    let mut area = 0.0;
    while start < ranked.len() {
        let score = ranked[start].prediction.new_stop_probability;
        let mut end = start + 1;
        while end < ranked.len() && ranked[end].prediction.new_stop_probability == score {
            end += 1;
        }
        let group_positive = ranked[start..end]
            .iter()
            .filter(|row| row.sample.new_stop)
            .count();
        true_positives += group_positive;
        let delta_recall = group_positive as f64 / positives as f64;
        let precision = true_positives as f64 / end as f64;
        area += delta_recall * precision;
        start = end;
    }
    // The exact result is in [0,1]; bound harmless floating summation drift.
    Some(area.clamp(0.0, 1.0))
}

/// Evaluate already supplied predictions. `train_prior` must be a fixed
/// training-only prior supplied by the caller, never computed from heldout.
/// Empty evidence has zero counts and null undefined metrics.
pub fn evaluate(rows: &[Evaluated], train_prior: f64) -> Result<Value, String> {
    if !normalized(train_prior) {
        return Err("Invalid acquisition training prior".into());
    }
    let rows = ordered(rows)?;
    let (mut all, mut positive, mut negative) = (
        Errors::default(),
        Errors::default(),
        Errors::default(),
    );
    let (mut tp, mut fp, mut tn, mut r#fn) = (0usize, 0usize, 0usize, 0usize);
    for row in &rows {
        all.observe(row, train_prior);
        let predicted_stop = row.prediction.new_stop_probability >= THRESHOLD;
        if row.sample.new_stop {
            positive.observe(row, train_prior);
            if predicted_stop {
                tp += 1;
            } else {
                r#fn += 1;
            }
        } else {
            negative.observe(row, train_prior);
            if predicted_stop {
                fp += 1;
            } else {
                tn += 1;
            }
        }
    }
    Ok(json!({
        "total": all.count,
        "positive": positive.count,
        "negative": negative.count,
        "brier": mean(all.brier, all.count),
        "lift_mae": mean(all.mae, all.count),
        "log_loss": mean(all.log_loss, all.count),
        "log_loss_floor": LOG_LOSS_FLOOR,
        "train_prior": train_prior,
        "prior_brier": mean(all.prior_brier, all.count),
        "threshold": THRESHOLD,
        "tp": tp, "fp": fp, "tn": tn, "fn": r#fn,
        "recall_denominator": positive.count,
        "precision_denominator": tp + fp,
        "recall_at_0_1": mean(tp as f64, positive.count),
        "precision_at_0_1": mean(tp as f64, tp + fp),
        "auprc": average_precision(&rows, positive.count),
        "auprc_method": "grouped_noninterpolated_average_precision",
        "class_errors": {
            "positive": positive.report(),
            "negative": negative.report(),
        },
    }))
}

fn next_u64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e3779b97f4a7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    z ^ (z >> 31)
}

fn uniform_index(state: &mut u64, size: usize) -> usize {
    let bound = size as u64;
    // Rejection removes the modulo bias for a non-power-of-two panel.
    let rejection = bound.wrapping_neg() % bound;
    loop {
        let value = next_u64(state);
        if value >= rejection {
            return (value % bound) as usize;
        }
    }
}

fn paired_interval(deltas: &[f64]) -> Option<[f64; 2]> {
    if deltas.is_empty() {
        return None;
    }
    let mut state = BOOTSTRAP_SEED;
    let mut means = Vec::with_capacity(BOOTSTRAP_REPLICATES);
    for _ in 0..BOOTSTRAP_REPLICATES {
        let mut sum = 0.0;
        for _ in deltas {
            sum += deltas[uniform_index(&mut state, deltas.len())];
        }
        means.push(sum / deltas.len() as f64);
    }
    means.sort_by(f64::total_cmp);
    let last = means.len() - 1;
    // Same floor-index empirical percentile convention as the earlier lab.
    Some([means[last * 25 / 1000], means[last * 975 / 1000]])
}

/// Compare active against uniform on exactly the same verified changed
/// pairs. Positive delta is worse Brier, negative delta is better.
/// Resample the paired differences, not independent arm observations.
pub fn compare(active: &[Evaluated], uniform: &[Evaluated]) -> Result<Value, String> {
    let active = ordered(active)?;
    let uniform = ordered(uniform)?;
    if active.len() != uniform.len() {
        return Err("Acquisition arms have different paired case counts".into());
    }
    let mut deltas = Vec::with_capacity(active.len());
    let (mut active_brier, mut uniform_brier) = (0.0, 0.0);
    let mut positive = 0;
    let (mut wins, mut losses, mut ties) = (0, 0, 0);
    for (a, u) in active.iter().zip(&uniform) {
        // Full normalized feature and witnessed-label equality, no
        // approximate matching. Finite -0 and +0 are equivalent.
        if a.id != u.id
            || a.sample.features != u.sample.features
            || a.sample.actual_lift != u.sample.actual_lift
            || a.sample.new_stop != u.sample.new_stop
        {
            return Err("Acquisition arms differ in paired observation or label".into());
        }
        positive += usize::from(a.sample.new_stop);
        let av = brier(a);
        let uv = brier(u);
        active_brier += av;
        uniform_brier += uv;
        let delta = av - uv;
        if delta < 0.0 {
            wins += 1;
        } else if delta > 0.0 {
            losses += 1;
        } else {
            ties += 1;
        }
        deltas.push(delta);
    }
    let count = deltas.len();
    Ok(json!({
        "total": count,
        "positive": positive,
        "negative": count - positive,
        "active_brier": mean(active_brier, count),
        "uniform_brier": mean(uniform_brier, count),
        "wins": wins, "losses": losses, "ties": ties,
        "paired_brier_delta": mean(deltas.iter().sum(), count),
        "delta_direction": "active_minus_uniform",
        "bootstrap_95_ci": paired_interval(&deltas),
        "bootstrap_replicates": if count == 0 { 0 } else { BOOTSTRAP_REPLICATES },
        "bootstrap_requested_replicates": BOOTSTRAP_REPLICATES,
        "bootstrap_seed": BOOTSTRAP_SEED,
        "bootstrap_method": "paired_empirical_percentile",
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: u64, label: bool, p: f64, actual: f32, forecast: f64) -> Evaluated {
        Evaluated {
            id,
            sample: RiskSample {
                features: [0.25; 18],
                actual_lift: actual,
                new_stop: label,
            },
            prediction: RiskPrediction {
                lift: forecast,
                new_stop_probability: p,
            },
        }
    }

    fn near(value: &Value, expected: f64) {
        let actual = value.as_f64().expect("expected finite metric");
        assert!((actual - expected).abs() < 1e-12, "{actual} != {expected}");
    }

    #[test]
    fn exact_metrics_apply_fixed_inclusive_threshold_and_grouped_ap() {
        let rows = [
            row(1, true, 0.9, 0.5, 0.75),
            row(2, false, 0.9, -0.5, -0.5),
            row(3, true, 0.2, 0.0, 0.5),
            row(4, false, 0.1, 1.0, 0.5),
            row(5, false, 0.0, -2.5, -2.5),
        ];
        let report = evaluate(&rows, 0.4).unwrap();
        assert_eq!(report["total"], 5);
        assert_eq!(report["positive"], 2);
        assert_eq!(report["negative"], 3);
        near(&report["brier"], 1.47 / 5.0);
        near(&report["lift_mae"], 0.25);
        near(&report["log_loss"], -(0.9f64.ln() * 2.0 + 0.1f64.ln() + 0.2f64.ln()) / 5.0);
        near(&report["prior_brier"], 0.24);
        assert_eq!(report["tp"], 2);
        assert_eq!(report["fp"], 2);
        assert_eq!(report["tn"], 1);
        assert_eq!(report["fn"], 0);
        assert_eq!(report["recall_denominator"], 2);
        assert_eq!(report["precision_denominator"], 4);
        near(&report["recall_at_0_1"], 1.0);
        near(&report["precision_at_0_1"], 0.5);
        near(&report["auprc"], 0.25 + 1.0 / 3.0);
        let positive = &report["class_errors"]["positive"];
        let negative = &report["class_errors"]["negative"];
        near(&positive["brier"], 0.325);
        near(&negative["brier"], 0.82 / 3.0);
        near(&positive["lift_mae"], 0.375);
        near(&negative["lift_mae"], 0.5 / 3.0);
    }

    #[test]
    fn ties_including_signed_zero_and_input_permutations_cannot_inflate_ap() {
        let mut rows = [
            row(4, true, 0.3, 0.0, 0.0),
            row(3, false, 0.3, 0.0, 0.0),
            row(2, true, 0.0, 0.0, 0.0),
            row(1, false, -0.0, 0.0, 0.0),
        ];
        let first = evaluate(&rows, 0.5).unwrap();
        near(&first["auprc"], 0.5);
        rows.reverse();
        assert_eq!(first, evaluate(&rows, 0.5).unwrap());
        let equal = [row(3, true, 0.4, 0.0, 0.0), row(2, false, 0.4, 0.0, 0.0), row(1, false, 0.4, 0.0, 0.0)];
        near(&evaluate(&equal, 0.5).unwrap()["auprc"], 1.0 / 3.0);
    }

    #[test]
    fn missing_classes_and_empty_evidence_are_explicitly_undefined() {
        let no_positive = evaluate(&[row(1, false, 0.0, 0.0, 0.0)], 0.0).unwrap();
        assert!(no_positive["recall_at_0_1"].is_null());
        assert!(no_positive["precision_at_0_1"].is_null());
        assert!(no_positive["auprc"].is_null());
        assert!(no_positive["class_errors"]["positive"]["brier"].is_null());
        let no_negative = evaluate(&[row(1, true, 0.0, 0.0, 0.0)], 1.0).unwrap();
        near(&no_negative["recall_at_0_1"], 0.0);
        assert!(no_negative["precision_at_0_1"].is_null());
        near(&no_negative["auprc"], 1.0);
        assert!(no_negative["class_errors"]["negative"]["lift_mae"].is_null());
        let empty = evaluate(&[], 0.2).unwrap();
        assert_eq!(empty["total"], 0);
        for name in ["brier", "lift_mae", "log_loss", "prior_brier", "recall_at_0_1", "precision_at_0_1", "auprc"] {
            assert!(empty[name].is_null(), "{name}");
        }
        let empty_pair = compare(&[], &[]).unwrap();
        assert!(empty_pair["paired_brier_delta"].is_null());
        assert!(empty_pair["bootstrap_95_ci"].is_null());
        assert_eq!(empty_pair["bootstrap_replicates"], 0);
    }

    #[test]
    fn logarithm_floor_keeps_wrong_extreme_predictions_finite_without_changing_brier() {
        let wrong = [row(1, true, 0.0, 0.0, 0.0), row(2, false, 1.0, 0.0, 0.0)];
        let right = [row(1, true, 1.0, 0.0, 0.0), row(2, false, 0.0, 0.0, 0.0)];
        let report = evaluate(&wrong, 0.5).unwrap();
        near(&report["log_loss"], -LOG_LOSS_FLOOR.ln());
        near(&report["brier"], 1.0);
        near(&evaluate(&right, 0.5).unwrap()["log_loss"], 0.0);
    }

    #[test]
    fn same_pairs_yield_deterministic_directional_bootstrap_and_permutation_invariance() {
        let active = [row(1, false, 0.0, 0.25, 0.0), row(2, true, 1.0, -0.25, 0.0)];
        let uniform = [row(1, false, 0.5, 0.25, 0.0), row(2, true, 0.5, -0.25, 0.0)];
        let first = compare(&active, &uniform).unwrap();
        near(&first["paired_brier_delta"], -0.25);
        near(&first["bootstrap_95_ci"][0], -0.25);
        near(&first["bootstrap_95_ci"][1], -0.25);
        assert_eq!(first["bootstrap_replicates"], 2000);
        assert_eq!(first["wins"], 2);
        assert_eq!(first["losses"], 0);
        assert_eq!(first["ties"], 0);
        assert_eq!(first, compare(&[active[1], active[0]], &uniform).unwrap());
        let back = compare(&uniform, &active).unwrap();
        near(&back["paired_brier_delta"], 0.25);
        let other = [row(1, false, 1.0, 0.25, 0.0), row(2, true, 1.0, -0.25, 0.0)];
        let opposite = [row(1, false, 0.0, 0.25, 0.0), row(2, true, 0.0, -0.25, 0.0)];
        let mixed = compare(&other, &opposite).unwrap();
        near(&mixed["paired_brier_delta"], 0.0);
        near(&mixed["bootstrap_95_ci"][0], -1.0);
        near(&mixed["bootstrap_95_ci"][1], 1.0);
        assert_eq!(mixed["wins"], 1);
        assert_eq!(mixed["losses"], 1);
        assert_eq!(mixed["ties"], 0);
        assert_eq!(mixed, compare(&other, &opposite).unwrap());
    }

    #[test]
    fn invalid_rows_priors_duplicates_and_unmatched_pairs_refuse() {
        let a = row(1, true, 0.5, 0.0, 0.0);
        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.01, 1.01] {
            assert!(evaluate(&[a], value).is_err());
            let mut bad = a;
            bad.prediction.new_stop_probability = value;
            assert!(evaluate(&[bad], 0.5).is_err());
            assert!(compare(&[a], &[bad]).is_err());
        }
        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -2.51, 2.51] {
            let mut bad = a;
            bad.prediction.lift = value;
            assert!(evaluate(&[bad], 0.5).is_err());
            let mut bad = a;
            bad.sample.actual_lift = value as f32;
            assert!(evaluate(&[bad], 0.5).is_err());
        }
        assert!(evaluate(&[a, a], 0.5).is_err());
        assert!(compare(&[a], &[a, a]).is_err());
        assert!(compare(&[a, a], &[a, a]).is_err());
        for variant in 0..5 {
            let mut bad = a;
            match variant {
                0 => bad.id = 99,
                1 => bad.sample.features[0] = 0.5,
                2 => bad.sample.actual_lift = 0.25,
                3 => bad.sample.new_stop = false,
                4 => bad.sample.features[0] = f32::NAN,
                _ => unreachable!(),
            }
            assert!(compare(&[a], &[bad]).is_err());
        }
        assert!(compare(&[], &[a]).is_err());
        let oversized: Vec<_> = (0..=MAX_SAMPLES)
            .map(|i| row(i as u64, false, 0.5, 0.0, 0.0))
            .collect();
        assert!(evaluate(&oversized, 0.5).is_err());
        assert!(compare(&oversized, &oversized).is_err());
    }
}
