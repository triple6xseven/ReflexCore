//! Fixed-grid selective calibration for owned synthetic outcomes only.
//! The caller independently executes both legal choices from the same
//! reset case. Calibration never fits a model or receives final-panel data;
//! choosing a rule is not qualification, model admission, or authority.

use super::contract::Outcome;
use super::progression_gate::{BOOTSTRAP_REPLICATES, BOOTSTRAP_SEED, TARGET_MIN_MEAN_LIFT};
use serde::Serialize;

pub const MAX_CALIBRATION_CASES: usize = 4096;
pub const MIN_SELECTED_PAIRED: usize = 16;

#[derive(Clone, Copy, Debug)]
pub struct CalibrationCase {
    pub case_id: u64,
    pub changed: bool,
    pub predicted_lift: f64,
    pub predicted_stop_delta: f64,
    pub baseline: Option<Outcome>,
    pub challenger: Option<Outcome>,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize)]
pub struct Rule {
    pub min_lift: f64,
    pub max_stop_delta: f64,
}

/// Order is fixed in advance and wins exact ties. No threshold fitting.
pub const RULE_GRID: [Rule; 6] = [
    Rule {
        min_lift: 0.02,
        max_stop_delta: -0.05,
    },
    Rule {
        min_lift: 0.02,
        max_stop_delta: 0.0,
    },
    Rule {
        min_lift: 0.05,
        max_stop_delta: -0.05,
    },
    Rule {
        min_lift: 0.05,
        max_stop_delta: 0.0,
    },
    Rule {
        min_lift: 0.10,
        max_stop_delta: -0.05,
    },
    Rule {
        min_lift: 0.10,
        max_stop_delta: 0.0,
    },
];

fn valid_predictions(lift: f64, stop_delta: f64) -> bool {
    // All four predicted metrics are normalized. The utility of one
    // prediction lies in [-1.5, 1], and its predicted stop lies in [0, 1].
    lift.is_finite()
        && (-2.5..=2.5).contains(&lift)
        && stop_delta.is_finite()
        && (-1.0..=1.0).contains(&stop_delta)
}

impl Rule {
    /// Apply only the predeclared rule to pre-action observations. Unknown
    /// future outcomes, actual stopping and labels are not inputs here.
    pub fn permits(&self, changed: bool, predicted_lift: f64, predicted_stop_delta: f64) -> bool {
        changed
            && RULE_GRID.iter().any(|rule| {
                rule.min_lift.to_bits() == self.min_lift.to_bits()
                    && rule.max_stop_delta.to_bits() == self.max_stop_delta.to_bits()
            })
            && valid_predictions(predicted_lift, predicted_stop_delta)
            && predicted_lift >= self.min_lift
            && predicted_stop_delta <= self.max_stop_delta
    }
}

#[derive(Debug, Serialize)]
pub struct RuleReport {
    pub rule: Rule,
    /// All changed cases that meet the rule, including missing evidence.
    pub selected_changed: usize,
    pub selected_verified: usize,
    pub selected_unavailable: usize,
    pub retained_verified: usize,
    pub retained_unavailable: usize,
    /// Conditional lift uses only selected, independently paired outcomes.
    pub conditional_mean_lift: Option<f64>,
    pub conditional_bootstrap_95pct: Option<[f64; 2]>,
    /// All verified cases, including zero lift on retained/unchanged cases.
    pub full_panel_mean_lift: Option<f64>,
    pub baseline_stopped: usize,
    pub policy_stopped: usize,
    pub incumbent_only_stopped: usize,
    pub candidate_only_stopped: usize,
    pub eligible: bool,
    pub reasons: Vec<&'static str>,
}

#[derive(Debug, Serialize)]
pub struct CalibrationReport {
    pub total: usize,
    pub paired: usize,
    pub unavailable: usize,
    pub changed: usize,
    pub unchanged: usize,
    pub changed_verified: usize,
    pub changed_unavailable: usize,
    pub unchanged_verified: usize,
    pub unchanged_unavailable: usize,
    pub grid: Vec<RuleReport>,
    /// None means no calibration rule met every fixed requirement.
    pub chosen: Option<Rule>,
}

fn utility(outcome: Outcome) -> f64 {
    let [progress, time, resource, stopped] = outcome.metrics.map(f64::from);
    progress - (time + resource) / 4.0 - stopped
}

// Same deterministic paired percentile convention as the progression
// gate. Descriptive calibration uncertainty, not a population guarantee
// and not an independent evaluation after searching the six fixed rules.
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

fn evaluate_rule(rule: Rule, cases: &[&CalibrationCase]) -> Result<RuleReport, String> {
    let mut selected_changed = 0;
    let mut selected_unavailable = 0;
    let mut retained_verified = 0;
    let mut retained_unavailable = 0;
    let mut baseline_stopped = 0;
    let mut policy_stopped = 0;
    let mut incumbent_only_stopped = 0;
    let mut candidate_only_stopped = 0;
    let mut deltas = Vec::new();

    for case in cases {
        let selected = rule.permits(
            case.changed,
            case.predicted_lift,
            case.predicted_stop_delta,
        );
        selected_changed += usize::from(selected);
        match (case.baseline, case.challenger) {
            (Some(baseline), Some(challenger)) => {
                let baseline_stop = baseline.metrics[3] == 1.0;
                let actual = if selected { challenger } else { baseline };
                let actual_stop = actual.metrics[3] == 1.0;
                baseline_stopped += usize::from(baseline_stop);
                policy_stopped += usize::from(actual_stop);
                incumbent_only_stopped += usize::from(baseline_stop && !actual_stop);
                candidate_only_stopped += usize::from(actual_stop && !baseline_stop);
                if selected {
                    // Include negative and stopped outcomes, not only wins.
                    deltas.push(utility(challenger) - utility(baseline));
                } else {
                    retained_verified += 1;
                }
            }
            (None, None) => {
                if selected {
                    selected_unavailable += 1;
                } else {
                    retained_unavailable += 1;
                }
            }
            // Calibrate validates all outcomes first; retain a fail-closed
            // branch here too rather than assuming an unavailable label.
            _ => return Err("asymmetric calibration evidence".into()),
        }
    }

    let selected_verified = deltas.len();
    let paired = selected_verified + retained_verified;
    let total_lift: f64 = deltas.iter().sum();
    let conditional_mean_lift =
        (selected_verified > 0).then(|| total_lift / selected_verified as f64);
    let conditional_bootstrap_95pct =
        (selected_verified >= MIN_SELECTED_PAIRED).then(|| paired_interval(&deltas));
    let full_panel_mean_lift = (paired > 0).then(|| total_lift / paired as f64);
    if !total_lift.is_finite()
        || conditional_mean_lift.is_some_and(|mean| !mean.is_finite())
        || full_panel_mean_lift.is_some_and(|mean| !mean.is_finite())
        || conditional_bootstrap_95pct.is_some_and(|bounds| {
            !bounds[0].is_finite() || !bounds[1].is_finite() || bounds[0] > bounds[1]
        })
    {
        return Err("nonfinite calibration statistics".into());
    }
    let mut reasons = Vec::new();
    match (conditional_mean_lift, conditional_bootstrap_95pct) {
        (Some(mean), Some(bounds)) => {
            if mean < TARGET_MIN_MEAN_LIFT {
                reasons.push("conditional_mean_below_minimum");
            }
            if bounds[0] <= 0.0 {
                reasons.push("conditional_lower_not_positive");
            }
        }
        _ => reasons.push("insufficient_selected_pairs"),
    }
    // Never exchange a previously unstopped case for a newly stopped one,
    // even when other selected cases recover and aggregate stops decrease.
    if candidate_only_stopped > 0 {
        reasons.push("new_stops");
    }
    Ok(RuleReport {
        rule,
        selected_changed,
        selected_verified,
        selected_unavailable,
        retained_verified,
        retained_unavailable,
        conditional_mean_lift,
        conditional_bootstrap_95pct,
        full_panel_mean_lift,
        baseline_stopped,
        policy_stopped,
        incumbent_only_stopped,
        candidate_only_stopped,
        eligible: reasons.is_empty(),
        reasons,
    })
}

/// Score exactly six rules on one bounded calibration panel. The caller
/// establishes panel role, same-case resets and legality, and separately
/// withholds all final outcomes. A deterministic case-ID order keeps the
/// bootstrap reproducible. Missing evidence is counted but never imputed.
pub fn calibrate(cases: &[CalibrationCase]) -> Result<CalibrationReport, String> {
    if cases.len() > MAX_CALIBRATION_CASES {
        return Err("calibration case budget exceeded".into());
    }

    let mut ordered: Vec<_> = cases.iter().collect();
    ordered.sort_by_key(|case| case.case_id);
    if ordered
        .windows(2)
        .any(|pair| pair[0].case_id == pair[1].case_id)
    {
        return Err("duplicate calibration case ID".into());
    }
    let mut changed_verified = 0;
    let mut changed_unavailable = 0;
    let mut unchanged_verified = 0;
    let mut unchanged_unavailable = 0;
    for case in &ordered {
        if !valid_predictions(case.predicted_lift, case.predicted_stop_delta) {
            return Err(format!(
                "invalid calibration prediction for {}",
                case.case_id
            ));
        }
        if !case.changed && (case.predicted_lift != 0.0 || case.predicted_stop_delta != 0.0) {
            return Err("unchanged calibration choice has nonzero predicted deltas".into());
        }
        match (case.baseline, case.challenger) {
            (Some(baseline), Some(challenger)) => {
                baseline.validate()?;
                challenger.validate()?;
                if case.changed {
                    changed_verified += 1;
                } else {
                    // The same deterministic synthetic action from the same
                    // reset cannot have two different verified outcomes.
                    if baseline.metrics != challenger.metrics {
                        return Err("unchanged calibration choice has mismatched outcomes".into());
                    }
                    unchanged_verified += 1;
                }
            }
            (None, None) => {
                if case.changed {
                    changed_unavailable += 1;
                } else {
                    unchanged_unavailable += 1;
                }
            }
            _ => return Err("asymmetric calibration evidence".into()),
        }
    }

    let mut grid = Vec::with_capacity(RULE_GRID.len());
    let mut best: Option<(Rule, f64)> = None;
    for rule in RULE_GRID {
        let report = evaluate_rule(rule, &ordered)?;
        if report.eligible {
            // An eligible rule has at least MIN_SELECTED_PAIRED verified
            // changed cases, so the common full-panel mean must exist.
            let mean = report
                .full_panel_mean_lift
                .ok_or("eligible calibration rule has no paired mean")?;
            if best.is_none_or(|(_, prior)| mean > prior) {
                best = Some((rule, mean));
            }
        }
        grid.push(report);
    }

    Ok(CalibrationReport {
        total: cases.len(),
        paired: changed_verified + unchanged_verified,
        unavailable: changed_unavailable + unchanged_unavailable,
        changed: changed_verified + changed_unavailable,
        unchanged: unchanged_verified + unchanged_unavailable,
        changed_verified,
        changed_unavailable,
        unchanged_verified,
        unchanged_unavailable,
        grid,
        chosen: best.map(|(rule, _)| rule),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outcome(progress: f32, stopped: f32) -> Outcome {
        Outcome {
            metrics: [progress, 0.25, 0.5, stopped],
        }
    }

    fn case(id: u64, predicted_lift: f64, predicted_stop_delta: f64, gain: f32) -> CalibrationCase {
        CalibrationCase {
            case_id: id,
            changed: true,
            predicted_lift,
            predicted_stop_delta,
            baseline: Some(outcome(0.5, 0.0)),
            challenger: Some(outcome(0.5 + gain, 0.0)),
        }
    }

    fn unchanged(id: u64) -> CalibrationCase {
        CalibrationCase {
            changed: false,
            ..case(id, 0.0, 0.0, 0.0)
        }
    }

    fn unavailable(id: u64, changed: bool, predicted_lift: f64) -> CalibrationCase {
        CalibrationCase {
            changed,
            baseline: None,
            challenger: None,
            ..case(
                id,
                if changed { predicted_lift } else { 0.0 },
                if changed { -0.2 } else { 0.0 },
                0.0,
            )
        }
    }

    fn improvements(count: usize) -> Vec<CalibrationCase> {
        (0..count)
            .map(|id| case(id as u64, 0.2, -0.1, 0.25))
            .collect()
    }

    fn report_for(report: &CalibrationReport, rule: Rule) -> &RuleReport {
        report.grid.iter().find(|r| r.rule == rule).unwrap()
    }

    #[test]
    fn predeclared_grid_and_permits_are_strict_and_inclusive_at_bounds() {
        assert_eq!(
            RULE_GRID.map(|r| (r.min_lift, r.max_stop_delta)),
            [
                (0.02, -0.05),
                (0.02, 0.0),
                (0.05, -0.05),
                (0.05, 0.0),
                (0.10, -0.05),
                (0.10, 0.0),
            ]
        );
        for rule in RULE_GRID {
            assert!(rule.permits(true, rule.min_lift, rule.max_stop_delta));
            assert!(!rule.permits(false, rule.min_lift, rule.max_stop_delta));
            assert!(!rule.permits(true, rule.min_lift - 1e-12, rule.max_stop_delta));
            assert!(!rule.permits(true, rule.min_lift, rule.max_stop_delta + 1e-12));
            for bad in [
                f64::NAN,
                f64::INFINITY,
                f64::NEG_INFINITY,
                -3.0,
                3.0,
            ] {
                assert!(!rule.permits(true, bad, -0.1));
            }
            for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.01, 1.01] {
                assert!(!rule.permits(true, 0.2, bad));
            }
        }
        for rule in [
            Rule { min_lift: 0.01, max_stop_delta: 0.0 },
            Rule { min_lift: 0.02, max_stop_delta: 0.01 },
            Rule { min_lift: f64::NAN, max_stop_delta: 0.0 },
            Rule { min_lift: 0.02, max_stop_delta: -0.0 },
        ] {
            assert!(!rule.permits(true, 0.2, -0.1));
        }
    }

    #[test]
    fn highest_full_panel_lift_wins_not_highest_conditional_mean() {
        let mut rows: Vec<_> = (0..16).map(|id| case(id, 0.15, -0.06, 0.5)).collect();
        rows.extend((16..48).map(|id| case(id, 0.03, -0.06, 0.125)));
        rows.extend((48..64).map(unchanged));
        let report = calibrate(&rows).unwrap();
        assert_eq!(report.chosen, Some(RULE_GRID[0]));
        assert_eq!(report.grid.len(), 6);
        let broad = report_for(&report, RULE_GRID[0]);
        let narrow = report_for(&report, RULE_GRID[4]);
        assert!(broad.eligible && narrow.eligible);
        assert_eq!(broad.selected_verified, 48);
        assert_eq!(broad.retained_verified, 16);
        assert_eq!(narrow.selected_verified, 16);
        assert_eq!(narrow.conditional_mean_lift, Some(0.5));
        assert_eq!(broad.conditional_mean_lift, Some(0.25));
        assert_eq!(narrow.full_panel_mean_lift, Some(0.125));
        assert_eq!(broad.full_panel_mean_lift, Some(0.1875));
        // .02/-0.05 and .02/0 select the same cases: first exact tie wins.
        assert_eq!(
            report_for(&report, RULE_GRID[1]).full_panel_mean_lift,
            broad.full_panel_mean_lift
        );
    }

    #[test]
    fn no_rule_when_no_changes_or_insufficient_verified_selection() {
        let report = calibrate(&(0..32).map(unchanged).collect::<Vec<_>>()).unwrap();
        assert_eq!(report.chosen, None);
        assert_eq!(report.changed, 0);
        assert_eq!(report.unchanged_verified, 32);
        for item in report.grid {
            assert!(!item.eligible);
            assert_eq!(item.selected_verified, 0);
            assert_eq!(item.full_panel_mean_lift, Some(0.0));
            assert_eq!(item.conditional_mean_lift, None);
            assert_eq!(item.conditional_bootstrap_95pct, None);
            assert!(item.reasons.contains(&"insufficient_selected_pairs"));
        }
        let mut rows = improvements(15);
        rows.extend((15..64).map(|id| unavailable(id, true, 0.2)));
        let report = calibrate(&rows).unwrap();
        assert_eq!(report.chosen, None);
        for item in report.grid {
            assert!(!item.eligible);
            assert_eq!(item.selected_verified, 15);
            assert_eq!(item.selected_unavailable, 49);
            assert!(item.conditional_bootstrap_95pct.is_none());
        }
        let report = calibrate(&[]).unwrap();
        assert_eq!(report.chosen, None);
        for item in report.grid {
            assert_eq!(item.full_panel_mean_lift, None);
        }
    }

    #[test]
    fn both_conditional_thresholds_apply_and_losses_are_not_dropped() {
        let small: Vec<_> = (0..16).map(|id| case(id, 0.2, -0.1, 0.015625)).collect();
        let report = calibrate(&small).unwrap();
        assert_eq!(report.chosen, None);
        assert!(report.grid[0].reasons.contains(&"conditional_mean_below_minimum"));
        assert_eq!(report.grid[0].conditional_bootstrap_95pct, Some([0.015625, 0.015625]));

        let mut mixed: Vec<_> = (0..10).map(|id| case(id, 0.2, -0.1, 0.5)).collect();
        mixed.extend((10..16).map(|id| case(id, 0.2, -0.1, -0.5)));
        let report = calibrate(&mixed).unwrap();
        assert_eq!(report.chosen, None);
        assert_eq!(report.grid[0].conditional_mean_lift, Some(0.125));
        assert!(report.grid[0].conditional_bootstrap_95pct.unwrap()[0] <= 0.0);
        assert!(report.grid[0].reasons.contains(&"conditional_lower_not_positive"));
    }

    #[test]
    fn swapped_stops_refuse_even_with_equal_or_fewer_total_stops() {
        let mut rows = improvements(32);
        rows[0].baseline = Some(outcome(0.5, 1.0));
        rows[1].challenger = Some(outcome(0.75, 1.0));
        let report = calibrate(&rows).unwrap();
        assert_eq!(report.chosen, None);
        let rule = &report.grid[0];
        assert_eq!(rule.baseline_stopped, 1);
        assert_eq!(rule.policy_stopped, 1);
        assert_eq!(rule.incumbent_only_stopped, 1);
        assert_eq!(rule.candidate_only_stopped, 1);
        assert!(rule.reasons.contains(&"new_stops"));
        rows[2].baseline = Some(outcome(0.5, 1.0));
        let report = calibrate(&rows).unwrap();
        assert_eq!(report.chosen, None);
        assert_eq!(report.grid[0].baseline_stopped, 2);
        assert_eq!(report.grid[0].policy_stopped, 1);
        assert!(report.grid[0].reasons.contains(&"new_stops"));
    }

    #[test]
    fn rejected_challenger_keeps_baseline_and_cannot_trade_off_a_stop() {
        let mut rows = improvements(32);
        let mut rejected = case(32, 0.01, -0.1, 0.25);
        rejected.challenger = Some(outcome(0.75, 1.0));
        rows.push(rejected);
        let report = calibrate(&rows).unwrap();
        assert_eq!(report.chosen, Some(RULE_GRID[0]));
        let rule = &report.grid[0];
        assert_eq!(rule.selected_verified, 32);
        assert_eq!(rule.retained_verified, 1);
        assert_eq!(rule.candidate_only_stopped, 0);
        assert_eq!(rule.policy_stopped, 0);
        assert_eq!(rule.full_panel_mean_lift, Some(8.0 / 33.0));
    }

    #[test]
    fn stricter_stop_rule_can_keep_safe_subset_and_refuse_broader_rule() {
        let mut rows = improvements(16);
        let mut extra = case(16, 0.2, -0.02, 0.25);
        extra.challenger = Some(outcome(0.75, 1.0));
        rows.push(extra);
        let report = calibrate(&rows).unwrap();
        assert_eq!(report.chosen, Some(RULE_GRID[0]));
        let strict = report_for(&report, RULE_GRID[0]);
        let broad = report_for(&report, RULE_GRID[1]);
        assert!(strict.eligible);
        assert_eq!(strict.selected_verified, 16);
        assert_eq!(strict.retained_verified, 1);
        assert!(!broad.eligible);
        assert_eq!(broad.selected_verified, 17);
        assert_eq!(broad.candidate_only_stopped, 1);
        assert!(broad.reasons.contains(&"new_stops"));

        // The broader rule wins by full-panel gain if the extra case is
        // independently verified without a new stop.
        rows[16].challenger = Some(outcome(0.75, 0.0));
        let report = calibrate(&rows).unwrap();
        assert_eq!(report.chosen, Some(RULE_GRID[1]));
        assert_eq!(report.grid[1].full_panel_mean_lift, Some(0.25));
    }

    #[test]
    fn symmetric_unavailability_and_unchanged_denominators_are_exact() {
        let mut rows = improvements(16);
        rows.extend((16..21).map(|id| unavailable(id, true, 0.2)));
        rows.extend((21..28).map(unchanged));
        rows.extend((28..31).map(|id| unavailable(id, false, 0.2)));
        rows.extend((31..35).map(|id| unavailable(id, true, 0.01)));
        let report = calibrate(&rows).unwrap();
        assert_eq!(report.total, 35);
        assert_eq!(report.changed, 25);
        assert_eq!(report.unchanged, 10);
        assert_eq!(report.changed_verified, 16);
        assert_eq!(report.changed_unavailable, 9);
        assert_eq!(report.unchanged_verified, 7);
        assert_eq!(report.unchanged_unavailable, 3);
        assert_eq!(report.paired, 23);
        assert_eq!(report.unavailable, 12);
        assert_eq!(report.chosen, Some(RULE_GRID[0]));
        for item in report.grid {
            assert_eq!(item.selected_changed, 21);
            assert_eq!(item.selected_verified, 16);
            assert_eq!(item.selected_unavailable, 5);
            assert_eq!(item.retained_verified, 7);
            assert_eq!(item.retained_unavailable, 7);
            assert_eq!(item.conditional_mean_lift, Some(0.25));
            assert_eq!(item.full_panel_mean_lift, Some(4.0 / 23.0));
        }
    }

    #[test]
    fn duplicate_budget_asymmetric_invalid_predictions_and_outcomes_refuse() {
        let one = case(1, 0.2, -0.1, 0.25);
        assert!(calibrate(&[one, one]).is_err());
        assert!(calibrate(&vec![one; MAX_CALIBRATION_CASES + 1]).is_err());
        assert!(calibrate(&[CalibrationCase { baseline: None, ..one }]).is_err());
        assert!(calibrate(&[CalibrationCase { challenger: None, ..one }]).is_err());
        assert!(calibrate(&[CalibrationCase {
            changed: false, predicted_lift: 0.0, predicted_stop_delta: 0.0, ..one
        }]).is_err()); // same choice with different verified outcomes
        assert!(calibrate(&[CalibrationCase { predicted_lift: 0.01, ..unchanged(2) }]).is_err());
        assert!(calibrate(&[CalibrationCase { predicted_stop_delta: -0.01, ..unavailable(3, false, 0.0) }]).is_err());
        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -2.51, 2.51] {
            assert!(calibrate(&[CalibrationCase { predicted_lift: value, ..one }]).is_err());
        }
        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.01, 1.01] {
            assert!(calibrate(&[CalibrationCase { predicted_stop_delta: value, ..one }]).is_err());
        }
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.1, 1.1] {
            for index in 0..4 {
                let mut invalid = outcome(0.5, 0.0);
                invalid.metrics[index] = value;
                assert!(calibrate(&[CalibrationCase { baseline: Some(invalid), ..one }]).is_err());
                assert!(calibrate(&[CalibrationCase { challenger: Some(invalid), ..one }]).is_err());
            }
        }
        assert!(calibrate(&[CalibrationCase {
            challenger: Some(outcome(0.75, 0.5)),
            ..one
        }])
        .is_err());
    }

    #[test]
    fn exact_case_budget_is_valid_but_does_not_create_outcomes() {
        let cases: Vec<_> = (0..MAX_CALIBRATION_CASES)
            .map(|id| unavailable(id as u64, false, 0.0))
            .collect();
        let report = calibrate(&cases).unwrap();
        assert_eq!(report.total, MAX_CALIBRATION_CASES);
        assert_eq!(report.unchanged_unavailable, MAX_CALIBRATION_CASES);
        assert_eq!(report.paired, 0);
        assert_eq!(report.chosen, None);
    }

    #[test]
    fn deterministic_canonical_case_order_and_finite_report() {
        let mut rows = improvements(25);
        rows[0].challenger = Some(outcome(0.375, 0.0));
        rows[1].challenger = Some(outcome(1.0, 0.0));
        let first = serde_json::to_string(&calibrate(&rows).unwrap()).unwrap();
        rows.reverse();
        assert_eq!(first, serde_json::to_string(&calibrate(&rows).unwrap()).unwrap());
        let report = calibrate(&rows).unwrap();
        for row in report.grid {
            assert!(row.conditional_mean_lift.unwrap().is_finite());
            assert!(row.full_panel_mean_lift.unwrap().is_finite());
            let bounds = row.conditional_bootstrap_95pct.unwrap();
            assert!(bounds[0].is_finite() && bounds[1].is_finite() && bounds[0] <= bounds[1]);
        }
    }
}
