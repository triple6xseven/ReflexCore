//! Point-in-time notification checks for one experimental managed FIDX scope.
use crate::notifications::ChangeBatch;
use serde::Serialize;
use std::io;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Hint {
    Idle,
    Events,
    Gap,
    SourceChanged,
}

pub(super) fn classify(result: io::Result<ChangeBatch>) -> Hint {
    match result {
        Ok(ChangeBatch::Idle) => Hint::Idle,
        Ok(ChangeBatch::Events(events)) if !events.is_empty() => Hint::Events,
        _ => Hint::Gap,
    }
}

#[derive(Serialize)]
pub(crate) struct Receipt {
    generation: i64,
    freshness: &'static str,
    reason: &'static str,
}

pub(super) fn report(generation: i64, hint: Hint) -> Receipt {
    let (freshness, reason) = match hint {
        Hint::Idle => ("no_hint_observed", "timeout"),
        Hint::Events => ("needs_reconciliation", "events"),
        Hint::Gap => ("needs_reconciliation", "notification_gap"),
        Hint::SourceChanged => ("unavailable", "source_changed"),
    };
    Receipt {
        generation,
        freshness,
        reason,
    }
}

pub(super) fn require_quiet(hint: Hint) -> io::Result<()> {
    match hint {
        Hint::Idle => Ok(()),
        Hint::Events => Err(io::Error::other(
            "Source changes arrived while reconciling; previous generation retained",
        )),
        Hint::Gap => Err(io::Error::other(
            "Notification continuity was lost while reconciling; previous generation retained",
        )),
        Hint::SourceChanged => Err(io::Error::other(
            "Bound source became unavailable while reconciling; previous generation retained",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lost_or_failed_notifications_never_claim_freshness_or_allow_publication() {
        for batch in [Ok(ChangeBatch::Lost), Err(io::Error::other("watch failed"))] {
            let hint = classify(batch);
            assert!(require_quiet(hint).is_err());
            let receipt = report(7, hint);
            assert_eq!(receipt.generation, 7);
            assert_eq!(receipt.freshness, "needs_reconciliation");
            assert_eq!(receipt.reason, "notification_gap");
        }
        let hint = classify(Ok(ChangeBatch::Idle));
        assert!(require_quiet(hint).is_ok());
        assert_eq!(report(7, hint).freshness, "no_hint_observed");
    }
}
