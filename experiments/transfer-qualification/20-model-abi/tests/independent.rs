use portable_model_abi::*;
use serde_json::{json, Value};
use std::fs;
fn artifact() -> Value {
    let features: Vec<_> = descriptors()
        .iter()
        .map(|d| json!({"id":d.id,"unit":d.unit,"semantic_revision":d.semantic_revision}))
        .collect();
    let mut weights = vec![vec![0.0; 13]; 8];
    weights[0][0] = 1.25;
    weights[0][4] = -2.0;
    json!({"format":FORMAT,"skill":SKILL,"utility":UTILITY,"features":features,"model":{"schema":MODEL_SCHEMA,"input_weights":weights,"hidden_bias":vec![0.0;8],"output_weights":[1.,0.,0.,0.,0.,0.,0.,0.],"output_bias":0.0}})
}
fn load(v: Value) -> Result<Loaded, Refusal> {
    let b = serde_json::to_vec(&v).unwrap();
    Loaded::load(&b, &sha(&b))
}
fn loadstr(s: &str) -> Result<Loaded, Refusal> {
    Loaded::load(s.as_bytes(), &sha(s.as_bytes()))
}
#[test]
fn duplicate_top_level_and_nested_descriptor_even_identical() {
    let v = serde_json::to_string(&artifact()).unwrap();
    let dup = format!("{{\"format\":\"{FORMAT}\",{}", &v[1..]);
    assert!(matches!(loadstr(&dup), Err(Refusal::Format)));
    let dup = v.replacen(
        "\"semantic_revision\":1",
        "\"semantic_revision\":1,\"semantic_revision\":1",
        1,
    );
    assert_ne!(dup, v);
    assert!(matches!(loadstr(&dup), Err(Refusal::Format)));
}
#[test]
fn unknown_nested_descriptor_semantic_fields() {
    let mut v = artifact();
    v["features"][0]["hidden_alternate_action"] = json!("foreign");
    assert!(matches!(load(v), Err(Refusal::Format)));
    let mut v = artifact();
    v["model"]["qualification"] = json!("Verified");
    assert!(matches!(load(v), Err(Refusal::Format)));
}
#[test]
fn format_trailing_and_shape_refused() {
    let v = serde_json::to_string(&artifact()).unwrap();
    assert!(matches!(
        loadstr(&(v.clone() + " null")),
        Err(Refusal::Format)
    ));
    let mut v = artifact();
    v["model"]["input_weights"][0] = json!(vec![0.0; 14]);
    assert!(matches!(load(v), Err(Refusal::Format)));
}
#[test]
fn nonfinite_expression_and_large_finite_rejected() {
    let v = serde_json::to_string(&artifact()).unwrap();
    for token in ["1e9999", "NaN", "null", "\"0.0\""] {
        let other = v.replace("\"output_bias\":0.0", &format!("\"output_bias\":{token}"));
        assert_ne!(v, other);
        assert!(matches!(loadstr(&other), Err(Refusal::Format)));
    }
    let mut v = artifact();
    v["model"]["input_weights"][7][12] = json!(-64.001);
    assert!(matches!(load(v), Err(Refusal::Numeric)));
}
#[test]
fn worst_legal_weights_and_inputs_finite() {
    let mut v = artifact();
    v["model"]["input_weights"] = json!(vec![vec![64.0; 13]; 8]);
    v["model"]["hidden_bias"] = json!(vec![64.0; 8]);
    v["model"]["output_weights"] = json!(vec![64.0; 8]);
    v["model"]["output_bias"] = json!(64.0);
    let loaded = load(v).unwrap();
    assert!(loaded
        .predict(&descriptors(), &[1.; 13])
        .unwrap()
        .is_finite());
    let mut x = [0.; 13];
    x[5] = f64::NAN;
    assert_eq!(loaded.predict(&descriptors(), &x), Err(Refusal::Numeric));
}
#[test]
fn exact_descriptor_mapping_and_wrong_semantics() {
    let model = load(artifact()).unwrap();
    let native: Vec<f64> = (0..13).map(|i| i as f64 / 12.).collect();
    let expected = model.predict(&descriptors(), &native).unwrap();
    let mut d = descriptors();
    let mut x = native.clone();
    d.rotate_left(5);
    x.rotate_left(5);
    assert_eq!(model.predict(&d, &x).unwrap().to_bits(), expected.to_bits());
    d[1].semantic_revision += 1;
    assert_eq!(model.predict(&d, &x), Err(Refusal::Feature));
    let mut v = artifact();
    v["features"].as_array_mut().unwrap().swap(0, 4);
    assert!(matches!(load(v), Err(Refusal::Feature)));
    let mut v = artifact();
    v["features"][0]["unit"] = json!("raw_budget");
    assert!(matches!(load(v), Err(Refusal::Feature)));
}
#[test]
fn exact_digest_and_prior_review_only_for_frozen() {
    let directory = std::env::var("REFLEX_ABI_GENERATED").unwrap_or_else(|_| "generated-a".into());
    let dir = std::path::Path::new(&directory);
    let frozen = read_bounded(&dir.join("frozen.json"), 32768).expect("run reproduce.py first");
    let adapt = read_bounded(&dir.join("adapt.json"), 32768).expect("run reproduce.py first");
    let o = Loaded::load(&frozen, FROZEN_SHA).unwrap();
    let a = Loaded::load(&adapt, ADAPT_SHA).unwrap();
    let t = PriorReview::previous_frozen();
    let report = "f512565126b1a42a58abc64be5ea09ab16695234f8b8843e62c8208375dfbcbc";
    assert_eq!(t.allows_review_of(&o, report), Ok(()));
    assert_eq!(t.allows_review_of(&a, report), Err(Refusal::Qualification));
    assert_eq!(
        t.allows_review_of(&o, "wrong report"),
        Err(Refusal::Qualification)
    );
    assert!(matches!(
        Loaded::load(&adapt, FROZEN_SHA),
        Err(Refusal::Digest)
    ));
    let mut edit: f64 = 0.;
    let mut v: Value = serde_json::from_slice(&frozen).unwrap();
    edit += v["model"]["output_bias"].as_f64().unwrap() + 0.001;
    v["model"]["output_bias"] = json!(edit);
    let newer = load(v).unwrap();
    assert_eq!(
        t.allows_review_of(&newer, report),
        Err(Refusal::Qualification)
    );
}
#[test]
fn own_sparse_and_nonregular_before_parse() {
    let dir = std::env::temp_dir().join(format!("own-model-abi-skeptic-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let file = dir.join("sparse.json");
    let f = fs::File::create(&file).unwrap();
    f.set_len(512 * 1024 + 1).unwrap();
    drop(f);
    assert!(matches!(
        read_bounded(&file, 512 * 1024),
        Err(Refusal::Size)
    ));
    assert!(matches!(
        Loaded::load_path(&file, "irrelevant"),
        Err(Refusal::Size)
    ));
    let link = dir.join("link");
    std::os::unix::fs::symlink(&file, &link).unwrap();
    assert!(matches!(read_bounded(&link, 512 * 1024), Err(Refusal::Io)));
    assert!(matches!(read_bounded(&dir, 512 * 1024), Err(Refusal::Io)));
    fs::write(&file, b"0123456789").unwrap();
    assert_eq!(read_bounded(&file, 10).unwrap(), b"0123456789");
    assert!(matches!(read_bounded(&file, 9), Err(Refusal::Size)));
    fs::remove_dir_all(&dir).unwrap();
}
