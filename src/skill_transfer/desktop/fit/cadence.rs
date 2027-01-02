//! A single observation choice can set the order of the final seven pairs.
//! Never let an unavailable witness consume the other witness's slots.
use super::{canonical_digest, Decision, Intent, Observation, Policy, PolicyInput, TransferResult};
use crate::skill_transfer::{
    contract::Freshness,
    policy::{learned_intent, prior},
};
use serde::Serialize;

pub(super) const FORK_MS: u32 = 2_000;

// Two bits from reads that were actually delivered in the common prefix.
// Ignore app, layout, absolute timestamps, unseen channels and all future data.
fn context(prefix: &[Decision]) -> usize {
    let screen_gap = prefix
        .iter()
        .any(|d| d.intent == Intent::Reobserve && d.next.freshness != Freshness::Fresh);
    let file_seen = prefix
        .iter()
        .any(|d| d.intent == Intent::AlternateCheck && d.next.freshness == Freshness::Fresh);
    usize::from(screen_gap) * 2 + usize::from(file_seen)
}

// Preserve the base learner's intent ordering, minimum support and prior cap.
// One preference at most per qualified physical start. Ties abstain.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub(super) struct Preferences([[u16; 4]; 4]);

impl Preferences {
    pub(super) fn credit(&mut self, decisions: &[Decision]) -> TransferResult<()> {
        let i = decisions
            .iter()
            .position(|d| d.observation.pending_ms == FORK_MS)
            .ok_or("qualified desktop trajectory did not reach phase choice")?;
        let column = match decisions[i].intent {
            Intent::Reobserve => 1,
            Intent::AlternateCheck => 2,
            _ => return Err("invalid desktop phase".into()),
        };
        self.0[context(&decisions[..i])][column] += 1;
        Ok(())
    }

    pub(super) fn adapt(self, target: Self) -> TransferResult<Self> {
        let mut result = target;
        for (row, old) in result.0.iter_mut().zip(self.0) {
            for (count, weight) in row.iter_mut().zip(prior(old, false)?) {
                *count += weight;
            }
        }
        Ok(result)
    }
}

pub(super) struct Cadence<'a> {
    base: &'a dyn Policy,
    pub(super) preferences: Preferences,
    digest: String,
}

impl<'a> Cadence<'a> {
    pub(super) fn new(base: &'a dyn Policy, preferences: Preferences) -> TransferResult<Self> {
        Ok(Self {
            base,
            preferences,
            digest: canonical_digest(
                "reflexcore.desktop.cadence.v2",
                &(base.revision(), preferences, FORK_MS),
            )?,
        })
    }
}

impl Policy for Cadence<'_> {
    fn propose(&self, obs: &Observation) -> Intent {
        if obs.permits(Intent::Reobserve) {
            Intent::Reobserve
        } else {
            Intent::Stop
        }
    }

    fn propose_history(&self, input: PolicyInput<'_>) -> Intent {
        let obs = input.observation();
        if !obs.permits(Intent::AlternateCheck) {
            return self.propose(obs);
        }
        let prefix = input.prefix();
        // The only adaptive decision. Both teachers have taken the exact same
        // eight reads by this point. A weak vote defers to the fitted table.
        if obs.pending_ms == FORK_MS {
            return match learned_intent(self.preferences.0[context(prefix)])
                .unwrap_or_else(|| self.base.propose_history(input))
            {
                Intent::AlternateCheck => Intent::AlternateCheck,
                Intent::Stop => Intent::Stop,
                _ => Intent::Reobserve,
            };
        }
        // Alternate attempts, including failed attempts. A missing file must
        // never starve screen capture, nor a missing frame block file reads.
        if prefix.last().is_some_and(|d| d.intent == Intent::Reobserve) {
            Intent::AlternateCheck
        } else {
            Intent::Reobserve
        }
    }

    fn revision(&self) -> String {
        self.digest.clone()
    }
}

#[test]
fn history_support_is_bounded_and_a_tie_cannot_fabricate_a_preference() {
    let mut source = Preferences::default();
    source.0[0] = [0, 29, 19, 0];
    source.0[2] = [0, 0, 1, 0];
    let frozen = source;
    let mut target = Preferences::default();
    target.0[1] = [0, 3, 3, 0];
    let combined = source.adapt(target).unwrap();
    assert_eq!(combined.0[0].iter().sum::<u16>(), 8);
    assert_eq!(learned_intent(combined.0[0]), Some(Intent::Reobserve));
    assert_eq!(learned_intent(combined.0[1]), None);
    assert_eq!(learned_intent(combined.0[2]), None);
    assert_eq!(source, frozen);
}
