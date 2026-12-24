//! Bounded conditional proof-query planner; no platform or dependency required.
//!
//! Two routes, each two or three facts, and costs 1..=2. Before any route
//! starts, its total cost must fit. Any F/U stops it; the optional distinct
//! route may start only if its total cost fits after the charged prefix. An
//! all-T route ends the proposal. Its reward is multiplied by the supplied
//! conditional settlement probability; terminal F/U never opens fallback. The supplied model conditions
//! only on preceding T observations within the route, not another route.
//!
//! `conditional_t[prefix][fact]` encodes an ORDERED T prefix in radix 4,
//! with index 0 for empty and append(i) = 4*prefix+(i+1). Only distinct
//! admissible indices are used; max valid prefix index is 14. The unused
//! entries, and any entries on zero-probability branches, may be NaN. A used
//! nonfinite or out-of-range entry is an error. Supports an allocation-free
//! exact bounded search: <=85 policies including abstain; <=30 distinct
//! admissible prefix/next-factor entries; <=36 table lookups without caching.
//! Exact here means evaluating the expected objective of every legal policy
//! under the supplied probabilities with ordinary binary64 arithmetic.

#[derive(Clone, Copy, Debug)]
pub struct Route {
    pub n: usize,
    pub costs: [u8; 3],
    /// P(terminal success | all local T); NaN is accepted only if unreachable.
    pub settle_t: f64,
    pub conditional_t: [[f64; 3]; 16],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QueryOrder {
    pub route: usize,
    pub len: usize,
    /// Only the first `len` entries are active. Inactive slot is 0.
    pub order: [usize; 3],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    pub first: Option<QueryOrder>,
    pub fallback: Option<QueryOrder>,
}

pub const ABSTAIN: Plan = Plan {
    first: None,
    fallback: None,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlanError {
    InvalidLambda,
    InvalidSettlement { route: usize },
    InvalidLength { route: usize },
    InvalidCost { route: usize, fact: usize },
    InvalidProbability { route: usize, prefix: usize, fact: usize },
}

const ORDER_2: [[usize; 3]; 2] = [[0, 1, 0], [1, 0, 0]];
const ORDER_3: [[usize; 3]; 6] = [
    [0, 1, 2], [0, 2, 1], [1, 0, 2],
    [1, 2, 0], [2, 0, 1], [2, 1, 0],
];

fn orders(n: usize) -> &'static [[usize; 3]] {
    if n == 2 { &ORDER_2 } else { &ORDER_3 }
}

#[derive(Clone, Copy)]
struct Summary {
    verified: f64,
    cost: f64,
    stopped: [(usize, f64); 3],
}

impl Summary {
    const EMPTY: Self = Self {
        verified: 0.0,
        cost: 0.0,
        stopped: [(0, 0.0); 3],
    };
}

fn summarize(route_index: usize, route: &Route, order: &[usize; 3]) -> Result<Summary, PlanError> {
    let mut out = Summary::EMPTY;
    let mut reach = 1.0;
    let mut prefix = 0;
    let mut spent = 0;
    for (i, &f) in order[..route.n].iter().enumerate() {
        if reach == 0.0 {
            break;
        }
        let p = route.conditional_t[prefix][f];
        if !p.is_finite() || !(0.0..=1.0).contains(&p) {
            return Err(PlanError::InvalidProbability { route: route_index, prefix, fact: f });
        }
        let c = route.costs[f] as usize;
        spent += c;
        out.cost += reach * c as f64;
        out.stopped[i] = (spent, reach * (1.0 - p));
        reach *= p;
        // Prefix needed only for a later query (at most two prior facts).
        if i + 1 < route.n {
            prefix = 4 * prefix + f + 1;
        }
    }
    if reach > 0.0 {
        if !route.settle_t.is_finite() || !(0.0..=1.0).contains(&route.settle_t) {
            return Err(PlanError::InvalidSettlement { route: route_index });
        }
        // Terminal F/U does not add fallback mass. Only a *local* F/U can.
        out.verified = reach * route.settle_t;
    }
    Ok(out)
}

/// Objective: probability of a verified completion minus lambda * expected actual
/// units charged. Ties: abstain, route, first order, no fallback, fallback
/// order. Strict improvement and fixed iteration order; no heap allocation.
pub fn plan(routes: &[Route; 2], budget: usize, lambda: f64) -> Result<Plan, PlanError> {
    if !lambda.is_finite() || lambda < 0.0 {
        return Err(PlanError::InvalidLambda);
    }
    let mut totals = [0; 2];
    for (r, route) in routes.iter().enumerate() {
        if !(2..=3).contains(&route.n) {
            return Err(PlanError::InvalidLength { route: r });
        }
        for (f, &c) in route.costs[..route.n].iter().enumerate() {
            if !(1..=2).contains(&c) {
                return Err(PlanError::InvalidCost { route: r, fact: f });
            }
            totals[r] += c as usize;
        }
    }
    if lambda >= 1.0 || budget < totals[0].min(totals[1]) {
        return Ok(ABSTAIN);
    }
    let mut all = [[Summary::EMPTY; 6]; 2];
    for r in 0..2 {
        if totals[r] > budget {
            continue;
        }
        for (i, o) in orders(routes[r].n).iter().enumerate() {
            all[r][i] = summarize(r, &routes[r], o)?;
        }
    }
    let mut best = ABSTAIN;
    let mut best_score = 0.0;
    for r in 0..2 {
        if totals[r] > budget {
            continue;
        }
        let other = 1 - r;
        for (i, &o) in orders(routes[r].n).iter().enumerate() {
            let s = &all[r][i];
            let first = Some(QueryOrder { route: r, len: routes[r].n, order: o });
            let score = s.verified - lambda * s.cost;
            if score > best_score {
                best_score = score;
                best = Plan { first, fallback: None };
            }
            if totals[other] > budget {
                continue;
            }
            let mut eligible = 0.0;
            for (spent, mass) in s.stopped {
                // spent <= 6, totals[other] <= 6: no budget overflow.
                if spent + totals[other] <= budget {
                    eligible += mass;
                }
            }
            if eligible == 0.0 {
                continue;
            }
            for (j, &fb_order) in orders(routes[other].n).iter().enumerate() {
                let fb = &all[other][j];
                let score = (s.verified + eligible * fb.verified) - lambda * (s.cost + eligible * fb.cost);
                if score > best_score {
                    best_score = score;
                    best = Plan {
                        first,
                        fallback: Some(QueryOrder { route: other, len: routes[other].n, order: fb_order }),
                    };
                }
            }
        }
    }
    Ok(best)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn constant(n: usize, costs: [u8; 3], p: f64) -> Route {
        Route { n, costs, settle_t: 1.0, conditional_t: [[p; 3]; 16] }
    }

    #[test]
    fn conditional_positive_joint_beats_unconditional_ranking() {
        let mut a = constant(2, [1, 1, 0], 0.2);
        a.conditional_t[0] = [0.55; 3];
        let mut b = constant(2, [1, 1, 0], 0.9);
        b.conditional_t[0] = [0.5; 3];
        let chosen = plan(&[a, b], 2, 0.0).unwrap();
        assert_eq!(chosen.first.unwrap().route, 1);
        assert_eq!(chosen.first.unwrap().order, [0, 1, 0]);
        assert_eq!(chosen.fallback, None);
    }

    #[test]
    fn fallback_fits_after_early_stop_not_both_full_costs() {
        let a = constant(2, [1, 2, 0], 0.5);
        let b = constant(2, [2, 1, 0], 0.5);
        let p = plan(&[a, b], 4, 0.05).unwrap();
        assert_eq!(p.first.unwrap().route, 0);
        assert_eq!(p.first.unwrap().order, [0, 1, 0]);
        assert_eq!(p.fallback.unwrap().route, 1);
        assert_eq!(p.fallback.unwrap().order, [1, 0, 0]);
        assert_eq!(plan(&[a, b], 2, 0.0), Ok(ABSTAIN));
    }

    #[test]
    fn settlement_changes_the_decision_without_adding_fallback() {
        let mut a = constant(2, [1, 1, 0], 1.0);
        let b = constant(2, [1, 1, 0], 0.75);
        assert_eq!(plan(&[a,b], 2, 0.0).unwrap().first.unwrap().route, 0);
        a.settle_t = 0.25;
        assert_eq!(plan(&[a,b], 2, 0.0).unwrap().first.unwrap().route, 1);
        let mut b = a;
        b.settle_t = 0.125;
        assert_eq!(plan(&[a,b], 4, 0.0).unwrap().fallback, None);
        a.settle_t = f64::NAN;
        assert_eq!(plan(&[a,b], 4, 0.0), Err(PlanError::InvalidSettlement {route: 0}));
    }

    #[test]
    fn invalid_or_impossible_branches_and_abstention() {
        let a = constant(2, [2, 2, 0], f64::NAN);
        let mut b = constant(3, [1, 1, 1], f64::NAN);
        b.conditional_t[0] = [0.0; 3];
        assert_eq!(plan(&[a, b], 3, 0.0), Ok(ABSTAIN));
        b.conditional_t[0][0] = 0.1;
        assert!(matches!(plan(&[a, b], 3, 0.0), Err(PlanError::InvalidProbability { .. })));
        assert_eq!(plan(&[a, b], 3, f64::NAN), Err(PlanError::InvalidLambda));
        assert_eq!(plan(&[a, b], 3, 1.0), Ok(ABSTAIN));
    }
}

// Standalone parity harness (not exported by the native planner library).
// Compile via rustc --cfg planner_parity --edition 2021 settlement_planner.rs.
#[cfg(planner_parity)]
fn main() {
    use std::io::{self, BufRead};
    fn decode(line: &str) -> Option<([Route; 2], usize, f64)> {
        if line.len() > 8192 { return None; }
        let mut tokens = line.split_ascii_whitespace();
        let mut input = [Route { n: 0, costs: [0; 3], settle_t: f64::NAN, conditional_t: [[f64::NAN; 3]; 16] }; 2];
        let budget = tokens.next()?.parse().ok()?;
        let lambda = tokens.next()?.parse().ok()?;
        for route in &mut input {
            route.n = tokens.next()?.parse().ok()?;
            route.settle_t = tokens.next()?.parse().ok()?;
            for c in &mut route.costs { *c = tokens.next()?.parse().ok()?; }
            for row in &mut route.conditional_t {
                for p in row { *p = tokens.next()?.parse().ok()?; }
            }
        }
        if tokens.next().is_some() { return None; }
        Some((input, budget, lambda))
    }
    fn encode(ordered: Option<QueryOrder>) -> String {
        let Some(q) = ordered else { return "-".to_owned(); };
        let mut s = q.route.to_string();
        for f in &q.order[..q.len] {
            s.push(':');
            s.push_str(&f.to_string());
        }
        s
    }
    for line in io::stdin().lock().lines() {
        let Ok(line) = line else { break; };
        match decode(&line).and_then(|(routes, budget, lambda)| plan(&routes, budget, lambda).ok()) {
            Some(p) => println!("{} {}", encode(p.first), encode(p.fallback)),
            None => println!("error"),
        }
    }
}
