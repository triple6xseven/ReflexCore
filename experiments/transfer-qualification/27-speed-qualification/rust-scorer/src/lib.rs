//! Research-only prepared scoring for owned file/SQLite dependency tasks.
//!
//! No action dispatch and no new training. A prepared scorer borrows an
//! immutable, already validated parameter set; a case is fully validated once
//! and copied into compact normalized per-goal features. All six order scores
//! use the original feature ordering, multiplication and expansion sum.
use portable_model_abi::{Case, Model, Result, ORDERS};
const MAX_PARAMETER: f64 = 64.0;
fn bounded_parameter(v: f64) -> bool {
    v.is_finite() && v.abs() <= MAX_PARAMETER
}
fn finite(v: f64) -> Result<f64> {
    if v.is_finite() {
        Ok(v)
    } else {
        Err("nonfinite scalar")
    }
}

/// One immutable case snapshot. Private fields prevent invalid feature injection.
pub struct PreparedFeatures {
    budget: f64,
    per_goal: [[f64; 6]; 3],
    overlap: [[f64; 3]; 3],
}
impl PreparedFeatures {
    pub fn new(c: &Case) -> Result<Self> {
        if !(1..=8).contains(&c.cap) || c.weights.contains(&0) {
            return Err("positive budget/weights");
        }
        let closure = portable_model_abi::closures(&c.graph)?;
        let cl = [closure[5], closure[6], closure[7]];
        let scope = cl[0] | cl[1] | cl[2];
        if !matches!(c.observed.len(), 0 | 2) {
            return Err("observation count");
        }
        if !c.observed.is_empty() {
            // Same ranking as sorting by (reverse closure membership, node id).
            // Top two only, using fixed arrays on the stack, no Vec/sort.
            let mut first = (0u8, 8u8);
            let mut second = first;
            for i in 0..8u8 {
                let bit = 1u8 << i;
                if scope & bit == 0 {
                    continue;
                }
                let score = cl.iter().filter(|q| **q & bit != 0).count() as u8;
                if score > first.0 {
                    second = first;
                    first = (score, i);
                } else if score > second.0 {
                    second = (score, i);
                }
            }
            if [c.observed[0].0, c.observed[1].0] != [first.1, second.1] {
                return Err("observation selector");
            }
        }
        let mut prior = 0u8;
        for (i, &v) in c.prior.iter().enumerate() {
            if v {
                prior |= 1u8 << i;
            }
        }
        let mut current = 0u8;
        let mut observed = 0u8;
        for &(i, v) in &c.observed {
            if i >= 8 || observed & (1u8 << i) != 0 || scope & (1u8 << i) == 0 {
                return Err("observation identity");
            }
            observed |= 1u8 << i;
            if v {
                current |= 1u8 << i;
            }
        }
        let mixed = (prior & !observed) | current;
        let denom = c.weights.iter().map(|w| *w as u64).sum::<u64>() as f64;
        let per_goal = std::array::from_fn(|i| {
            [
                c.weights[i] as f64 / denom,
                cl[i].count_ones() as f64 / 8.,
                (cl[i] & !mixed).count_ones() as f64 / 8.,
                (cl[i] & observed).count_ones() as f64 / 8.,
                (cl[i] & observed & !current).count_ones() as f64 / 8.,
                (cl[i] & observed & (prior ^ current)).count_ones() as f64 / 8.,
            ]
        });
        let overlap = std::array::from_fn(|i| {
            std::array::from_fn(|j| (cl[i] & cl[j]).count_ones() as f64 / 8.)
        });
        Ok(Self {
            budget: c.cap as f64 / 8.,
            per_goal,
            overlap,
        })
    }
    fn row(&self, order: [u8; 3]) -> [f64; 22] {
        let [a, b, c] = order.map(|i| (i - 5) as usize);
        let [p, q, r] = [self.per_goal[a], self.per_goal[b], self.per_goal[c]];
        [
            self.budget,
            p[0],
            q[0],
            r[0],
            p[1],
            q[1],
            r[1],
            p[2],
            q[2],
            r[2],
            self.overlap[a][b],
            self.overlap[a][c],
            self.overlap[b][c],
            p[3],
            q[3],
            r[3],
            p[4],
            q[4],
            r[4],
            p[5],
            q[5],
            r[5],
        ]
    }
    pub fn rows(&self) -> [[f64; 22]; 6] {
        ORDERS.map(|order| self.row(order))
    }
}

// This is the original study25 expansion-sum arithmetic, with the same
// multiplication order, partial residual retention, and final half-tie
// correction. Inputs here are internally generated finite bounded dot-product
// terms from immutable validated parameters and normalized features. The
// previous per-term finite check is therefore redundant: abs(w)<=64, x in
// [0,1], hidden tanh in [-1,1], and <=22 terms. Keep final finite check.
fn sum(xs: impl IntoIterator<Item = f64>) -> Result<f64> {
    let mut partials = [0.; 22];
    let mut n = 0usize;
    for mut x in xs {
        let mut i = 0;
        for j in 0..n {
            let mut y: f64 = partials[j];
            if x.abs() < y.abs() {
                std::mem::swap(&mut x, &mut y);
            }
            let hi = x + y;
            let lo = y - (hi - x);
            if lo != 0. {
                partials[i] = lo;
                i += 1;
            }
            x = hi;
        }
        if x != 0. {
            if i >= partials.len() {
                return Err("sum size");
            }
            partials[i] = x;
            i += 1;
        }
        n = i;
    }
    if n == 0 {
        return Ok(0.);
    }
    n -= 1;
    let mut hi = partials[n];
    let mut lo = 0.0;
    while n > 0 {
        let x = hi;
        n -= 1;
        let y = partials[n];
        hi = x + y;
        lo = y - (hi - x);
        if lo != 0. {
            break;
        }
    }
    if n > 0 && ((lo < 0. && partials[n - 1] < 0.) || (lo > 0. && partials[n - 1] > 0.)) {
        let y = lo * 2.;
        let x = hi + y;
        if x - hi == y {
            hi = x;
        }
    }
    finite(hi)
}

#[derive(Clone, Copy)]
pub enum Channel<'a> {
    Residual(&'a [f64; 22]),
    Scratch(&'a [f64; 22]),
}
impl<'a> Channel<'a> {
    fn weights(&self) -> &'a [f64; 22] {
        match self {
            Self::Residual(w) | Self::Scratch(w) => w,
        }
    }
}

/// Runtime-owned parameters remain borrowed for the scorer's full lifetime.
/// N is determined by the calling code, not deserialized from untrusted input.
pub struct PreparedPanel<'a, const N: usize> {
    base: &'a Model,
    channels: [Channel<'a>; N],
}

#[derive(Clone, Debug)]
pub struct CaseScores<const N: usize> {
    pub features: [[f64; 22]; 6],
    pub base: [f64; 6],
    pub channels: [[f64; N]; 6],
}
impl<const N: usize> CaseScores<N> {
    /// Deterministic lexicographic first winner on exact equality, including ±0.
    pub fn picks(&self) -> (usize, [usize; N]) {
        fn max6(v: impl Fn(usize) -> f64) -> usize {
            (1..6).fold(0, |best, k| if v(k) > v(best) { k } else { best })
        }
        (
            max6(|i| self.base[i]),
            std::array::from_fn(|j| max6(|i| self.channels[i][j])),
        )
    }
}
impl<'a, const N: usize> PreparedPanel<'a, N> {
    pub fn new(base: &'a Model, channels: [Channel<'a>; N]) -> Result<Self> {
        base.validate()?;
        if channels
            .iter()
            .flat_map(|ch| ch.weights())
            .any(|&v| !bounded_parameter(v))
        {
            return Err("residual parameter");
        }
        Ok(Self { base, channels })
    }
    pub fn score_case(&self, c: &Case) -> Result<CaseScores<N>> {
        let rows = PreparedFeatures::new(c)?.rows();
        let mut base = [0.; 6];
        let mut channels = [[0.; N]; 6];
        for (i, x) in rows.iter().enumerate() {
            let mut h = [0.; 8];
            for (j, w) in self.base.input_weights.iter().enumerate() {
                h[j] =
                    (sum(w.iter().zip(x).map(|(w, v)| w * v))? + self.base.hidden_bias[j]).tanh();
            }
            base[i] = finite(
                sum(h.iter().zip(&self.base.output_weights).map(|(h, w)| h * w))?
                    + self.base.output_bias,
            )?;
            for (j, ch) in self.channels.iter().enumerate() {
                let score = sum(ch.weights().iter().zip(x).map(|(w, x)| w * x))?;
                channels[i][j] = match ch {
                    Channel::Residual(_) => finite(base[i] + score)?,
                    Channel::Scratch(_) => score,
                };
            }
        }
        Ok(CaseScores {
            features: rows,
            base,
            channels,
        })
    }
}

/// Literal original checked pipeline as a differential/benchmark oracle.
/// No use of private fast feature or score constructors.
pub fn before<const N: usize>(
    base: &Model,
    channels: [Channel<'_>; N],
    c: &Case,
) -> Result<CaseScores<N>> {
    let mut features = [[0.; 22]; 6];
    let mut scores = [0.; 6];
    let mut out = [[0.; N]; 6];
    for (i, &o) in ORDERS.iter().enumerate() {
        let x = portable_model_abi::features(c, o)?;
        scores[i] = base.score(&x)?;
        for (j, ch) in channels.iter().enumerate() {
            let v = portable_model_abi::linear(ch.weights(), &x)?;
            out[i][j] = match ch {
                Channel::Residual(_) => finite(scores[i] + v)?,
                Channel::Scratch(_) => v,
            };
        }
        features[i] = x;
    }
    Ok(CaseScores {
        features,
        base: scores,
        channels: out,
    })
}

pub fn bit_equal<const N: usize>(a: &CaseScores<N>, b: &CaseScores<N>) -> bool {
    a.features
        .iter()
        .flatten()
        .zip(b.features.iter().flatten())
        .chain(a.base.iter().zip(&b.base))
        .chain(a.channels.iter().flatten().zip(b.channels.iter().flatten()))
        .all(|(a, b)| a.to_bits() == b.to_bits())
        && a.picks() == b.picks()
}
#[cfg(test)]
mod tests {
    use super::*;
    use portable_model_abi::{Reference, MODEL_SCHEMA};
    fn prng(s: &mut u64) -> u64 {
        *s ^= *s << 13;
        *s ^= *s >> 7;
        *s ^= *s << 17;
        *s
    }
    fn random_model(s: &mut u64) -> Model {
        fn val(s: &mut u64) -> f64 {
            let v = prng(s);
            ((v % 2000) as f64 - 1000.) / 16.
        }
        Model {
            schema: MODEL_SCHEMA.into(),
            input_weights: std::array::from_fn(|_| std::array::from_fn(|_| val(s))),
            hidden_bias: std::array::from_fn(|_| val(s)),
            output_weights: std::array::from_fn(|_| val(s)),
            output_bias: val(s),
        }
    }
    fn cseed(s: &mut u64) -> Case {
        let graph = std::array::from_fn(|i| (0..i as u8).filter(|_| prng(s) % 2 == 0).collect());
        let cl = portable_model_abi::closures(&graph).unwrap();
        let scope = cl[5] | cl[6] | cl[7];
        let mut obs: Vec<_> = (0..8u8).filter(|i| scope & (1 << i) != 0).collect();
        obs.sort_by_key(|i| {
            (
                std::cmp::Reverse([5, 6, 7].iter().filter(|&&g| cl[g] & (1 << i) != 0).count()),
                *i,
            )
        });
        let observed = if prng(s) % 3 == 0 {
            Vec::new()
        } else {
            obs.into_iter()
                .take(2)
                .map(|i| (i, prng(s) % 2 == 0))
                .collect()
        };
        Case {
            id: prng(s),
            graph,
            weights: std::array::from_fn(|_| (prng(s) as u32).max(1)),
            cap: (prng(s) % 8 + 1) as u8,
            prior: std::array::from_fn(|_| prng(s) % 2 == 0),
            observed,
            reference: std::array::from_fn(|i| Reference {
                order: ORDERS[i],
                features: [0.; 22],
                base: 0.,
                residual: 0.,
                scratch: 0.,
            }),
        }
    }
    #[test]
    fn differential_extreme_bounded_case_set() {
        let mut rng = 7;
        for _ in 0..8 {
            let base = random_model(&mut rng);
            let weights = [
                std::array::from_fn(|_| ((prng(&mut rng) % 2048) as f64 - 1024.) / 16.),
                std::array::from_fn(|_| ((prng(&mut rng) % 2048) as f64 - 1024.) / 16.),
            ];
            let channels = [
                Channel::Residual(&weights[0]),
                Channel::Scratch(&weights[1]),
            ];
            let prepared = PreparedPanel::new(&base, channels).unwrap();
            for _ in 0..512 {
                let c = cseed(&mut rng);
                assert!(bit_equal(
                    &prepared.score_case(&c).unwrap(),
                    &before(&base, channels, &c).unwrap()
                ));
            }
        }
    }
    #[test]
    fn invalid_cases_rejected_by_both() {
        let mut rng = 11;
        let base = random_model(&mut rng);
        let z = [0.; 22];
        let ch = [Channel::Residual(&z)];
        let fast = PreparedPanel::new(&base, ch).unwrap();
        let c = cseed(&mut rng);
        let mut cases = Vec::new();
        let mut push = |mutate: fn(&mut Case)| {
            let mut b = c.clone();
            mutate(&mut b);
            cases.push(b);
        };
        push(|c| c.cap = 0);
        push(|c| c.cap = 9);
        push(|c| c.weights[1] = 0);
        push(|c| c.graph[1] = vec![1]);
        push(|c| c.graph[1] = vec![0, 0]);
        push(|c| c.graph[2] = vec![255]);
        push(|c| c.observed = vec![(0, true)]);
        push(|c| c.observed = vec![(0, true), (0, false)]);
        push(|c| c.observed = vec![(0, true), (8, false)]);
        push(|c| c.observed = vec![(0, true), (1, false), (2, true)]);
        for c in cases {
            assert!(fast.score_case(&c).is_err());
            assert!(before(&base, ch, &c).is_err());
        }
    }
    #[test]
    fn all_observation_order_pairs_match_admission() {
        let mut rng = 101;
        for _ in 0..128 {
            let mut c = cseed(&mut rng);
            for i in 0..9 {
                for j in 0..9 {
                    c.observed = vec![(i, false), (j, true)];
                    let f = PreparedFeatures::new(&c).map(|x| x.rows()[0]);
                    let b = portable_model_abi::features(&c, ORDERS[0]);
                    assert_eq!(f, b);
                }
            }
        }
    }
    #[test]
    fn parameter_bounds_and_schema_rejected_upfront() {
        let mut rng = 31;
        let mut base = random_model(&mut rng);
        let zero = [0.; 22];
        let ch = [Channel::Residual(&zero)];
        assert!(PreparedPanel::new(&base, ch).is_ok());
        base.schema = "wrong".into();
        assert!(PreparedPanel::new(&base, ch).is_err());
        base.schema = MODEL_SCHEMA.into();
        base.output_bias = f64::INFINITY;
        assert!(PreparedPanel::new(&base, ch).is_err());
        base.output_bias = 64.0;
        let mut bad = zero;
        bad[21] = f64::NAN;
        assert!(PreparedPanel::new(&base, [Channel::Scratch(&bad)]).is_err());
        bad[21] = 64.000001;
        assert!(PreparedPanel::new(&base, [Channel::Residual(&bad)]).is_err());
    }
    #[test]
    fn exact_tie_picks_first() {
        let base = Model {
            schema: MODEL_SCHEMA.into(),
            input_weights: [[0.; 13]; 8],
            hidden_bias: [0.; 8],
            output_weights: [0.; 8],
            output_bias: 0.,
        };
        let z = [0.; 22];
        let ch = [Channel::Residual(&z), Channel::Scratch(&z)];
        let c = cseed(&mut 41);
        assert_eq!(
            PreparedPanel::new(&base, ch)
                .unwrap()
                .score_case(&c)
                .unwrap()
                .picks(),
            (0, [0, 0])
        );
    }
    #[test]
    fn in_domain_cancellation_and_half_ties() {
        let a = 1.0;
        let half = 2f64.powi(-53);
        let tiny = 2f64.powi(-107);
        assert_eq!(sum([64., half, -64.]), Ok(half));
        assert_eq!(sum([a, half]), Ok(a));
        assert_eq!(sum([a, half, tiny]), Ok(a + 2f64.powi(-52)));
        assert_eq!(sum([-a, -half, -tiny]), Ok(-a - 2f64.powi(-52)));
        let v = [64., half, -64., tiny];
        let mut x = [0.; 22];
        let mut w = [0.; 22];
        x[..4].fill(1.);
        w[..4].copy_from_slice(&v);
        assert_eq!(sum(v), portable_model_abi::linear(&w, &x));
    }
    #[test]
    fn negative_zero_subnormal_parameters_and_large_weights() {
        let mut c = cseed(&mut 21);
        c.weights = [u32::MAX, u32::MAX - 1, u32::MAX - 2];
        let base = Model {
            schema: MODEL_SCHEMA.into(),
            input_weights: [[f64::from_bits(1); 13]; 8],
            hidden_bias: [-0.; 8],
            output_weights: [-64.; 8],
            output_bias: -0.,
        };
        let z = std::array::from_fn(|i| {
            if i % 3 == 0 {
                f64::from_bits(1)
            } else if i % 3 == 1 {
                -0.
            } else {
                -64.
            }
        });
        let ch = [Channel::Residual(&z), Channel::Scratch(&z)];
        assert!(bit_equal(
            &PreparedPanel::new(&base, ch)
                .unwrap()
                .score_case(&c)
                .unwrap(),
            &before(&base, ch, &c).unwrap()
        ));
    }
}
