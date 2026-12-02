//! Terminal classification shared by independently verified recovery adapters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Outcome {
    Verified,
    Disproved,
    Interrupted,
    Unobserved,
}

// Adapter-owned verifier supplies the observed identity and predicate. A
// proposal, score, or dispatch acknowledgement alone cannot supply either.
pub(crate) fn classify<K: Eq>(
    dispatched: Option<K>,
    observed: Option<(K, bool)>,
    interrupted: bool,
) -> Outcome {
    if interrupted {
        return Outcome::Interrupted;
    }
    match (dispatched, observed) {
        (Some(expected), Some((actual, matches))) if expected == actual => {
            if matches {
                Outcome::Verified
            } else {
                Outcome::Disproved
            }
        }
        _ => Outcome::Unobserved,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn refuses_missing_or_foreign_effects_and_prioritizes_interruption() {
        assert_eq!(
            classify(Some(1), Some((2, true)), false),
            Outcome::Unobserved
        );
        assert_eq!(classify(None, Some((1, true)), false), Outcome::Unobserved);
        assert_eq!(
            classify(Some(1), Some((1, true)), true),
            Outcome::Interrupted
        );
        assert_eq!(
            classify(Some(1), Some((1, false)), false),
            Outcome::Disproved
        );
    }
}
