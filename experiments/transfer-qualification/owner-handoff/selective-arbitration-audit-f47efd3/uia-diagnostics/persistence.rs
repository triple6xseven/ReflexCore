use privacy_fixture::sanitize_uia_report;
use serde_json::{json, Value};
use std::fs;

fn round_trip(report: Value, name: &str) -> Value {
    // Same sanitizer and pretty-JSON persistence as dispatch/run; fixture only.
    let mut report = report;
    sanitize_uia_report(&mut report);
    let p = std::env::temp_dir().join(format!("reflex-diagnostic-{}-{}.json", std::process::id(),name));
    let bytes = serde_json::to_vec_pretty(&report).unwrap();
    let mut f = fs::OpenOptions::new().create_new(true).write(true).open(&p).unwrap();
    std::io::Write::write_all(&mut f, &bytes).unwrap();
    drop(f);
    let disk = fs::read(&p).unwrap();
    fs::remove_file(p).unwrap();
    serde_json::from_slice(&disk).unwrap()
}

fn run(detail: &str, name: &str) -> Value {
    round_trip(json!({"schema":"reflexcore.uia.action.v1","status":"action_error",
        "verification":"not_applicable","match_count":1,"error":detail}),name)
}

#[test]
fn label_only_is_not_stored() {
    let v = run("Fixture Quarterly Ledger", "label");
    assert_eq!(v["error"], "[private error text]");
}

#[test]
fn local_diagnostic_prefix_is_not_an_allowlist_entry() {
    let v = run("Target value is read-only: Fixture Quarterly Ledger", "prefix");
    assert_eq!(v["error"], "[private error text]");
}

#[test]
fn known_local_cause_preserves_status_and_shape() {
    let v = run("Target value is read-only","known");
    assert_eq!(v["status"],"action_error");
    assert_eq!(v["verification"],"not_applicable");
    assert_eq!(v["match_count"],1);
    assert_eq!(v["error"],"Target value is read-only");
}

#[test]
fn previously_masked_email_remains_private() {
    assert_eq!(run("fixture@example.test","address")["error"],"[private error text]");
}

#[test]
fn absent_error_stays_absent() {
    let v = round_trip(json!({"status":"issued","verification":"verified"}),"none");
    assert_eq!(v, json!({"status":"issued","verification":"verified"}));
}
