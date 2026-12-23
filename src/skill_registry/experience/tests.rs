use super::*;

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "ReflexExperience-{}",
            crate::task_integrity::run_id()
        ));
        fs::create_dir_all(root.join("data/private")).unwrap();
        Self(root)
    }

    fn path(&self) -> PathBuf {
        self.0.join(crate::agent::memory::DB)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        // Fixed suffixes inside the exclusive, random fixture root.
        let path = self.path();
        let _ = fs::remove_file(path.with_file_name("goal-memory-v1.sqlite3-journal"));
        let _ = fs::remove_file(&path);
        let _ = fs::remove_dir(self.0.join("data/private"));
        let _ = fs::remove_dir(self.0.join("data"));
        let _ = fs::remove_dir(&self.0);
    }
}

fn current() -> Identity {
    let (skill, binding) = super::super::current_binding().unwrap();
    let manifest = super::super::contract(skill, binding);
    let mut identity = Identity::current(
        "document-preview.saved-text",
        skill,
        binding,
        super::super::fingerprint(&manifest).unwrap(),
    )
    .unwrap();
    identity.environment = Some(Environment {
        profile: PROFILE.into(),
        windows: [10, 0, 22631],
        architecture: "x86_64".into(),
        storage: "system_volume_ntfs".into(),
    });
    identity
}

fn provenance(commit: &'static str) -> Provenance {
    Provenance {
        executable: "a".repeat(64),
        source_commit: Some(commit),
    }
}

fn begin(store: &mut Store, identity: &Identity) -> String {
    let run = crate::task_integrity::run_id();
    store
        .begin(
            &run,
            identity,
            &"b".repeat(64),
            &provenance("0123456789012345678901234567890123456789"),
        )
        .unwrap();
    run
}

#[test]
fn planner_cost_is_outside_the_experience_identity() {
    let (skill, binding) = super::super::current_binding().unwrap();
    let changed = super::super::Skill {
        cost: skill.cost + 23,
        ..*skill
    };
    let identity = |skill| {
        let contract = super::super::contract(skill, binding);
        Identity::current(
            "document-preview.saved-text",
            skill,
            binding,
            super::super::fingerprint(&contract).unwrap(),
        )
        .unwrap()
    };
    assert_eq!(identity(skill), identity(&changed));
}

#[test]
fn compatible_effects_require_exact_semantic_identity_and_known_environment() {
    let identity = current();
    assert_eq!(compare(&identity, &identity), Compatibility::Compatible);
    let mut changed = identity.clone();
    changed.verifier_version += 1;
    assert_eq!(
        compare(&changed, &identity),
        Compatibility::DifferentVerifier
    );
    changed = identity.clone();
    changed.adapter_version += 1;
    assert_eq!(
        compare(&changed, &identity),
        Compatibility::DifferentBinding
    );
    changed = identity.clone();
    changed.capability_contract_version += 1;
    assert_eq!(
        compare(&changed, &identity),
        Compatibility::DifferentBinding
    );
    changed = identity.clone();
    changed.implementation = "f".repeat(64);
    assert_eq!(
        compare(&changed, &identity),
        Compatibility::DifferentImplementation
    );
    changed = identity.clone();
    changed.environment.as_mut().unwrap().storage = "other_local_volume_ntfs".into();
    assert_eq!(
        compare(&changed, &identity),
        Compatibility::DifferentEnvironment
    );
    changed.environment = None;
    assert_eq!(
        compare(&changed, &identity),
        Compatibility::UnknownEnvironment
    );
    assert_eq!(
        compare(&changed, &changed),
        Compatibility::UnknownEnvironment
    );
}

#[test]
fn terminal_once_across_reopen_and_counts_ignore_provenance() {
    let root = Scratch::new();
    let path = root.path();
    let identity = current();
    let mut store = Store::open(&path, true).unwrap().unwrap();
    let run = begin(&mut store, &identity);
    store
        .finish_classified(&run, "completed", "verified_match", Some(12))
        .unwrap();
    drop(store);
    let mut next = Store::open(&path, true).unwrap().unwrap();
    assert!(next
        .begin(
            &run,
            &identity,
            &"c".repeat(64),
            &provenance("ffffffffffffffffffffffffffffffffffffffff")
        )
        .is_err());
    next.finish_classified(&run, "completed", "verified_match", Some(12))
        .unwrap();
    assert!(next
        .finish_classified(&run, "failed", "unknown", None)
        .is_err());
    assert!(next
        .finish_classified(&"0".repeat(56), "completed", "verified_match", Some(12))
        .is_err());
    let new_run = crate::task_integrity::run_id();
    next.begin(
        &new_run,
        &identity,
        &"d".repeat(64),
        &provenance("ffffffffffffffffffffffffffffffffffffffff"),
    )
    .unwrap();
    next.finish_classified(&new_run, "completed", "verified_match", Some(9))
        .unwrap();
    let report = next.inspect(&identity, true).unwrap();
    assert_eq!(report["compatible"]["verified_matches"], 2);
    assert_eq!(
        report["recent"][0]["source_commit"],
        "ffffffffffffffffffffffffffffffffffffffff"
    );
    let mut foreign = identity.clone();
    foreign.environment = None;
    let report = next.inspect(&foreign, true).unwrap();
    assert_eq!(report["compatible"]["sample_size"], 0);
    assert_eq!(report["history_only"], 2);
}

fn failure(fault: Fault) -> Result<Evidence<'static>> {
    Err(fault.into())
}

#[test]
fn cancellation_and_unknown_effect_never_count_as_success() {
    let root = Scratch::new();
    let mut store = Store::open(&root.path(), true).unwrap().unwrap();
    let identity = current();
    for fault in [
        Fault::CancelledUnknown,
        Fault::EffectUnknown,
        Fault::VerificationFailed,
    ] {
        let run = begin(&mut store, &identity);
        store.finish(&run, &failure(fault)).unwrap();
    }
    let interrupted = begin(&mut store, &identity);
    let next = begin(&mut store, &identity);
    assert!(store
        .finish_classified(&interrupted, "completed", "verified_match", Some(12))
        .is_err());
    assert!(store
        .finish_classified(&next, "completed", "unknown", None)
        .is_err());
    let report = store.inspect(&identity, true).unwrap();
    let counts = &report["compatible"];
    assert_eq!(counts["verified_matches"], 0);
    assert_eq!(counts["verified_mismatches"], 1);
    assert_eq!(counts["unknown_effects"], 3);
    assert_eq!(counts["cancelled"], 1);
    assert_eq!(counts["interrupted"], 1);
    assert_eq!(counts["pending"], 1);
}

#[test]
fn additive_schema_keeps_legacy_tables_and_rolls_back_on_interruption() {
    const CHILD: &str = "REFLEX_EXPERIENCE_TEST_CRASH_DB";
    if let Some(path) = std::env::var_os(CHILD) {
        let mut db = Connection::open(path).unwrap();
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .unwrap();
        tx.execute_batch(DDL).unwrap();
        tx.cache_flush().unwrap();
        std::process::exit(74);
    }
    let root = Scratch::new();
    let path = root.path();
    let db = Connection::open(&path).unwrap();
    db.execute_batch(
        "CREATE TABLE routes (legacy TEXT); INSERT INTO routes VALUES ('old unbound result');",
    )
    .unwrap();
    drop(db);
    let result = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact","skill_registry::admission::experience::tests::additive_schema_keeps_legacy_tables_and_rolls_back_on_interruption"])
        .env(CHILD, &path).output().unwrap();
    assert_eq!(result.status.code(), Some(74), "{:?}", result);
    let db = Connection::open(&path).unwrap();
    assert!(!Store::check_schema(&db).unwrap());
    assert_eq!(
        db.query_row("SELECT legacy FROM routes", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "old unbound result"
    );
    drop(db);
    let store = Store::open(&path, true).unwrap().unwrap();
    assert_eq!(
        store.inspect(&current(), true).unwrap()["compatible"]["sample_size"],
        0
    );
    assert_eq!(
        store
            .db
            .query_row("SELECT count(*) FROM routes", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
}

#[test]
fn abrupt_exit_during_terminal_commit_preserves_pending_and_rejects_replay() {
    const CHILD: &str = "REFLEX_EXPERIENCE_TEST_EXIT_DB";
    if let Some(path) = std::env::var_os(CHILD) {
        let mut store = Store::open(Path::new(&path), true).unwrap().unwrap();
        let run = begin(&mut store, &current());
        let tx = store
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .unwrap();
        tx.execute("UPDATE skill_experience_v1 SET execution='completed',effect='verified_match',readback_us=1 WHERE run=?1", [run]).unwrap();
        tx.cache_flush().unwrap();
        std::process::exit(75);
    }
    let root = Scratch::new();
    let path = root.path();
    let result = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact","skill_registry::admission::experience::tests::abrupt_exit_during_terminal_commit_preserves_pending_and_rejects_replay"])
        .env(CHILD, &path).output().unwrap();
    assert_eq!(result.status.code(), Some(75), "{:?}", result);
    let mut store = Store::open(&path, true).unwrap().unwrap();
    let identity = current();
    let report = store.inspect(&identity, true).unwrap();
    assert_eq!(report["compatible"]["pending"], 1);
    assert_eq!(report["compatible"]["verified_matches"], 0);
    let old = report["recent"][0]["run_id"].as_str().unwrap();
    assert_eq!(Store::interrupt_pending(&store.db).unwrap(), 1);
    assert_eq!(Store::interrupt_pending(&store.db).unwrap(), 0);
    assert!(store
        .finish_classified(old, "completed", "verified_match", Some(1))
        .is_err());
    assert_eq!(
        store.inspect(&identity, true).unwrap()["compatible"]["interrupted"],
        1
    );
}

#[test]
fn bundle_reads_one_bounded_history_for_all_scopes_and_refreshes_next_time() {
    use rusqlite::hooks::{AuthAction, AuthContext, Authorization};
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };

    let mut db = Connection::open_in_memory().unwrap();
    db.execute_batch(DDL).unwrap();
    let a = current();
    let mut b = a.clone();
    b.binding_id = "sdk.example.other".into();
    let put = |db: &Connection, run: usize, identity: &Identity| {
        db.execute(
            "INSERT INTO skill_experience_v1 VALUES (?1,?2,?3,?4,NULL,'completed','verified_match',7)",
            params![format!("{run:056x}"), serde_json::to_string(identity).unwrap(), "a".repeat(64), "b".repeat(64)],
        ).unwrap();
    };
    for run in 0..RETAIN {
        put(&db, run, &a);
    }
    let selects = Arc::new(AtomicUsize::new(0));
    let observed = Arc::clone(&selects);
    db.authorizer(Some(move |ctx: AuthContext<'_>| {
        if ctx.action == AuthAction::Select {
            observed.fetch_add(1, Ordering::SeqCst);
        }
        Authorization::Allow
    }))
    .unwrap();
    let all = [
        a.clone(),
        b.clone(),
        a.clone(),
        b.clone(),
        a.clone(),
        b.clone(),
        a.clone(),
        b.clone(),
    ];
    let first = inspect_rows(&db, &all, true).unwrap();
    assert_eq!(selects.load(Ordering::SeqCst), 1);
    assert_eq!(first.len(), all.len());
    for (i, report) in first.iter().enumerate() {
        let own = i % 2 == 0;
        assert_eq!(report["scope"]["binding_id"], all[i].binding_id);
        assert_eq!(
            report["compatible"]["verified_matches"],
            if own { RETAIN } else { 0 }
        );
        assert_eq!(report["history_only"], if own { 0 } else { RETAIN });
        let recent = report["recent"].as_array().unwrap();
        assert_eq!(recent.len(), 12);
        assert_eq!(recent[0]["run_id"], format!("{:056x}", RETAIN - 1));
        assert_eq!(
            recent[0]["compatibility"],
            if own {
                "compatible"
            } else {
                "different_binding"
            }
        );
    }
    put(&db, RETAIN, &b);
    let next = inspect_rows(&db, &all, false).unwrap();
    assert_eq!(selects.load(Ordering::SeqCst), 2);
    assert_eq!(next[0]["compatible"]["verified_matches"], RETAIN - 1);
    assert_eq!(next[1]["compatible"]["verified_matches"], 1);
    assert_eq!(next[1]["history_only"], RETAIN - 1);
    assert!(next
        .iter()
        .all(|report| report["recent"].as_array().unwrap().is_empty()));
}

#[test]
fn commit_during_bundle_read_is_visible_only_to_the_next_inspection() {
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    };
    let scratch = Scratch::new();
    let mut reader = Connection::open(scratch.path()).unwrap();
    reader.execute_batch("PRAGMA journal_mode=WAL;").unwrap();
    reader.execute_batch(DDL).unwrap();
    let writer = Connection::open(scratch.path()).unwrap();
    let a = current();
    let mut b = a.clone();
    b.binding_id = "sdk.example.other".into();
    let insert =
        "INSERT INTO skill_experience_v1 VALUES (?1,?2,?3,?4,NULL,'completed','verified_match',7)";
    for run in 0..64 {
        writer
            .execute(
                insert,
                params![
                    format!("{run:056x}"),
                    serde_json::to_string(&a).unwrap(),
                    "a".repeat(64),
                    "b".repeat(64)
                ],
            )
            .unwrap();
    }
    let committed = Arc::new(AtomicBool::new(false));
    let witness = committed.clone();
    let other = serde_json::to_string(&b).unwrap();
    let mut attempted = false;
    // The scan has stepped well into its 64 retained rows before this hook.
    reader
        .progress_handler(
            200,
            Some(move || {
                if !attempted {
                    attempted = true;
                    witness.store(
                        writer
                            .execute(
                                insert,
                                params![
                                    format!("{:056x}", 64),
                                    other,
                                    "a".repeat(64),
                                    "b".repeat(64)
                                ],
                            )
                            .is_ok(),
                        Ordering::SeqCst,
                    );
                }
                false
            }),
        )
        .unwrap();
    let scopes = [a, b];
    let during = inspect_rows(&reader, &scopes, true).unwrap();
    assert!(committed.load(Ordering::SeqCst));
    let after = inspect_rows(&reader, &scopes, true).unwrap();
    for (index, report) in during.iter().enumerate() {
        assert_eq!(report["recent"][0]["run_id"], format!("{:056x}", 63));
        assert_eq!(
            report["compatible"]["verified_matches"],
            if index == 0 { 64 } else { 0 }
        );
        assert_eq!(after[index]["recent"][0]["run_id"], format!("{:056x}", 64));
    }
    assert_eq!(after[1]["compatible"]["verified_matches"], 1);
}
