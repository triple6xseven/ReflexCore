#![cfg(windows)]
// The actual CLI, in a disposable directory. No window, actions or model needed.
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        // Parallel tests can see the same Windows clock tick. The counter
        // only disambiguates names; create_dir still requires a fresh root.
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "rc-goal-status-{}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn command(root: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_reflexcore"));
    cmd.arg("agent")
        .env("REFLEX_LEARNING_MODE", "off")
        .env_remove("REFLEXCORE_QUEUE_MANIFEST")
        .env_remove("REFLEXCORE_EDITOR_RUN")
        .current_dir(root);
    cmd
}
fn status(root: &Path, id: Option<&str>) -> Output {
    let mut cmd = command(root);
    cmd.arg("status");
    if let Some(id) = id {
        cmd.args(["--run-id", id]);
    }
    cmd.output().unwrap()
}
fn value(out: Output) -> Value {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn preparation_refusal_has_its_own_run_identity_without_granting_actions() {
    let root = Scratch::new();
    let preview = command(&root.0)
        .args(["run", "missing.json"])
        .output()
        .unwrap();
    assert!(!preview.status.success());
    assert!(!root.0.join("data").exists());
    let attempt = command(&root.0)
        .args(["run", "missing.json", "--execute"])
        .output()
        .unwrap();
    assert!(!attempt.status.success());
    let first = value(status(&root.0, None));
    let first_id = first["run_id"].as_str().unwrap();
    assert!(String::from_utf8(attempt.stdout)
        .unwrap()
        .contains(first_id));
    assert_eq!(first["phase"], "failed");
    assert_eq!(first["total_skills"], 0);
    assert_eq!(first["completed_skills"], 0);
    fs::write(
        root.0.join("goal.json"),
        serde_json::to_vec(&json!({"schema":"reflexcore.goal.v1",
        "name":"unreachable","initial_state":"a","goal_state":"c",
        "skills":[{"id":"only","from":"a","to":"b","flow":"demo"}]}))
        .unwrap(),
    )
    .unwrap();
    let task = "20261220000000000-eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee";
    let running = root.0.join("data/bridge/running");
    fs::create_dir_all(&running).unwrap();
    fs::write(running.join(format!("{task}.job")), b"fixture").unwrap();
    let failed = command(&root.0)
        .args(["run", "goal.json", "--execute"])
        .env("REFLEXCORE_QUEUE_MANIFEST", format!("{task}.job"))
        .output()
        .unwrap();
    assert!(!failed.status.success());
    let second = value(status(&root.0, None));
    assert_eq!(second["phase"], "failed");
    assert_ne!(second["run_id"], first["run_id"]);
    assert_eq!(value(status(&root.0, Some(first_id))), first);
    let receipt: Value =
        serde_json::from_slice(&fs::read(running.join(format!("{task}.receipt.json"))).unwrap())
            .unwrap();
    assert_eq!(receipt["run_id"], second["run_id"]);
    assert_ne!(receipt["verification"], "verified");
    // A non-existent claim must not create even a failure receipt in this directory.
    let stale = "20261220000000000-ffffffffffffffffffffffffffffffff";
    let refused = command(&root.0)
        .args(["run", "missing.json", "--execute"])
        .env("REFLEXCORE_QUEUE_MANIFEST", format!("{stale}.job"))
        .output()
        .unwrap();
    assert!(!refused.status.success() && !running.join(format!("{stale}.receipt.json")).exists());
}

#[test]
fn published_sequence_and_identity_survive_out_of_order_writes_and_bad_neighbors() {
    let root = Scratch::new();
    let dir = root.0.join("data/agent/events");
    fs::create_dir_all(&dir).unwrap();
    let old = "1".repeat(56);
    let new = "2".repeat(56);
    let write = |id: &str, seq: u32, phase: &str, done: u32| {
        let event = json!({"schema":"reflexcore.agent.event.v1","run_id":id,"phase":phase,
            "completed_skills":done,"total_skills":1,"elapsed_ms":123});
        let path = dir.join(format!("{id}-{seq:05}.json"));
        fs::write(&path, serde_json::to_vec(&event).unwrap()).unwrap();
        path
    };
    write(&new, 1, "failed", 0);
    write(&new, 0, "running", 0);
    write(&old, 0, "running", 0);
    let late = write(&old, 1, "verified", 1);
    fs::File::options()
        .write(true)
        .open(late)
        .unwrap()
        .set_times(
            fs::FileTimes::new()
                .set_modified(SystemTime::now() + std::time::Duration::from_secs(60)),
        )
        .unwrap();
    fs::write(dir.join("unrelated.json"), b"not a Goal event").unwrap();
    fs::write(dir.join(format!("{new}-00002.pending")), b"unpublished").unwrap();
    assert_eq!(value(status(&root.0, None))["phase"], "failed");
    assert_eq!(value(status(&root.0, Some(&old)))["phase"], "verified");
    assert!(!status(&root.0, Some(&"3".repeat(56))).status.success());
    assert!(!status(&root.0, Some("../unrelated")).status.success());
    let path = dir.join(format!("{new}-00001.json"));
    fs::write(
        &path,
        fs::read(dir.join(format!("{old}-00001.json"))).unwrap(),
    )
    .unwrap();
    assert!(
        !status(&root.0, None).status.success(),
        "foreign run identity was exposed"
    );
    fs::write(path, vec![b'X'; 2049]).unwrap();
    assert!(
        !status(&root.0, None).status.success(),
        "oversized newest fell back to old success"
    );
}

#[test]
fn guarded_state_alias_is_not_a_verifiable_transition() {
    let root = Scratch::new();
    let mut goal: Value =
        serde_json::from_str(include_str!("../examples/guarded_goal.json")).unwrap();
    let path = root.0.join("goal.json");
    fs::write(&path, serde_json::to_vec(&goal).unwrap()).unwrap();
    assert!(command(&root.0)
        .args(["plan", "goal.json"])
        .output()
        .unwrap()
        .status
        .success());
    goal["guard"]["states"]["prepared"] = goal["guard"]["states"]["empty"].clone();
    fs::write(&path, serde_json::to_vec(&goal).unwrap()).unwrap();
    let preview = command(&root.0)
        .args(["plan", "goal.json"])
        .output()
        .unwrap();
    assert!(!preview.status.success());
    assert!(String::from_utf8_lossy(&preview.stderr).contains("change its observable state"));
    assert!(!root.0.join("data").exists());
    let attempt = command(&root.0)
        .args(["run", "goal.json", "--execute"])
        .output()
        .unwrap();
    assert!(!attempt.status.success());
    let latest = value(status(&root.0, None));
    assert_eq!(latest["phase"], "failed");
    assert_eq!(latest["total_skills"], 0);
    assert_eq!(latest["completed_skills"], 0);
}

#[test]
fn zero_edge_attempt_starts_running_and_does_not_invent_proof() {
    let root = Scratch::new();
    let goal = json!({"schema":"reflexcore.goal.v1", "name":"at-start",
        "initial_state":"a","goal_state":"a","skills":[{"id":"other","from":"a","to":"b","flow":"demo"}]});
    fs::write(root.0.join("goal.json"), serde_json::to_vec(&goal).unwrap()).unwrap();
    let out = command(&root.0)
        .args(["run", "goal.json", "--execute"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    let terminal = value(status(&root.0, None));
    let id = terminal["run_id"].as_str().unwrap();
    assert_eq!(terminal["phase"], "unverified");
    // Simulate reading after the first publish but before the guard observation.
    let dir = root.0.join("data/agent/events");
    fs::remove_file(dir.join(format!("{id}-00001.json"))).unwrap();
    let initial = value(status(&root.0, Some(id)));
    assert_eq!(initial["phase"], "running");
    assert_eq!(initial["completed_skills"], 0);
    assert_eq!(initial["total_skills"], 0);
}

#[test]
fn goal_status_requires_a_consistent_contiguous_prefix() {
    let root = Scratch::new();
    let dir = root.0.join("data/agent/events");
    fs::create_dir_all(&dir).unwrap();
    let id = "4".repeat(56);
    let path = |seq: usize| dir.join(format!("{id}-{seq:05}.json"));
    let write = |seq: usize, phase: &str, done: usize, total: usize, elapsed: usize| {
        let event = json!({"schema":"reflexcore.agent.event.v1","run_id":id,"phase":phase,
            "completed_skills":done,"total_skills":total,"elapsed_ms":elapsed});
        fs::write(path(seq), serde_json::to_vec(&event).unwrap()).unwrap();
    };
    write(2, "verified", 2, 2, 20);
    assert!(
        !status(&root.0, Some(&id)).status.success(),
        "not one action has a published start"
    );
    write(0, "running", 0, 2, 0);
    assert!(
        !status(&root.0, None).status.success(),
        "missing progress was silently skipped"
    );
    write(1, "failed", 0, 2, 5);
    assert!(
        !status(&root.0, Some(&id)).status.success(),
        "terminal run was treated as if resumed"
    );
    write(1, "running", 1, 3, 10);
    assert!(
        !status(&root.0, None).status.success(),
        "pinned plan size changed"
    );
    write(1, "running", 1, 2, 25);
    assert!(
        !status(&root.0, Some(&id)).status.success(),
        "elapsed time moved backwards"
    );
    write(1, "running", 1, 2, 10);
    assert_eq!(value(status(&root.0, Some(&id)))["phase"], "verified");
    // All skills completed cannot be followed by a contradictory failure.
    write(3, "failed", 2, 2, 30);
    assert!(!status(&root.0, None).status.success());
}

#[test]
fn zero_edge_legacy_start_can_precede_a_verified_observation() {
    let root = Scratch::new();
    let dir = root.0.join("data/agent/events");
    fs::create_dir_all(&dir).unwrap();
    let id = "5".repeat(56);
    for (seq, phase) in [(0, "unverified"), (1, "verified")] {
        let event = json!({"schema":"reflexcore.agent.event.v1","run_id":id,"phase":phase,
            "completed_skills":0,"total_skills":0,"elapsed_ms":seq});
        fs::write(
            dir.join(format!("{id}-{seq:05}.json")),
            serde_json::to_vec(&event).unwrap(),
        )
        .unwrap();
    }
    assert_eq!(value(status(&root.0, Some(&id)))["phase"], "verified");
}
