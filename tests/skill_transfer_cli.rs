//! Exercise the real executable in separate processes, including reloading a
//! capsule produced by another invocation. Only owned synthetic fixtures.
use serde_json::{json, Value};
use std::{
    io::Write,
    process::{Command, Output, Stdio},
};

fn invoke(args: &[&str], input: Option<&Value>) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_reflexcore"))
        .args(["learning", "transfer"])
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start transfer CLI");
    let mut stdin = child.stdin.take().unwrap();
    if let Some(value) = input {
        stdin
            .write_all(&serde_json::to_vec(value).unwrap())
            .expect("write bounded fixture request");
    }
    drop(stdin);
    child.wait_with_output().expect("transfer CLI output")
}

fn valid(args: &[&str], input: Option<&Value>) -> Value {
    let result = invoke(args, input);
    assert!(
        result.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    serde_json::from_slice(&result.stdout).expect("one JSON result")
}

#[test]
fn fits_then_reloads_the_same_parent_and_target_capsule() {
    let contract = valid(&["contract"], None);
    assert_eq!(contract["active_in_core"], false);
    // These identities came from the native locked Linux CLI and are also
    // asserted in the hosted Windows run: the wire format and backend v1
    // must not depend on host paths, clocks, or byte order.
    assert_eq!(
        contract["contract_sha256"],
        "34f3fa055387f716c336f03117d16259e8fffc69c05dedd7735d3027f029a9a9"
    );
    let source = valid(&["fixture-corpus", "source", "16"], None);
    let target = valid(&["fixture-corpus", "target", "16"], None);
    let source_report = valid(&["validate-corpus"], Some(&source));
    let target_report = valid(&["validate-corpus"], Some(&target));
    assert_eq!(source_report["episodes"], 16);
    assert_eq!(target_report["episodes"], 16);
    assert_ne!(
        source_report["corpus_sha256"],
        target_report["corpus_sha256"]
    );
    assert_eq!(source_report["live_evidence"], false);
    assert!(!invoke(&["fixture-corpus", "target", "65"], None)
        .status
        .success());

    let parent = valid(
        &["fit"],
        Some(&json!({"schema":"reflexcore.transfer.fit.v1", "parent":null, "corpus":source})),
    );
    let frozen_parent = valid(&["inspect-capsule"], Some(&parent));
    assert_eq!(frozen_parent["active_in_core"], false);
    assert_eq!(
        frozen_parent["capsule_sha256"],
        "56385d1364b5a5bbb0c7a376d6576c06a1fd81f1230118c575d8be36c0b837fc"
    );
    assert_eq!(
        frozen_parent["corpus_sha256"],
        source_report["corpus_sha256"]
    );
    assert!(frozen_parent["parent_sha256"].is_null());
    let scratch = valid(
        &["fit"],
        Some(&json!({"schema":"reflexcore.transfer.fit.v1", "parent":null, "corpus":target})),
    );
    let request = json!({"schema":"reflexcore.transfer.fit.v1", "parent":parent, "corpus":target});
    let adapted = valid(&["fit"], Some(&request));
    let candidate = valid(&["inspect-capsule"], Some(&adapted));
    assert_eq!(candidate["active_in_core"], false);
    assert_eq!(candidate["backend_version"], 2);
    assert_eq!(
        candidate["capsule_sha256"],
        "3fac0e99e1ad6c7e4c55055d74ce615ab0692189be1613f361fb8b0195dee8b1"
    );
    assert_eq!(candidate["parent_sha256"], frozen_parent["capsule_sha256"]);
    assert_eq!(candidate["corpus_sha256"], scratch["corpus_sha256"]);
    assert_eq!(candidate["corpus_sha256"], target_report["corpus_sha256"]);
    assert_eq!(
        valid(&["fit"], Some(&request)),
        adapted,
        "deterministic fit"
    );

    let result = valid(&["run-fixture", "target", "holdout", "0"], Some(&adapted));
    assert_eq!(result["schema"], "reflexcore.transfer.episode.v1");
    assert_eq!(result["policy_sha256"], candidate["capsule_sha256"]);
    assert_eq!(result["binding"]["environment"], "target");
    assert_eq!(
        result,
        valid(&["run-fixture", "target", "holdout", "0"], Some(&adapted)),
        "new fixture instance preserves deterministic evidence"
    );
    assert_eq!(
        valid(&["inspect-capsule"], Some(&request["parent"])),
        frozen_parent,
        "parent capsule remains unchanged"
    );

    let holdout = json!({"schema":"reflexcore.transfer.corpus.v1", "episodes":[result]});
    let holdout_fit =
        json!({"schema":"reflexcore.transfer.fit.v1", "parent":null, "corpus":holdout});
    assert!(
        !invoke(&["fit"], Some(&holdout_fit)).status.success(),
        "holdout corpus cannot enter fitting"
    );
    let repeated_fit = json!({"schema":"reflexcore.transfer.fit.v1", "parent":adapted, "corpus":request["corpus"]});
    assert!(
        !invoke(&["fit"], Some(&repeated_fit)).status.success(),
        "lineage refuses repeated demonstrations"
    );

    let mut corrupt = adapted.clone();
    corrupt["artifact_sha256"] = json!("0".repeat(64));
    assert!(!invoke(&["inspect-capsule"], Some(&corrupt))
        .status
        .success());
    assert!(
        !invoke(&["run-fixture", "target", "holdout", "0"], Some(&corrupt))
            .status
            .success()
    );
    let mut duplicate_corpus = request["corpus"].clone();
    let repeat = duplicate_corpus["episodes"][0].clone();
    duplicate_corpus["episodes"]
        .as_array_mut()
        .unwrap()
        .push(repeat);
    assert!(!invoke(&["validate-corpus"], Some(&duplicate_corpus))
        .status
        .success());
}

#[test]
fn legacy_v1_capsule_reloads_exactly_and_adapts_without_rewriting() {
    // These are actual outputs of the original 1951421 native executable,
    // captured before the v2 fitter was implemented.
    let old: Value =
        serde_json::from_str(include_str!("fixtures/skill-transfer-legacy-v1.json")).unwrap();
    let old_case: Value =
        serde_json::from_str(include_str!("fixtures/skill-transfer-legacy-case-v1.json")).unwrap();
    let receipt = valid(&["inspect-capsule"], Some(&old));
    assert_eq!(receipt["backend_version"], 1);
    assert_eq!(
        receipt["capsule_sha256"],
        "d55a4bccec60408cc1a198345b76ca48ce2e995a795c2bcd42b681289aaaa234"
    );
    assert_eq!(
        valid(&["run-fixture", "target", "holdout", "0"], Some(&old)),
        old_case
    );
    let additional = valid(&["fixture-corpus", "target", "17"], None);
    let new_episode = additional["episodes"][16].clone();
    let request = json!({"schema":"reflexcore.transfer.fit.v1","parent":old,
        "corpus":{"schema":"reflexcore.transfer.corpus.v1","episodes":[new_episode]}});
    let child = valid(&["fit"], Some(&request));
    let child_receipt = valid(&["inspect-capsule"], Some(&child));
    assert_eq!(child_receipt["backend_version"], 2);
    assert_eq!(child_receipt["parent_sha256"], receipt["capsule_sha256"]);
    assert_eq!(
        valid(&["inspect-capsule"], Some(&request["parent"])),
        receipt
    );
    assert_eq!(
        valid(
            &["run-fixture", "target", "holdout", "0"],
            Some(&request["parent"])
        ),
        old_case
    );
}
