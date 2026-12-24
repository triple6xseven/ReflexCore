//! Bounded, digest-checked streaming decode for a local research artifact.
//! No activation. The expected digest is externally supplied; no signature or
//! authority is inferred. Read twice to preserve first-pass digest rejection,
//! and hash the exact second-pass bytes before returning a typed snapshot.
use portable_model_abi::{Case, Model, Panel, Reference, Result, MAX_BYTES, ORDERS};
use prepared_portable_scorer::{Channel, PreparedFeatures, PreparedPanel};
use serde::de::{self, IgnoredAny, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::Path;
const MAX_CASES: usize = 1024;
pub const BUFFER: usize = 32 * 1024;

#[derive(Debug)]
struct Limited<T, const N: usize>(Vec<T>);
impl<'de, T: Deserialize<'de>, const N: usize> Deserialize<'de> for Limited<T, N> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        struct V<T, const N: usize>(std::marker::PhantomData<T>);
        impl<'de, T: Deserialize<'de>, const N: usize> Visitor<'de> for V<T, N> {
            type Value = Limited<T, N>;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "sequence bounded to {N}")
            }
            fn visit_seq<A: SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                let mut out = Vec::new();
                while out.len() < N {
                    match seq.next_element()? {
                        Some(v) => out.push(v),
                        None => return Ok(Limited(out)),
                    }
                }
                if seq.next_element::<IgnoredAny>()?.is_some() {
                    return Err(de::Error::custom("sequence bound"));
                }
                Ok(Limited(out))
            }
        }
        d.deserialize_seq(V::<T, N>(std::marker::PhantomData))
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WireCase {
    id: u64,
    graph: [Limited<u8, 7>; 8],
    weights: [u32; 3],
    cap: u8,
    prior: [bool; 8],
    observed: Limited<(u8, bool), 2>,
    reference: [Reference; 6],
}
impl From<WireCase> for Case {
    fn from(w: WireCase) -> Self {
        Self {
            id: w.id,
            graph: w.graph.map(|x| x.0),
            weights: w.weights,
            cap: w.cap,
            prior: w.prior,
            observed: w.observed.0,
            reference: w.reference,
        }
    }
}
fn cases<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<Vec<Case>, D::Error> {
    // Convert each wire case immediately into the final representation: one
    // case Vec, not a simultaneous WireCase Vec and Case Vec.
    struct V;
    impl<'de> Visitor<'de> for V {
        type Value = Vec<Case>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "at most {MAX_CASES} cases")
        }
        fn visit_seq<A: SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> std::result::Result<Self::Value, A::Error> {
            let mut out = Vec::new();
            while out.len() < MAX_CASES {
                match seq.next_element::<WireCase>()? {
                    Some(w) => out.push(w.into()),
                    None => return Ok(out),
                }
            }
            if seq.next_element::<IgnoredAny>()?.is_some() {
                return Err(de::Error::custom("case bound"));
            }
            Ok(out)
        }
    }
    d.deserialize_seq(V)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WirePanel {
    base: Model,
    residual: [f64; 22],
    scratch: [f64; 22],
    #[serde(deserialize_with = "cases")]
    cases: Vec<Case>,
}
impl From<WirePanel> for Panel {
    fn from(w: WirePanel) -> Self {
        Self {
            base: w.base,
            residual: w.residual,
            scratch: w.scratch,
            cases: w.cases,
        }
    }
}
pub fn validate(p: &Panel) -> Result<()> {
    PreparedPanel::new(
        &p.base,
        [Channel::Residual(&p.residual), Channel::Scratch(&p.scratch)],
    )?;
    if p.cases.is_empty() || p.cases.len() > MAX_CASES {
        return Err("panel count");
    }
    let mut ids = BTreeSet::new();
    for c in &p.cases {
        if !ids.insert(c.id) {
            return Err("duplicate case");
        }
        PreparedFeatures::new(c)?;
        for (&o, r) in ORDERS.iter().zip(&c.reference) {
            if r.order != o {
                return Err("reference order");
            }
            if r.features
                .iter()
                .any(|v| !v.is_finite() || !(0.0..=1.0).contains(v))
            {
                return Err("reference feature bounds");
            }
            if [r.base, r.residual, r.scratch]
                .iter()
                .any(|v| !v.is_finite())
            {
                return Err("reference score");
            }
        }
    }
    Ok(())
}
fn open(path: &Path) -> Result<File> {
    let meta = fs::symlink_metadata(path).map_err(|_| "metadata")?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_BYTES as u64 {
        return Err("panel file size/type");
    }
    let f = File::open(path).map_err(|_| "open")?;
    let reopened = f.metadata().map_err(|_| "metadata open")?;
    if !reopened.is_file() || reopened.len() == 0 || reopened.len() > MAX_BYTES as u64 {
        return Err("panel file size/type");
    }
    Ok(f)
}
struct HashReader<R> {
    inner: R,
    digest: Sha256,
    bytes: usize,
}
impl<R: Read> HashReader<R> {
    fn new(inner: R) -> Self {
        Self {
            inner,
            digest: Sha256::new(),
            bytes: 0,
        }
    }
    fn pin(self) -> (usize, String) {
        (self.bytes, format!("{:x}", self.digest.finalize()))
    }
}
impl<R: Read> Read for HashReader<R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }
        let cap = (MAX_BYTES + 1 - self.bytes).min(out.len());
        if cap == 0 {
            return Err(io::Error::other("panel size"));
        }
        let n = self.inner.read(&mut out[..cap])?;
        self.bytes += n;
        if self.bytes > MAX_BYTES {
            return Err(io::Error::other("panel size"));
        }
        self.digest.update(&out[..n]);
        Ok(n)
    }
}
fn load_inner(path: &Path, expected: &str, between: impl FnOnce()) -> Result<Panel> {
    let mut f = open(path)?;
    // First pass: validate unknown input before allocating any decoded cases.
    let first = {
        let mut h = HashReader::new(&mut f);
        let mut buf = [0u8; BUFFER];
        loop {
            let n = h.read(&mut buf).map_err(|_| "panel read or bound")?;
            if n == 0 {
                break;
            }
        }
        h.pin()
    };
    if first.0 == 0 || first.1 != expected {
        return Err("panel digest");
    }
    between();
    f.seek(SeekFrom::Start(0)).map_err(|_| "panel seek")?;
    let mut br = BufReader::with_capacity(BUFFER, HashReader::new(&mut f));
    let p: Panel = serde_json::from_reader::<_, WirePanel>(&mut br)
        .map_err(|_| "panel schema or bound")?
        .into();
    // Require entire same byte stream, not just parsed prefix. Reject a
    // modified-in-place file between passes, even if it is valid JSON.
    io::copy(&mut br, &mut io::sink()).map_err(|_| "panel read or bound")?;
    let second = br.into_inner().pin();
    if second != first {
        return Err("panel changed during decode");
    }
    validate(&p)?;
    Ok(p)
}
pub fn load(path: &Path, expected: &str) -> Result<Panel> {
    load_inner(path, expected, || {})
}
pub fn load_before(path: &Path, expected: &str) -> Result<Panel> {
    let raw = portable_model_abi::read_bounded(path)?;
    if portable_model_abi::sha(&raw) != expected {
        return Err("panel digest");
    }
    let p: Panel = serde_json::from_slice(&raw).map_err(|_| "panel schema")?;
    validate(&p)?;
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    struct Dir(std::path::PathBuf);
    impl Dir {
        fn new() -> Self {
            let p = std::env::temp_dir().join(format!(
                "reflex-artifact-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir(&p).unwrap();
            Self(p)
        }
        fn file(&self, name: &str, v: &Value) -> (std::path::PathBuf, String) {
            let path = self.0.join(name);
            let raw = serde_json::to_vec(v).unwrap();
            fs::write(&path, &raw).unwrap();
            (path, portable_model_abi::sha(&raw))
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn fixture() -> Value {
        let r: Vec<_> = ORDERS
            .iter()
            .map(|o| json!({"order":o,"features":vec![0.;22],"base":0.,"residual":0.,"scratch":0.}))
            .collect();
        json!({"base":{"schema":portable_model_abi::MODEL_SCHEMA,"input_weights":vec![vec![0.;13];8],
            "hidden_bias":vec![0.;8],"output_weights":vec![0.;8],"output_bias":0.},
            "residual":vec![0.;22],"scratch":vec![0.;22],"cases":[{
                "id":0,"graph":vec![Vec::<u8>::new();8],"weights":[1,2,3],"cap":2,
                "prior":vec![false;8],"observed":[],"reference":r}]})
    }
    #[test]
    fn exact_typed_snapshot_and_digest_first() {
        let d = Dir::new();
        let (p, s) = d.file("ok", &fixture());
        let a = load_before(&p, &s).unwrap();
        let b = load(&p, &s).unwrap();
        assert_eq!(a.cases[0].id, b.cases[0].id);
        assert!(prepared_portable_scorer::bit_equal(
            &PreparedPanel::new(&a.base, [Channel::Residual(&a.residual)])
                .unwrap()
                .score_case(&a.cases[0])
                .unwrap(),
            &PreparedPanel::new(&b.base, [Channel::Residual(&b.residual)])
                .unwrap()
                .score_case(&b.cases[0])
                .unwrap()
        ));
        assert!(matches!(load(&p, "wrong"), Err("panel digest")));
    }
    #[test]
    fn same_length_mutation_after_first_pass_fails() {
        let d = Dir::new();
        let mut v = fixture();
        let (p, s) = d.file("ok", &v);
        v["cases"][0]["id"] = json!(1);
        assert!(matches!(
            load_inner(&p, &s, || {
                fs::write(&p, serde_json::to_vec(&v).unwrap()).unwrap();
            }),
            Err("panel changed during decode")
        ));
    }
    #[test]
    fn strict_schema_case_count_and_sequence_bounds() {
        let d = Dir::new();
        for (i, key, invalid) in [
            (
                0,
                "graph",
                json!([[], [], [], [], [], [], [], [0, 1, 2, 3, 4, 5, 6, 7]]),
            ),
            (1, "observed", json!([[5, true], [6, false], [7, true]])),
            (2, "graph", json!([[], [], [], [], [], [0, 0], [], []])),
            (3, "cap", json!(0)),
            (4, "other", json!(true)),
        ] {
            let mut v = fixture();
            v["cases"][0][key] = invalid;
            let (p, s) = d.file(&format!("bad{i}"), &v);
            assert!(load(&p, &s).is_err());
        }
        let mut v = fixture();
        v["cases"] = json!(vec![v["cases"][0].clone(); MAX_CASES + 1]);
        let (p, s) = d.file("many", &v);
        assert!(matches!(load(&p, &s), Err("panel schema or bound")));
        v = fixture();
        let row = v["cases"][0].clone();
        v["cases"].as_array_mut().unwrap().push(row);
        let (p, s) = d.file("dup", &v);
        assert!(matches!(load(&p, &s), Err("duplicate case")));
    }
    #[test]
    fn trailing_non_json_empty_and_oversize_refuse() {
        let d = Dir::new();
        let p = d.0.join("invalid");
        let mut raw = serde_json::to_vec(&fixture()).unwrap();
        raw.extend(b"X");
        fs::write(&p, &raw).unwrap();
        assert!(load(&p, &portable_model_abi::sha(&raw)).is_err());
        let f = File::create(&p).unwrap();
        f.set_len((MAX_BYTES + 1) as u64).unwrap();
        assert!(matches!(load(&p, "x"), Err("panel file size/type")));
        f.set_len(0).unwrap();
        assert!(matches!(load(&p, "x"), Err("panel file size/type")));
    }
    #[cfg(unix)]
    #[test]
    fn symlink_refused() {
        let d = Dir::new();
        let (p, s) = d.file("ok", &fixture());
        let link = d.0.join("link");
        std::os::unix::fs::symlink(p, &link).unwrap();
        assert!(matches!(load(&link, &s), Err("panel file size/type")));
    }
}
