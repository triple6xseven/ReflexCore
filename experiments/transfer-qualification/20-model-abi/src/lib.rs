use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::Read,
    path::Path,
};
pub const SKILL: &str = "owned-dependency-goal-order-v1";
pub const UTILITY: &str = "verified-weighted-goals-minus-write-and-probe-cost-v1";
pub const FORMAT: &str = "goal-order-artifact-v1";
pub const MODEL_SCHEMA: &str = "shared-utility-mlp-13x8x1-v1";
pub const FROZEN_SHA: &str = "521b14d91daedbb564e6caec4132049875c880401ced13f715853f7f00b9d490";
pub const ADAPT_SHA: &str = "74a0bc7db94786a0ebc824663942093085934ee6d14b62f4b67e3a6dd942f652";
pub const INPUTS_SHA: &str = "ac0e3c6c1de4fb61220ba3a43f1eaf8f47f897da37d15caecf9372d1b9446337";
const MAX_ARTIFACT: usize = 32768;

#[derive(Clone, Debug, Eq, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Descriptor {
    pub id: String,
    pub unit: String,
    pub semantic_revision: u32,
}
pub fn descriptors() -> Vec<Descriptor> {
    [
        ("write_budget", "writes_over_8"),
        ("goal_weight_0", "weight_over_sum"),
        ("goal_weight_1", "weight_over_sum"),
        ("goal_weight_2", "weight_over_sum"),
        ("closure_size_0", "nodes_over_8"),
        ("closure_size_1", "nodes_over_8"),
        ("closure_size_2", "nodes_over_8"),
        ("prior_missing_0", "nodes_over_8"),
        ("prior_missing_1", "nodes_over_8"),
        ("prior_missing_2", "nodes_over_8"),
        ("closure_overlap_01", "nodes_over_8"),
        ("closure_overlap_02", "nodes_over_8"),
        ("closure_overlap_12", "nodes_over_8"),
    ]
    .into_iter()
    .map(|(i, u)| Descriptor {
        id: i.into(),
        unit: u.into(),
        semantic_revision: 1,
    })
    .collect()
}
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Model {
    schema: String,
    input_weights: [[f64; 13]; 8],
    hidden_bias: [f64; 8],
    output_weights: [f64; 8],
    output_bias: f64,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Artifact {
    format: String,
    skill: String,
    utility: String,
    features: [Descriptor; 13],
    model: Model,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    Io,
    Size,
    Digest,
    Format,
    Schema,
    Feature,
    Numeric,
    Qualification,
}
/// Bounded local read; ordinary generated files only. This is not a
/// hostile-path sandbox. Refuse nonregular files and oversized metadata
/// before allocating, and limit actual reading independently.
pub fn read_bounded(path: &Path, max: usize) -> Result<Vec<u8>, Refusal> {
    if max == 0 || max > 1024 * 1024 {
        return Err(Refusal::Size);
    }
    let meta = fs::symlink_metadata(path).map_err(|_| Refusal::Io)?;
    if !meta.is_file() {
        return Err(Refusal::Io);
    }
    if meta.len() > max as u64 {
        return Err(Refusal::Size);
    }
    let file = File::open(path).map_err(|_| Refusal::Io)?;
    let opened = file.metadata().map_err(|_| Refusal::Io)?;
    if !opened.is_file() {
        return Err(Refusal::Io);
    }
    if opened.len() > max as u64 {
        return Err(Refusal::Size);
    }
    let mut bytes = Vec::new();
    file.take(max as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Refusal::Io)?;
    if bytes.len() > max {
        return Err(Refusal::Size);
    }
    Ok(bytes)
}
pub fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
#[derive(Clone, Debug)]
pub struct Loaded {
    artifact: Artifact,
    artifact_sha: String,
}
impl Loaded {
    /// The expected digest comes from a separately frozen review record,
    /// not a self-declared digest inside the artifact. Not authentication.
    pub fn load(bytes: &[u8], expected_digest: &str) -> Result<Self, Refusal> {
        if bytes.is_empty() || bytes.len() > MAX_ARTIFACT {
            return Err(Refusal::Size);
        }
        let actual = sha(bytes);
        if actual != expected_digest {
            return Err(Refusal::Digest);
        }
        let a: Artifact = serde_json::from_slice(bytes).map_err(|_| Refusal::Format)?;
        if a.format != FORMAT
            || a.skill != SKILL
            || a.utility != UTILITY
            || a.model.schema != MODEL_SCHEMA
        {
            return Err(Refusal::Schema);
        }
        if a.features.as_slice() != descriptors().as_slice() {
            return Err(Refusal::Feature);
        }
        let finite = |x: &f64| x.is_finite() && x.abs() <= 64.0;
        if !a
            .model
            .input_weights
            .iter()
            .flatten()
            .chain(a.model.hidden_bias.iter())
            .chain(a.model.output_weights.iter())
            .chain(std::iter::once(&a.model.output_bias))
            .all(finite)
        {
            return Err(Refusal::Numeric);
        }
        Ok(Self {
            artifact: a,
            artifact_sha: actual,
        })
    }
    pub fn load_path(path: &Path, expected_digest: &str) -> Result<Self, Refusal> {
        let bytes = read_bounded(path, MAX_ARTIFACT)?;
        Self::load(&bytes, expected_digest)
    }
    pub fn artifact_sha(&self) -> &str {
        &self.artifact_sha
    }
    fn score(&self, x: &[f64; 13]) -> Result<f64, Refusal> {
        if x.iter().any(|v| !v.is_finite() || *v < 0.0 || *v > 1.0) {
            return Err(Refusal::Numeric);
        }
        let m = &self.artifact.model;
        let mut h = [0.0; 8];
        for (j, row) in m.input_weights.iter().enumerate() {
            h[j] = (row.iter().zip(x).map(|(w, v)| w * v).sum::<f64>() + m.hidden_bias[j]).tanh();
        }
        let y = h
            .iter()
            .zip(m.output_weights)
            .map(|(v, w)| v * w)
            .sum::<f64>()
            + m.output_bias;
        if !y.is_finite() || h.iter().any(|v| !v.is_finite()) {
            return Err(Refusal::Numeric);
        }
        Ok(y)
    }
    /// Exact descriptor equality (id, unit and semantic revision); adapter order
    /// may differ but each feature must appear exactly once. No unit coercion.
    pub fn predict(&self, offered: &[Descriptor], values: &[f64]) -> Result<f64, Refusal> {
        if offered.len() != 13 || values.len() != 13 {
            return Err(Refusal::Feature);
        }
        let ids: BTreeSet<_> = offered.iter().map(|d| &d.id).collect();
        if ids.len() != 13 {
            return Err(Refusal::Feature);
        }
        let mut x = [0.0; 13];
        for (i, d) in self.artifact.features.iter().enumerate() {
            let j = offered
                .iter()
                .position(|v| v == d)
                .ok_or(Refusal::Feature)?;
            x[i] = values[j];
        }
        self.score(&x)
    }
}
/// Historical evidence validates an exact review identity only. This is
/// not an activation, grant, or independently issued current qualification.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PriorReview {
    artifact_sha: String,
    report_sha: String,
    skill: String,
    utility: String,
}
impl PriorReview {
    pub fn previous_frozen() -> Self {
        Self {
            artifact_sha: FROZEN_SHA.into(),
            report_sha: "f512565126b1a42a58abc64be5ea09ab16695234f8b8843e62c8208375dfbcbc".into(),
            skill: SKILL.into(),
            utility: UTILITY.into(),
        }
    }
    pub fn allows_review_of(&self, m: &Loaded, expected_report: &str) -> Result<(), Refusal> {
        if self.artifact_sha != m.artifact_sha()
            || self.report_sha != expected_report
            || self.skill != SKILL
            || self.utility != UTILITY
        {
            return Err(Refusal::Qualification);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    fn artifact() -> Value {
        let d: Vec<_> = descriptors()
            .iter()
            .map(|d| json!({"id":d.id,"unit":d.unit,"semantic_revision":d.semantic_revision}))
            .collect();
        let mut matrix = vec![vec![0.0; 13]; 8];
        matrix[0][0] = 2.0;
        matrix[0][1] = -1.0;
        json!({"format":FORMAT,"skill":SKILL,"utility":UTILITY,"features":d,"model":{"schema":MODEL_SCHEMA,"input_weights":matrix,"hidden_bias":vec![0.0;8],"output_weights":[1.,0.,0.,0.,0.,0.,0.,0.],"output_bias":0.0}})
    }
    fn parse(a: &Value) -> Result<Loaded, Refusal> {
        let bytes = serde_json::to_vec(a).unwrap();
        Loaded::load(&bytes, &sha(&bytes))
    }
    fn values() -> Vec<f64> {
        let mut x = vec![0.; 13];
        x[0] = 0.2;
        x[1] = 0.9;
        x
    }
    #[test]
    fn exact_mapping() {
        let l = parse(&artifact()).unwrap();
        let mut d = descriptors();
        let mut x = values();
        let native = l.predict(&d, &x).unwrap();
        d.reverse();
        x.reverse();
        assert_eq!(native.to_bits(), l.predict(&d, &x).unwrap().to_bits());
        assert_ne!(
            native.to_bits(),
            l.predict(&descriptors(), &x).unwrap().to_bits()
        );
    }
    #[test]
    fn reject_changed_feature_unit() {
        let l = parse(&artifact()).unwrap();
        let mut d = descriptors();
        d[0].unit = "raw_writes".into();
        assert_eq!(l.predict(&d, &values()), Err(Refusal::Feature));
    }
    #[test]
    fn reject_semantic_revision() {
        let l = parse(&artifact()).unwrap();
        let mut d = descriptors();
        d[0].semantic_revision = 2;
        assert_eq!(l.predict(&d, &values()), Err(Refusal::Feature));
    }
    #[test]
    fn reject_duplicate_feature() {
        let l = parse(&artifact()).unwrap();
        let mut d = descriptors();
        d[1] = d[0].clone();
        assert_eq!(l.predict(&d, &values()), Err(Refusal::Feature));
    }
    #[test]
    fn reject_missing_feature() {
        let l = parse(&artifact()).unwrap();
        let d = descriptors();
        assert_eq!(l.predict(&d[..12], &values()[..12]), Err(Refusal::Feature));
    }
    #[test]
    fn refuse_nonfinite_and_range() {
        let l = parse(&artifact()).unwrap();
        for v in [f64::NAN, f64::INFINITY, -0.1, 1.1] {
            let mut x = values();
            x[0] = v;
            assert_eq!(l.predict(&descriptors(), &x), Err(Refusal::Numeric));
        }
    }
    #[test]
    fn reject_model_feature_reorder() {
        let mut a = artifact();
        a["features"].as_array_mut().unwrap().reverse();
        assert!(matches!(parse(&a), Err(Refusal::Feature)));
    }
    #[test]
    fn changed_skill_and_utility() {
        let mut a = artifact();
        a["skill"] = json!("other");
        assert!(matches!(parse(&a), Err(Refusal::Schema)));
        let mut a = artifact();
        a["utility"] = json!("other");
        assert!(matches!(parse(&a), Err(Refusal::Schema)));
    }
    #[test]
    fn reject_unrecognized_artifact_shape() {
        let mut a = artifact();
        a["model"]["input_weights"][0] = json!(vec![0.; 12]);
        assert!(matches!(parse(&a), Err(Refusal::Format)));
        let mut a = artifact();
        a["model"]["output_weights"] = json!(vec![0.; 9]);
        assert!(matches!(parse(&a), Err(Refusal::Format)));
    }
    #[test]
    fn reject_unsupported_model_schema() {
        let mut a = artifact();
        a["model"]["schema"] = json!("v2");
        assert!(matches!(parse(&a), Err(Refusal::Schema)));
    }
    #[test]
    fn bounded_weights() {
        let mut a = artifact();
        a["model"]["output_bias"] = json!(65.0);
        assert!(matches!(parse(&a), Err(Refusal::Numeric)));
    }
    #[test]
    fn reject_digest_mismatch() {
        let a = artifact();
        let bytes = serde_json::to_vec(&a).unwrap();
        let mut b = a.clone();
        b["model"]["output_bias"] = json!(0.01);
        let b = serde_json::to_vec(&b).unwrap();
        assert!(matches!(
            Loaded::load(&b, &sha(&bytes)),
            Err(Refusal::Digest)
        ));
    }
    #[test]
    fn reject_unknown_field() {
        let mut a = artifact();
        a["qualified"] = json!(true);
        assert!(matches!(parse(&a), Err(Refusal::Format)));
        let mut a = artifact();
        a["model"]["runtime_authority"] = json!(true);
        assert!(matches!(parse(&a), Err(Refusal::Format)));
    }
    #[test]
    fn duplicate_nested_field() {
        let a = serde_json::to_string(&artifact()).unwrap();
        let b = a.replace(
            "\"output_bias\":0.0",
            "\"output_bias\":0.0,\"output_bias\":0.0",
        );
        assert_ne!(a, b);
        assert!(matches!(
            Loaded::load(b.as_bytes(), &sha(b.as_bytes())),
            Err(Refusal::Format)
        ));
    }
    #[test]
    fn reject_trailing_and_large() {
        let mut b = serde_json::to_vec(&artifact()).unwrap();
        b.extend(b"{}");
        assert!(matches!(Loaded::load(&b, &sha(&b)), Err(Refusal::Format)));
        let b = vec![0u8; MAX_ARTIFACT + 1];
        assert!(matches!(Loaded::load(&b, &sha(&b)), Err(Refusal::Size)));
    }
    #[test]
    fn oversized_artifact_path_refused_without_reading() {
        let path =
            std::env::temp_dir().join(format!("reflex-model-abi-size-{}", std::process::id()));
        let f = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&path)
            .unwrap();
        f.set_len((MAX_ARTIFACT + 1) as u64).unwrap();
        drop(f);
        let got = Loaded::load_path(&path, "not-trusted");
        std::fs::remove_file(path).unwrap();
        assert!(matches!(got, Err(Refusal::Size)));
    }
    #[test]
    fn previous_review_does_not_transfer() {
        let l = parse(&artifact()).unwrap();
        let mut review = PriorReview {
            artifact_sha: l.artifact_sha().into(),
            report_sha: "original".into(),
            skill: SKILL.into(),
            utility: UTILITY.into(),
        };
        assert_eq!(review.allows_review_of(&l, "original"), Ok(()));
        assert_eq!(
            review.allows_review_of(&l, "other"),
            Err(Refusal::Qualification)
        );
        let mut a = artifact();
        a["model"]["output_bias"] = json!(0.01);
        let new = parse(&a).unwrap();
        assert_eq!(
            review.allows_review_of(&new, "original"),
            Err(Refusal::Qualification)
        );
        review.utility = "other".into();
        assert_eq!(
            review.allows_review_of(&l, "original"),
            Err(Refusal::Qualification)
        );
    }
}
