//! Interpretation of persisted v1 receipts. Public display, Shelf, and
//! history rotation must agree about legacy "verified + cancelled" rows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Receipt {
    Verified,
    Terminal,
    Unconfirmed,
    Protected,
}

impl Receipt {
    pub(super) fn from_record(status: &str, cancelled: bool) -> Self {
        match (status, cancelled) {
            ("verified", false) => Self::Verified,
            ("verified", true) | ("unconfirmed", _) => Self::Unconfirmed,
            ("duplicate" | "failed" | "cancelled" | "interrupted" | "skipped", _) => Self::Terminal,
            _ => Self::Protected,
        }
    }

    pub(super) fn evictable(self) -> bool {
        matches!(self, Self::Verified | Self::Terminal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_late_stop_and_explicit_uncertainty_are_not_terminal() {
        for (status, flag) in [
            ("verified", true),
            ("unconfirmed", true),
            ("unconfirmed", false),
        ] {
            let r = Receipt::from_record(status, flag);
            assert_eq!(r, Receipt::Unconfirmed);
            assert!(!r.evictable());
        }
    }
    #[test]
    fn unfinished_and_unknown_rows_are_never_evicted() {
        for status in ["queued", "downloading", "verifying", "future-state", ""] {
            for cancelled in [false, true] {
                assert!(!Receipt::from_record(status, cancelled).evictable());
            }
        }
    }
    #[test]
    fn confirmed_and_prepublication_terminal_rows_can_rotate_without_new_authority() {
        assert_eq!(Receipt::from_record("verified", false), Receipt::Verified);
        assert!(Receipt::Verified.evictable());
        for status in ["duplicate", "failed", "cancelled", "interrupted", "skipped"] {
            for cancelled in [false, true] {
                let r = Receipt::from_record(status, cancelled);
                assert_eq!(r, Receipt::Terminal);
                assert!(r.evictable());
            }
        }
    }
}
