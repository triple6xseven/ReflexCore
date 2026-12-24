//! Fixed-grid P3 calibration over independently executed, owned synthetic
//! pairs. Only pre-action predictions determine a rule's selection. Predicted
//! new-stop risk is an absolute [0,1] score, never a stop delta or proof of
//! safety. The caller owns pair/role identity, witness-class equality and
//! legality; this module has no fitting, validation/final data or authority.
use super::contract::Outcome;
use super::progression_gate::{BOOTSTRAP_REPLICATES, BOOTSTRAP_SEED, TARGET_MIN_MEAN_LIFT};
use serde::Serialize;

pub const MAX_CALIBRATION_CASES: usize = 4096;
pub const MIN_SELECTED_PAIRED: usize = 16;

#[derive(Clone, Copy, Debug)]
pub struct RiskCalibrationCase {
    pub case_id: u64,
    pub changed: bool,
    pub predicted_lift: f64,
    pub predicted_new_stop: f64,
    pub baseline: Option<Outcome>,
    pub challenger: Option<Outcome>,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize)]
pub struct RiskRule {
    pub min_lift: f64,
    pub max_new_stop: f64,
}

/// Exact, predeclared order; earliest eligible rule wins equal full-panel lift.
pub const RULE_GRID: [RiskRule; 9] = [
    RiskRule { min_lift: 0.02, max_new_stop: 0.05 },
    RiskRule { min_lift: 0.02, max_new_stop: 0.10 },
    RiskRule { min_lift: 0.02, max_new_stop: 0.20 },
    RiskRule { min_lift: 0.05, max_new_stop: 0.05 },
    RiskRule { min_lift: 0.05, max_new_stop: 0.10 },
    RiskRule { min_lift: 0.05, max_new_stop: 0.20 },
    RiskRule { min_lift: 0.10, max_new_stop: 0.05 },
    RiskRule { min_lift: 0.10, max_new_stop: 0.10 },
    RiskRule { min_lift: 0.10, max_new_stop: 0.20 },
];

fn valid_predictions(lift: f64, new_stop: f64) -> bool {
    lift.is_finite() && (-2.5..=2.5).contains(&lift)
        && new_stop.is_finite() && (0.0..=1.0).contains(&new_stop)
}

impl RiskRule {
    pub fn permits(&self, changed: bool, predicted_lift: f64, predicted_new_stop: f64) -> bool {
        changed
            && RULE_GRID.contains(self)
            && valid_predictions(predicted_lift, predicted_new_stop)
            && predicted_lift >= self.min_lift
            && predicted_new_stop <= self.max_new_stop
    }
}

#[derive(Debug, Serialize)]
pub struct RiskRuleReport {
    pub rule: RiskRule,
    pub selected_changed: usize,
    pub selected_verified: usize,
    pub selected_unavailable: usize,
    pub retained_verified: usize,
    pub retained_unavailable: usize,
    pub conditional_mean_lift: Option<f64>,
    pub conditional_bootstrap_95pct: Option<[f64; 2]>,
    /// Includes zero lift for unchanged and retained verified pairs.
    pub full_panel_mean_lift: Option<f64>,
    /// Conservative bounds over all cases, without imputing unavailable labels.
    pub all_case_delta_bounds_without_imputation: Option<[f64; 2]>,
    pub baseline_stopped: usize,
    pub policy_stopped: usize,
    pub incumbent_only_stopped: usize,
    pub candidate_only_stopped: usize,
    pub eligible: bool,
    pub reasons: Vec<&'static str>,
}

#[derive(Debug, Serialize)]
pub struct RiskCalibrationReport {
    pub total: usize,
    pub paired: usize,
    pub unavailable: usize,
    pub changed: usize,
    pub unchanged: usize,
    pub changed_verified: usize,
    pub changed_unavailable: usize,
    pub unchanged_verified: usize,
    pub unchanged_unavailable: usize,
    pub grid: Vec<RiskRuleReport>,
    pub chosen: Option<RiskRule>,
}

fn utility(outcome: Outcome) -> f64 {
    let [progress, time, resource, stopped] = outcome.metrics.map(f64::from);
    progress - (time + resource) / 4.0 - stopped
}

// Match P1/P2 paired fixed-seed percentile convention. This interval on
// calibration is descriptive, not independent evidence after searching rules.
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

#[derive(Clone, Copy)]
struct Pair {
    delta: f64,
    baseline_stopped: bool,
    challenger_stopped: bool,
}

struct CheckedCase<'a> {
    input: &'a RiskCalibrationCase,
    pair: Option<Pair>,
}

fn validate(input: &RiskCalibrationCase) -> Result<CheckedCase<'_>, String> {
    if !valid_predictions(input.predicted_lift, input.predicted_new_stop) {
        return Err(format!("invalid calibration prediction for {}", input.case_id));
    }
    if !input.changed && (input.predicted_lift != 0.0 || input.predicted_new_stop != 0.0) {
        return Err("unchanged calibration choice has nonzero predicted lift or new-stop risk".into());
    }
    let pair = match (input.baseline, input.challenger) {
        (Some(baseline), Some(challenger)) => {
            baseline.validate()?;
            challenger.validate()?;
            // Both choices really executed from the same deterministic reset.
            // Retaining the incumbent is zero lift by identity, not imputation.
            if !input.changed && baseline.metrics != challenger.metrics {
                return Err("unchanged calibration choice has mismatched outcomes".into());
            }
            Some(Pair {
                delta: utility(challenger) - utility(baseline),
                baseline_stopped: baseline.metrics[3] == 1.0,
                challenger_stopped: challenger.metrics[3] == 1.0,
            })
        }
        (None, None) => None,
        _ => return Err("asymmetric calibration evidence".into()),
    };
    Ok(CheckedCase { input, pair })
}

fn evaluate_rule(rule: RiskRule, cases: &[CheckedCase<'_>]) -> Result<RiskRuleReport, String> {
    let mut deltas = Vec::new();
    let mut row = RiskRuleReport {
        rule, selected_changed: 0, selected_verified: 0, selected_unavailable: 0,
        retained_verified: 0, retained_unavailable: 0, conditional_mean_lift: None,
        conditional_bootstrap_95pct: None, full_panel_mean_lift: None,
        all_case_delta_bounds_without_imputation: None,
        baseline_stopped: 0, policy_stopped: 0, incumbent_only_stopped: 0,
        candidate_only_stopped: 0, eligible: false, reasons: Vec::new(),
    };
    for case in cases {
        let input = case.input;
        let selected = rule.permits(input.changed, input.predicted_lift, input.predicted_new_stop);
        row.selected_changed += usize::from(selected);
        if let Some(pair) = case.pair {
            let actual_stop = if selected { pair.challenger_stopped } else { pair.baseline_stopped };
            row.baseline_stopped += usize::from(pair.baseline_stopped);
            row.policy_stopped += usize::from(actual_stop);
            row.incumbent_only_stopped += usize::from(pair.baseline_stopped && !actual_stop);
            row.candidate_only_stopped += usize::from(!pair.baseline_stopped && actual_stop);
            if selected { deltas.push(pair.delta); }
            else { row.retained_verified += 1; }
        } else if selected {
            row.selected_unavailable += 1;
        } else {
            row.retained_unavailable += 1;
        }
    }
    row.selected_verified = deltas.len();
    let sum: f64 = deltas.iter().sum();
    let paired = row.selected_verified + row.retained_verified;
    row.full_panel_mean_lift = (paired > 0).then(|| sum / paired as f64);
    // A nonselected choice is the baseline regardless of unavailable effect.
    // Unknown *selected changed* utility differences lie in [-2.5, 2.5].
    row.all_case_delta_bounds_without_imputation = (!cases.is_empty()).then(|| {
        let uncertainty = 2.5 * row.selected_unavailable as f64;
        [(sum - uncertainty) / cases.len() as f64, (sum + uncertainty) / cases.len() as f64]
    });
    row.conditional_mean_lift = (row.selected_verified > 0).then(|| sum / row.selected_verified as f64);
    row.conditional_bootstrap_95pct = (row.selected_verified >= MIN_SELECTED_PAIRED)
        .then(|| paired_interval(&deltas));
    let invalid_interval = |range: [f64; 2]| {
        !range[0].is_finite() || !range[1].is_finite() || range[0] > range[1]
    };
    if row.conditional_mean_lift.is_some_and(|mean| !mean.is_finite())
        || row.full_panel_mean_lift.is_some_and(|mean| !mean.is_finite())
        || row.conditional_bootstrap_95pct.is_some_and(invalid_interval)
        || row.all_case_delta_bounds_without_imputation.is_some_and(invalid_interval) {
        return Err("nonfinite calibration statistics".into());
    }
    match (row.conditional_mean_lift, row.conditional_bootstrap_95pct) {
        (Some(mean), Some(bounds)) => {
            if mean < TARGET_MIN_MEAN_LIFT { row.reasons.push("conditional_mean_below_minimum"); }
            if bounds[0] <= 0.0 { row.reasons.push("conditional_lower_not_positive"); }
        }
        _ => row.reasons.push("insufficient_selected_pairs"),
    }
    // Even a recovered stop cannot offset one newly stopped case.
    if row.candidate_only_stopped > 0 { row.reasons.push("new_stops"); }
    row.eligible = row.reasons.is_empty();
    Ok(row)
}

pub fn calibrate(cases: &[RiskCalibrationCase]) -> Result<RiskCalibrationReport, String> {
    if cases.len() > MAX_CALIBRATION_CASES {
        return Err("calibration case budget exceeded".into());
    }
    let mut ordered: Vec<_> = cases.iter().collect();
    ordered.sort_by_key(|case| case.case_id);
    if ordered.windows(2).any(|pair| pair[0].case_id == pair[1].case_id) {
        return Err("duplicate calibration case ID".into());
    }
    // Validate all cases, including those no rule selects, before choosing.
    let checked = ordered.into_iter().map(validate).collect::<Result<Vec<_>, _>>()?;
    let changed = checked.iter().filter(|case| case.input.changed).count();
    let changed_verified = checked.iter().filter(|case| case.input.changed && case.pair.is_some()).count();
    let unchanged_verified = checked.iter().filter(|case| !case.input.changed && case.pair.is_some()).count();
    let paired = changed_verified + unchanged_verified;
    let mut grid = Vec::with_capacity(RULE_GRID.len());
    let mut best: Option<(RiskRule, f64)> = None;
    for rule in RULE_GRID {
        let row = evaluate_rule(rule, &checked)?;
        if row.eligible {
            let mean = row.full_panel_mean_lift.ok_or("eligible rule has no paired mean")?;
            if !mean.is_finite() { return Err("nonfinite calibration statistics".into()); }
            if best.is_none_or(|(_, prior)| mean > prior) { best = Some((rule, mean)); }
        }
        grid.push(row);
    }
    let unchanged = cases.len() - changed;
    Ok(RiskCalibrationReport {
        total: cases.len(), paired, unavailable: cases.len() - paired, changed, unchanged,
        changed_verified, changed_unavailable: changed - changed_verified,
        unchanged_verified, unchanged_unavailable: unchanged - unchanged_verified,
        grid, chosen: best.map(|(rule, _)| rule),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn outcome(progress: f32, stopped: f32) -> Outcome {
        Outcome { metrics: [progress, 0.25, 0.50, stopped] }
    }
    fn changed(case_id: u64, predicted_lift: f64, predicted_new_stop: f64, gain: f32) -> RiskCalibrationCase {
        RiskCalibrationCase {
            case_id, changed: true, predicted_lift, predicted_new_stop,
            baseline: Some(outcome(0.5, 0.0)), challenger: Some(outcome(0.5 + gain, 0.0)),
        }
    }
    fn unchanged(id: u64) -> RiskCalibrationCase {
        RiskCalibrationCase { changed: false, ..changed(id, 0.0, 0.0, 0.0) }
    }
    fn missing(case: RiskCalibrationCase) -> RiskCalibrationCase {
        RiskCalibrationCase { baseline: None, challenger: None, ..case }
    }
    fn good(count: usize) -> Vec<RiskCalibrationCase> {
        (0..count as u64).map(|id| changed(id, 0.25, 0.01, 0.25)).collect()
    }

    #[test]
    fn predeclared_grid_and_absolute_risk_bounds() {
        assert_eq!(RULE_GRID.map(|r| (r.min_lift,r.max_new_stop)), [
            (0.02,0.05),(0.02,0.10),(0.02,0.20),
            (0.05,0.05),(0.05,0.10),(0.05,0.20),
            (0.10,0.05),(0.10,0.10),(0.10,0.20),
        ]);
        for rule in RULE_GRID {
            assert!(rule.permits(true, rule.min_lift, rule.max_new_stop));
            assert!(!rule.permits(false, rule.min_lift, rule.max_new_stop));
            assert!(!rule.permits(true, rule.min_lift - 1e-8, rule.max_new_stop));
            assert!(!rule.permits(true, rule.min_lift, rule.max_new_stop + 1e-8));
            // A decrease in marginal stopped forecast cannot be interpreted as
            // an absolute new-stop probability. Negative risk is invalid.
            for risk in [-0.05, f64::NAN, f64::INFINITY, 1.01, 0.80] {
                assert!(!rule.permits(true, 0.5, risk));
            }
            for lift in [f64::NAN,f64::INFINITY,-2.51,2.51] {
                assert!(!rule.permits(true, lift, 0.01));
            }
        }
        assert!(!RiskRule{min_lift:0.01,max_new_stop:0.90}.permits(true,0.5,0.02));
    }

    #[test]
    fn exact_tie_prefers_first_rule_and_sorted_case_identity() {
        let mut cases = good(MIN_SELECTED_PAIRED);
        let report = calibrate(&cases).unwrap();
        assert_eq!(report.chosen, Some(RULE_GRID[0]));
        for row in &report.grid {
            assert!(row.eligible);
            assert_eq!(row.selected_changed, MIN_SELECTED_PAIRED);
            assert_eq!(row.conditional_bootstrap_95pct, Some([0.25,0.25]));
            assert_eq!(row.full_panel_mean_lift, Some(0.25));
        }
        cases.reverse();
        assert_eq!(serde_json::to_vec(&report).unwrap(),
            serde_json::to_vec(&calibrate(&cases).unwrap()).unwrap());
    }

    #[test]
    fn full_panel_ranking_not_conditional_gain() {
        let mut cases: Vec<_> = (0..16).map(|id| changed(id,0.15,0.04,0.10)).collect();
        cases.extend((16..64).map(|id| changed(id,0.03,0.15,0.03)));
        cases.extend((64..128).map(unchanged));
        let report = calibrate(&cases).unwrap();
        // Broad rule wins overall despite smaller gain *per changed action*.
        assert_eq!(report.chosen, Some(RULE_GRID[2]));
        let narrow = &report.grid[0];
        let broad = &report.grid[2];
        assert!(narrow.eligible && broad.eligible);
        assert!(narrow.conditional_mean_lift.unwrap() > broad.conditional_mean_lift.unwrap());
        assert!(narrow.full_panel_mean_lift.unwrap() < broad.full_panel_mean_lift.unwrap());
        assert_eq!((broad.selected_verified,broad.retained_verified), (64,64));
        assert_eq!(report.paired,128);
    }

    #[test]
    fn low_predicted_risk_does_not_authorize_actual_new_stop() {
        let mut cases = good(64);
        cases[62].challenger = Some(outcome(0.5,1.0));
        cases[63].baseline = Some(outcome(0.5,1.0));
        let report = calibrate(&cases).unwrap();
        assert_eq!(report.chosen,None);
        for row in report.grid {
            assert_eq!((row.baseline_stopped,row.policy_stopped),(1,1));
            assert_eq!((row.candidate_only_stopped,row.incumbent_only_stopped),(1,1));
            assert!(row.conditional_mean_lift.unwrap()>TARGET_MIN_MEAN_LIFT);
            assert!(row.conditional_bootstrap_95pct.unwrap()[0]>0.0);
            assert_eq!(row.reasons,vec!["new_stops"]);
        }
    }

    #[test]
    fn conditional_mean_and_lower_bound_are_separate_gates() {
        let cases: Vec<_> = (0..32).map(|id| changed(id,0.5,0.01,0.01)).collect();
        let report = calibrate(&cases).unwrap();
        assert_eq!(report.chosen,None);
        for row in report.grid {
            assert!(row.conditional_bootstrap_95pct.unwrap()[0]>0.0);
            assert_eq!(row.reasons,vec!["conditional_mean_below_minimum"]);
        }

        // Positive mean above .02 but enough negative paired changes for a
        // nonpositive lower bound; no new stop or missing outcome confounder.
        let cases: Vec<_> = (0..16).map(|id| changed(id,0.5,0.01,
            if id < 8 { 0.25 } else {-0.125})).collect();
        let report = calibrate(&cases).unwrap();
        assert_eq!(report.chosen,None);
        for row in report.grid {
            assert!(row.conditional_mean_lift.unwrap()>TARGET_MIN_MEAN_LIFT);
            assert!(row.conditional_bootstrap_95pct.unwrap()[0]<=0.0);
            assert_eq!(row.reasons,vec!["conditional_lower_not_positive"]);
        }
    }

    #[test]
    fn unavailable_changes_count_but_never_confirm_safety_or_lift() {
        let mut cases = good(MIN_SELECTED_PAIRED - 1);
        cases.extend((15..25).map(|id| missing(changed(id,0.5,0.01,0.25))));
        cases.extend([unchanged(25),missing(unchanged(26))]);
        let report = calibrate(&cases).unwrap();
        assert_eq!((report.total,report.paired,report.unavailable),(27,16,11));
        assert_eq!((report.changed,report.changed_verified,report.changed_unavailable),(25,15,10));
        assert_eq!((report.unchanged,report.unchanged_verified,report.unchanged_unavailable),(2,1,1));
        assert_eq!(report.chosen,None);
        for row in report.grid {
            assert_eq!((row.selected_changed,row.selected_verified,row.selected_unavailable),(25,15,10));
            assert_eq!((row.retained_verified,row.retained_unavailable),(1,1));
            assert_eq!(row.conditional_bootstrap_95pct,None);
            assert_eq!(row.reasons,vec!["insufficient_selected_pairs"]);
            let bounds=row.all_case_delta_bounds_without_imputation.unwrap();
            assert!(bounds[0]<0.0 && bounds[1]>0.0);
        }
    }

    #[test]
    fn ties_or_unselected_cases_never_qualify() {
        for cases in [Vec::new(),vec![missing(unchanged(1))],
            (0..32).map(unchanged).collect(),
            (0..32).map(|id|changed(id,0.5,0.90,0.25)).collect(),
            (0..32).map(|id|changed(id,0.5,0.01,0.0)).collect()] {
            assert_eq!(calibrate(&cases).unwrap().chosen,None);
        }
    }

    #[test]
    fn invalid_unused_pairs_fail_before_search() {
        let valid = changed(1,0.5,0.01,0.25);
        let invalid = [
            RiskCalibrationCase{predicted_new_stop:-0.01,..valid},
            RiskCalibrationCase{predicted_new_stop:f64::NAN,..valid},
            RiskCalibrationCase{predicted_new_stop:1.01,..valid},
            RiskCalibrationCase{predicted_lift:2.51,..valid},
            RiskCalibrationCase{predicted_lift:f64::NAN,..valid},
            // No rule selects high predicted risk, but asymmetric or bad
            // labels must still stop calibration rather than hide a bad case.
            RiskCalibrationCase{predicted_new_stop:0.99,baseline:None,..valid},
            RiskCalibrationCase{predicted_new_stop:0.99,challenger:Some(outcome(0.3,0.5)),..valid},
            RiskCalibrationCase{baseline:Some(outcome(f32::NAN,0.0)),..valid},
            RiskCalibrationCase{changed:false,..valid},
            RiskCalibrationCase{changed:false,predicted_lift:0.0,predicted_new_stop:0.0,..valid},
            RiskCalibrationCase{changed:false,predicted_lift:0.0,predicted_new_stop:0.1,..unchanged(1)},
        ];
        for case in invalid { assert!(calibrate(&[case]).is_err()); }
        assert!(calibrate(&[valid,missing(valid)]).is_err());
        let oversized=vec![valid;MAX_CALIBRATION_CASES+1];
        assert!(calibrate(&oversized).is_err());
    }
}
