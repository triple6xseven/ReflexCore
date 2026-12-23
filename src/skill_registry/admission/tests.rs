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
        runtime_compatibility: compatible_runtime().to_owned(),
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
fn runtime_key_is_shared_and_matches_the_uncached_contract() {
    let first = compatible_runtime();
    assert_eq!(first, compute_runtime_key());
    assert!(std::ptr::eq(first, compatible_runtime()));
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
