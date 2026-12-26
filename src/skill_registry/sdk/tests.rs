use super::super::{Decision, Outcome, Proposal, Qualified, Trial};
use super::*;
use std::{fs, path::PathBuf};

const EXAMPLES: &[u8] = include_bytes!("../../../examples/skill-sdk.json");
const PREVIEW: &str = "examples.document-preview";
const REGRESSION: &str = "examples.document-regression";

fn fixture() -> Value {
    serde_json::from_slice(EXAMPLES).unwrap()
}

fn from_value(value: &Value) -> Result<BTreeMap<String, Resolved>> {
    Ok(parse(&serde_json::to_vec(value)?)?
        .into_iter()
        .map(|(id, p)| (id, p.contract))
        .collect())
}

fn retained_status(entry: &Entry, expected: &Resolved) -> Result<State> {
    state(entry, &expected.digest()?, || entry.current())
}

// The public JSON Schema is a file-shape projection, not permission to
// execute. Pin its representable native constants to the actual catalog
// and effect profiles. Dependencies, trust and live admission still need
// the runtime validator. Keep this in the separate test source so adding
// a check does not change the hashed admission implementation inputs.
#[test]
fn public_sdk_schema_tracks_native_registry_and_effect_profiles() {
    let schema: Value = serde_json::from_str(include_str!("../../../docs/skill-sdk.schema.json"))
        .unwrap();
    let defs = &schema["$defs"];
    assert_eq!(schema["properties"]["schema"]["const"], SCHEMA);
    assert_eq!(schema["properties"]["packages"]["maxItems"], MAX_PACKAGES);
    assert_eq!(defs["package"]["properties"]["runtime_contract"]["const"], ABI);
    assert_eq!(
        defs["package"]["properties"]["dependencies"]["maxItems"],
        MAX_DIRECT_DEPENDENCIES
    );
    let (skill, binding) = current_binding().unwrap();
    let catalog = skill.catalog_entry();
    let fields = &defs["skill"]["properties"];
    assert_eq!(
        fields["operation"]["const"],
        json!({"id": catalog["id"], "version": catalog["version"]})
    );
    assert_eq!(fields["inputs"]["const"], catalog["inputs"]);
    assert_eq!(fields["capabilities"]["const"], catalog["requires"]);
    assert_eq!(
        fields["verifier"]["const"],
        json!({"id": catalog["verifier"], "version": saved_text::VERIFIER_VERSION})
    );
    let bound = serde_json::to_value(binding).unwrap();
    assert_eq!(
        fields["binding"]["const"],
        json!({
            "adapter": bound["adapter"],
            "adapter_version": bound["adapter_version"],
            "contract_version": bound["contract_version"],
            "backend": bound["backend"],
        })
    );
    assert_eq!(
        fields["restrictions"]["properties"]["max_artifact_bytes"]["const"],
        catalog["max_bytes"]
    );

    let declared_profiles = fields["expected_effect"]["enum"].as_array().unwrap();
    let declared_outputs = fields["outputs"]["enum"].as_array().unwrap();
    let declared_trials = fields["restrictions"]["properties"]["trials_per_run"]["enum"]
        .as_array().unwrap();
    assert_eq!((declared_profiles.len(), declared_outputs.len(), declared_trials.len()), (2, 2, 2));
    for (profile, branch) in [
        (Profile::VerifiedMatch, "then"),
        (Profile::VerifiedMatchWithNegativeControl, "else"),
    ] {
        let condition = serde_json::to_value(profile).unwrap();
        let outputs = json!(profile.outputs());
        let trials = json!(profile.trials());
        assert!(declared_profiles.contains(&condition));
        assert!(declared_outputs.contains(&outputs));
        assert!(declared_trials.contains(&trials));
        let rule = &defs["skill"][branch]["properties"];
        assert_eq!(rule["outputs"]["const"], outputs);
        assert_eq!(rule["restrictions"]["properties"]["trials_per_run"]["const"], trials);
    }
    assert_eq!(
        defs["skill"]["if"]["properties"]["expected_effect"]["const"],
        serde_json::to_value(Profile::VerifiedMatch).unwrap()
    );

    let id_limit = defs["identity"]["maxLength"].as_u64().unwrap() as usize;
    assert!((3..=128).contains(&id_limit));
    assert!(identity(&format!("a.{}", "b".repeat(id_limit - 2))));
    assert!(!identity(&format!("a.{}", "b".repeat(id_limit - 1))));
    assert_eq!(defs["version"]["minimum"], 1);
    assert_eq!(defs["version"]["maximum"], u32::MAX);

    // The existing validates_both_profiles_and_pins_transitive_dependencies
    // test independently checks the parser and graph on these same examples.
    let examples = fixture();
    for package in examples["packages"].as_array().unwrap() {
        let declared = &package["skill"];
        assert_eq!(declared["preconditions"], fields["preconditions"]["const"]);
        for key in ["owned_fixture_only", "nonactivating"] {
            assert_eq!(declared["restrictions"][key], fields["restrictions"]["properties"][key]["const"]);
        }
    }
}

#[test]
fn catalog_status_keeps_revocation_distinct_from_runtime_compatibility() {
    for recorded in [State::Admitted, State::Rejected, State::Revoked] {
        assert_eq!(runtime_state(recorded, true), recorded);
        let expected = if recorded == State::Revoked {
            State::Revoked
        } else {
            State::Stale
        };
        assert_eq!(runtime_state(recorded, false), expected);
    }
}

#[test]
fn validates_both_profiles_and_pins_transitive_dependencies() {
    let mut sample = fixture();
    let previous = from_value(&sample).unwrap();
    assert_eq!(
        previous[PREVIEW].package.skill.expected_effect,
        Profile::VerifiedMatch
    );
    assert_eq!(
        previous[REGRESSION].package.skill.expected_effect,
        Profile::VerifiedMatchWithNegativeControl
    );
    assert_eq!(
        previous[REGRESSION].dependencies[0].contract_sha256,
        previous[PREVIEW].digest().unwrap()
    );
    sample["packages"][0]["skill"]["version"] = 2.into();
    let later = from_value(&sample).unwrap();
    assert_ne!(
        later[REGRESSION].digest().unwrap(),
        previous[REGRESSION].digest().unwrap()
    );

    sample["packages"].as_array_mut().unwrap().reverse();
    assert_eq!(from_value(&sample).unwrap(), later);
}

#[test]
fn rejects_invalid_untrusted_or_excessive_packages() {
    let sample = fixture();
    assert!(parse(&vec![b' '; MAX_BYTES + 1]).is_err());
    assert!(parse(
        br#"{"schema":"reflexcore.skill-package-bundle.v1","schema":"other","packages":[]}"#
    )
    .is_err());
    for (field, wrong) in [
        ("verifier", json!({"id":"foreign","version":1})),
        (
            "binding",
            json!({"adapter":"notepad","adapter_version":1,"contract_version":1,"backend":"owned_foreground_editor"}),
        ),
        ("capabilities", json!(["reopen_disk"])),
        (
            "capabilities",
            json!(["owned_artifact", "reopen_disk", "observe_motion"]),
        ),
        (
            "restrictions",
            json!({"owned_fixture_only":true,"nonactivating":true,"trials_per_run":3,"max_artifact_bytes":4096}),
        ),
        (
            "restrictions",
            json!({"owned_fixture_only":true,"nonactivating":true,"trials_per_run":1,"max_artifact_bytes":4097}),
        ),
        ("preconditions", json!(["foreground_application"])),
        ("script", json!("unsupported")),
    ] {
        let mut bad = sample.clone();
        bad["packages"][0]["skill"][field] = wrong;
        assert!(from_value(&bad).is_err(), "{field}");
    }
    for field in ["verifier", "capabilities"] {
        let mut bad = sample.clone();
        bad["packages"][0]["skill"]
            .as_object_mut()
            .unwrap()
            .remove(field);
        assert!(from_value(&bad).is_err(), "{field}");
    }
    let mut version = sample;
    version["schema"] = "reflexcore.skill-package-bundle.v2".into();
    assert!(from_value(&version).is_err());
}

#[test]
fn rejects_duplicate_ids_and_unresolved_or_cyclic_graphs() {
    let mut duplicate = fixture();
    duplicate["packages"][1]["id"] = duplicate["packages"][0]["id"].clone();
    assert!(from_value(&duplicate).is_err());
    let mut duplicate = fixture();
    duplicate["packages"][1]["skill"]["id"] = duplicate["packages"][0]["skill"]["id"].clone();
    assert!(from_value(&duplicate).is_err());

    let mut missing = fixture();
    missing["packages"][1]["dependencies"][0]["id"] = "examples.unknown".into();
    assert!(from_value(&missing).is_err());
    let mut wrong = fixture();
    wrong["packages"][1]["dependencies"][0]["version"] = 2.into();
    assert!(from_value(&wrong).is_err());
    let mut cycle = fixture();
    cycle["packages"][0]["dependencies"] = json!([{"id":REGRESSION,"version":1}]);
    assert!(from_value(&cycle).is_err());
}

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!("ReflexSdkTest-{}", task_integrity::run_id()));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
    fn path(&self) -> PathBuf {
        self.0.join(super::super::STORE)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

// Synthetic evidence for transaction tests only. The Windows acceptance
// creates both live trials in the runtime before approving a package.
fn fixture_proof() -> Qualified {
    let (skill, binding) = current_binding().unwrap();
    let contract = contract(skill, binding);
    let trial = |outcome| Trial {
        id: task_integrity::run_id(),
        outcome,
        readback_us: 1,
    };
    Qualified(Proposal {
        binding_id: super::super::SLOT.into(),
        candidate_sha256: "a".repeat(64),
        contract_sha256: fingerprint(&contract).unwrap(),
        contract,
        runtime_compatibility: super::super::compatible_runtime().unwrap().into(),
        qualification_run: task_integrity::run_id(),
        matching: trial(Outcome::Verified),
        mismatching: trial(Outcome::MismatchRejected),
        qualification_us: 2,
    })
}

fn pending(resolved: &Resolved, prior: Option<String>) -> super::super::Pending {
    fixture_proof()
        .into_sdk(&resolved.key(), resolved)
        .unwrap()
        .propose(prior)
        .unwrap()
}

#[test]
fn admission_rejects_substitution_preserves_legacy_and_retains_revocation() {
    let scratch = Scratch::new();
    let path = scratch.path();
    let packages = parse(EXAMPLES).unwrap();
    let a = &packages[PREVIEW].contract;
    let b = &packages[REGRESSION].contract;
    let mut store = write_store(&path).unwrap();
    assert!(!Store::sdk_table(&store.conn).unwrap());
    let legacy = fixture_proof().propose(None).unwrap();
    let legacy_answer = format!("reject {}", legacy.seal);
    store.decide(legacy, &legacy_answer).unwrap();
    let snapshot = Store::existing(&store.conn).unwrap().unwrap().0;
    let approved = pending(a, None);
    let approve = format!("approve {}", approved.seal);
    assert!(store.decide(pending(b, None), &approve).is_err());
    assert_eq!(store.decide(approved, &approve).unwrap().0, State::Admitted);
    assert!(store.decide(pending(a, None), &approve).is_err());
    let duplicate = pending(a, None);
    let duplicate_answer = format!("approve {}", duplicate.seal);
    assert!(store.decide(duplicate, &duplicate_answer).is_err());
    let mut altered = a.clone();
    altered.package.id = "examples.other".into();
    let (raw, entry) = Store::existing_for(&store.conn, &a.key()).unwrap().unwrap();
    assert_eq!(
        retained_status(&entry, &altered).unwrap(),
        State::Incompatible
    );
    let answer = format!("revoke {}", entry.proposal_fingerprint);
    super::super::revoke_for(&mut store, &a.key(), &raw, &answer).unwrap();
    let changed_owner = pending(
        &altered,
        Some(
            Store::existing_for(&store.conn, &a.key())
                .unwrap()
                .unwrap()
                .0,
        ),
    );
    let altered_answer = format!("approve {}", changed_owner.seal);
    assert!(store.decide(changed_owner, &altered_answer).is_err());
    assert_eq!(Store::existing(&store.conn).unwrap().unwrap().0, snapshot);
    drop(store);
    let reopened = Store::open(&path, false).unwrap().unwrap();
    let entry = Store::existing_for(&reopened.conn, &a.key())
        .unwrap()
        .unwrap()
        .1;
    assert_eq!(retained_status(&entry, a).unwrap(), State::Revoked);
    drop(reopened);
    let mut downgrade = write_store(&path).unwrap();
    let txn = downgrade.conn.transaction().unwrap();
    txn.execute_batch("DROP TABLE sdk_admission_v1").unwrap();
    txn.commit().unwrap();
    assert!(!Store::sdk_table(&downgrade.conn).unwrap());
    assert_eq!(
        Store::existing(&downgrade.conn).unwrap().unwrap().0,
        snapshot
    );
}

#[test]
fn bundle_reports_share_one_admission_scan_and_refresh_on_next_inspection() {
    use rusqlite::hooks::{AuthAction, AuthContext, Authorization};
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };
    let scratch = Scratch::new();
    let path = scratch.path();
    let mut packages = parse(EXAMPLES).unwrap();
    let inspect = |bundle: &Packages, store: Option<&Store>| -> Result<Vec<Value>> {
        let snapshot = AdmissionSnapshot::read(store.map(|s| &s.conn))?;
        inspect_bundle(bundle, &snapshot, |_, _| Ok(Vec::new()))
    };
    let mut store = write_store(&path).unwrap();
    // A missing database or an existing legacy database without the SDK table
    // must not synthesize decisions.
    for source in [None, Some(&store)] {
        let reports = inspect(&packages, source).unwrap();
        assert_eq!(reports.len(), 2);
        assert!(reports
            .iter()
            .all(|r| r["state"] == "validated" && r["record"].is_null()));
    }
    for package in packages.values() {
        let proposal = pending(&package.contract, None);
        let approve = format!("approve {}", proposal.seal);
        store.decide(proposal, &approve).unwrap();
    }
    let mut reader = Store::open(&path, false).unwrap().unwrap();
    let selects = Arc::new(AtomicUsize::new(0));
    let observed = selects.clone();
    reader
        .conn
        .authorizer(Some(move |ctx: AuthContext<'_>| {
            if ctx.action == AuthAction::Select {
                observed.fetch_add(1, Ordering::SeqCst);
            }
            Authorization::Allow
        }))
        .unwrap();

    let reports = inspect(&packages, Some(&reader)).unwrap();
    // One schema check, one bounded data SELECT; never one pair per package.
    assert_eq!(selects.swap(0, Ordering::SeqCst), 2);
    for (row, package) in reports.iter().zip(packages.values()) {
        assert_eq!(row["binding_id"], package.contract.key());
        assert_eq!(row["state"], "admitted");
        assert_eq!(row["record"]["state"], "admitted");
    }
    let key = packages[REGRESSION].contract.key();
    let (raw, entry) = Store::existing_for(&store.conn, &key).unwrap().unwrap();
    let answer = format!("revoke {}", entry.proposal_fingerprint);
    super::super::revoke_for(&mut store, &key, &raw, &answer).unwrap();
    let fresh = inspect(&packages, Some(&reader)).unwrap();
    assert_eq!(selects.load(Ordering::SeqCst), 2);
    assert_eq!(fresh[0], reports[0]);
    assert_eq!(fresh[1]["state"], "revoked");
    assert_eq!(fresh[1]["record"]["state"], "revoked");
    assert_eq!(reports[1]["state"], "admitted");

    // An invalid *other* row invalidates the whole registry, even for a
    // manifest that only requests the intact package.
    store
        .conn
        .execute(
            "UPDATE sdk_admission_v1 SET record='{}' WHERE binding_id=?1",
            [&key],
        )
        .unwrap();
    packages.retain(|name, _| name == PREVIEW);
    assert!(inspect(&packages, Some(&reader)).is_err());
}

#[test]
fn sdk_v1_runtime_compatibility_requires_the_exact_legacy_fingerprint() {
    let scratch = Scratch::new();
    let mut store = write_store(&scratch.path()).unwrap();
    let packages = parse(EXAMPLES).unwrap();
    let original = &packages[PREVIEW].contract;
    let mut pending = pending(original, None);
    let legacy = runtime_key_for(super::super::legacy_runtime_fingerprint()).unwrap();
    assert_ne!(pending.proposal.runtime_compatibility, legacy);
    pending.proposal.runtime_compatibility = legacy;
    pending.seal = fingerprint(&pending.proposal).unwrap();
    let approve = format!("approve {}", pending.seal);
    assert_eq!(store.decide(pending, &approve).unwrap().0, State::Admitted);
    let (raw, mut entry) = Store::existing_for(&store.conn, &original.key())
        .unwrap()
        .unwrap();
    assert_eq!(retained_status(&entry, original).unwrap(), State::Admitted);
    assert_eq!(
        Store::existing_for(&store.conn, &original.key())
            .unwrap()
            .unwrap()
            .0,
        raw
    );

    // Registry edits do not skip the SDK's exact resolved contract check.
    let mut changed = original.clone();
    changed.package.version += 1;
    assert_eq!(
        retained_status(&entry, &changed).unwrap(),
        State::Incompatible
    );

    entry.proposal.runtime_compatibility = runtime_key_for(&"0".repeat(64)).unwrap();
    entry.proposal_fingerprint = fingerprint(&entry.proposal).unwrap();
    assert_eq!(retained_status(&entry, original).unwrap(), State::Stale);
}

#[test]
fn process_exit_during_sdk_table_creation_rolls_back() {
    const CHILD: &str = "REFLEX_SDK_TEST_CRASH_DATABASE";
    if let Some(path) = std::env::var_os(CHILD) {
        let resolved = &parse(EXAMPLES).unwrap()[PREVIEW].contract;
        let pending = pending(resolved, None);
        let mut store = write_store(Path::new(&path)).unwrap();
        let txn = store
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .unwrap();
        Store::save(
            &txn,
            &Entry {
                state: State::Admitted,
                proposal_fingerprint: pending.seal,
                proposal: pending.proposal,
                decision: Decision::Approved,
                revocation: None,
            },
        )
        .unwrap();
        txn.cache_flush().unwrap();
        std::process::exit(74);
    }
    let scratch = Scratch::new();
    let path = scratch.path();
    drop(write_store(&path).unwrap());
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "skill_registry::admission::sdk::tests::process_exit_during_sdk_table_creation_rolls_back"])
        .env(CHILD, &path).output().unwrap();
    assert_eq!(
        child.status.code(),
        Some(74),
        "{}",
        String::from_utf8_lossy(&child.stdout)
    );
    let recovered = write_store(&path).unwrap();
    assert!(!Store::sdk_table(&recovered.conn).unwrap());
}

#[test]
fn bundle_inspection_reads_the_entire_registry_once_and_never_uses_a_stale_snapshot() {
    use rusqlite::hooks::{AuthAction, AuthContext, Authorization};
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };

    let mut sample = fixture();
    let mut template = sample["packages"][0].clone();
    template["dependencies"] = json!([]);
    sample["packages"] = Value::Array(
        (0..MAX_PACKAGES)
            .map(|i| {
                let mut p = template.clone();
                p["id"] = format!("examples.pkg{i}").into();
                p["skill"]["id"] = format!("examples.skill{i}").into();
                p
            })
            .collect(),
    );
    let packages = from_value(&sample).unwrap();
    let mut conn = rusqlite::Connection::open_in_memory().unwrap();
    for resolved in packages.values() {
        let pending = pending(resolved, None);
        let entry = Entry {
            state: State::Admitted,
            proposal_fingerprint: pending.seal,
            proposal: pending.proposal,
            decision: Decision::Approved,
            revocation: None,
        };
        Store::save(&conn, &entry).unwrap();
    }
    let selects = Arc::new(AtomicUsize::new(0));
    let observed = selects.clone();
    conn.authorizer(Some(move |ctx: AuthContext<'_>| {
        if let AuthAction::Select = ctx.action {
            observed.fetch_add(1, Ordering::SeqCst);
        }
        Authorization::Allow
    }))
    .unwrap();
    let snapshot = AdmissionSnapshot::read(Some(&conn)).unwrap();
    for package in packages.values() {
        let (status, entry) = snapshot
            .lookup(&package.key(), &package.digest().unwrap())
            .unwrap();
        assert_eq!(status, State::Admitted);
        assert!(entry.is_some());
    }
    assert_eq!(
        selects.load(Ordering::SeqCst),
        2,
        "one schema query and one row scan for all eight packages"
    );
    // A corrupt sibling blocks a later report, even when that binding is not
    // requested. A previously captured report is never used for authorization.
    conn.execute(
        "UPDATE sdk_admission_v1 SET record='{}' WHERE binding_id='sdk.examples.skill7'",
        [],
    )
    .unwrap();
    assert!(AdmissionSnapshot::read(Some(&conn)).is_err());
}

#[test]
fn shared_dependency_pins_and_history_match_their_own_binding_in_one_report() {
    let mut sample = fixture();
    let template = sample["packages"][0].clone();
    sample["packages"] = Value::Array(
        (0..MAX_PACKAGES)
            .rev()
            .map(|i| {
                let mut p = template.clone();
                p["id"] = format!("examples.pkg{i}").into();
                p["skill"]["id"] = format!("examples.skill{i}").into();
                p["dependencies"] = (i.saturating_sub(MAX_DIRECT_DEPENDENCIES)..i)
                    .map(|j| json!({"id":format!("examples.pkg{j}"), "version":1}))
                    .collect();
                p
            })
            .collect(),
    );
    let packages = parse(&serde_json::to_vec(&sample).unwrap()).unwrap();
    let mut edges = 0;
    for p in packages.values() {
        assert_eq!(p.digest, p.contract.digest().unwrap());
        for dep in &p.contract.dependencies {
            edges += 1;
            assert_eq!(dep.contract_sha256, packages[&dep.package.id].digest);
        }
    }
    assert_eq!(edges, 22);
    let snapshot = AdmissionSnapshot::read(None).unwrap();
    let rows = inspect_bundle(&packages, &snapshot, |scopes, detailed| {
        assert!(detailed);
        assert_eq!(scopes.len(), MAX_PACKAGES);
        Ok(scopes.iter().map(|scope| json!({"scope": scope})).collect())
    })
    .unwrap();
    for (row, p) in rows.iter().zip(packages.values()) {
        assert_eq!(row["experience"]["scope"]["binding_id"], p.contract.key());
        assert_eq!(row["experience"]["scope"]["contract_sha256"], p.digest);
        assert_eq!(row["contract_sha256"], p.digest);
        assert_eq!(row["state"], json!(State::Validated));
        assert!(row["record"].is_null());
    }
    // A failed read or a partial/misaligned count is not evidence of no attempts.
    for history in [
        Err("synthetic read failure".into()),
        Ok(vec![]),
        Ok(vec![Value::Null; MAX_PACKAGES + 1]),
    ] {
        let rows = inspect_bundle(&packages, &snapshot, |_, _| history).unwrap();
        assert_eq!(rows.len(), MAX_PACKAGES);
        for row in rows {
            assert_eq!(row["state"], json!(State::Validated));
            assert_eq!(row["experience"], json!({"status":"unavailable"}));
        }
    }
}
