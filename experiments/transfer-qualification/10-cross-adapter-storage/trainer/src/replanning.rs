//! Pure decision retention extracted from the Strategy Games observer.
//! Callers own candidate validity, freshness, the improvement predicate and
//! any execution authority. No game geometry, IO or model state lives here.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum Reason {
    #[default]
    NoChoice = 0,
    New = 1,
    Stable = 2,
    Margin = 3,
    Changed = 4,
    Fallback = 5,
}

/// Select only from already revalidated candidates. The challenger must
/// satisfy the caller's domain-specific improvement criterion. Absence of
/// a candidate is not proof of failure; this never dispatches anything.
pub fn retain<T: PartialEq>(
    incumbent: Option<T>,
    challenger: Option<T>,
    improves: impl FnOnce(&T, &T) -> bool,
) -> (Option<T>, Reason) {
    match (incumbent, challenger) {
        (None, None) => (None, Reason::NoChoice),
        (None, Some(p)) => (Some(p), Reason::New),
        (Some(p), None) => (Some(p), Reason::Fallback),
        (Some(p), Some(q)) if p == q => (Some(q), Reason::Stable),
        (Some(p), Some(q)) if improves(&p, &q) => (Some(q), Reason::Changed),
        (Some(p), Some(_)) => (Some(p), Reason::Margin),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_available_action_and_ties_are_not_improvement() {
        let improve = |a: &i32, b: &i32| b > a;
        assert_eq!(retain(None, None, improve), (None, Reason::NoChoice));
        assert_eq!(retain(None, Some(1), improve), (Some(1), Reason::New));
        assert_eq!(retain(Some(1), None, improve), (Some(1), Reason::Fallback));
        assert_eq!(retain(Some(1), Some(1), improve), (Some(1), Reason::Stable));
        assert_eq!(
            retain(Some(1), Some(2), improve),
            (Some(2), Reason::Changed)
        );
        assert_eq!(retain(Some(2), Some(1), improve), (Some(2), Reason::Margin));
    }

    #[test]
    fn same_selection_different_domain_improvement() {
        assert_eq!(
            retain(Some(10), Some(11), |a, b| b - a > 2),
            (Some(10), Reason::Margin)
        );
        assert_eq!(
            retain(Some(10), Some(11), |a, b| b > a),
            (Some(11), Reason::Changed)
        );
    }
}
