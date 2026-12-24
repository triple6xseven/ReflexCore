//! Candidate exact in-place expansion scratch for benign portable scoring.
//! No action dispatch, training, activation, approximate arithmetic or models.
use portable_model_abi::{Case, Model, Result};
use prepared_portable_scorer::{CaseScores, Channel, PreparedFeatures};

fn bounded(v: f64) -> bool {
    v.is_finite() && v.abs() <= 64.
}
fn finite(v: f64) -> Result<f64> {
    if v.is_finite() {
        Ok(v)
    } else {
        Err("nonfinite scalar")
    }
}

/// This exact expansion uses one array both for independent rounded products
/// and for the partials. At step k, n <= k and all writes have index <= k;
/// p[k] is copied first. Unconsumed products therefore never change.
/// The arithmetic/term order and final half-tie correction are those of
/// study27. K is statically 13/8/22. No additional scratch or heap.
#[inline]
fn dot<const K: usize>(w: &[f64; K], x: &[f64; K]) -> Result<f64> {
    let mut p: [f64; K] = std::array::from_fn(|i| w[i] * x[i]);
    let mut n = 0usize;
    for k in 0..K {
        let mut x = p[k];
        let mut i = 0;
        for j in 0..n {
            let mut y = p[j];
            if x.abs() < y.abs() {
                std::mem::swap(&mut x, &mut y);
            }
            let hi = x + y;
            let lo = y - (hi - x);
            if lo != 0. {
                p[i] = lo;
                i += 1;
            }
            x = hi;
        }
        if x != 0. {
            p[i] = x;
            i += 1;
        }
        n = i;
    }
    if n == 0 {
        return Ok(0.);
    }
    n -= 1;
    let mut hi = p[n];
    let mut lo = 0.0;
    while n > 0 {
        let x = hi;
        n -= 1;
        let y = p[n];
        hi = x + y;
        lo = y - (hi - x);
        if lo != 0. {
            break;
        }
    }
    if n > 0 && ((lo < 0. && p[n - 1] < 0.) || (lo > 0. && p[n - 1] > 0.)) {
        let y = lo * 2.;
        let x = hi + y;
        if x - hi == y {
            hi = x;
        }
    }
    finite(hi)
}
fn weights<'a>(ch: Channel<'a>) -> &'a [f64; 22] {
    match ch {
        Channel::Residual(w) | Channel::Scratch(w) => w,
    }
}
pub struct InplacePanel<'a, const N: usize> {
    base: &'a Model,
    channels: [Channel<'a>; N],
}
impl<'a, const N: usize> InplacePanel<'a, N> {
    pub fn new(base: &'a Model, channels: [Channel<'a>; N]) -> Result<Self> {
        base.validate()?;
        if channels
            .iter()
            .flat_map(|&ch| weights(ch))
            .any(|&v| !bounded(v))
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
            let x13: &[f64; 13] = x[..13].try_into().expect("fixed feature width");
            let mut h = [0.; 8];
            for (j, w) in self.base.input_weights.iter().enumerate() {
                h[j] = (dot(w, x13)? + self.base.hidden_bias[j]).tanh();
            }
            base[i] = finite(dot(&h, &self.base.output_weights)? + self.base.output_bias)?;
            for (j, &ch) in self.channels.iter().enumerate() {
                let score = dot(weights(ch), x)?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use portable_model_abi::{Reference, MODEL_SCHEMA, ORDERS};
    use prepared_portable_scorer::{before, bit_equal, PreparedPanel};
    fn rng(s: &mut u64) -> u64 {
        *s ^= *s << 13;
        *s ^= *s >> 7;
        *s ^= *s << 17;
        *s
    }
    fn val(s: &mut u64) -> f64 {
        match rng(s) % 10 {
            0 => 0.,
            1 => -0.,
            2 => f64::from_bits(1),
            3 => -f64::from_bits(1),
            4 => 64.,
            5 => -64.,
            _ => ((rng(s) % 2048) as f64 - 1024.) / 16.,
        }
    }
    fn model(s: &mut u64) -> Model {
        Model {
            schema: MODEL_SCHEMA.into(),
            input_weights: std::array::from_fn(|_| std::array::from_fn(|_| val(s))),
            hidden_bias: std::array::from_fn(|_| val(s)),
            output_weights: std::array::from_fn(|_| val(s)),
            output_bias: val(s),
        }
    }
    fn case(s: &mut u64) -> Case {
        let graph = std::array::from_fn(|i| (0..i as u8).filter(|_| rng(s) % 3 == 0).collect());
        let cl = portable_model_abi::closures(&graph).unwrap();
        let scope = cl[5] | cl[6] | cl[7];
        let mut legal: Vec<_> = (0..8u8).filter(|i| scope & (1 << i) != 0).collect();
        legal.sort_by_key(|i| {
            (
                std::cmp::Reverse([5, 6, 7].iter().filter(|&&g| cl[g] & (1 << i) != 0).count()),
                *i,
            )
        });
        let observed = if rng(s) % 3 == 0 {
            Vec::new()
        } else {
            legal
                .into_iter()
                .take(2)
                .map(|i| (i, rng(s) % 2 == 0))
                .collect()
        };
        Case {
            id: rng(s),
            graph,
            weights: std::array::from_fn(|_| (rng(s) as u32).max(1)),
            cap: (1 + rng(s) % 8) as u8,
            prior: std::array::from_fn(|_| rng(s) % 2 == 0),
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
    fn exact_all_channels_extreme_generated() {
        let mut s = 29;
        for _ in 0..16 {
            let m = model(&mut s);
            let w: [[f64; 22]; 5] = std::array::from_fn(|_| std::array::from_fn(|_| val(&mut s)));
            let ch = [
                Channel::Residual(&w[0]),
                Channel::Residual(&w[1]),
                Channel::Scratch(&w[2]),
                Channel::Residual(&w[3]),
                Channel::Scratch(&w[4]),
            ];
            let old = PreparedPanel::new(&m, ch).unwrap();
            let new = InplacePanel::new(&m, ch).unwrap();
            for _ in 0..512 {
                let c = case(&mut s);
                let a = old.score_case(&c).unwrap();
                let b = new.score_case(&c).unwrap();
                assert!(bit_equal(&a, &b));
                assert!(bit_equal(&before(&m, ch, &c).unwrap(), &b));
            }
        }
    }
    #[test]
    fn expansion_dense_cancellation_half_ties() {
        let mut s = 127;
        for _ in 0..10000 {
            let w: [f64; 22] = std::array::from_fn(|_| val(&mut s));
            let x: [f64; 22] = std::array::from_fn(|_| match rng(&mut s) % 4 {
                0 => 0.,
                1 => f64::from_bits(1),
                2 => 1.,
                _ => {
                    f64::from_bits((rng(&mut s) % 1023) << 52 | (rng(&mut s) & ((1u64 << 52) - 1)))
                }
            });
            assert_eq!(
                dot(&w, &x).unwrap().to_bits(),
                portable_model_abi::linear(&w, &x).unwrap().to_bits()
            );
        }
        let h = 2f64.powi(-53);
        let t = 2f64.powi(-107);
        assert_eq!(dot(&[64., h, -64.], &[1.; 3]), Ok(h));
        assert_eq!(dot(&[1., h], &[1.; 2]), Ok(1.));
        assert_eq!(dot(&[1., h, t], &[1.; 3]), Ok(1. + 2f64.powi(-52)));
    }
    #[test]
    fn rejects_bad_case_and_parameter() {
        let mut s = 51;
        let mut m = model(&mut s);
        let z = [0.; 22];
        let ch = [Channel::Residual(&z)];
        let mut c = case(&mut s);
        c.graph[1] = vec![1];
        assert!(InplacePanel::new(&m, ch).unwrap().score_case(&c).is_err());
        m.hidden_bias[0] = f64::NAN;
        assert!(InplacePanel::new(&m, ch).is_err());
        m.hidden_bias[0] = 0.;
        let mut w = z;
        w[0] = 65.;
        assert!(InplacePanel::new(&m, [Channel::Scratch(&w)]).is_err());
    }
    #[test]
    fn no_channels_and_exact_ties() {
        let m = Model {
            schema: MODEL_SCHEMA.into(),
            input_weights: [[0.; 13]; 8],
            hidden_bias: [0.; 8],
            output_weights: [0.; 8],
            output_bias: -0.,
        };
        let c = case(&mut 51);
        let z = [-0.; 22];
        let ch = [Channel::Residual(&z), Channel::Scratch(&z)];
        assert_eq!(
            InplacePanel::new(&m, ch)
                .unwrap()
                .score_case(&c)
                .unwrap()
                .picks(),
            (0, [0, 0])
        );
        assert!(bit_equal(
            &InplacePanel::new(&m, []).unwrap().score_case(&c).unwrap(),
            &PreparedPanel::new(&m, []).unwrap().score_case(&c).unwrap()
        ));
    }
}

pub mod artifact;
