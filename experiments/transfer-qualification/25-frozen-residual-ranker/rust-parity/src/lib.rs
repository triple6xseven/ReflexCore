//! Research-only bounded residual scoring and independent feature construction.
//! No adapter, training data, action dispatch, or artifact promotion.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

pub const ORDERS: [[u8; 3]; 6] = [
    [5, 6, 7],
    [5, 7, 6],
    [6, 5, 7],
    [6, 7, 5],
    [7, 5, 6],
    [7, 6, 5],
];
pub const ABI: &str = "observed-closure-feature-v1";
pub const MODEL_SCHEMA: &str = "shared-utility-mlp-13x8x1-v1";
pub const FEATURE_ORDER: [&str; 22] = [
    "write_budget",
    "weight_0",
    "weight_1",
    "weight_2",
    "closure_size_0",
    "closure_size_1",
    "closure_size_2",
    "mixed_missing_0",
    "mixed_missing_1",
    "mixed_missing_2",
    "overlap_01",
    "overlap_02",
    "overlap_12",
    "observed_count_0",
    "observed_count_1",
    "observed_count_2",
    "observed_missing_0",
    "observed_missing_1",
    "observed_missing_2",
    "observed_disagreement_0",
    "observed_disagreement_1",
    "observed_disagreement_2",
];
pub const MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_CASES: usize = 1024;
const MAX_PARAMETER: f64 = 64.0;
const SCORE_TOLERANCE: f64 = 1e-12;

pub type Result<T> = std::result::Result<T, &'static str>;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Model {
    pub schema: String,
    pub input_weights: [[f64; 13]; 8],
    pub hidden_bias: [f64; 8],
    pub output_weights: [f64; 8],
    pub output_bias: f64,
}
impl Model {
    pub fn validate(&self) -> Result<()> {
        if self.schema != MODEL_SCHEMA {
            return Err("MLP schema");
        }
        if self
            .input_weights
            .iter()
            .flatten()
            .chain(&self.hidden_bias)
            .chain(&self.output_weights)
            .chain(std::iter::once(&self.output_bias))
            .any(|v| !bounded_parameter(*v))
        {
            return Err("MLP parameter");
        }
        Ok(())
    }
    pub fn score(&self, x: &[f64; 22]) -> Result<f64> {
        self.validate()?;
        check_features(x)?;
        let mut h = [0.; 8];
        for (i, row) in self.input_weights.iter().enumerate() {
            h[i] = (sum(row.iter().zip(x).map(|(w, v)| w * v))? + self.hidden_bias[i]).tanh();
        }
        finite(sum(h.iter().zip(&self.output_weights).map(|(h, w)| h * w))? + self.output_bias)
    }
}
fn finite(v: f64) -> Result<f64> {
    if v.is_finite() {
        Ok(v)
    } else {
        Err("nonfinite scalar")
    }
}
fn bounded_parameter(v: f64) -> bool {
    v.is_finite() && v.abs() <= MAX_PARAMETER
}
fn check_features(x: &[f64; 22]) -> Result<()> {
    if x.iter().all(|v| v.is_finite() && (0.0..=1.0).contains(v)) {
        Ok(())
    } else {
        Err("feature bounds")
    }
}

/// Expansion summation on this bounded, tiny (<=22) dot-product domain.
/// Retains cancellation residuals and rounds final half-ties like Python fsum.
/// tanh is still platform libm, which is an explicitly verified parity boundary.
fn sum(xs: impl IntoIterator<Item = f64>) -> Result<f64> {
    let mut partials = [0.; 22];
    let mut n = 0usize;
    for mut x in xs {
        finite(x)?;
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

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    pub id: u64,
    pub graph: [Vec<u8>; 8],
    pub weights: [u32; 3],
    pub cap: u8,
    pub prior: [bool; 8],
    pub observed: Vec<(u8, bool)>,
    pub reference: [Reference; 6],
}
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reference {
    pub order: [u8; 3],
    pub features: [f64; 22],
    pub base: f64,
    pub residual: f64,
    pub scratch: f64,
}

pub fn closures(graph: &[Vec<u8>; 8]) -> Result<[u8; 8]> {
    let mut result = [0u8; 8];
    for (i, parents) in graph.iter().enumerate() {
        let mut seen = 0;
        let mut c = 1u8 << i;
        for &p in parents {
            if p as usize >= i || seen & (1u8 << p) != 0 {
                return Err("DAG edge");
            }
            seen |= 1u8 << p;
            c |= result[p as usize];
        }
        result[i] = c;
    }
    Ok(result)
}

pub fn features(case: &Case, order: [u8; 3]) -> Result<[f64; 22]> {
    if !ORDERS.contains(&order) {
        return Err("goal order");
    }
    if !(1..=8).contains(&case.cap) || case.weights.contains(&0) {
        return Err("positive budget/weights");
    }
    let closure = closures(&case.graph)?;
    let scope = closure[5] | closure[6] | closure[7];
    // Exactly zero (stale) or two (current) observed bits, no other values.
    if !matches!(case.observed.len(), 0 | 2) {
        return Err("observation count");
    }
    if !case.observed.is_empty() {
        let mut legal: Vec<u8> = (0..8u8).filter(|i| scope & (1u8 << i) != 0).collect();
        legal.sort_by_key(|i| {
            (
                std::cmp::Reverse(
                    [5, 6, 7]
                        .iter()
                        .filter(|g| closure[**g] & (1u8 << i) != 0)
                        .count(),
                ),
                *i,
            )
        });
        if case
            .observed
            .iter()
            .map(|(i, _)| *i)
            .ne(legal.into_iter().take(2))
        {
            return Err("observation selector");
        }
    }
    let mut prior = 0u8;
    for (i, &v) in case.prior.iter().enumerate() {
        if v {
            prior |= 1u8 << i;
        }
    }
    let mut current = 0u8;
    let mut observed = 0u8;
    for &(i, v) in &case.observed {
        if i >= 8 || observed & (1u8 << i) != 0 || scope & (1u8 << i) == 0 {
            return Err("observation identity");
        }
        observed |= 1u8 << i;
        if v {
            current |= 1u8 << i;
        }
    }
    let mixed = (prior & !observed) | current;
    let cl = order.map(|g| closure[g as usize]);
    let denom = case.weights.iter().map(|w| *w as u64).sum::<u64>() as f64;
    let mut x = [0.; 22];
    x[0] = case.cap as f64 / 8.;
    for i in 0..3 {
        x[i + 1] = case.weights[(order[i] - 5) as usize] as f64 / denom;
        x[i + 4] = cl[i].count_ones() as f64 / 8.;
        x[i + 7] = (cl[i] & !mixed).count_ones() as f64 / 8.;
        x[i + 13] = (cl[i] & observed).count_ones() as f64 / 8.;
        x[i + 16] = (cl[i] & observed & !current).count_ones() as f64 / 8.;
        x[i + 19] = (cl[i] & observed & (prior ^ current)).count_ones() as f64 / 8.;
    }
    x[10] = (cl[0] & cl[1]).count_ones() as f64 / 8.;
    x[11] = (cl[0] & cl[2]).count_ones() as f64 / 8.;
    x[12] = (cl[1] & cl[2]).count_ones() as f64 / 8.;
    check_features(&x)?;
    Ok(x)
}
pub fn linear(w: &[f64; 22], x: &[f64; 22]) -> Result<f64> {
    if !w.iter().all(|v| bounded_parameter(*v)) {
        return Err("residual parameter");
    }
    check_features(x)?;
    sum(w.iter().zip(x).map(|(w, x)| w * x))
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Panel {
    pub base: Model,
    pub residual: [f64; 22],
    pub scratch: [f64; 22],
    pub cases: Vec<Case>,
}
#[derive(Debug, Serialize)]
pub struct Report {
    pub feature_abi: &'static str,
    pub feature_order: [&'static str; 22],
    pub panel_sha256: String,
    pub cases: usize,
    pub order_inputs: usize,
    pub scalar_scores: usize,
    pub max_error_base: f64,
    pub max_error_residual: f64,
    pub max_error_scratch: f64,
    pub feature_bit_mismatches: usize,
    pub choice_mismatches_base: usize,
    pub choice_mismatches_residual: usize,
    pub choice_mismatches_scratch: usize,
}
pub fn read_bounded(path: &Path) -> Result<Vec<u8>> {
    let meta = fs::symlink_metadata(path).map_err(|_| "metadata")?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_BYTES as u64 {
        return Err("panel file size/type");
    }
    let file = File::open(path).map_err(|_| "open")?;
    let reopened = file.metadata().map_err(|_| "metadata open")?;
    if !reopened.is_file() || reopened.len() == 0 || reopened.len() > MAX_BYTES as u64 {
        return Err("panel file size/type");
    }
    let mut b = Vec::new();
    file.take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut b)
        .map_err(|_| "read")?;
    if b.len() == 0 || b.len() > MAX_BYTES {
        return Err("panel size");
    }
    Ok(b)
}
pub fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
pub fn evaluate(bytes: &[u8], expected_sha: &str) -> Result<Report> {
    if bytes.is_empty() || bytes.len() > MAX_BYTES {
        return Err("panel size");
    }
    let digest = sha(bytes);
    if digest != expected_sha {
        return Err("panel digest");
    }
    let panel: Panel = serde_json::from_slice(bytes).map_err(|_| "panel schema")?;
    panel.base.validate()?;
    if panel.cases.is_empty() || panel.cases.len() > MAX_CASES {
        return Err("panel count");
    }
    if panel
        .residual
        .iter()
        .chain(&panel.scratch)
        .any(|v| !bounded_parameter(*v))
    {
        return Err("panel weights");
    }
    let mut ids = BTreeSet::new();
    let mut report = Report {
        feature_abi: ABI,
        feature_order: FEATURE_ORDER,
        panel_sha256: digest,
        cases: panel.cases.len(),
        order_inputs: panel.cases.len() * 6,
        scalar_scores: panel.cases.len() * 18,
        max_error_base: 0.,
        max_error_residual: 0.,
        max_error_scratch: 0.,
        feature_bit_mismatches: 0,
        choice_mismatches_base: 0,
        choice_mismatches_residual: 0,
        choice_mismatches_scratch: 0,
    };
    for c in &panel.cases {
        if !ids.insert(c.id) {
            return Err("duplicate case");
        }
        let mut actual = [[0.; 3]; 6];
        let mut expected = [[0.; 3]; 6];
        for (i, (&o, r)) in ORDERS.iter().zip(&c.reference).enumerate() {
            if r.order != o {
                return Err("reference order");
            }
            check_features(&r.features)?;
            let x = features(c, o)?;
            report.feature_bit_mismatches += x
                .iter()
                .zip(r.features)
                .filter(|(a, b)| a.to_bits() != b.to_bits())
                .count();
            let base = panel.base.score(&x)?;
            let residual = finite(base + linear(&panel.residual, &x)?)?;
            let scratch = linear(&panel.scratch, &x)?;
            actual[i] = [base, residual, scratch];
            expected[i] = [finite(r.base)?, finite(r.residual)?, finite(r.scratch)?];
            let diff: [f64; 3] = std::array::from_fn(|j| (actual[i][j] - expected[i][j]).abs());
            report.max_error_base = report.max_error_base.max(diff[0]);
            report.max_error_residual = report.max_error_residual.max(diff[1]);
            report.max_error_scratch = report.max_error_scratch.max(diff[2]);
        }
        fn pick(a: &[[f64; 3]; 6], channel: usize) -> usize {
            (1..6).fold(0, |best, k| {
                if a[k][channel] > a[best][channel] {
                    k
                } else {
                    best
                }
            })
        }
        report.choice_mismatches_base += (pick(&actual, 0) != pick(&expected, 0)) as usize;
        report.choice_mismatches_residual += (pick(&actual, 1) != pick(&expected, 1)) as usize;
        report.choice_mismatches_scratch += (pick(&actual, 2) != pick(&expected, 2)) as usize;
    }
    Ok(report)
}
pub fn parity_passed(r: &Report) -> bool {
    r.feature_bit_mismatches == 0
        && r.choice_mismatches_base == 0
        && r.choice_mismatches_residual == 0
        && r.choice_mismatches_scratch == 0
        && r.max_error_base <= SCORE_TOLERANCE
        && r.max_error_residual <= SCORE_TOLERANCE
        && r.max_error_scratch <= SCORE_TOLERANCE
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    fn fixture() -> Case {
        let r = std::array::from_fn(|i| Reference {
            order: ORDERS[i],
            features: [0.; 22],
            base: 0.,
            residual: 0.,
            scratch: 0.,
        });
        Case {
            id: 0,
            graph: [
                vec![],
                vec![],
                vec![],
                vec![],
                vec![],
                vec![0, 1],
                vec![0, 2],
                vec![0, 3],
            ],
            weights: [6, 5, 4],
            cap: 3,
            prior: [true, false, true, false, false, false, true, false],
            observed: vec![(0, false), (1, true)],
            reference: r,
        }
    }
    fn zero() -> Model {
        Model {
            schema: MODEL_SCHEMA.into(),
            input_weights: [[0.; 13]; 8],
            hidden_bias: [0.; 8],
            output_weights: [0.; 8],
            output_bias: 0.,
        }
    }
    #[test]
    fn exact_features() {
        let c = fixture();
        assert_eq!(
            features(&c, [5, 6, 7]),
            Ok([
                3. / 8.,
                6. / 15.,
                5. / 15.,
                4. / 15.,
                3. / 8.,
                3. / 8.,
                3. / 8.,
                2. / 8.,
                1. / 8.,
                3. / 8.,
                1. / 8.,
                1. / 8.,
                1. / 8.,
                2. / 8.,
                1. / 8.,
                1. / 8.,
                1. / 8.,
                1. / 8.,
                1. / 8.,
                2. / 8.,
                1. / 8.,
                1. / 8.
            ])
        );
        let p = features(&c, [7, 6, 5]).unwrap();
        assert_eq!(
            &p[13..],
            &[
                1. / 8.,
                1. / 8.,
                2. / 8.,
                1. / 8.,
                1. / 8.,
                1. / 8.,
                1. / 8.,
                1. / 8.,
                2. / 8.
            ]
        );
    }
    #[test]
    fn stale_is_not_a_fresh_claim() {
        let mut c = fixture();
        c.observed.clear();
        let f = features(&c, [5, 6, 7]).unwrap();
        assert_eq!(&f[13..], &[0.; 9]);
        assert_eq!(&f[7..10], &[2. / 8., 0., 2. / 8.]);
    }
    #[test]
    fn rejects_bad_scope_and_orders() {
        let mut c = fixture();
        assert!(features(&c, [5, 5, 7]).is_err());
        c.observed = vec![(0, true), (0, false)];
        assert!(features(&c, [5, 6, 7]).is_err());
        c.observed = vec![(1, true), (0, false)];
        assert!(features(&c, [5, 6, 7]).is_err());
        c.observed = vec![(0, true), (4, false)];
        assert!(features(&c, [5, 6, 7]).is_err());
        c.observed = vec![(0, true)];
        assert!(features(&c, [5, 6, 7]).is_err());
        c.observed = vec![(0, true), (8, false)];
        assert!(features(&c, [5, 6, 7]).is_err());
        c.observed.clear();
        c.graph[1] = vec![1];
        assert!(features(&c, [5, 6, 7]).is_err());
        c.graph[1] = vec![0, 0];
        assert!(features(&c, [5, 6, 7]).is_err());
    }
    #[test]
    fn rejects_bad_budget_and_zero_weight() {
        let mut c = fixture();
        c.cap = 0;
        assert!(features(&c, [5, 6, 7]).is_err());
        c.cap = 9;
        assert!(features(&c, [5, 6, 7]).is_err());
        c.cap = 3;
        c.weights[1] = 0;
        assert!(features(&c, [5, 6, 7]).is_err());
    }
    #[test]
    fn numeric_guards() {
        let mut m = zero();
        let mut w = [0.; 22];
        let mut a = [0.1; 22];
        assert_eq!(m.score(&a), Ok(0.));
        m.output_bias = 65.;
        assert!(m.score(&a).is_err());
        m.output_bias = f64::INFINITY;
        assert!(m.score(&a).is_err());
        w[0] = f64::NAN;
        assert!(linear(&w, &a).is_err());
        w[0] = 0.;
        a[13] = f64::NEG_INFINITY;
        assert!(linear(&w, &a).is_err());
        a[13] = 1.01;
        assert!(linear(&w, &a).is_err());
    }
    #[test]
    fn cancellation_and_half_even() {
        assert_eq!(sum([1e16, 1., -1e16]), Ok(1.));
        assert_eq!(sum([1., 2f64.powi(-53)]), Ok(1.));
        assert_eq!(
            sum([1., 2f64.powi(-53), 2f64.powi(-107)]),
            Ok(1. + 2f64.powi(-52))
        );
    }
    fn json_fixture() -> Value {
        let c = fixture();
        let refs:Vec<_>=ORDERS.into_iter().map(|o|json!({
            "order":o,"features":features(&c,o).unwrap(),"base":0.0,"residual":0.0,"scratch":0.0
        })).collect();
        json!({"base":{"schema":MODEL_SCHEMA,"input_weights":vec![vec![0.;13];8],"hidden_bias":vec![0.;8],
            "output_weights":vec![0.;8],"output_bias":0.},
        "residual":vec![0.;22],"scratch":vec![0.;22],"cases":[{
            "id":c.id,"graph":c.graph,"weights":c.weights,"cap":c.cap,"prior":c.prior,"observed":c.observed,"reference":refs
        }]})
    }
    fn parse(v: &Value) -> Result<Report> {
        let b = serde_json::to_vec(v).unwrap();
        evaluate(&b, &sha(&b))
    }
    #[test]
    fn exact_tie_parity_and_bad_reference() {
        let mut v = json_fixture();
        assert!(parity_passed(&parse(&v).unwrap()));
        // A forged numerical reference must not silently pass.
        v["cases"][0]["reference"][1]["residual"] = json!(0.01);
        let got = parse(&v).unwrap();
        assert!(!parity_passed(&got));
        assert_eq!(got.choice_mismatches_residual, 1);
    }
    #[test]
    fn artifact_schema_length_and_digest() {
        let v = json_fixture();
        let b = serde_json::to_vec(&v).unwrap();
        assert_eq!(evaluate(&b, "wrong").unwrap_err(), "panel digest");
        assert_eq!(evaluate(&[], "").unwrap_err(), "panel size");
        let mut v = v;
        v["scratch"] = json!([0.0]);
        assert!(parse(&v).is_err());
        v = json_fixture();
        v["base"]["schema"] = json!("unsupported-v2");
        assert!(parse(&v).is_err());
        v = json_fixture();
        v["cases"][0]["reference"][0]["features"][0] = json!(2.);
        assert!(parse(&v).is_err());
    }
    #[test]
    fn rejects_duplicate_case_reordered_or_missing_action() {
        let mut v = json_fixture();
        let row = v["cases"][0].clone();
        v["cases"].as_array_mut().unwrap().push(row);
        assert!(parse(&v).is_err());
        let mut v = json_fixture();
        v["cases"][0]["reference"]
            .as_array_mut()
            .unwrap()
            .swap(0, 1);
        assert!(parse(&v).is_err());
        let mut v = json_fixture();
        v["cases"][0]["reference"].as_array_mut().unwrap().pop();
        assert!(parse(&v).is_err());
    }
    #[test]
    fn reference_feature_bit_mismatch_is_not_parity() {
        let mut v = json_fixture();
        v["cases"][0]["reference"][0]["features"][13] = json!(0.01);
        let r = parse(&v).unwrap();
        assert_eq!(r.feature_bit_mismatches, 1);
        assert!(!parity_passed(&r));
    }
}
