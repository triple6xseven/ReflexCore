#![cfg(windows)]
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::process::Command;

#[derive(Serialize)]
struct Case {
    id: String,
    language: &'static str,
    expected: &'static str,
    input_sha256: String,
}

#[test]
fn cli_reports_absent_terminal_evidence_without_creating_a_ledger() {
    let dir = std::env::temp_dir().join(format!(
        "reflex-evaluation-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&dir).unwrap();
    let cases: Vec<_> = (0..120)
        .map(|i| Case {
            id: format!("case-{i}"),
            language: if i < 60 { "en" } else { "ru" },
            expected: ["inspect", "copy", "refuse"][i / 20 % 3],
            input_sha256: format!("{:064x}", i + 1),
        })
        .collect();
    let case_set = format!("{:x}", Sha256::digest(serde_json::to_vec(&cases).unwrap()));
    let hash = "a".repeat(64);
    let base = json!({
        "base_weights":hash,"adapter_checkpoint":null,"merged_weights":null,"served_artifact":hash,
        "backend_build":hash,"tokenizer":hash,"template":hash,"policy":hash,"dtype":"f16",
        "context_tokens":256,"decoder":hash,"termination":hash,
    });
    let mut candidate = base.clone();
    candidate["adapter_checkpoint"] = json!("b".repeat(64));
    candidate["merged_weights"] = json!("c".repeat(64));
    candidate["served_artifact"] = json!("d".repeat(64));
    let manifest = json!({
        "schema":"reflex.neural.evaluation.v1","study":"test-study","stage":"final","case_set":case_set,
        "label_contract":hash,"max_attempts_per_case_arm":1,"base":base,"candidate":candidate,"cases":cases,"transfer":null,
    });
    std::fs::write(
        dir.join("freeze.json"),
        serde_json::to_vec(&manifest).unwrap(),
    )
    .unwrap();
    std::fs::write(dir.join("evidence.json"), b"[]").unwrap();
    let local = dir.join("absent-ledger");
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_reflexcore"))
            .current_dir(&dir)
            .env("LOCALAPPDATA", &local)
            .arg("neural-campaign")
            .args(args)
            .output()
            .unwrap()
    };
    let scored = run(&["evaluate", "freeze.json", "evidence.json"]);
    assert!(
        scored.status.success(),
        "{}",
        String::from_utf8_lossy(&scored.stderr)
    );
    let report: Value = serde_json::from_slice(&scored.stdout).unwrap();
    assert_eq!(report["verdict"], "INCOMPLETE");
    assert_eq!(report["stage"], "final");
    assert_eq!(report["authority"], "inspection_only");
    assert_eq!(report["per_arm_denominator"], 120);
    assert_eq!(report["missing"].as_array().unwrap().len(), 240);
    let final_case = run(&[
        "check-final",
        "freeze.json",
        "freeze.json",
        "evidence.json",
        "evidence.json",
        "case-0",
        "candidate",
    ]);
    assert!(!final_case.status.success());
    assert!(final_case.stdout.is_empty());
    assert!(!local.exists());
    std::fs::remove_dir_all(dir).unwrap();
}
