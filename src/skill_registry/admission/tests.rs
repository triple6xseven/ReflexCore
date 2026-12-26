use super::*;

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let folder =
            std::env::temp_dir().join(format!("ReflexAdmission-{}", task_integrity::run_id()));
        fs::create_dir(&folder).unwrap();
        Self(folder)
    }

    fn path(&self) -> PathBuf {
        self.0.join(STORE)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let path = self.path();
        let _ = fs::remove_file(path.with_file_name("skill-admission.sqlite3-journal"));
        let _ = fs::remove_file(&path);
        let _ = fs::remove_dir(path.parent().unwrap());
        let _ = fs::remove_dir(&self.0);
    }
}

// Private test data exercises transaction and decision logic. The isolated
// Windows console acceptance produces its proposal using actual UIA probes.
fn proposal(prior: Option<String>) -> Pending {
    let (skill, binding) = current_binding().unwrap();
    let contract = contract(skill, binding);
    let ids = discovery::RunIds::new();
    Qualified(Proposal {
        binding_id: SLOT.into(),
        candidate_sha256: "b".repeat(64),
        contract_sha256: fingerprint(&contract).unwrap(),
        contract,
        runtime_compatibility: compatible_runtime().unwrap().into(),
        qualification_run: ids.run,
        matching: Trial {
            id: ids.matching,
            outcome: Outcome::Verified,
            readback_us: 1,
        },
        mismatching: Trial {
            id: ids.mismatching,
            outcome: Outcome::MismatchRejected,
            readback_us: 1,
        },
        qualification_us: 2,
    })
    .propose(prior)
    .unwrap()
}

fn approve(pending: &Pending) -> String {
    format!("approve {}", pending.seal)
}

#[test]
fn rejects_missing_modified_expired_or_foreign_approval() {
    let scratch = Scratch::new();
    let mut store = write_store(&scratch.path()).unwrap();
    assert!(store
        .decide(proposal(None), r#"{"outcome":"verified"}"#)
        .is_err());

    let mut pending = proposal(None);
    let answer = approve(&pending);
    pending.proposal.contract["verifier_version"] = 3.into();
    assert!(store.decide(pending, &answer).is_err());

    assert!(store
        .decide(proposal(None), &approve(&proposal(None)))
        .is_err());

    let mut pending = proposal(None);
    pending.opened -= REVIEW_PERIOD;
    let answer = approve(&pending);
    assert!(store.decide(pending, &answer).is_err());
    assert!(Store::existing(&store.conn).unwrap().is_none());
}

#[test]
fn admission_is_single_slot_and_reopens_after_both_decisions_and_revocation() {
    let scratch = Scratch::new();
    let path = scratch.path();
    let mut store = write_store(&path).unwrap();
    let pending = proposal(None);
    let reject = format!("reject {}", pending.seal);
    assert_eq!(store.decide(pending, &reject).unwrap().0, State::Rejected);
    let snapshot = Store::existing(&store.conn).unwrap().unwrap().0;

    let pending = proposal(Some(snapshot.clone()));
    let racing = proposal(Some(snapshot));
    let answer = approve(&pending);
    assert_eq!(store.decide(pending, &answer).unwrap().0, State::Admitted);
    let racing_answer = approve(&racing);
    assert!(store.decide(racing, &racing_answer).is_err());
    drop(store);
    assert_eq!(status(&path).unwrap()["state"], "admitted");

    let mut store = write_store(&path).unwrap();
    let (raw, entry) = active(&store).unwrap();
    let duplicate = proposal(Some(raw.clone()));
    let duplicate_answer = approve(&duplicate);
    assert!(store.decide(duplicate, &duplicate_answer).is_err());
    assert!(store.decide(proposal(Some(raw.clone())), &answer).is_err());
    let stale_run = task_integrity::run_id();
    let fresh_run = task_integrity::run_id();
    assert!(run_reuse(
        &mut store,
        &raw,
        &fresh_run,
        &reuse_confirmation(&entry, &stale_run)
    )
    .is_err());
    let revoke = format!("revoke {}", entry.proposal_fingerprint);
    revoke_binding(&mut store, &raw, &revoke).unwrap();
    assert!(revoke_binding(&mut store, &raw, &revoke).is_err());
    assert!(active(&store).is_err());
    drop(store);
    assert_eq!(status(&path).unwrap()["state"], "revoked");
}

#[test]
fn scoped_runtime_fingerprint_binds_effect_contract_not_catalog_text() {
    let (skill, binding) = current_binding().unwrap();
    let native = contract(skill, binding);
    let current = owned_saved_text_fingerprint(&native).unwrap();
    assert_eq!(current, compatible_runtime().unwrap());
    assert!(runtime_matches(&current, &native).unwrap());

    // A v1 record from a different catalog still goes stale: it cannot
    // adopt the new fingerprint just because the selected contract matches.
    let old_catalog = [
        include_bytes!("../../skill_registry.rs").as_slice(),
        b"// unrelated catalog edit",
    ]
    .concat();
    let legacy_other = runtime_fingerprint(LEGACY_COMPATIBILITY, &old_catalog);
    assert_ne!(legacy_other, legacy_runtime_fingerprint());
    assert!(!runtime_matches(&legacy_other, &native).unwrap());

    let mut changed = native.clone();
    changed["verifier_version"] = 2.into();
    assert!(!runtime_matches(&current, &changed).unwrap());
    changed = native.clone();
    changed["binding"]["adapter_version"] = 2.into();
    assert!(!runtime_matches(&current, &changed).unwrap());
}

#[test]
fn exact_legacy_admission_remains_readable_without_upgrading_its_approval() {
    let scratch = Scratch::new();
    let path = scratch.path();
    let mut store = write_store(&path).unwrap();
    let mut pending = proposal(None);
    pending.proposal.runtime_compatibility = legacy_runtime_fingerprint().into();
    pending.seal = fingerprint(&pending.proposal).unwrap();
    let answer = approve(&pending);
    assert_eq!(store.decide(pending, &answer).unwrap().0, State::Admitted);
    let (raw, entry) = active(&store).unwrap();
    assert!(entry.current().unwrap());

    // Inspection does not reseal or rewrite the stored terminal decision.
    assert_eq!(status(&path).unwrap()["state"], "admitted");
    assert_eq!(active(&store).unwrap().0, raw);
}

#[test]
fn incompatible_versions_and_corrupt_registry_fail_closed() {
    let scratch = Scratch::new();
    let path = scratch.path();
    let mut store = write_store(&path).unwrap();
    let pending = proposal(None);
    let answer = approve(&pending);
    store.decide(pending, &answer).unwrap();
    let (_, mut historic) = active(&store).unwrap();
    let original_compatibility = historic.proposal.runtime_compatibility.clone();
    historic.proposal.runtime_compatibility = "0".repeat(64);
    historic.proposal_fingerprint = fingerprint(&historic.proposal).unwrap();
    Store::save(&store.conn, &historic).unwrap();
    assert_eq!(status(&path).unwrap()["state"], "stale");
    historic.proposal.runtime_compatibility = original_compatibility;
    historic.proposal.contract["binding"]["adapter"] = "notepad".into();
    historic.proposal.contract["verifier_version"] = 2.into();
    historic.proposal.contract_sha256 = fingerprint(&historic.proposal.contract).unwrap();
    historic.proposal_fingerprint = fingerprint(&historic.proposal).unwrap();
    Store::save(&store.conn, &historic).unwrap();
    assert_eq!(status(&path).unwrap()["state"], "incompatible");
    let raw = active(&store).unwrap().0;
    let run = task_integrity::run_id();
    assert!(run_reuse(&mut store, &raw, &run, &reuse_confirmation(&historic, &run)).is_err());

    store
        .conn
        .execute("UPDATE admission SET record=?1", ["{}"])
        .unwrap();
    assert!(status(&path).is_err());
    store.conn.pragma_update(None, "user_version", 2).unwrap();
    drop(store);
    assert!(write_store(&path).is_err());
}

#[test]
fn process_exit_during_persistence_rolls_back_on_reopen() {
    const CHILD: &str = "REFLEX_ADMISSION_TEST_CRASH_DATABASE";
    if let Some(path) = std::env::var_os(CHILD) {
        let mut store = write_store(Path::new(&path)).unwrap();
        let txn = store
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .unwrap();
        let pending = proposal(None);
        let entry = Entry {
            state: State::Admitted,
            proposal_fingerprint: pending.seal,
            proposal: pending.proposal,
            decision: Decision::Approved,
            revocation: None,
        };
        Store::save(&txn, &entry).unwrap();
        txn.cache_flush().unwrap();
        std::process::exit(73);
    }
    let scratch = Scratch::new();
    let path = scratch.path();
    let mut store = write_store(&path).unwrap();
    let pending = proposal(None);
    let answer = format!("reject {}", pending.seal);
    store.decide(pending, &answer).unwrap();
    let prior = Store::existing(&store.conn).unwrap().unwrap().0;
    drop(store);
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "skill_registry::admission::tests::process_exit_during_persistence_rolls_back_on_reopen"])
        .env(CHILD, &path).output().unwrap();
    assert_eq!(
        child.status.code(),
        Some(73),
        "{}",
        String::from_utf8_lossy(&child.stdout)
    );
    let store = write_store(&path).unwrap();
    let record = Store::existing(&store.conn).unwrap().unwrap();
    assert_eq!(record.0, prior);
    assert_eq!(record.1.state, State::Rejected);
}

#[test]
fn compiled_keys_are_shared_without_caching_user_data_or_changing_fingerprints() {
    let (skill, binding) = current_binding().unwrap();
    let native = contract(skill, binding);
    assert_eq!(
        compatible_runtime().unwrap(),
        owned_saved_text_fingerprint(&native).unwrap()
    );
    assert!(std::ptr::eq(
        compatible_runtime().unwrap(),
        compatible_runtime().unwrap()
    ));
    assert_eq!(
        legacy_runtime_fingerprint(),
        runtime_fingerprint(
            LEGACY_COMPATIBILITY,
            include_bytes!("../../skill_registry.rs")
        )
    );
    assert!(std::ptr::eq(
        legacy_runtime_fingerprint(),
        legacy_runtime_fingerprint()
    ));
    let mut different = native.clone();
    different["scope"] = "different".into();
    assert!(!runtime_matches(legacy_runtime_fingerprint(), &different).unwrap());
}

// Build declarations from the same manifest used by the SDK tests. These
// approvals are synthetic; no UI effect or arbitrary manifest is executed.
fn sdk_pending(index: usize, prior: Option<String>) -> Pending {
    let source: Value =
        serde_json::from_slice(include_bytes!("../../../examples/skill-sdk.json")).unwrap();
    let mut package = source["packages"][0].clone();
    package["id"] = format!("examples.pkg{index}").into();
    package["skill"]["id"] = format!("examples.skill{index}").into();
    let id = format!("sdk.examples.skill{index}");
    let implementation = format!(
        "{:x}",
        Sha256::digest(normalize_lines(include_bytes!("../sdk/effect.rs")))
    );
    let mut p = proposal(prior.clone()).proposal;
    p.binding_id = id;
    p.contract = json!({
        "package":package,
        "dependencies":[],
        "native_contract":p.contract,
        "effect_implementation":implementation
    });
    p.contract_sha256 = fingerprint(&p.contract).unwrap();
    p.runtime_compatibility = fingerprint(&(
        compatible_runtime().unwrap(),
        "reflexcore.sdk.owned-saved-text.v1",
        implementation,
    ))
    .unwrap();
    Qualified(p).propose(prior).unwrap()
}

#[test]
fn sdk_decision_and_revocation_read_one_complete_registry_each() {
    use rusqlite::hooks::{AuthAction, AuthContext, Authorization};
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };

    let scratch = Scratch::new();
    let mut store = write_store(&scratch.path()).unwrap();
    for i in 0..sdk::MAX_ADMISSIONS - 1 {
        let p = sdk_pending(i, None);
        let answer = approve(&p);
        assert_eq!(store.decide(p, &answer).unwrap().0, State::Admitted);
    }
    let count = Arc::new(AtomicUsize::new(0));
    let seen = count.clone();
    store
        .conn
        .authorizer(Some(move |ctx: AuthContext<'_>| {
            if ctx.action == AuthAction::Select {
                seen.fetch_add(1, Ordering::SeqCst);
            }
            Authorization::Allow
        }))
        .unwrap();

    let p = sdk_pending(sdk::MAX_ADMISSIONS - 1, None);
    let key = p.proposal.binding_id.clone();
    let answer = approve(&p);
    assert_eq!(store.decide(p, &answer).unwrap().0, State::Admitted);
    assert_eq!(count.swap(0, Ordering::SeqCst), 2);
    let (prior, row) = Store::existing_for(&store.conn, &key).unwrap().unwrap();
    let answer = format!("revoke {}", row.proposal_fingerprint);
    let _ = count.swap(0, Ordering::SeqCst);
    revoke_for(&mut store, &key, &prior, &answer).unwrap();
    assert_eq!(count.swap(0, Ordering::SeqCst), 2);
    let (_, revoked) = Store::existing_for(&store.conn, &key).unwrap().unwrap();
    assert_eq!(revoked.state, State::Revoked);

    // All slots, including revoked ones, retain their owner identity/cap.
    let p = sdk_pending(sdk::MAX_ADMISSIONS, None);
    let answer = approve(&p);
    assert!(store.decide(p, &answer).is_err());
    let p = sdk_pending(sdk::MAX_ADMISSIONS - 1, Some(prior));
    let answer = approve(&p);
    assert!(store.decide(p, &answer).is_err(), "stale raw approval");

    // Corruption of an unrelated row still blocks any decision under this lock.
    let (fresh, _) = Store::existing_for(&store.conn, &key).unwrap().unwrap();
    store
        .conn
        .execute(
            "UPDATE sdk_admission_v1 SET record='{}' WHERE binding_id='sdk.examples.skill0'",
            [],
        )
        .unwrap();
    let p = sdk_pending(sdk::MAX_ADMISSIONS - 1, Some(fresh));
    let answer = approve(&p);
    assert!(store.decide(p, &answer).is_err());
    let unchanged: String = store
        .conn
        .query_row(
            "SELECT record FROM sdk_admission_v1 WHERE binding_id=?1",
            [&key],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Entry>(&unchanged).unwrap().state,
        State::Revoked
    );
}

#[test]
fn sdk_schema_and_rows_share_snapshot_even_when_writer_commits_between_queries() {
    use rusqlite::hooks::{AuthAction, AuthContext, Authorization};
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };
    let scratch = Scratch::new();
    let mut store = write_store(&scratch.path()).unwrap();
    store
        .conn
        .execute_batch("PRAGMA journal_mode=WAL;")
        .unwrap();
    let p = sdk_pending(0, None);
    let key = p.proposal.binding_id.clone();
    let answer = approve(&p);
    assert_eq!(store.decide(p, &answer).unwrap().0, State::Admitted);
    let (prior, mut entry) = Store::existing_for(&store.conn, &key).unwrap().unwrap();
    entry.state = State::Revoked;
    entry.revocation = Some(task_integrity::run_id());
    let payload = serde_json::to_string(&entry).unwrap();

    let mut reader = Connection::open(scratch.path()).unwrap();
    let writer = Connection::open(scratch.path()).unwrap();
    let count = Arc::new(AtomicUsize::new(0));
    let select_count = count.clone();
    let updated = Arc::new(AtomicUsize::new(0));
    let writes = updated.clone();
    reader
        .authorizer(Some(move |ctx: AuthContext<'_>| {
            if ctx.action == AuthAction::Select && select_count.fetch_add(1, Ordering::SeqCst) == 1
            {
                writes.store(
                    writer
                        .execute("UPDATE sdk_admission_v1 SET record=?1", [&payload])
                        .unwrap_or_default(),
                    Ordering::SeqCst,
                );
            }
            Authorization::Allow
        }))
        .unwrap();
    let snapshot = Store::sdk_entries(&reader).unwrap();
    assert_eq!(count.load(Ordering::SeqCst), 2);
    assert_eq!(updated.load(Ordering::SeqCst), 1);
    assert_eq!(snapshot[&key].raw, prior);
    assert_eq!(snapshot[&key].entry.state, State::Admitted);
    assert_eq!(
        Store::sdk_entries(&reader).unwrap()[&key].entry.state,
        State::Revoked
    );
}
