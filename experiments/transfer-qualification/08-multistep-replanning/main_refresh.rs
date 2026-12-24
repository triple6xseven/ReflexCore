//! Disposable, std-only acquisition-contract qualification sketch.
//! This accepts synthetic capture samples, not Game X status messages,
//! historical scores, or an external authority's claimed verification.
//! No product integration, no input, and no training weights.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Scope {
    run: u64,
    session: u64,
    generation: u64,
    goal: u64,
}
#[derive(Clone, Copy, Debug)]
struct Decision {
    scope: Scope,
    id: u64,
    // Source-local monotonic clock, frozen before dispatch.
    cutoff_ms: u64,
}
#[derive(Clone, Copy, Debug)]
enum Reading {
    Known(u32),
    Unknown,
    Interrupted,
}
#[derive(Clone, Copy, Debug)]
struct Sample {
    scope: Scope,
    sequence: u64,
    captured_ms: u64,
    received_ms: u64,
    reading: Reading,
}
#[derive(Clone, Copy, Debug)]
struct Policy {
    // All values declared before sampling; fixture units only.
    goal_total: u32,
    max_sample_age_ms: u64,
    max_pair_gap_ms: u64,
    reference_ms: u64,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Refusal {
    InvalidPolicy,
    TooFewOrMany,
    ScopeMismatch,
    UnknownReading,
    Interrupted,
    Order,
    Clock,
    Stale,
    Gap,
    InvalidValue,
    Regression,
    GoalComplete,
    InitialOriginUnknown,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Anchor {
    // Time since the latest independently observed increase, not since an
    // inferred physical instant somewhere between two camera samples.
    LastObservedGain,
    // First observed value did not establish the timer origin. A conservative
    // lower bound is sufficient only after the declared reference saturates.
    SaturatedObservedLowerBound,
}
#[derive(Debug)]
struct PredecisionStall {
    decision_id: u64,
    last_sequence: u64,
    observed_ms: u64,
    anchor: Anchor,
    normalized: f32,
}
const MAX_SAMPLES: usize = 256;

// A complete, contiguous, owned sample panel is supplied by the fixture.
// Identity equality here is NOT a source-authentication mechanism: a real
// owner/capture gate must authenticate these properties, and a real verifier
// must establish the independent outcome after selection.
fn qualify(
    decision: Decision,
    policy: Policy,
    samples: &[Sample],
) -> Result<PredecisionStall, Refusal> {
    if decision.id == 0
        || policy.goal_total == 0
        || policy.max_sample_age_ms == 0
        || policy.max_pair_gap_ms == 0
        || policy.reference_ms == 0
    {
        return Err(Refusal::InvalidPolicy);
    }
    if !(2..=MAX_SAMPLES).contains(&samples.len()) {
        return Err(Refusal::TooFewOrMany);
    }
    let mut previous: Option<(Sample, u32)> = None;
    let mut last_gain = None;
    for &current in samples {
        if current.scope != decision.scope {
            return Err(Refusal::ScopeMismatch);
        }
        let value = match current.reading {
            Reading::Known(value) if value <= policy.goal_total => value,
            Reading::Known(_) => return Err(Refusal::InvalidValue),
            Reading::Unknown => return Err(Refusal::UnknownReading),
            Reading::Interrupted => return Err(Refusal::Interrupted),
        };
        if current.sequence == 0
            || current.captured_ms > current.received_ms
            || current.received_ms > decision.cutoff_ms
        {
            return Err(Refusal::Clock);
        }
        if current.received_ms - current.captured_ms > policy.max_sample_age_ms {
            return Err(Refusal::Stale);
        }
        if let Some((prior, prior_value)) = previous {
            if current.sequence <= prior.sequence
                || current.captured_ms <= prior.captured_ms
                || current.received_ms < prior.received_ms
            {
                return Err(Refusal::Order);
            }
            if current.captured_ms - prior.captured_ms > policy.max_pair_gap_ms {
                return Err(Refusal::Gap);
            }
            if value < prior_value {
                return Err(Refusal::Regression);
            }
            if value > prior_value {
                last_gain = Some(current.captured_ms);
            }
        }
        previous = Some((current, value));
    }
    let (last, value) = previous.expect("count checked");
    if decision.cutoff_ms - last.captured_ms > policy.max_sample_age_ms {
        return Err(Refusal::Stale);
    }
    // A fully observed goal needs independent settlement, not another stall
    // estimate. In particular, a 100% label is not a terminal success.
    if value == policy.goal_total {
        return Err(Refusal::GoalComplete);
    }
    let (observed_ms, anchor) = match last_gain {
        Some(at) => (last.captured_ms - at, Anchor::LastObservedGain),
        None => {
            let lower = last.captured_ms - samples[0].captured_ms;
            if lower < policy.reference_ms {
                return Err(Refusal::InitialOriginUnknown);
            }
            (lower, Anchor::SaturatedObservedLowerBound)
        }
    };
    Ok(PredecisionStall {
        decision_id: decision.id,
        last_sequence: last.sequence,
        observed_ms,
        anchor,
        // Never extrapolate through the time after the last capture. Clip
        // only at the declared, precommitted reference, not a bad observation.
        normalized: (observed_ms.min(policy.reference_ms) as f64 / policy.reference_ms as f64)
            as f32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const SCOPE: Scope = Scope {run: 1, session: 11, generation: 3, goal: 9};
    const POLICY: Policy = Policy {
        goal_total: 100,
        max_sample_age_ms: 650,
        max_pair_gap_ms: 1300,
        reference_ms: 4000,
    };
    fn decision(cutoff_ms: u64) -> Decision {
        Decision {scope: SCOPE, id: 21, cutoff_ms}
    }
    fn sample(sequence: u64, captured_ms: u64, reading: Reading) -> Sample {
        Sample { scope:SCOPE, sequence, captured_ms, received_ms:captured_ms + 40, reading }
    }
    fn plateau() -> Vec<Sample> {
        (1..=20).map(|i| sample(i, i * 400, Reading::Known(5))).collect()
    }
    fn refusal(d: Decision, p: Policy, s: &[Sample], why: Refusal) {
        assert_eq!(qualify(d, p, s).unwrap_err(), why);
    }

    #[test]
    fn continuous_plateau_reaches_only_the_frozen_reference() {
        let w = qualify(decision(8100), POLICY, &plateau()).unwrap();
        assert_eq!(w.decision_id, 21);
        assert_eq!(w.last_sequence, 20);
        assert_eq!(w.observed_ms, 7600);
        assert_eq!(w.anchor, Anchor::SaturatedObservedLowerBound);
        assert_eq!(w.normalized, 1.0);
    }

    #[test]
    fn unknown_and_sparse_histories_cannot_be_substituted_for_a_plateau() {
        let mut unknown = plateau();
        for s in &mut unknown[10..15] { s.reading = Reading::Unknown; }
        refusal(decision(8100), POLICY, &unknown, Refusal::UnknownReading);
        let sparse = [400, 800, 4000, 8000].into_iter().enumerate()
            .map(|(i,t)| sample(i as u64 + 1,t,Reading::Known(5))).collect::<Vec<_>>();
        refusal(decision(8100), POLICY, &sparse, Refusal::Gap);
        // Filtering Unknown out is unsafe: the resulting gap refuses too.
        unknown.retain(|s| matches!(s.reading, Reading::Known(_)));
        refusal(decision(8100), POLICY, &unknown, Refusal::Gap);
    }

    #[test]
    fn observed_gain_anchors_known_fraction_and_exact_zero() {
        let mut s = [5, 6, 6, 6, 6].into_iter().enumerate()
            .map(|(i,v)| sample(i as u64 + 1,(i as u64 + 1)*400,Reading::Known(v))).collect::<Vec<_>>();
        let w = qualify(decision(2100), POLICY, &s).unwrap();
        assert_eq!(w.anchor, Anchor::LastObservedGain);
        assert_eq!(w.observed_ms, 1200);
        assert!((w.normalized - 0.3).abs() < 1e-6);
        s[4].reading = Reading::Known(7);
        let w = qualify(decision(2100), POLICY, &s).unwrap();
        assert_eq!(w.observed_ms, 0);
        assert_eq!(w.normalized, 0.0);
    }

    #[test]
    fn short_flat_prefix_cannot_guess_the_timer_origin() {
        refusal(decision(2100), POLICY, &plateau()[..5], Refusal::InitialOriginUnknown);
        refusal(decision(8100), POLICY, &plateau()[..1], Refusal::TooFewOrMany);
    }

    #[test]
    fn foreign_run_session_generation_or_goal_fails_closed() {
        for field in 0..4 {
            let mut s = plateau();
            let bad = &mut s[10].scope;
            match field {0=>bad.run+=1,1=>bad.session+=1,2=>bad.generation+=1,_=>bad.goal+=1}
            refusal(decision(8100), POLICY, &s, Refusal::ScopeMismatch);
        }
    }

    #[test]
    fn replay_reorder_future_and_observation_age_are_independent_gates() {
        let mut s = plateau();
        s[10].sequence = s[9].sequence;
        refusal(decision(8100), POLICY, &s, Refusal::Order);
        s=plateau();
        s[10].captured_ms = s[9].captured_ms;
        refusal(decision(8100), POLICY, &s, Refusal::Order);
        s=plateau();
        let captured = s[10].captured_ms;
        s[10].received_ms = captured - 1;
        refusal(decision(8100), POLICY, &s, Refusal::Clock);
        s=plateau();
        s[10].received_ms = captured + 651;
        refusal(decision(8100), POLICY, &s, Refusal::Stale);
        refusal(decision(8651), POLICY, &plateau(), Refusal::Stale);
        refusal(decision(8039), POLICY, &plateau(), Refusal::Clock);
        // No subsequent decision or frame can borrow a future reading.
        let mut s=plateau();
        s.push(sample(21,8400,Reading::Known(5)));
        refusal(decision(8100), POLICY, &s, Refusal::Clock);
    }

    #[test]
    fn real_gap_limit_does_not_require_consecutive_capture_numbers() {
        let readings = [5,6,6];
        let s = [1,8,20].into_iter().zip([10,1310,2610]).zip(readings)
            .map(|((seq,t),v)| sample(seq,t,Reading::Known(v))).collect::<Vec<_>>();
        assert_eq!(qualify(decision(2650), POLICY,&s).unwrap().observed_ms,1300);
        let mut bad = s.clone();
        bad[2] = sample(20, 2611, Reading::Known(6));
        refusal(decision(2651), POLICY, &bad, Refusal::Gap);
    }

    #[test]
    fn interrupted_nonmonotone_complete_and_invalid_readings_are_not_features() {
        let mut s=plateau();
        s[10].reading = Reading::Interrupted;
        refusal(decision(8100), POLICY, &s, Refusal::Interrupted);
        s[10].reading = Reading::Known(4);
        refusal(decision(8100), POLICY, &s, Refusal::Regression);
        s[10].reading = Reading::Known(101);
        refusal(decision(8100), POLICY, &s, Refusal::InvalidValue);
        s=plateau();s[19].reading = Reading::Known(100);
        refusal(decision(8100), POLICY, &s, Refusal::GoalComplete);
        let invalid = Policy{reference_ms:0,..POLICY};
        refusal(decision(8100), invalid, &plateau(), Refusal::InvalidPolicy);
    }

    #[test]
    fn exact_controller_probe_has_equal_transcripts_but_different_sample_eligibility() {
        // Qualification can optionally consume the actual inert PS extraction.
        // This is a separate generated truth schedule, never a pulse parser.
        let Some(path) = std::env::var_os("PULSE_PROBE_TSV") else {
            // The test suite remains portable on hosts without PowerShell.
            eprintln!("optional PS transport cross-check skipped (set PULSE_PROBE_TSV)");
            return;
        };
        let text = std::fs::read_to_string(path).unwrap();
        let mut cases: std::collections::BTreeMap<&str, Vec<Sample>> =
            std::collections::BTreeMap::new();
        let mut wire = std::collections::BTreeMap::new();
        for row in text.lines() {
            let row = row.trim_start_matches('\u{feff}');
            let cols:Vec<_> = row.split('\t').collect();
            match cols[0] {
                "WIRE" => {assert_eq!(cols.len(),3);assert!(wire.insert(cols[1],cols[2]).is_none());}
                "SAMPLE" => {
                    assert_eq!(cols.len(),5);
                    let seq:u64=cols[2].parse().unwrap();
                    let t:u64=cols[3].parse().unwrap();
                    let value:i32=cols[4].parse().unwrap();
                    let reading = if value<0 {Reading::Unknown}else{Reading::Known(value as u32)};
                    cases.entry(cols[1]).or_default().push(sample(seq,t,reading));
                }
                _ => panic!("unexpected TSV row: {row}"),
            }
        }
        for name in ["continuous","gap","sparse"] {
            assert_eq!(wire[name],"monitor|meter 5|pulse 1 1|pulse 2 1|pulse 3 0");
        }
        assert_eq!(cases["continuous"].len(),20);
        assert_eq!(cases["gap"].len(),20);
        assert_eq!(cases["sparse"].len(),4);
        let w=qualify(decision(8100),POLICY,&cases["continuous"]).unwrap();
        assert_eq!(w.normalized,1.0);
        refusal(decision(8100),POLICY,&cases["gap"],Refusal::UnknownReading);
        refusal(decision(8100),POLICY,&cases["sparse"],Refusal::Gap);
        eprintln!("same actual wire output; continuous=known 1, gap=unknown, sparse=unknown");
    }
}

mod replanning;
#[path="file_fixture_refresh.rs"] mod file_fixture;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    file_fixture::run_main()
}
