//! Exact six-order marginal planning for owned, generated dependency fixtures.
//!
//! Same quarter-flip assumption and integer utility as Study24/27. This module
//! performs no actions and knows neither effects nor actual payloads. Parent
//! masks are the canonical representation of distinct earlier prerequisite IDs;
//! serializers must reject malformed lists *before* converting to masks.
//! Local memory is bounded by the eight input records and seven incidence groups.

pub const ORDER_BITS: [[u8; 3]; 6] = [
    [1, 2, 4], [1, 4, 2], [2, 1, 4], [2, 4, 1], [4, 1, 2], [4, 2, 1],
];
pub const ORDERS: [[u8; 3]; 6] = [
    [5, 6, 7], [5, 7, 6], [6, 5, 7], [6, 7, 5], [7, 5, 6], [7, 6, 5],
];

/// Restrict weights to nonzero u32 values; no Python integer truncation.
pub const MAX_WEIGHT: u64 = u32::MAX as u64;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Input {
    pub parents: [u8; 8],
    pub weights: [u64; 3],
    pub cap: u8,
    pub prior: u8,
    /// Exactly zero or two distinct in-scope observed bits.
    pub observed_mask: u8,
    /// Set only observed bits whose actual value is true.
    pub observed_values: u8,
    pub impute_only: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    InvalidGraph,
    InvalidWeight,
    InvalidCap,
    InvalidObservation,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Scores {
    pub numerators: [i64; 6],
    pub denominator: i64,
    pub best: usize,
}

#[derive(Clone, Copy)]
struct View {
    goals: [u8; 3],
    scope: u8,
    estimate: u8,
    unknown: u8,
    cap: u8,
    weights: [i64; 3],
}

fn validate(input: &Input) -> Result<View, Error> {
    if input.cap == 0 || input.cap > 8 {
        return Err(Error::InvalidCap);
    }
    if input.weights.iter().any(|&w| w == 0 || w > MAX_WEIGHT) {
        return Err(Error::InvalidWeight);
    }
    let mut closure = [0u8; 8];
    for i in 0..8 {
        let earlier = ((1u16 << i) - 1) as u8;
        let parents = input.parents[i];
        if parents & !earlier != 0 {
            return Err(Error::InvalidGraph);
        }
        let mut mask = 1u8 << i;
        let mut rest = parents;
        while rest != 0 {
            let p = rest.trailing_zeros() as usize;
            mask |= closure[p];
            rest &= rest - 1;
        }
        closure[i] = mask;
    }
    let goals = [closure[5], closure[6], closure[7]];
    let scope = goals[0] | goals[1] | goals[2];
    let obs = input.observed_mask;
    if !matches!(obs.count_ones(), 0 | 2)
        || obs & !scope != 0
        || input.observed_values & !obs != 0
    {
        return Err(Error::InvalidObservation);
    }
    Ok(View {
        goals,
        scope,
        estimate: ((input.prior & !obs) | input.observed_values) & scope,
        unknown: if input.impute_only { 0 } else { scope & !obs },
        cap: input.cap,
        weights: input.weights.map(|w| w as i64),
    })
}

#[derive(Clone, Copy)]
struct Dist {
    fixed: u8,
    len: usize,
    masses: [u32; 9],
}

fn dist(class: u8, estimate: u8, unknown: u8) -> Dist {
    let fixed = (class & !estimate & !unknown).count_ones() as u8;
    let pending = class & unknown;
    let n = pending.count_ones() as usize;
    let prior_missing = (pending & !estimate).count_ones() as usize;
    let mut masses = [0u32; 9];
    masses[0] = 1;
    for i in 0..n {
        let (present, absent) = if i < prior_missing { (1, 3) } else { (3, 1) };
        // Descending update preserves pre-convolution coefficients. Their sum
        // is exactly 4^k <= 4^8, so u32 is safe at every step.
        for j in (1..=i + 1).rev() {
            masses[j] = masses[j] * present + masses[j - 1] * absent;
        }
        masses[0] *= present;
    }
    Dist { fixed, len: n + 1, masses }
}

fn subset_costs(missing: [u8; 7]) -> [u8; 8] {
    let [a, b, c, d, e, f, g] = missing;
    let total = a + b + c + d + e + f + g;
    [
        0, a + c + e + g, b + c + f + g, total - d,
        d + e + f + g, total - b, total - a, total,
    ]
}

fn direct_costs(view: &View) -> [u8; 8] {
    let [a, b, c] = view.goals.map(|m| m & !view.estimate);
    [0, a.count_ones() as u8, b.count_ones() as u8, (a | b).count_ones() as u8,
     c.count_ones() as u8, (a | c).count_ones() as u8, (b | c).count_ones() as u8,
     (a | b | c).count_ones() as u8]
}

#[derive(Clone, Copy)]
struct Utility {
    weights: [i64; 3],
    cap: u8,
    all_gain: i64,
    gain_factor: i64,
    write_factor: i64,
    constant: i64,
    denominator: i64,
}

impl Utility {
    fn new(v: &View) -> Self {
        let sum: i64 = v.weights.iter().sum();
        let cap = i64::from(v.cap);
        // MAX_WEIGHT * 3 * 32 * cap * 4^8 < 2^58, and every utility
        // is in [-1, 1] on that denominator. Thus every intermediate
        // (including signed accumulation) stays inside i64.
        Self {
            weights: v.weights,
            cap: v.cap,
            all_gain: sum * 32 * cap,
            gain_factor: 32 * cap,
            write_factor: 8 * sum,
            constant: i64::from(v.scope.count_ones()) * sum * cap,
            denominator: 32 * cap * sum * (1i64 << (2 * v.unknown.count_ones())),
        }
    }

    fn all_value(&self, total: u8) -> i64 {
        self.all_gain - i64::from(total) * self.write_factor - self.constant
    }

    fn values(&self, costs: [u8; 8]) -> [i64; 6] {
        if costs[7] <= self.cap {
            return [self.all_value(costs[7]); 6];
        }
        let c = self.cap;
        let mut values = [0i64; 6];
        // Reusing a subset's utility here is purely algebraic, not caching
        // physical outcomes. A subset can be reached by several fixed orders.
        let mut utility_cache = [0i64; 7];
        let mut evaluated = 0u8;
        for (j, [x, y, z]) in ORDER_BITS.into_iter().enumerate() {
            let selected = if costs[x as usize] <= c {
                if costs[(x | y) as usize] <= c { x | y }
                else if costs[(x | z) as usize] <= c { x | z }
                else { x }
            } else if costs[y as usize] <= c {
                if costs[(y | z) as usize] <= c { y | z } else { y }
            } else if costs[z as usize] <= c { z } else { 0 };
            // No subset 7 can be selected here: full union exceeds cap.
            let i = selected as usize;
            if evaluated & (1u8 << i) == 0 {
                let w = costs[i];
                let mut gain = 0i64;
                for g in 0..3 {
                    if costs[(selected | (1 << g)) as usize] == w {
                        gain += self.weights[g];
                    }
                }
                utility_cache[i] = gain * self.gain_factor
                    - i64::from(w) * self.write_factor - self.constant;
                evaluated |= 1u8 << i;
            }
            values[j] = utility_cache[i];
        }
        values
    }
}

fn finalize(nums: [i64; 6], denominator: i64) -> Scores {
    let mut best = 0;
    for i in 1..6 {
        if nums[i] > nums[best] { best = i; }
    }
    Scores { numerators: nums, denominator, best }
}

/// Allocation-free, validated exact marginalization. Integer comparison alone
/// selects the first maximal score in the Study24 order; no float conversion.
pub fn score(input: &Input) -> Result<Scores, Error> {
    let v = validate(input)?;
    let u = Utility::new(&v);
    if v.unknown == 0 {
        return Ok(finalize(u.values(direct_costs(&v)), u.denominator));
    }
    let mut classes = [0u8; 7];
    for i in 0..8 {
        let bit = 1u8 << i;
        let mut sig = 0;
        for j in 0..3 {
            if v.goals[j] & bit != 0 { sig |= 1usize << j; }
        }
        if sig != 0 { classes[sig - 1] |= bit; }
    }
    let d = classes.map(|class| dist(class, v.estimate, v.unknown));
    // Seven bounded mixed-radix counters, heapless. All fully affordable groups
    // have a shared order-independent numerator.
    let mut pos = [0usize; 7];
    let mut totals = [0i64; 6];
    let mut all = 0i64;
    loop {
        let mut counts = [0u8; 7];
        let mut mass = 1i64;
        for i in 0..7 {
            counts[i] = d[i].fixed + pos[i] as u8;
            mass *= i64::from(d[i].masses[pos[i]]);
        }
        let costs = subset_costs(counts);
        if costs[7] <= u.cap {
            all += mass * u.all_value(costs[7]);
        } else {
            for (j, value) in u.values(costs).into_iter().enumerate() {
                totals[j] += mass * value;
            }
        }
        let mut digit = 7;
        loop {
            if digit == 0 {
                return Ok(finalize(totals.map(|value| value + all), u.denominator));
            }
            digit -= 1;
            pos[digit] += 1;
            if pos[digit] < d[digit].len { break; }
            pos[digit] = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn base() -> Input {
        Input { parents: [0; 8], weights: [2, 3, 5], cap: 2, prior: 0,
                observed_mask: 0, observed_values: 0, impute_only: false }
    }
    // Independent direct-mask original enumeration, not grouped algebra.
    fn brute(input: &Input) -> Scores {
        let v = validate(input).unwrap();
        let sum: i64 = v.weights.iter().sum();
        let n = v.unknown.count_ones();
        let cap = i64::from(v.cap);
        let mut totals = [0i64; 6];
        let mut flip = v.unknown;
        loop {
            let start = v.estimate ^ flip;
            let mass = 3i64.pow(n - flip.count_ones());
            for (j, order) in ORDERS.iter().enumerate() {
                let mut state = start;
                let mut writes = 0i64;
                for &g in order {
                    let missing = v.goals[(g - 5) as usize] & !state;
                    let need = i64::from(missing.count_ones());
                    if need <= cap - writes {
                        state |= missing;
                        writes += need;
                    }
                }
                let mut gain = 0;
                for g in 0..3 {
                    if state & v.goals[g] == v.goals[g] { gain += v.weights[g]; }
                }
                totals[j] += mass * (gain * 32 * cap - writes * 8 * sum
                    - i64::from(v.scope.count_ones()) * sum * cap);
            }
            if flip == 0 { break; }
            flip = (flip - 1) & v.unknown;
        }
        finalize(totals, 32 * cap * sum * 4i64.pow(n))
    }
    #[test]
    fn exact_random_direct_enumeration() {
        let mut seed = 0xA64E_9292_2026u64;
        let mut rand = || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed };
        for i in 0..4096 {
            let mut x = base();
            for j in 0..8 { x.parents[j] = (rand() & ((1 << j) - 1)) as u8; }
            x.weights = [rand() % MAX_WEIGHT + 1, rand() % MAX_WEIGHT + 1, rand() % MAX_WEIGHT + 1];
            x.cap = (rand() % 8 + 1) as u8; x.prior = rand() as u8;
            if i % 2 == 0 {
                let scope = validate(&x).unwrap().scope;
                let left = scope.trailing_zeros();
                let right = (scope & !(1 << left)).trailing_zeros();
                x.observed_mask = (1 << left) | (1 << right);
                x.observed_values = rand() as u8 & x.observed_mask;
            }
            x.impute_only = i % 5 == 0;
            assert_eq!(score(&x).unwrap(), brute(&x), "{x:?}");
        }
    }
    #[test]
    fn maximum_weight_and_full_scope() {
        let mut x = base();
        x.parents = [0,1,2,4,8,16,16,16];
        x.weights = [MAX_WEIGHT; 3]; x.cap = 8;
        let s = score(&x).unwrap();
        assert_eq!(s, brute(&x));
        assert!(s.denominator > (1i64 << 57) && s.denominator < (1i64 << 58));
        assert_eq!(s.best, 0);
    }
    #[test]
    fn invalid_weights_are_not_truncated() {
        for w in [0, MAX_WEIGHT + 1, u64::MAX] {
            let mut x=base(); x.weights[0]=w;
            assert_eq!(score(&x),Err(Error::InvalidWeight));
        }
    }
    #[test]
    fn invalid_cap_and_parent_mask() {
        for cap in [0,9,255] { let mut x=base();x.cap=cap;assert_eq!(score(&x),Err(Error::InvalidCap)); }
        for i in 0..8 { let mut x=base();x.parents[i]=1<<i;assert_eq!(score(&x),Err(Error::InvalidGraph)); }
    }
    #[test]
    fn refuses_out_of_scope_observation_and_unmasked_value() {
        let mut x=base();x.observed_mask=1|(1<<5);
        assert_eq!(score(&x),Err(Error::InvalidObservation));
        x.observed_mask=1<<5;assert_eq!(score(&x),Err(Error::InvalidObservation));
        x.observed_mask=(1<<5)|(1<<6);x.observed_values=1<<7;
        assert_eq!(score(&x),Err(Error::InvalidObservation));
    }
    #[test]
    fn exact_lex_first_tie() {
        let mut x=base();x.cap=8;x.weights=[1;3];
        let s=score(&x).unwrap();assert_eq!(s.best,0);
        assert!(s.numerators.iter().all(|n|*n==s.numerators[0]));
    }
    #[test]
    fn out_of_scope_prior_bits_do_not_matter() {
        let x=base();let mut y=x;y.prior=31;
        assert_eq!(score(&x),score(&y));
    }
    #[test]
    fn measured_bit_replaces_wrong_prior_and_imputes() {
        let mut x=base();x.observed_mask=(1<<5)|(1<<6);x.observed_values=1<<5;
        let mut y=x;y.prior=x.observed_mask;
        assert_eq!(score(&x),score(&y));
        x.impute_only=true;y.impute_only=true;assert_eq!(score(&x),score(&y));
        assert_eq!(score(&x).unwrap(),brute(&x));
    }
    #[test]
    fn class_count_mass_exact_for_all_priors() {
        for mask in 0..=u8::MAX {
            let d=dist(u8::MAX, mask, u8::MAX);
            assert_eq!(d.masses.iter().sum::<u32>(),65536);
            assert_eq!(d.len,9);
        }
    }
}
