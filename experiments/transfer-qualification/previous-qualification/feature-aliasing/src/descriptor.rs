// Audit-only candidate descriptor. Not used by P0 or any fit.
// Both values must denote the same known unit and observation epoch.
// Unknown demand or nonpositive budget never becomes a pseudo-measurement.
pub const SCHEMA: &str = "reflexcore.transfer-budget-descriptor.audit-v2";
pub fn encode(demand: Option<u32>, budget: Option<u32>) -> Option<f32> {
    let demand = f64::from(demand?);
    let budget = f64::from(budget?);
    if budget <= 0.0 { return None; }
    // f64 avoids integer overflow in the denominator; f32 output is bounded.
    Some((demand / (demand + budget)) as f32)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn p0(demand: u32, budget: u32) -> f32 {
        demand.min(budget) as f32 / budget as f32
    }
    #[test]
    fn clipped_estimates_are_distinct_with_versioned_descriptor() {
        assert_eq!(p0(53,48), p0(70,48));
        assert_eq!(p0(53,48), 1.0);
        let a=encode(Some(53),Some(48)).unwrap();
        let b=encode(Some(70),Some(48)).unwrap();
        assert!(0.5<a && a<b && b<1.);
    }
    #[test]
    fn bounded_monotonic_over_fixture_range_and_known_budget_only() {
        assert_eq!(encode(Some(0),Some(48)),Some(0.));
        assert_eq!(encode(Some(48),Some(48)),Some(0.5));
        assert_eq!(encode(Some(0),Some(0)),None);
        assert_eq!(encode(None,Some(48)),None);
        assert_eq!(encode(Some(53),None),None);
        for b in [1,24,48,100] {
            let mut last=-1.;
            for d in 0..=1024u32 {
                let v=encode(Some(d),Some(b)).unwrap();
                assert!((0.0..=1.0).contains(&v));
                assert!(v>last,"fixture-scale precision regression for {d}/{b}");
                last=v;
            }
        }
        // f32 output is not globally strictly monotonic at arbitrary u32 scales.
        let v=encode(Some(u32::MAX),Some(u32::MAX)).unwrap();
        assert_eq!(v,0.5);
    }
}
