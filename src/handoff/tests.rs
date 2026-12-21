use super::*;
use std::{
    fs::{self, OpenOptions},
    os::windows::fs::OpenOptionsExt,
    process::{Command, Stdio},
    thread,
    time::Duration,
};

#[test]
fn worker_decodes_only_the_claimed_handoff() {
    let request = json!({"folder":"folder","checklist":"list","report":"first",
        "checklist_sha256":"a".repeat(64)})
    .to_string();
    let manifest = b"REVIEW\nverify-handoff.ps1";
    let digest = Sha256::digest(format!(
        "reflexcore.handoff.approval.v1\njob\nREVIEW\n{request}"
    ));
    let proof = format!("{digest:x}");
    let payload = request.as_bytes();
    let original = approved_request("job", manifest, payload, &proof).unwrap();
    assert_eq!(original.report, Path::new("first"));
    let changed = request.replace("first", "other");
    assert!(approved_request("job", manifest, changed.as_bytes(), &proof).is_err());
    assert!(approved_request("job", manifest, payload, "").is_err());
    assert!(approved_request("other", manifest, payload, &proof).is_err());
    assert!(approved_request("job", b"RUN\nverify-handoff.ps1", payload, &proof).is_err());
    assert!(approved_request("job", b"REVIEW\nother.ps1", payload, &proof).is_err());
}

#[test]
fn controlled_worker() {
    if std::env::var_os("HANDOFF_TEST_STAGE").is_some() {
        let _ = run(&["--queued".into()]);
    }
}

// The parent process holds the source writer, checks stage ownership, or cancels
// the live claim. Only the test binary contains the synchronization barrier.
fn interrupt(case: &str) {
    let dir = std::env::temp_dir().join(format!("ReflexHandoff-{}", task_integrity::run_id()));
    let id = "20260101000000000-0123456789abcdef0123456789abcdef";
    for sub in [
        "data/bridge/running",
        "data/bridge/queue-requests",
        "data/private/handoff",
        "folder",
    ] {
        fs::create_dir_all(dir.join(sub)).unwrap();
    }
    let payload = dir.join("folder/example");
    let mut writer = OpenOptions::new()
        .write(true)
        .create_new(true)
        .share_mode(3)
        .open(&payload)
        .unwrap();
    writer.write_all(&[1; 131072]).unwrap();
    let mut writer = Some(writer);
    if case != "changed" {
        drop(writer.take())
    }
    let checklist = dir.join("checklist.json");
    let report = dir.join("report.json");
    fs::write(
        &checklist,
        json!({"schema":"reflexcore.handoff.checklist.v1","name":"Synthetic",
        "files":[{"path":"example","sha256":"0".repeat(64)}]})
        .to_string(),
    )
    .unwrap();
    let request = json!({
        "folder":dir.join("folder"),"checklist":checklist,"report":report,
        "checklist_sha256":format!("{:x}", Sha256::digest(fs::read(&checklist).unwrap()))
    })
    .to_string();
    fs::write(
        dir.join(format!("data/private/handoff/{id}.json")),
        &request,
    )
    .unwrap();
    let approval = Sha256::digest(format!(
        "reflexcore.handoff.approval.v1\n{id}\nRUN\n{request}"
    ));
    fs::write(
        dir.join(format!("data/bridge/running/{id}.job")),
        "RUN\nverify-handoff.ps1",
    )
    .unwrap();
    let stage = match case {
        "changed" => "sampled",
        "cancel_read" => "hashing",
        "pinned" | "collision" => "verified_stage",
        "cancel_published" | "readback_unavailable" => "published",
        _ => "staged",
    };
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "handoff::tests::controlled_worker"])
        .env("REFLEXCORE_QUEUE_MANIFEST", format!("{id}.job"))
        .env("REFLEXCORE_HANDOFF_APPROVAL", format!("{approval:x}"))
        .env("HANDOFF_TEST_STAGE", stage)
        .env(
            "HANDOFF_TEST_FAIL_READBACK",
            if case == "readback_unavailable" {
                "1"
            } else {
                "0"
            },
        )
        .current_dir(&dir)
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    while !dir.join("reached").exists() {
        assert!(
            child.try_wait().unwrap().is_none() && Instant::now() < deadline,
            "worker missed {stage}"
        );
        thread::sleep(Duration::from_millis(5));
    }
    let staged = dir.join(format!(".reflex-handoff-{id}.tmp"));
    if case == "terminated" {
        child.kill().unwrap();
        assert!(!child.wait().unwrap().success());
        assert!(!report.exists());
        let reader = scope::open_for_readback(&staged).unwrap();
        let before = bounded(reader, MAX_REPORT).unwrap();
        assert!(scope::StagedFile::create(staged.clone()).is_err());
        assert_eq!(fs::read(&staged).unwrap(), before);
        fs::remove_dir_all(dir).unwrap();
        return;
    }
    match case {
        "changed" => {
            writer.as_mut().unwrap().write_all(&[2; 16]).unwrap();
            drop(writer.take());
        }
        "cancel_read" | "cancel_publish" | "cancel_published" => fs::write(
            dir.join(format!("data/bridge/queue-requests/{id}.cancel")),
            "",
        )
        .unwrap(),
        "pinned" => {
            assert!(fs::write(&staged, b"{").is_err());
            assert!(fs::rename(&staged, dir.join("other.tmp")).is_err());
            assert!(fs::remove_file(&staged).is_err());
        }
        "readback_unavailable" => assert!(report.is_file()),
        "collision" => fs::write(&report, "existing").unwrap(),
        _ => unreachable!(),
    }
    fs::write(dir.join("resume"), "").unwrap();
    assert!(child.wait().unwrap().success());
    let receipt: serde_json::Value = serde_json::from_slice(
        &fs::read(dir.join(format!("data/bridge/running/{id}.receipt.json"))).unwrap(),
    )
    .unwrap();
    assert_eq!(receipt["run_id"], id);
    assert_eq!(receipt["metrics"]["model_calls"], 0);
    match case {
        "changed" => {
            assert_eq!(receipt["outcome"], "unverified");
            let r: Report = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
            assert_eq!(r.results[0].status, Status::Changed);
            assert_eq!(r.verdict, "Needs attention");
        }
        "collision" => {
            assert_eq!(receipt["outcome"], "failed");
            assert_eq!(fs::read(&report).unwrap(), b"existing");
        }
        "pinned" | "readback_unavailable" | "cancel_published" => {
            let r: Report = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
            assert_eq!(r.run_id, id);
            assert_eq!(r.results[0].status, Status::Mismatched);
            let (outcome, verification, reason) = match case {
                "pinned" => ("verified", "verified", "disk_readback"),
                "readback_unavailable" => ("unverified", "unknown", "effect_unknown"),
                _ => ("cancelled", "unknown", "cancelled_effect_unknown"),
            };
            assert_eq!(receipt["outcome"], outcome);
            assert_eq!(receipt["verification"], verification);
            assert_eq!(receipt["reason"], reason);
        }
        _ => {
            assert!(!report.exists());
            assert_eq!(
                receipt["reason"],
                if case.starts_with("cancel") {
                    "operator_cancelled"
                } else {
                    "verification_failed"
                }
            );
        }
    }
    assert!(!staged.exists());
    fs::remove_dir_all(dir).unwrap();
}
#[test]
fn changed_during_check() {
    interrupt("changed")
}
#[test]
fn cancelled_during_hash() {
    interrupt("cancel_read")
}
#[test]
fn cancelled_before_publish() {
    interrupt("cancel_publish")
}
#[test]
fn staged_file_stays_pinned_through_publication() {
    interrupt("pinned")
}
#[test]
fn cancellation_after_publication_leaves_report_and_unknown_receipt() {
    interrupt("cancel_published")
}
#[test]
fn published_report_without_verifier_is_unconfirmed() {
    interrupt("readback_unavailable")
}
#[test]
fn destination_race() {
    interrupt("collision")
}

#[test]
fn terminated_stage_cannot_be_adopted_as_new_output() {
    interrupt("terminated")
}

#[test]
fn long_report_keeps_its_identity_and_never_replaces_a_neighbor() {
    let dir = std::env::temp_dir().join(format!("ReflexHandoff-{}", task_integrity::run_id()));
    let parent = dir.join("a".repeat(90)).join("b".repeat(90));
    fs::create_dir_all(&parent).unwrap();
    let path = parent.join(format!("{}-📄.json", "r".repeat(80)));
    assert!(path.to_str().unwrap().encode_utf16().count() > 260);
    let temp = parent.join("stage.tmp");
    let mut stage = scope::StagedFile::create(temp.clone()).unwrap();
    stage.file.write_all(b"{}").unwrap();
    let identity = scope::file_identity(&stage.file).unwrap();
    stage.publish(&path).unwrap();
    drop(stage);
    assert!(!temp.exists());
    assert!(readback(&path, &identity, b"{}").is_ok());

    // A competing file may appear after we have written the stage.
    let mut later = scope::StagedFile::create(temp.clone()).unwrap();
    later.file.write_all(b"[]").unwrap();
    assert!(later.publish(&path).is_err());
    let other = parent.join("other");
    fs::create_dir(&other).unwrap();
    let redirected = other.join(path.file_name().unwrap());
    assert!(later.publish(&redirected).is_err());
    assert!(!redirected.exists());
    assert!(later
        .publish(&parent.join(format!("{}. ", "invalid".repeat(12))))
        .is_err());
    drop(later);
    assert!(!temp.exists());
    assert!(readback(&path, &identity, b"{}").is_ok());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn independent_readback_refuses_identical_bytes_on_another_object() {
    let dir = std::env::temp_dir().join(format!("ReflexHandoff-{}", task_integrity::run_id()));
    fs::create_dir(&dir).unwrap();
    let original = dir.join("original.json");
    let foreign = dir.join("foreign.json");
    fs::write(&original, b"{}").unwrap();
    fs::copy(&original, &foreign).unwrap();
    let file = scope::open_for_readback(&original).unwrap();
    let identity = scope::file_identity(&file).unwrap();
    assert!(readback(&original, &identity, b"{}").is_ok());
    assert!(matches!(
        readback(&foreign, &identity, b"{}"),
        Err(Fault::VerificationFailed)
    ));
    assert!(matches!(
        readback(&original, &identity, b"[]"),
        Err(Fault::VerificationFailed)
    ));
    drop(file);
    fs::remove_dir_all(dir).unwrap();
}
