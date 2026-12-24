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
pub(super) fn scenario(d: Domain, split: Split, case: u16) -> Scenario {
    use Primary::*;
    let holdout = split == Split::ChallengeHoldout;
    let (a, b) = jitter(d, case, holdout);
    let (due, wrong, primary, alternate, cancel, reads) = match (holdout, case % 8) {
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
    let (_, b) = jitter(Domain::Journal, case, split == Split::ChallengeHoldout);
    match (split, case % 8) {
        (Split::ChallengeTrain, 1 | 3 | 4) => 370 + b,
        (Split::ChallengeTrain, 2 | 5) => 1050 + b,
        (Split::ChallengeHoldout, 0 | 1 | 7) => 580 + b,
        (Split::ChallengeHoldout, 3 | 5) => 1230 + b,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skill_transfer::{corpus::CorpusV1, policy};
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
