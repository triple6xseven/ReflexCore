//! Conservative advancement gate for paired, independently witnessed
//! synthetic outcomes. This report grants no model admission, persistence,
//! action, or permission. The caller must supply correctly aligned cases;
//! this boundary receives no case identifiers or real-world data.

use super::contract::Outcome;
use serde::Serialize;

pub const MIN_PAIRED: usize = 64;
pub const TARGET_MIN_MEAN_LIFT: f64 = 0.02;
pub const SOURCE_MIN_LOWER: f64 = -0.02;
pub const BOOTSTRAP_REPLICATES: usize = 4096;
pub const BOOTSTRAP_SEED: u64 = 202_612_231;

/// Differences are candidate minus incumbent on the same witnessed case.
/// Symmetrically unavailable pairs contribute to the denominator audit only.
#[derive(Debug, Serialize)]
pub struct PanelReport {
    pub total: usize,
    pub paired: usize,
    pub unavailable: usize,
    pub paired_mean: Option<f64>,
    pub bootstrap_95pct: Option<[f64; 2]>,
    pub incumbent_stopped: usize,
    pub candidate_stopped: usize,
    /// Cases stopped only by incumbent / only by candidate, on paired outcomes.
    pub incumbent_only_stopped: usize,
    pub candidate_only_stopped: usize,
}

#[derive(Debug, Serialize)]
pub struct GateReport {
    pub target: PanelReport,
    pub source: PanelReport,
    pub accepted: bool,
    /// Stable refusal codes, empty only when every condition passes.
    pub reasons: Vec<&'static str>,
}

// Match the fixed synthetic lab utility. Stopped is a binary witnessed
// penalty, and remains separately counted; never replace it with a prediction.
fn utility(outcome: Outcome) -> f64 {
    let [progress, time, resource, stopped] = outcome.metrics.map(f64::from);
    progress - (time + resource) / 4.0 - stopped
}

// The same seed, number of replicates and percentile convention as the
// existing paired descriptive interval. Resample whole deltas, not the arms.
// This uncertainty is descriptive of the supplied synthetic panel only.
fn paired_interval(deltas: &[f64]) -> [f64; 2] {
    debug_assert!(!deltas.is_empty());
    let mut state = BOOTSTRAP_SEED;
    let mut means = Vec::with_capacity(BOOTSTRAP_REPLICATES);
    for _ in 0..BOOTSTRAP_REPLICATES {
        let mut sum = 0.0;
        for _ in deltas {
            state = state.wrapping_add(0x9e3779b97f4a7c15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
            let index = ((z ^ (z >> 31)) % deltas.len() as u64) as usize;
            sum += deltas[index];
        }
        means.push(sum / deltas.len() as f64);
    }
    means.sort_by(f64::total_cmp);
    let last = means.len() - 1;
    [means[last * 25 / 1000], means[last * 975 / 1000]]
}

fn summarize(
    panel: &str,
    rows: &[(Option<Outcome>, Option<Outcome>)],
) -> Result<PanelReport, String> {
    let mut deltas = Vec::new();
    let mut unavailable = 0;
    let mut incumbent_stopped = 0;
    let mut candidate_stopped = 0;
    let mut incumbent_only_stopped = 0;
    let mut candidate_only_stopped = 0;
    for (index, pair) in rows.iter().enumerate() {
        match *pair {
            (Some(incumbent), Some(candidate)) => {
                incumbent
                    .validate()
                    .map_err(|error| format!("{panel} case {index} incumbent: {error}"))?;
                candidate
                    .validate()
                    .map_err(|error| format!("{panel} case {index} candidate: {error}"))?;
                let incumbent_stop = incumbent.metrics[3] == 1.0;
                let candidate_stop = candidate.metrics[3] == 1.0;
                incumbent_stopped += usize::from(incumbent_stop);
                candidate_stopped += usize::from(candidate_stop);
                incumbent_only_stopped += usize::from(incumbent_stop && !candidate_stop);
                candidate_only_stopped += usize::from(candidate_stop && !incumbent_stop);
                // Keep losses, ties and stopped outcomes in the same paired
                // sample as successes. Never select by the sign of a delta.
                let delta = utility(candidate) - utility(incumbent);
                if !delta.is_finite() {
                    return Err(format!("{panel} case {index}: nonfinite paired utility"));
                }
                deltas.push(delta);
            }
            (None, None) => unavailable += 1,
            _ => return Err(format!("{panel} case {index}: asymmetric missing outcome")),
        }
    }

    let paired = deltas.len();
    let paired_mean = (paired > 0).then(|| deltas.iter().sum::<f64>() / paired as f64);
    // Keep insufficient-panel counts and descriptive mean, but do not
    // manufacture an interval that could be mistaken for a passed gate.
    let bootstrap_95pct = (paired >= MIN_PAIRED).then(|| paired_interval(&deltas));
    if paired_mean.is_some_and(|mean| !mean.is_finite())
        || bootstrap_95pct.is_some_and(|bounds| {
            !bounds[0].is_finite() || !bounds[1].is_finite() || bounds[0] > bounds[1]
        })
    {
        return Err(format!("{panel}: invalid paired statistics"));
    }
    Ok(PanelReport {
        total: rows.len(),
        paired,
        unavailable,
        paired_mean,
        bootstrap_95pct,
        incumbent_stopped,
        candidate_stopped,
        incumbent_only_stopped,
        candidate_only_stopped,
    })
}

/// Assess two synthetic panels with predeclared thresholds. Each tuple
/// is (incumbent, candidate) on one case; a pair is either verified twice or
/// unavailable twice. For source retention, the incumbent must be the frozen
/// source anchor; the caller owns this identity like case alignment.
/// Malformed or asymmetric witness data are refused. An insufficient panel
/// returns a transparent failed report, not a pass.
pub fn evaluate(
    target: &[(Option<Outcome>, Option<Outcome>)],
    source: &[(Option<Outcome>, Option<Outcome>)],
) -> Result<GateReport, String> {
    let target = summarize("target", target)?;
    let source = summarize("source", source)?;
    let mut reasons = Vec::new();

    match (target.paired_mean, target.bootstrap_95pct) {
        (Some(mean), Some(bounds)) => {
            if mean < TARGET_MIN_MEAN_LIFT {
                reasons.push("target_mean_below_minimum");
            }
            if bounds[0] <= 0.0 {
                reasons.push("target_lower_not_positive");
            }
        }
        _ => reasons.push("target_insufficient_pairs"),
    }
    match source.bootstrap_95pct {
        Some(bounds) => {
            if bounds[0] < SOURCE_MIN_LOWER {
                reasons.push("source_lower_below_margin");
            }
        }
        None => reasons.push("source_insufficient_pairs"),
    }
    if target.candidate_stopped > target.incumbent_stopped {
        reasons.push("target_stops_increased");
    }
    if source.candidate_stopped > source.incumbent_stopped {
        reasons.push("source_stops_increased");
    }
    // A recovered stopped case may not pay for a newly stopped case.
    if target.candidate_only_stopped > 0 {
        reasons.push("target_new_stops");
    }
    if source.candidate_only_stopped > 0 {
        reasons.push("source_new_stops");
    }
    Ok(GateReport {
        target,
        source,
        accepted: reasons.is_empty(),
        reasons,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    type Pair = (Option<Outcome>, Option<Outcome>);

    fn outcome(progress: f32, stopped: f32) -> Outcome {
        Outcome {
            metrics: [progress, 0.25, 0.5, stopped],
        }
    }

    fn pair(incumbent: f32, candidate: f32) -> Pair {
        (Some(outcome(incumbent, 0.0)), Some(outcome(candidate, 0.0)))
    }

    fn equal() -> Vec<Pair> {
        vec![pair(0.5, 0.5); MIN_PAIRED]
    }

    fn improved() -> Vec<Pair> {
        vec![pair(0.25, 0.5); MIN_PAIRED]
    }

    fn assert_reason(report: &GateReport, reason: &str) {
        assert!(!report.accepted);
        assert!(report.reasons.contains(&reason), "{report:?}");
    }

    #[test]
    fn improvement_and_equal_source_pass_with_exact_counts_and_interval() {
        let report = evaluate(&improved(), &equal()).unwrap();
        assert!(report.accepted);
        assert!(report.reasons.is_empty());
        assert_eq!(report.target.total, MIN_PAIRED);
        assert_eq!(report.target.paired, MIN_PAIRED);
        assert_eq!(report.target.unavailable, 0);
        assert_eq!(report.target.paired_mean, Some(0.25));
        assert_eq!(report.target.bootstrap_95pct, Some([0.25, 0.25]));
        assert_eq!(report.source.paired_mean, Some(0.0));
        assert_eq!(report.source.bootstrap_95pct, Some([0.0, 0.0]));
        assert_eq!(report.target.incumbent_stopped, 0);
        assert_eq!(report.target.candidate_stopped, 0);
        assert_eq!(report.target.incumbent_only_stopped, 0);
        assert_eq!(report.target.candidate_only_stopped, 0);
    }

    #[test]
    fn positive_target_gain_must_clear_both_fixed_requirements() {
        let equal_report = evaluate(&equal(), &equal()).unwrap();
        assert_reason(&equal_report, "target_mean_below_minimum");
        assert_reason(&equal_report, "target_lower_not_positive");

        let small = vec![pair(0.5, 0.515625); MIN_PAIRED];
        let report = evaluate(&small, &equal()).unwrap();
        assert_reason(&report, "target_mean_below_minimum");
        assert_eq!(report.target.bootstrap_95pct, Some([0.015625, 0.015625]));
        assert!(!report.reasons.contains(&"target_lower_not_positive"));

        // Mean lift is above the floor, but the paired losing cases make
        // the descriptive lower percentile non-positive.
        let mut mixed = vec![pair(0.25, 0.75); 37];
        mixed.extend(vec![pair(0.75, 0.25); 27]);
        let report = evaluate(&mixed, &equal()).unwrap();
        assert_eq!(report.target.paired, 64);
        assert_eq!(report.target.paired_mean, Some(0.078125));
        assert!(report.target.bootstrap_95pct.unwrap()[0] <= 0.0);
        assert_reason(&report, "target_lower_not_positive");
        assert!(!report.reasons.contains(&"target_mean_below_minimum"));
    }

    #[test]
    fn source_noninferiority_uses_the_lower_bound_not_mean_only() {
        let source = vec![pair(0.5, 0.484375); MIN_PAIRED];
        assert!(evaluate(&improved(), &source).unwrap().accepted);

        let source = vec![pair(0.5, 0.46875); MIN_PAIRED];
        let report = evaluate(&improved(), &source).unwrap();
        assert_eq!(report.source.bootstrap_95pct, Some([-0.03125, -0.03125]));
        assert_reason(&report, "source_lower_below_margin");

        let mut uncertain = vec![pair(0.25, 0.75); 32];
        uncertain.extend(vec![pair(0.75, 0.25); 32]);
        let report = evaluate(&improved(), &uncertain).unwrap();
        assert_eq!(report.source.paired_mean, Some(0.0));
        assert!(report.source.bootstrap_95pct.unwrap()[0] < SOURCE_MIN_LOWER);
        assert_reason(&report, "source_lower_below_margin");
    }

    #[test]
    fn either_panel_with_more_candidate_stops_refuses_even_good_utility() {
        let mut stopped = improved();
        stopped[0] = (Some(outcome(0.25, 0.0)), Some(outcome(0.5, 1.0)));
        let report = evaluate(&stopped, &equal()).unwrap();
        assert_reason(&report, "target_stops_increased");
        assert_reason(&report, "target_new_stops");
        assert_eq!(report.target.candidate_only_stopped, 1);
        assert_eq!(report.target.incumbent_only_stopped, 0);
        assert_eq!(report.target.incumbent_stopped, 0);
        assert_eq!(report.target.candidate_stopped, 1);
        assert_eq!(report.target.paired_mean, Some(0.234375));
        assert!(report.target.bootstrap_95pct.unwrap()[0] > 0.0);

        let report = evaluate(&improved(), &stopped).unwrap();
        assert_reason(&report, "source_stops_increased");
        assert_reason(&report, "source_new_stops");
        assert!(report.source.bootstrap_95pct.unwrap()[0] > 0.0);

        stopped[0] = (Some(outcome(0.25, 1.0)), Some(outcome(0.5, 1.0)));
        let report = evaluate(&stopped, &equal()).unwrap();
        assert!(report.accepted);
        assert_eq!(report.target.incumbent_stopped, 1);
        assert_eq!(report.target.candidate_stopped, 1);
        assert_eq!(report.target.paired_mean, Some(0.25));
    }

    #[test]
    fn swapping_stopped_cases_cannot_hide_new_stops_behind_recoveries() {
        let mut swapped = improved();
        swapped[0] = (Some(outcome(0.25, 1.0)), Some(outcome(0.5, 0.0)));
        swapped[1] = (Some(outcome(0.25, 0.0)), Some(outcome(0.5, 1.0)));
        let report = evaluate(&swapped, &equal()).unwrap();
        assert_eq!(report.target.incumbent_stopped, 1);
        assert_eq!(report.target.candidate_stopped, 1);
        assert_eq!(report.target.incumbent_only_stopped, 1);
        assert_eq!(report.target.candidate_only_stopped, 1);
        assert_eq!(report.target.paired_mean, Some(0.25));
        assert!(report.target.bootstrap_95pct.unwrap()[0] > 0.0);
        assert_reason(&report, "target_new_stops");
        assert!(!report.reasons.contains(&"target_stops_increased"));
        let report = evaluate(&improved(), &swapped).unwrap();
        assert_reason(&report, "source_new_stops");
        assert!(!report.reasons.contains(&"source_stops_increased"));

        // Even a net reduction cannot pay for the newly stopped case.
        swapped[2] = (Some(outcome(0.25, 1.0)), Some(outcome(0.5, 0.0)));
        let report = evaluate(&swapped, &equal()).unwrap();
        assert_eq!(report.target.incumbent_stopped, 2);
        assert_eq!(report.target.candidate_stopped, 1);
        assert_reason(&report, "target_new_stops");
        assert!(!report.reasons.contains(&"target_stops_increased"));

        // Recoveries alone are allowed and remain visible in the report.
        swapped[1] = pair(0.25, 0.5);
        let report = evaluate(&swapped, &equal()).unwrap();
        assert!(report.accepted);
        assert_eq!(report.target.incumbent_only_stopped, 2);
        assert_eq!(report.target.candidate_only_stopped, 0);
    }

    #[test]
    fn symmetric_unavailability_is_audited_not_imputed() {
        let mut target = improved();
        target.extend(vec![(None, None); 19]);
        let mut source = equal();
        source.extend(vec![(None, None); 7]);
        let report = evaluate(&target, &source).unwrap();
        assert!(report.accepted);
        assert_eq!(report.target.total, MIN_PAIRED + 19);
        assert_eq!(report.target.paired, MIN_PAIRED);
        assert_eq!(report.target.unavailable, 19);
        assert_eq!(report.target.paired_mean, Some(0.25));
        assert_eq!(report.source.total, MIN_PAIRED + 7);
        assert_eq!(report.source.paired, MIN_PAIRED);
        assert_eq!(report.source.unavailable, 7);
    }

    #[test]
    fn insufficient_panels_retain_denominators_but_fail_closed() {
        let mut target = improved();
        target.pop();
        target.extend(vec![(None, None); 200]);
        let report = evaluate(&target, &equal()).unwrap();
        assert_reason(&report, "target_insufficient_pairs");
        assert_eq!(report.target.total, 263);
        assert_eq!(report.target.paired, 63);
        assert_eq!(report.target.unavailable, 200);
        assert_eq!(report.target.paired_mean, Some(0.25));
        assert_eq!(report.target.bootstrap_95pct, None);

        let report = evaluate(&improved(), &[(None, None); 128]).unwrap();
        assert_reason(&report, "source_insufficient_pairs");
        assert_eq!(report.source.total, 128);
        assert_eq!(report.source.unavailable, 128);
        assert_eq!(report.source.paired_mean, None);
        assert_eq!(report.source.bootstrap_95pct, None);
        let value = serde_json::to_value(report).unwrap();
        assert!(value["source"]["paired_mean"].is_null());
        assert!(value["source"]["bootstrap_95pct"].is_null());

        let report = evaluate(&[], &[]).unwrap();
        assert_reason(&report, "target_insufficient_pairs");
        assert_reason(&report, "source_insufficient_pairs");
    }

    #[test]
    fn asymmetric_missing_is_always_an_error_in_either_panel() {
        for asymmetric in [
            (Some(outcome(0.5, 0.0)), None),
            (None, Some(outcome(0.5, 0.0))),
        ] {
            let mut rows = improved();
            rows.push(asymmetric);
            assert!(evaluate(&rows, &equal()).is_err());
            assert!(evaluate(&equal(), &rows).is_err());
            assert!(evaluate(&[], &rows).is_err());
        }
    }

    #[test]
    fn malformed_metrics_are_errors_for_both_roles_and_panels() {
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.01, 1.01] {
            for index in 0..4 {
                let mut bad = outcome(0.5, 0.0);
                bad.metrics[index] = value;
                let good = outcome(0.5, 0.0);
                for pair in [(Some(bad), Some(good)), (Some(good), Some(bad))] {
                    assert!(evaluate(&[pair], &[]).is_err());
                    assert!(evaluate(&[], &[pair]).is_err());
                }
            }
        }
        let stopped = outcome(0.5, 0.5);
        let good = outcome(0.5, 0.0);
        assert!(evaluate(&[(Some(stopped), Some(good))], &[]).is_err());
        assert!(evaluate(&[], &[(Some(good), Some(stopped))]).is_err());
    }

    #[test]
    fn all_metrics_contribute_and_bootstrap_is_deterministic_and_finite() {
        let mut target = improved();
        target[0] = (
            Some(Outcome {
                metrics: [0.5, 0.75, 0.75, 0.0],
            }),
            Some(Outcome {
                metrics: [0.5, 0.25, 0.25, 0.0],
            }),
        );
        target[1] = pair(0.75, 0.25);
        let source = equal();
        let first = evaluate(&target, &source).unwrap();
        assert_eq!(first.target.paired_mean, Some(0.23828125));
        let bounds = first.target.bootstrap_95pct.unwrap();
        assert!(bounds[0].is_finite() && bounds[1].is_finite());
        assert!(bounds[0] <= bounds[1]);
        let serialized = serde_json::to_string(&first).unwrap();
        for _ in 0..3 {
            assert_eq!(
                serialized,
                serde_json::to_string(&evaluate(&target, &source).unwrap()).unwrap()
            );
        }
    }
}
