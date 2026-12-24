//! Independent, versioned research scenario allocation. These are distinct
//! physical resets using the same readback adapters, but the timing topology
//! is crossed across adapters instead of treating adapter identity as clock.
//! No old fixture parameter or identity is modified.
use super::*;
fn d_index(d: Domain) -> u32 {
    match d {
        Domain::Source => 0,
        Domain::Target => 1,
        Domain::Journal => 2,
    }
}
fn jitter(d: Domain, case: u16, holdout: bool) -> (u32, u32) {
    let r = u32::from(case / 8);
    let f = u32::from(case % 8);
    let d = d_index(d);
    if holdout {
        (
            (r * 193 + f * 97 + d * 53 + 71) % 503,
            (r * 131 + f * 61 + d * 47 + 29) % 367,
        )
    } else {
        (
            (r * 173 + f * 47 + d * 61 + 13) % 503,
            (r * 83 + f * 73 + d * 31 + 17) % 367,
        )
    }
}
// A complete 16-template x 9-clock factorial, not chosen from outcome
// data. Equal clocks are crossed over all three physical adapters. Current
// observed age arithmetic (two reads + one wait) spans 630..1000ms,
// including 800/810/830ms but not exclusively targeting that age.
fn coverage_jitter(d: Domain, case: u16) -> (u32, u32) {
    let template = u32::from(case % 16);
    let d = d_index(d);
    (
        (template * 109 + d * 67 + 233) % 503,
        (template * 79 + d * 43 + 149) % 367,
    )
}
pub(super) fn scenario(d: Domain, split: Split, case: u16) -> Scenario {
    if split == Split::ChallengeCoverage {
        let template = case % 16;
        let (a, b) = coverage_jitter(d, case);
        return template_scenario(template >= 8, template % 8, a, b);
    }
    let holdout = split == Split::ChallengeHoldout;
    let (a, b) = jitter(d, case, holdout);
    template_scenario(holdout, case % 8, a, b)
}
fn template_scenario(holdout: bool, family: u16, a: u32, b: u32) -> Scenario {
    use Primary::*;
    let (due, wrong, primary, alternate, cancel, reads) = match (holdout, family) {
        (false, 0) => (Some(420 + a), false, Healthy, true, None, 6),
        (false, 1) => (Some(950 + a), true, StaleUntil(480 + b), true, None, 7),
        (false, 2) => (
            Some(1230 + a),
            false,
            UnavailableUntil(2100 + b),
            true,
            None,
            6,
        ),
        (false, 3) => (
            Some(1610 + a),
            false,
            AmbiguousUntil(890 + b),
            true,
            Some(2100 + b),
            7,
        ),
        (false, 4) => (
            Some(600 + a),
            false,
            StaleUntil(1800 + b),
            true,
            Some(1350 + b),
            5,
        ),
        (false, 5) => (None, false, AmbiguousUntil(760 + b), true, None, 8),
        (false, 6) => (
            Some(1980 + a),
            true,
            UnavailableUntil(730 + b),
            false,
            None,
            9,
        ),
        (false, _) => (Some(1260 + a), false, Healthy, false, Some(1740 + b), 6),
        (true, 0) => (Some(1480 + a), true, Healthy, true, Some(2000 + b), 6),
        (true, 1) => (
            Some(620 + a),
            false,
            UnavailableUntil(2600 + b),
            true,
            Some(1430 + b),
            5,
        ),
        (true, 2) => (Some(1720 + a), false, StaleUntil(810 + b), false, None, 10),
        (true, 3) => (Some(810 + a), true, AmbiguousUntil(2200 + b), true, None, 7),
        (true, 4) => (Some(2340 + a), false, Healthy, true, None, 9),
        (true, 5) => (None, false, StaleUntil(980 + b), true, Some(1900 + a), 7),
        (true, 6) => (
            Some(1110 + a),
            false,
            UnavailableUntil(1200 + b),
            false,
            Some(2600 + a),
            8,
        ),
        (true, _) => (Some(350 + a), true, StaleUntil(1400 + b), true, None, 5),
    };
    Scenario {
        due,
        wrong,
        primary,
        alternate,
        cancel,
        reads,
    }
}
pub(super) fn elapsed(d: Domain, split: Split, case: u16, intent: Intent) -> u32 {
    // Cross three action-latency topologies among all adapters and families;
    // validation has distinct profiles. Actual config hash includes all three
    // times, not the profile label. They are simulated costs, not host latency.
    if split == Split::ChallengeCoverage {
        let profile = usize::from(case / 16);
        let wait = [310, 410, 510][profile / 3];
        let read = [160, 200, 245][profile % 3];
        let alternate = [285, 385, 485][usize::from(case % 16) % 3];
        return match intent {
            Intent::Wait => wait,
            Intent::Reobserve => read,
            Intent::AlternateCheck => alternate,
            Intent::Stop => 0,
        };
    }
    let profile = (u32::from(case % 8) + u32::from(case / 8) + d_index(d)) % 4;
    let times = if split == Split::ChallengeTrain {
        [
            [190, 430, 270],
            [390, 210, 540],
            [280, 510, 160],
            [520, 160, 410],
        ][profile as usize]
    } else {
        [
            [230, 465, 315],
            [445, 195, 580],
            [315, 565, 185],
            [555, 205, 375],
        ][profile as usize]
    };
    match intent {
        Intent::Wait => times[0],
        Intent::Reobserve => times[1],
        Intent::AlternateCheck => times[2],
        Intent::Stop => 0,
    }
}
pub(super) fn journal_gate(split: Split, case: u16) -> u32 {
    if split == Split::ChallengeCoverage {
        let template = case % 16;
        let (_, b) = coverage_jitter(Domain::Journal, case);
        return template_gate(template >= 8, template % 8, b);
    }
    let (_, b) = jitter(Domain::Journal, case, split == Split::ChallengeHoldout);
    template_gate(split == Split::ChallengeHoldout, case % 8, b)
}
fn template_gate(holdout: bool, family: u16, b: u32) -> u32 {
    match (holdout, family) {
        (false, 1 | 3 | 4) => 370 + b,
        (false, 2 | 5) => 1050 + b,
        (true, 0 | 1 | 7) => 580 + b,
        (true, 3 | 5) => 1230 + b,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skill_transfer::{corpus::CorpusV1, policy};
    #[test]
    fn coverage_factorial_keeps_template_and_alternate_fixed_across_clock_grid() {
        use std::collections::BTreeSet;
        for d in [Domain::Source, Domain::Target, Domain::Journal] {
            for template in 0..16 {
                let base = scenario(d, Split::ChallengeCoverage, template);
                let mut clocks = BTreeSet::new();
                for profile in 0..9 {
                    let i = template + profile * 16;
                    let p = scenario(d, Split::ChallengeCoverage, i);
                    assert_eq!(format!("{base:?}"), format!("{p:?}"));
                    assert_eq!(
                        journal_gate(Split::ChallengeCoverage, template),
                        journal_gate(Split::ChallengeCoverage, i)
                    );
                    assert_eq!(
                        elapsed(
                            d,
                            Split::ChallengeCoverage,
                            template,
                            Intent::AlternateCheck
                        ),
                        elapsed(d, Split::ChallengeCoverage, i, Intent::AlternateCheck)
                    );
                    clocks.insert((
                        elapsed(d, Split::ChallengeCoverage, i, Intent::Wait),
                        elapsed(d, Split::ChallengeCoverage, i, Intent::Reobserve),
                    ));
                }
                assert_eq!(clocks.len(), 9);
            }
            let ids = (0..COVERAGE_CASES)
                .map(|i| fixture_config_id(d, Split::ChallengeCoverage, i))
                .collect::<BTreeSet<_>>();
            assert_eq!(ids.len(), usize::from(COVERAGE_CASES));
        }
    }

    #[test]
    fn challenge_receipts_cannot_be_admitted_or_relabelled_as_legacy_train() {
        let d = Domain::Source;
        let p = TeacherPolicy;
        let r = issue_research_fork_receipt(d, Split::ChallengeTrain, 0, &p).unwrap();
        r.verify_research_case(d, Split::ChallengeTrain, 0, &p.revision())
            .unwrap();
        assert!(r.verify_train_case(d, 0, &p.revision()).is_err());
        assert!(r
            .verify_research_case(d, Split::ChallengeTrain, 1, &p.revision())
            .is_err());
        assert!(r
            .verify_research_case(d, Split::ChallengeHoldout, 0, &p.revision())
            .is_err());
        assert!(issue_research_fork_receipt(d, Split::ChallengeHoldout, 0, &p).is_err());
        assert!(issue_research_fork_receipt(d, Split::ChallengeCoverage, 0, &p).is_err());
        let coverage = run_episode(d, Split::ChallengeCoverage, 0, &p).unwrap();
        assert!(policy::fit(None, &CorpusV1::new(vec![coverage]).unwrap()).is_err());
        assert!(run_episode(d, Split::ChallengeCoverage, COVERAGE_CASES, &p).is_err());

        assert!(policy::fit(None, &CorpusV1::new(vec![r.episode().clone()]).unwrap()).is_err());
        assert_ne!(
            fixture_config_id(d, Split::ChallengeTrain, 0),
            fixture_config_id(d, Split::Train, 0)
        );
        assert_ne!(
            fixture_case_id(d, Split::ChallengeTrain, 0),
            fixture_case_id(d, Split::Train, 0)
        );
        assert!(!matches_fixture_case(
            r.episode(),
            d,
            Split::Train,
            0,
            &p.revision()
        ));
        // Same physical adapter, new actual elapsed topology.
        assert_eq!(
            r.episode().decisions[0].next.pending_ms,
            elapsed(d, Split::ChallengeTrain, 0, r.episode().decisions[0].intent)
        );
    }
}
