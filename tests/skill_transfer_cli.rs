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
fn desktop_inspection_is_bounded_and_never_admits_a_training_example() {
    let attempt = "1".repeat(32);
    let session = "2".repeat(32);
    let mut document = json!({
        "schema":"reflexcore.desktop-export.acquisition.v1",
        "manifest_sha256":"a".repeat(64), "collector_sha256":"b".repeat(64),
        "studio_sha256":"c".repeat(64), "forms_sha256":"d".repeat(64),
        "wpf_sha256":"e".repeat(64),
        "rows":[{
            "id":"refused-local-1","seed":987,"attempt_id":attempt,"session_id":session,
            "trial":1,"started_100ns":0,"ended_100ns":0,"dispatched":0,"interventions":0,
            "stop":"Refused","screen_reads":0,"file_reads":0,"opens":0,"events":[],
            "truth":{"fixture":"forms","seed":987,"layout":"duplicate","effect":"both",
                "attempt_id":attempt,"session_id":session,"trial":1,"challenge":"observe",
                "screen":"unknown","bytes":"absent","producer":"none","settled":false,
                "accepted_export":0,"accepted_preview":0}
        }]
    });
    let summary = valid(&["inspect-desktop"], Some(&document));
    assert_eq!(summary["refused"], 1);
    assert_eq!(summary["dispatched"], 0);
    assert_eq!(summary["training_admitted"], false);
    assert_eq!(summary["active_in_core"], false);
    assert!(!summary.to_string().contains("refused-local-1"));
    for rejected in ["fit", "validate-corpus"] {
        assert!(!invoke(&[rejected], Some(&document)).status.success());
    }
    document["rows"][0]["truth"]["private_text"] = json!("never-echo-this");
    let invalid = invoke(&["inspect-desktop"], Some(&document));
    assert!(!invalid.status.success());
    for stream in [&invalid.stdout, &invalid.stderr] {
        assert!(!String::from_utf8_lossy(stream).contains("never-echo-this"));
    }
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
    // The optimized wire path must still reject all malformed input before
    // returning an artifact. Duplicate corpus, corrupted parent and a forged
    // episode identity that fails the structural check.
    let mut invalid = request.clone();
    invalid["corpus"] = duplicate_corpus;
    let mut oversized_parent = request.clone();
    oversized_parent["parent"]["artifact"] = json!(vec![0u8; 64 * 1024 + 1]);
    let rejected = invoke(&["fit"], Some(&oversized_parent));
    assert!(!rejected.status.success());
    assert!(rejected.stdout.is_empty());
    assert!(String::from_utf8_lossy(&rejected.stderr).contains("transfer artifact exceeds size bound"));
    for input in [invalid, {
        let mut bad_parent = request.clone();
        bad_parent["parent"]["artifact_sha256"] = json!("0".repeat(64));
        bad_parent
    }, {
        let mut bad_identity = request.clone();
        bad_identity["corpus"]["episodes"][0]["policy_sha256"] = json!("invalid");
        bad_identity
    }] {
        let rejected = invoke(&["fit"], Some(&input));
        assert!(!rejected.status.success());
        assert!(rejected.stdout.is_empty());
    }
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

// The full benchmark is deliberately invoked once by the CLI integration
// test. Keep every former internal full-report invariant on that same actual
// result, rather than spending another complete set of physical starts.
fn assert_report_accounting(report: &Value) {
    assert_eq!(report["source_train"]["episodes"], 48);
    assert_eq!(report["target_train"]["episodes"], 16);
    assert_eq!(report["source_train"]["unique_configurations"], 43);
    assert_eq!(report["target_train"]["unique_configurations"], 15);
    assert_eq!(
        report["source_train"]["corpus_sha256"],
        "aeee3685bdeb132b5bd07f0ddfd1286c5326cf1ed8a9a48f1b68e5c2942f1378"
    );
    assert_eq!(
        report["source"]["frozen_teacher_corpus"]["corpus_sha256"],
        "0a5d38e6532dea6ee37b62aa29f5217e15d5abda80ea77b9d9120fa843d08822"
    );
    assert_eq!(
        report["target"]["frozen_teacher_corpus"]["corpus_sha256"],
        "d44a94ff73d5e9289064f4f170a5118f5366c965f94ad17d148b398c63ede56d"
    );
    assert_eq!(report["behavior"]["partition_classes"], 672);
    assert_eq!(report["behavior"]["changed_untouched_classes"], 0);
    let cases = &report["source"]["teacher"]["cases"];
    assert_ne!(cases[5]["case_id"], cases[13]["case_id"]);
    assert_eq!(
        cases[5]["configuration_sha256"],
        cases[13]["configuration_sha256"]
    );
    assert_ne!(
        cases[0]["configuration_sha256"],
        cases[8]["configuration_sha256"]
    );
    assert_eq!(
        report["capsules"]["adaptation_and_scratch_corpus_sha256"],
        report["target_train"]["corpus_sha256"]
    );
    assert_eq!(
        report["capsules"]["adapted_parent_sha256"],
        report["capsules"]["parent_sha256"]
    );
    let sum =
        |m: &Value, names: &[&str]| names.iter().map(|&k| m[k].as_u64().unwrap()).sum::<u64>();
    for key in ["source", "target"] {
        let set = &report[key];
        assert_eq!(set["frozen_teacher_corpus"]["episodes"], 48);
        assert_eq!(set["frozen_teacher_corpus"]["unique_configurations"], 43);
        for arm in [
            "fixed",
            "frozen_parent",
            "target_only",
            "adapted",
            "teacher",
        ] {
            let m = &set[arm]["totals"];
            assert_eq!(m["starts"], 48);
            assert_eq!(
                sum(
                    m,
                    &[
                        "confirmed",
                        "mismatch",
                        "unknown",
                        "cancelled",
                        "unavailable"
                    ]
                ),
                48
            );
            assert!(
                m["autonomous_resolutions"].as_u64().unwrap() <= sum(m, &["confirmed", "mismatch"])
            );
        }
        for pair in [
            "adapted_vs_fixed",
            "adapted_vs_parent",
            "adapted_vs_target_only",
        ] {
            let m = &set[pair];
            assert_eq!(m["starts"], 48);
            assert_eq!(
                sum(
                    m,
                    &[
                        "same_effective_trace",
                        "different_intent_same_observation",
                        "observation_diverged_first",
                        "length_diverged_first",
                        "no_decisions",
                        "intervened_trace_pairs"
                    ]
                ),
                48
            );
            assert_eq!(
                sum(
                    m,
                    &["resolution_wins", "resolution_losses", "resolution_ties"]
                ),
                48
            );
            assert_eq!(
                sum(m, &["confirmed_wins", "confirmed_losses", "confirmed_ties"]),
                48
            );
        }
    }
    let passed = report["gates"]
        .as_object()
        .unwrap()
        .values()
        .all(|v| v.as_bool().unwrap());
    assert_eq!(report["verdict"] == "fixture_transfer_signal", passed);
    assert_eq!(report["active_in_core"], false);
    assert_eq!(report["auto_approved"], false);
}

#[test]
fn acquisition_report_exports_the_exact_replayable_candidate() {
    let report = valid(&["benchmark"], None);
    assert_report_accounting(&report);
    assert_eq!(report["schema"], "reflexcore.transfer.benchmark.v17");
    let acquired = &report["acquired_target"];
    assert_eq!(acquired["candidate_starts"], 48);
    assert_eq!(acquired["shared_teacher_starts"], 16);
    assert_eq!(acquired["additional_starts"], 32);
    assert_eq!(acquired["acquisition_interventions"], 0);
    assert_eq!(acquired["all_acquisition_decisions"], 247);
    assert_eq!(acquired["selected_dataset"]["episodes"], 16);
    assert_eq!(acquired["selected_dataset"]["decisions"], 78);
    assert_eq!(
        acquired["selected_dataset"]["resolved_without_intervention"],
        10
    );
    assert_eq!(acquired["active_in_core"], false);
    assert_eq!(acquired["auto_approved"], false);

    let source = valid(&["fixture-corpus", "source", "48"], None);
    let parent = valid(
        &["fit"],
        Some(&json!({
            "schema":"reflexcore.transfer.fit.v1", "parent":null, "corpus":source
        })),
    );
    let parent_receipt = valid(&["inspect-capsule"], Some(&parent));
    assert_eq!(
        parent_receipt["capsule_sha256"],
        report["capsules"]["parent_sha256"]
    );
    let selected = &acquired["selected_corpus"];
    let validated = valid(&["validate-corpus"], Some(selected));
    assert_eq!(
        validated["corpus_sha256"],
        acquired["selected_dataset"]["corpus_sha256"]
    );

    let scratch = valid(
        &["fit"],
        Some(&json!({
            "schema":"reflexcore.transfer.fit.v1","parent":null,"corpus":selected
        })),
    );
    let child = valid(
        &["fit"],
        Some(&json!({
            "schema":"reflexcore.transfer.fit.v1","parent":parent,"corpus":selected
        })),
    );
    assert_eq!(scratch, acquired["scratch_capsule"]);
    assert_eq!(child, acquired["adapted_capsule"]);
    let receipt = valid(&["inspect-capsule"], Some(&child));
    assert_eq!(
        receipt["capsule_sha256"],
        acquired["capsules"]["adapted_sha256"]
    );
    assert_eq!(receipt["parent_sha256"], parent_receipt["capsule_sha256"]);
    let episode = valid(&["run-fixture", "target", "holdout", "0"], Some(&child));
    assert_eq!(
        episode["episode_id"],
        acquired["target"]["adapted"]["cases"][0]["episode_id"]
    );
    assert_eq!(
        episode["terminal"],
        acquired["target"]["adapted"]["cases"][0]["outcome"]
    );
    let fork = &report["forked_target"];
    assert_eq!(fork["budget"]["charged_starts"], 198);
    assert_eq!(fork["budget"]["deliberate_single_action_overrides"], 150);
    assert_eq!(fork["budget"]["executed_decisions"], 1084);
    assert_eq!(fork["budget"]["shorter_same_resolution"], 8);
    assert_eq!(fork["budget"]["resolved_from_unresolved"], 0);
    assert_eq!(fork["selected_dataset"]["decisions"], 248);
    assert_eq!(fork["baseline_only_dataset"]["decisions"], 256);
    assert_eq!(fork["selected_dataset"]["episodes"], 48);
    assert_eq!(fork["active_in_core"], false);
    assert_eq!(fork["auto_approved"], false);
    let selected = &fork["selected_corpus"];
    let validated = valid(&["validate-corpus"], Some(selected));
    assert_eq!(
        validated["corpus_sha256"],
        fork["selected_dataset"]["corpus_sha256"]
    );
    let fork_child = valid(
        &["fit"],
        Some(&json!({
            "schema":"reflexcore.transfer.fit.v1","parent":&parent,"corpus":selected
        })),
    );
    assert_eq!(fork_child, fork["adapted_capsule"]);
    let fork_scratch = valid(
        &["fit"],
        Some(&json!({
            "schema":"reflexcore.transfer.fit.v1","parent":null,"corpus":selected
        })),
    );
    assert_eq!(fork_scratch, fork["scratch_capsule"]);
    let baseline_episodes: Vec<_> = fork["cases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["baseline"].clone())
        .collect();
    let baseline = valid(
        &["fit"],
        Some(&json!({
            "schema":"reflexcore.transfer.fit.v1","parent":&parent,
            "corpus":{"schema":"reflexcore.transfer.corpus.v1","episodes":baseline_episodes}
        })),
    );
    assert_eq!(baseline, fork["baseline_only_capsule"]);
    let fork_receipt = valid(&["inspect-capsule"], Some(&fork_child));
    assert_eq!(
        fork_receipt["parent_sha256"],
        parent_receipt["capsule_sha256"]
    );
    assert_eq!(
        fork_receipt["capsule_sha256"],
        fork["capsules"]["adapted_sha256"]
    );
    let preference = &report["preference_target"];
    assert_eq!(preference["charged_acquisition_starts"], 198);
    assert_eq!(preference["additional_train_replay_starts"], 48);
    assert_eq!(preference["prospective_evaluation_starts"], 420);
    assert_eq!(
        preference["source"]["ordinals"].as_array().unwrap().len(),
        42
    );
    assert_eq!(
        preference["target"]["ordinals"].as_array().unwrap().len(),
        42
    );
    let corrected = &preference["corrected_capsule"];
    let receipt = valid(&["inspect-capsule"], Some(corrected));
    assert_eq!(receipt["backend"], "recovery.preference");
    assert_eq!(
        receipt["capsule_sha256"],
        preference["corrected_capsule_sha256"]
    );
    assert_eq!(receipt["corpus_sha256"], fork["evidence_sha256"]);
    assert_eq!(receipt["parent_sha256"], parent_receipt["capsule_sha256"]);
    let trial = valid(&["run-fixture", "target", "train", "4"], Some(corrected));
    let expected = &preference["train_candidate"]["cases"][4];
    assert_eq!(trial["episode_id"], expected["episode_id"]);
    assert_eq!(trial["terminal"], expected["outcome"]);
    assert_eq!(
        trial["decisions"].as_array().unwrap().len(),
        expected["decisions"].as_u64().unwrap() as usize
    );
    assert_eq!(trial["decisions"][1]["intent"], "wait");
    assert_eq!(trial["terminal"], "mismatch");
    assert_eq!(preference["active_in_core"], false);
    assert_eq!(preference["auto_approved"], false);
    let probe = &report["probe_target"];
    assert_eq!(probe["alias"]["current_keys"], 25);
    assert_eq!(probe["alias"]["complete_prefix_keys"], 25);
    assert_eq!(probe["charged_starts"], 78);
    assert_eq!(probe["charged_decisions"], 409);
    assert_eq!(probe["reused_train_baseline_starts"], 96);
    assert_eq!(probe["train_replay_starts"], 96);
    assert_eq!(probe["holdout_starts"], 336);
    assert_eq!(probe["verdict"], "not_proven");
    let history = &probe["history"];
    let receipt = valid(&["inspect-capsule"], Some(history));
    assert_eq!(receipt["backend"], "recovery.probe");
    assert_eq!(receipt["parent_sha256"], parent_receipt["capsule_sha256"]);
    let trial = valid(&["run-fixture", "target", "train", "4"], Some(history));
    assert_eq!(
        trial["episode_id"],
        probe["train"]["history"]["cases"][4]["episode_id"]
    );
    assert_eq!(trial["decisions"][0]["intent"], "alternate_check");
    assert_eq!(trial["decisions"][1]["intent"], "wait");
    assert_eq!(
        trial,
        valid(&["run-fixture", "target", "train", "4"], Some(history))
    );
    assert_eq!(probe["active_in_core"], false);
    assert_eq!(probe["auto_approved"], false);
    let admitted = &report["admitted_training"];
    assert_eq!(admitted["reused_teacher_starts"], 64);
    assert_eq!(admitted["new_autonomous_collection_starts"], 8);
    assert_eq!(admitted["source_audit"]["credited_configurations"], 30);
    assert_eq!(admitted["target_audit"]["credited_configurations"], 10);
    assert_eq!(admitted["source_audit"]["unresolved_starts"], 18);
    assert_eq!(admitted["target_audit"]["unresolved_starts"], 6);
    assert_eq!(admitted["autonomous_audit"]["credited_configurations"], 5);
    assert_eq!(
        admitted["autonomous_candidate"]["cumulative_charged_starts"],
        72
    );
    assert_eq!(
        admitted["autonomous_candidate"]["cumulative_credited_configurations"],
        45
    );
    assert_eq!(
        admitted["autonomous_candidate"]["cumulative_attempt_keys"],
        72
    );
    assert_eq!(admitted["autonomous_candidate"]["generation"], 3);
    assert_eq!(admitted["admitted_adapted_vs_legacy"]["changed_classes"], 0);
    assert_eq!(
        admitted["autonomous_vs_admitted_parent"]["changed_classes"],
        0
    );
    let sealed_candidate = &admitted["autonomous_candidate"]["capsule"];
    let receipt = valid(&["inspect-capsule"], Some(sealed_candidate));
    assert_eq!(
        receipt["capsule_sha256"],
        admitted["autonomous_candidate"]["capsule_sha256"]
    );
    assert_eq!(
        receipt["parent_sha256"],
        admitted["adapted_candidate"]["capsule_sha256"]
    );
    assert_eq!(receipt["active_in_core"], false);
    assert_eq!(admitted["auto_approved"], false);
    let r = &report["requalified_training"];
    assert_eq!(r["replayed_physical_starts"], 72);
    assert_eq!(r["reconstructed_logical_starts"], 72);
    assert_eq!(r["new_resume_starts"], 8);
    assert_eq!(
        r["replayed_capsule_sha256"],
        admitted["autonomous_candidate"]["capsule_sha256"]
    );
    assert_eq!(
        r["replayed_lineage_sha256"],
        admitted["autonomous_candidate"]["lineage_sha256"]
    );
    assert_eq!(
        r["original_recipe"]["recipe"]["stages"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(
        r["resumed_recipe"]["recipe"]["stages"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
    assert_eq!(r["resumed_candidate"]["cumulative_charged_starts"], 80);
    assert_eq!(r["resumed_candidate"]["cumulative_attempt_keys"], 80);
    assert_eq!(
        r["resumed_candidate"]["cumulative_credited_configurations"],
        50
    );
    assert_eq!(r["resumed_candidate"]["generation"], 4);
    assert_eq!(r["resume_vs_requalified"]["changed_classes"], 0);
    assert_eq!(r["active_in_core"], false);
    assert_eq!(r["auto_approved"], false);
    let resumed_receipt = valid(
        &["inspect-capsule"],
        Some(&r["resumed_candidate"]["capsule"]),
    );
    assert_eq!(
        resumed_receipt["capsule_sha256"],
        r["resumed_candidate"]["capsule_sha256"]
    );
    let j = &report["journal_transfer"];
    assert_eq!(j["additional_train_starts"], 16);
    assert_eq!(j["teacher_audit"]["unique_configurations"], 15);
    assert_eq!(j["teacher_audit"]["credited_configurations"], 10);
    assert_eq!(j["adapted"]["cumulative_charged_starts"], 96);
    assert_eq!(j["adapted"]["cumulative_credited_configurations"], 60);
    assert_eq!(j["adapted"]["generation"], 5);
    assert_eq!(j["behavior"]["changed_classes"], 4);
    assert_eq!(j["evaluation"]["heldout_starts"], 128);
    assert_eq!(j["evaluation"]["retention_starts"], 56);
    assert_eq!(
        j["evaluation"]["adapted"]["totals"]["autonomous_resolutions"],
        16
    );
    assert_eq!(
        j["evaluation"]["frozen_parent"]["totals"]["autonomous_resolutions"],
        16
    );
    assert_eq!(
        j["evaluation"]["scratch"]["totals"]["autonomous_resolutions"],
        16
    );
    assert_eq!(
        j["evaluation"]["adapted_vs_scratch"]["different_intent_same_observation"],
        0
    );
    assert_eq!(j["evaluation"]["verdict"], "not_proven");
    assert_eq!(
        j["evaluation"]["source_retention"]["adapted_vs_parent"]["resolution_losses"],
        0
    );
    assert_eq!(
        j["evaluation"]["target_retention"]["adapted_vs_parent"]["resolution_losses"],
        0
    );
    assert_eq!(
        j["extended_recipe"]["recipe"]["stages"]
            .as_array()
            .unwrap()
            .len(),
        5
    );
    assert_eq!(j["active_in_core"], false);
    assert_eq!(j["auto_approved"], false);
    let journal_receipt = valid(&["inspect-capsule"], Some(&j["adapted"]["capsule"]));
    assert_eq!(
        journal_receipt["capsule_sha256"],
        j["adapted"]["capsule_sha256"]
    );
    assert!(
        !invoke(&["fixture-corpus", "journal", "16"], None)
            .status
            .success(),
        "legacy CLI remains source/target only"
    );
    let portable = &j["contextual_requalification"];
    assert_eq!(portable["physical_replay_starts"], 248);
    assert_eq!(portable["logical_parent_starts"], 96);
    assert_eq!(portable["new_logical_support"], 0);
    assert_eq!(portable["active_in_core"], false);
    assert_eq!(portable["auto_approved"], false);
    assert_eq!(
        portable["restored_capsule_sha256"],
        portable["export"]["recipe"]["proof"]["capsule_sha256"]
    );
    let fresh = &portable["fresh_panel"];
    assert_eq!(fresh["physical_starts"], 96);
    assert_eq!(fresh["exact_trajectory_match"], true);
    assert_eq!(fresh["restored_vs_original"]["same_effective_trace"], 32);
    assert_eq!(fresh["restored_vs_parent"]["resolution_wins"], 3);
    assert_eq!(fresh["restored_vs_parent"]["resolution_losses"], 0);
    assert_eq!(
        fresh["restored_vs_parent"]["different_intent_same_observation"],
        16
    );
    assert_eq!(
        fresh["panel"]["arms"][0]["totals"]["autonomous_resolutions"],
        17
    );
    assert_eq!(
        fresh["panel"]["arms"][2]["totals"]["autonomous_resolutions"],
        20
    );
    assert_eq!(
        fresh["efficiency_vs_parent"]["all_start_savings"],
        json!([-11, -2, -8320])
    );
    let cost = &j["contextual_cost"];
    assert_eq!(cost["verdict"], "not_proven");
    assert_eq!(cost["active_in_core"], false);
    assert_eq!(cost["auto_approved"], false);
    assert_eq!(cost["selection"]["searched_masks"], 65536);
    assert_eq!(cost["selection"]["feasible_masks"], 5040);
    assert_eq!(cost["selection"]["selected_rows"], 13);
    assert_eq!(cost["selection"]["full_mask_feasible"], true);
    assert_eq!(cost["selection"]["distinct_train_configurations"], 15);
    assert_eq!(cost["selection"]["distinct_strict_wins"], 6);
    assert_eq!(
        cost["train_cost_vs_original"]["all_start_savings"],
        json!([4, 4, 3600])
    );
    assert_eq!(cost["train_vs_original"]["resolution_losses"], 0);
    assert_eq!(cost["additional_acquisition_starts"], 0);
    assert_eq!(cost["additional_train_starts"], 16);
    assert_eq!(cost["heldout_starts"], 180);
    assert_eq!(cost["journal"]["candidate_vs_parent"]["resolution_wins"], 3);
    assert_eq!(
        cost["journal"]["candidate_cost_vs_original"]["all_start_savings"],
        json!([0, 0, 0])
    );
    assert_eq!(
        cost["source"]["candidate_vs_original"]["resolution_losses"],
        1
    );
    assert_eq!(
        cost["target"]["candidate_vs_original"]["resolution_losses"],
        1
    );
    // These are actual fresh independent adverse examples, not just totals.
    for (domain, case, old, new) in [
        ("source", 179, "mismatch", "unavailable"),
        ("target", 191, "confirmed", "unknown"),
    ] {
        let panel = &cost[domain]["panel"];
        let at = panel["ordinals"]
            .as_array()
            .unwrap()
            .iter()
            .position(|v| v == case)
            .unwrap();
        assert_eq!(panel["arms"][1]["cases"][at]["outcome"], old);
        assert_eq!(panel["arms"][2]["cases"][at]["outcome"], new);
    }
    let multi = &j["multidomain_cost"];
    assert_eq!(multi["verdict"], "not_proven");
    assert_eq!(multi["active_in_core"], false);
    assert_eq!(multi["selection"]["searched_masks"], 65536);
    assert_eq!(multi["selection"]["feasible_masks"], 640);
    assert_eq!(multi["selection"]["full_mask_feasible"], false);
    assert_eq!(multi["selection"]["selected_rows"], 15);
    assert_eq!(multi["selection"]["distinct_train_configurations"], 43);
    assert_eq!(multi["selection"]["distinct_resolution_recoveries"], 4);
    assert_eq!(multi["selection"]["distinct_strict_wins"], 0);
    assert_eq!(multi["additional_calibration_starts"], 98);
    assert_eq!(multi["calibration"][0]["branch_starts"], 22);
    assert_eq!(multi["calibration"][1]["branch_starts"], 20);
    let mc = &multi["candidate"];
    assert_eq!(mc["replay_starts"], 44);
    assert_eq!(mc["heldout_starts"], 180);
    for i in 0..2 {
        assert_eq!(
            multi["calibration"][i]["parent"]["totals"]["autonomous_resolutions"],
            10
        );
        assert_eq!(
            multi["calibration"][i]["original"]["totals"]["autonomous_resolutions"],
            8
        );
        assert_eq!(mc["train"][i + 1]["totals"]["autonomous_resolutions"], 10);
    }
    for (i, total) in [20, 3, 4].into_iter().enumerate() {
        let d = &mc["fresh"][i];
        assert_eq!(
            d["panel"]["arms"][1]["totals"]["autonomous_resolutions"],
            total
        );
        assert_eq!(
            d["panel"]["arms"][2]["totals"]["autonomous_resolutions"],
            total
        );
        assert_eq!(d["candidate_vs_parent"]["resolution_losses"], 0);
        assert_eq!(d["candidate_vs_original"]["resolution_losses"], 0);
        assert_eq!(d["cost_vs_original"]["all_start_savings"], json!([0, 0, 0]));
    }
    let h = &multi["primary_history"];
    assert_eq!(h["verdict"], "not_proven");
    assert_eq!(h["active_in_core"], false);
    assert_eq!(h["auto_approved"], false);
    assert_eq!(h["train_qualified"], true);
    assert_eq!(h["additional_acquisition_starts"], 0);
    assert_eq!(h["additional_train_starts"], 88);
    assert_eq!(h["heldout_starts"], 240);
    assert_eq!(h["same_family_validation_starts"], 168);
    assert_eq!(h["same_family_resolution_signal"], false);
    assert_eq!(h["same_family_incumbent_relative_recovery_only"], true);
    assert_eq!(h["history"]["gates"].as_array().unwrap().len(), 2);
    assert_eq!(h["history"]["gates"][0]["row"], 2);
    assert_eq!(h["history"]["gates"][0]["primary"], 11);
    assert_eq!(h["history"]["gates"][1]["row"], 3);
    assert_eq!(h["history"]["gates"][1]["primary"], 0);
    assert_eq!(h["erased"]["gates"].as_array().unwrap().len(), 0);
    assert_eq!(
        h["history"]["exact_current_observation_witnesses"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    for i in 1..3 {
        assert_eq!(
            h["history"]["train"][i]["vs_original"]["resolution_wins"],
            2
        );
        assert_eq!(
            h["history"]["train"][i]["vs_parent"]["resolution_losses"],
            0
        );
        assert_eq!(h["erased"]["train"][i]["vs_parent"]["resolution_losses"], 2);
    }
    for (i, total) in [19, 4, 6].into_iter().enumerate() {
        let d = &h["fresh"][i];
        assert_eq!(
            d["panel"]["arms"][3]["totals"]["autonomous_resolutions"],
            total
        );
        assert_eq!(d["vs_erased"]["different_intent_same_observation"], 0);
        assert_eq!(d["vs_original"]["resolution_losses"], 0);
    }
    assert_eq!(
        h["same_family_validation"][0]["vs_parent"]["resolution_losses"],
        2
    );
    for i in 1..3 {
        let d = &h["same_family_validation"][i];
        assert_eq!(d["vs_original"]["resolution_wins"], 2);
        assert_eq!(d["vs_erased"]["resolution_wins"], 2);
        assert_eq!(d["vs_original"]["resolution_losses"], 0);
        assert_eq!(d["vs_erased"]["different_intent_same_observation"], 2);
        for case in [67, 75] {
            let panel = &d["panel"];
            let at = panel["ordinals"]
                .as_array()
                .unwrap()
                .iter()
                .position(|v| v == case)
                .unwrap();
            assert_eq!(panel["arms"][1]["cases"][at]["outcome"], "unavailable");
            assert_eq!(panel["arms"][3]["cases"][at]["outcome"], "confirmed");
        }
    }
    let history_receipt = valid(&["inspect-capsule"], Some(&h["history"]["capsule"]));
    assert_eq!(history_receipt["backend"], "recovery.primary-history-gate");
    let old_receipt = valid(
        &["inspect-capsule"],
        Some(&j["contextual"]["contextual_capsule"]),
    );
    assert_eq!(
        history_receipt["parent_sha256"],
        old_receipt["capsule_sha256"]
    );
    assert_eq!(
        history_receipt["capsule_sha256"],
        "eff55a6efed4fbb8a0f39917a9850335717294369488ac139c58f58540b0c206"
    );
    let permission = &multi["positive_permission"];
    assert_eq!(permission["verdict"], "not_proven");
    assert_eq!(permission["active_in_core"], false);
    assert_eq!(permission["auto_approved"], false);
    assert_eq!(permission["train_qualified"], true);
    assert_eq!(permission["new_baseline_starts"], 42);
    assert_eq!(permission["new_branch_starts"], 149);
    assert_eq!(permission["reused_baseline_starts"], 44);
    assert_eq!(permission["reused_branch_starts"], 92);
    assert_eq!(permission["distinct_train_configurations"], 85);
    assert_eq!(permission["train_replay_starts"], 256);
    assert_eq!(permission["reused_train_control_starts"], 88);
    assert_eq!(permission["heldout_starts"], 300);
    assert_eq!(permission["same_family_starts"], 210);
    assert_eq!(permission["same_family_parent_safe"], true);
    assert_eq!(permission["same_family_incumbent_safe"], true);
    let positive = &permission["positive"];
    let erased = &permission["erased"];
    assert_eq!(positive["gates"].as_array().unwrap().len(), 1);
    assert_eq!(positive["gates"][0]["row"], 2);
    assert_eq!(positive["gates"][0]["primary"], 1);
    assert_eq!(
        positive["gates"][0]["permission_witnesses"]
            .as_array()
            .unwrap()
            .len(),
        7
    );
    assert_eq!(erased["gates"].as_array().unwrap().len(), 0);
    for (i, total) in [24, 20, 20].into_iter().enumerate() {
        let d = &permission["train"][i];
        assert_eq!(
            d["panel"]["arms"][4]["totals"]["autonomous_resolutions"],
            total
        );
        assert_eq!(d["vs_parent"]["resolution_losses"], 0);
        assert_eq!(d["vs_history"]["resolution_losses"], 0);
        assert_eq!(d["cost_vs_parent"]["pareto_regressions"], 0);
    }
    for (i, total) in [17, 3, 4].into_iter().enumerate() {
        let d = &permission["heldout"][i];
        assert_eq!(
            d["panel"]["arms"][4]["totals"]["autonomous_resolutions"],
            total
        );
        assert_eq!(d["vs_parent"]["resolution_losses"], 0);
        assert_eq!(d["vs_parent"]["resolution_wins"], 0);
        assert_eq!(
            d["vs_history"]["resolution_losses"],
            if i == 0 { 3 } else { 0 }
        );
    }
    for (i, total) in [12, 10, 10].into_iter().enumerate() {
        let d = &permission["same_family"][i];
        assert_eq!(
            d["panel"]["arms"][4]["totals"]["autonomous_resolutions"],
            total
        );
        assert_eq!(d["vs_parent"]["resolution_losses"], 0);
        assert_eq!(d["vs_history"]["resolution_losses"], 0);
        assert_eq!(d["cost_vs_parent"]["pareto_regressions"], 0);
    }
    let reserved = &permission["same_family"][0]["panel"];
    let at = reserved["ordinals"]
        .as_array()
        .unwrap()
        .iter()
        .position(|v| v == 71)
        .unwrap();
    assert_eq!(reserved["arms"][0]["cases"][at]["outcome"], "cancelled");
    assert_eq!(reserved["arms"][3]["cases"][at]["outcome"], "cancelled");
    assert_eq!(reserved["arms"][4]["cases"][at]["outcome"], "confirmed");
    let pos_receipt = valid(&["inspect-capsule"], Some(&positive["capsule"]));
    assert_eq!(
        pos_receipt["backend"],
        "recovery.primary-history-permission"
    );
    assert_eq!(pos_receipt["parent_sha256"], old_receipt["capsule_sha256"]);
    assert_eq!(pos_receipt["active_in_core"], false);
    // The identical bytes relabeled with the opposite backend are forbidden.
    let mut flipped = h["history"]["capsule"].clone();
    flipped["backend"] = json!("recovery.primary-history-permission");
    assert!(!invoke(&["inspect-capsule"], Some(&flipped))
        .status
        .success());
    let mut flipped = positive["capsule"].clone();
    flipped["backend"] = json!("recovery.primary-history-gate");
    assert!(!invoke(&["inspect-capsule"], Some(&flipped))
        .status
        .success());
    let old_artifact: Vec<u8> =
        serde_json::from_value(j["contextual"]["contextual_capsule"]["artifact"].clone()).unwrap();
    let old_artifact: Value = serde_json::from_slice(&old_artifact).unwrap();
    let base_case = valid(
        &["run-fixture", "source", "train", "50"],
        Some(&old_artifact["parent"]),
    );
    let erased_case = valid(
        &["run-fixture", "source", "train", "50"],
        Some(&erased["capsule"]),
    );
    let positive_case = valid(
        &["run-fixture", "source", "train", "50"],
        Some(&positive["capsule"]),
    );
    assert_eq!(erased_case["decisions"], base_case["decisions"]);
    assert_eq!(
        positive_case["decisions"].as_array().unwrap().len() + 1,
        base_case["decisions"].as_array().unwrap().len()
    );
    assert_eq!(positive_case["terminal"], base_case["terminal"]);
    let raw_corpus = valid(&["fixture-corpus", "source", "1"], None);
    assert!(!invoke(&["fit"],Some(&json!({"schema":"reflexcore.transfer.fit.v1","parent":positive["capsule"],"corpus":raw_corpus}))).status.success());
    let second = &multi["second_correction"];
    assert_eq!(second["verdict"], "not_proven");
    assert_eq!(second["train_qualified"], true);
    assert_eq!(second["same_family_relative_resolution_signal"], true);
    assert_eq!(second["active_in_core"], false);
    assert_eq!(second["auto_approved"], false);
    assert_eq!(second["distinct_train_configs"], 127);
    assert_eq!(second["reused_first_starts"], 86);
    assert_eq!(second["new_first_starts"], 42);
    assert_eq!(second["new_table_starts"], 42);
    assert_eq!(second["branch_starts"], 422);
    assert_eq!(second["train_replay_starts"], 256);
    assert_eq!(second["heldout_starts"], 300);
    assert_eq!(second["same_family_starts"], 210);
    assert_eq!(second["aware"]["rows"].as_array().unwrap().len(), 6);
    assert_eq!(second["erased"]["rows"].as_array().unwrap().len(), 3);
    for (i, total) in [36, 30, 30].into_iter().enumerate() {
        let d = &second["train"][i];
        assert_eq!(
            d["panel"]["arms"][3]["totals"]["autonomous_resolutions"],
            total
        );
        assert_eq!(d["vs_first"]["resolution_wins"], if i == 0 { 3 } else { 0 });
        assert_eq!(d["vs_first"]["resolution_losses"], 0);
        assert_eq!(d["vs_table"]["resolution_losses"], 0);
        assert_eq!(d["cost_vs_first"]["pareto_regressions"], 0);
        assert_eq!(d["actual_second_starts"], [13, 3, 2][i]);
    }
    let c = second["cohorts"][0]["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["case"] == 55)
        .unwrap();
    let b = c["branches"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["spec"]["index"] == 2 && b["spec"]["alternative"] == "alternate_check")
        .unwrap();
    assert_eq!(c["baseline"]["terminal"], "cancelled");
    assert_eq!(b["episode"]["terminal"], "confirmed");
    assert_eq!(b["episode"]["decisions"][0], c["baseline"]["decisions"][0]);
    assert_eq!(b["episode"]["decisions"][1], c["baseline"]["decisions"][1]);
    assert_eq!(b["episode"]["decisions"][2]["next"]["pending_ms"], 1500);
    for (i, total) in [20, 4, 5].into_iter().enumerate() {
        let d = &second["heldout"][i];
        assert_eq!(
            d["panel"]["arms"][4]["totals"]["autonomous_resolutions"],
            total
        );
        assert_eq!(d["vs_first"]["resolution_wins"], 0);
        assert_eq!(d["vs_first"]["resolution_losses"], 0);
        assert_eq!(
            d["cost_vs_first"]["pareto_regressions"],
            if i == 0 { 0 } else { 2 }
        );
        assert_eq!(d["actual_second_starts"], if i == 0 { 0 } else { 2 });
    }
    let family = &second["same_family"][0];
    assert_eq!(family["vs_first"]["resolution_wins"], 2);
    assert_eq!(family["vs_erased"]["resolution_wins"], 2);
    assert_eq!(family["vs_first"]["resolution_losses"], 0);
    assert_eq!(family["actual_second_starts"], 6);
    for case in [103, 111] {
        let panel = &family["panel"];
        let i = panel["ordinals"]
            .as_array()
            .unwrap()
            .iter()
            .position(|v| v == case)
            .unwrap();
        assert_eq!(panel["arms"][1]["cases"][i]["outcome"], "cancelled");
        assert_eq!(panel["arms"][3]["cases"][i]["outcome"], "cancelled");
        assert_eq!(panel["arms"][4]["cases"][i]["outcome"], "confirmed");
    }
    let two = &second["aware"]["capsule"];
    let two_receipt = valid(&["inspect-capsule"], Some(two));
    assert_eq!(two_receipt["backend"], "recovery.second-correction");
    assert_eq!(
        two_receipt["parent_sha256"],
        history_receipt["capsule_sha256"]
    );
    assert_eq!(two_receipt["active_in_core"], false);
    let first_case = valid(
        &["run-fixture", "source", "train", "48"],
        Some(&h["history"]["capsule"]),
    );
    let two_case = valid(&["run-fixture", "source", "train", "48"], Some(two));
    let left = first_case["decisions"].as_array().unwrap();
    let right = two_case["decisions"].as_array().unwrap();
    assert_eq!(&left[..3], &right[..3]);
    assert_eq!(left[3]["intent"], "wait");
    assert_eq!(right[3]["intent"], "reobserve");
    assert_eq!(right.len() + 1, left.len());
    assert_eq!(two_case["terminal"], first_case["terminal"]);
    let mut mislabel = h["history"]["capsule"].clone();
    mislabel["backend"] = json!("recovery.second-correction");
    assert!(!invoke(&["inspect-capsule"], Some(&mislabel))
        .status
        .success());
    assert!(!invoke(
        &["fit"],
        Some(&json!({"schema":"reflexcore.transfer.fit.v1","parent":two,"corpus":raw_corpus}))
    )
    .status
    .success());
    let challenge = &multi["challenge_transfer"];
    assert_eq!(challenge["verdict"], "train_gate_failed");
    let age = &challenge["age_guard"];
    assert_eq!(age["projected_train_qualified"], true);
    assert_eq!(age["actual_train_qualified"], true);
    assert_eq!(age["projection"]["cases"], 176);
    assert_eq!(age["projection"]["challenge_strict_wins"], 3);
    assert_eq!(age["projection"]["challenge_resolution_recoveries"], 2);
    assert_eq!(age["projection"]["table_losses"], 0);
    assert_eq!(age["projection"]["first_losses"], 0);
    assert_eq!(age["projection"]["incumbent_cost_regressions"], 0);
    assert_eq!(age["plan"]["guards"].as_array().unwrap().len(), 1);
    assert_eq!(age["plan"]["guards"][0]["incumbent"]["class"], 42);
    assert_eq!(age["plan"]["guards"][0]["current_age_bin"], 8);
    assert_eq!(age["age_erased_qualified_groups"], 0);
    assert_eq!(age["train_starts"], 176);
    assert_eq!(age["holdout_starts"], 384);
    assert_eq!(challenge["additional_starts_including_age"], 1919);
    let covered = &age["conditional_coverage"];
    assert_eq!(covered["frozen_policy_sha256"], age["policy_sha256"]);
    assert_eq!(covered["screened_starts"], 432);
    assert_eq!(covered["actual_first_prefix_starts"], 324);
    assert_eq!(covered["actual_second_proposal_starts"], 63);
    assert_eq!(covered["trained_coarse_key_starts"], 24);
    assert_eq!(covered["observed_opportunities"], 9);
    assert_eq!(covered["opportunity_domains"], 3);
    assert_eq!(covered["selected_sentinels"], 12);
    assert_eq!(covered["sentinel_overlap"], 0);
    assert_eq!(covered["selected_cases"], 21);
    assert_eq!(covered["causal_matches"], 9);
    assert_eq!(covered["causal_mismatches"], 0);
    assert_eq!(covered["sentinel_trace_mismatches"], 0);
    assert_eq!(covered["triggered_resolution_wins"], 1);
    assert_eq!(covered["triggered_restorations"], 1);
    assert_eq!(covered["triggered_novel_resolutions"], 0);
    assert_eq!(covered["triggered_cost_wins"], 3);
    assert_eq!(covered["total_starts"], 495);
    assert_eq!(challenge["additional_starts_including_coverage"], 2414);
    assert_eq!(covered["verdict"], "conditioned_safety_gate_failed");
    let aliases = covered["exact_prefix_conflicts"].as_array().unwrap();
    assert_eq!(aliases.len(), 2);
    assert!(aliases.iter().any(|a| a["pending_ms"] == 800));
    assert!(aliases.iter().any(|a| a["pending_ms"] == 810
        && a["benefits"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w["domain"] == "source"
                && w["incumbent_terminal"] == "unknown"
                && w["candidate_terminal"] == "confirmed")));

    assert_eq!(
        covered["domains"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| d["paired_evidence"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|p| p["matched_cost_regression"] == true)
                .count())
            .sum::<usize>(),
        4
    );

    assert_eq!(
        age["train"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["guard_veto_starts"].as_u64().unwrap())
            .sum::<u64>(),
        3
    );
    assert!(age["heldout"]
        .as_array()
        .unwrap()
        .iter()
        .all(|t| t["guard_veto_starts"] == 0 && t["unresolved_changes_vs_incumbent"] == 0));
    assert_eq!(age["holdout_veto_starts"], 0);
    assert_eq!(age["holdout_coverage"], "no_observed_guard_activation");
    assert_eq!(age["verdict"], "not_proven");
    assert_eq!(age["active_in_core"], false);
    let preflight = &challenge["repair_preflight"];
    assert_eq!(preflight["evaluated_cases"], 176);
    assert_eq!(preflight["distinct_configurations"], 175);
    assert_eq!(preflight["assignments"], 1152);
    assert_eq!(preflight["incumbent_safe_assignments"], 32);
    assert_eq!(preflight["strict_safe_assignments"], 0);
    assert_eq!(preflight["qualifying_assignments"], 0);
    assert_eq!(preflight["verdict"], "no_admissible_projected_repair");
    assert_eq!(preflight["projected_only"], true);
    assert_eq!(preflight["additional_starts"], 0);
    assert_eq!(
        preflight["best_incumbent_safe"]["score"]["strict_challenge_configs"],
        2
    );
    assert_eq!(
        preflight["best_incumbent_safe"]["score"]["changed_cases"],
        2
    );
    let conflict = &preflight["minimal_pair_conflict"];
    assert_eq!(conflict["shared_admissible_assignments"], 0);
    assert_eq!(conflict["left"]["domain"], "source");
    assert_eq!(conflict["left"]["case"], 48);
    assert_eq!(conflict["left"]["admissible_assignments"], 384);
    assert_eq!(conflict["right"]["domain"], "journal");
    assert_eq!(conflict["right"]["case"], 7);
    assert_eq!(conflict["right"]["admissible_assignments"], 768);
    assert_eq!(
        conflict["disjoint_group_options"][0]["coarse_key"]["class"],
        42
    );
    assert_eq!(
        preflight["best_incumbent_safe"]["strict_gains"]
            .as_array()
            .unwrap()
            .len(),
        2
    );

    assert!(conflict["left"]["admissible_assignments"].as_u64().unwrap() > 0);
    assert!(
        conflict["right"]["admissible_assignments"]
            .as_u64()
            .unwrap()
            > 0
    );
    assert!(!conflict["disjoint_group_options"]
        .as_array()
        .unwrap()
        .is_empty());

    assert_eq!(challenge["train_qualified"], false);
    assert_eq!(challenge["active_in_core"], false);
    assert_eq!(challenge["auto_approved"], false);
    assert_eq!(challenge["frozen_v16_relative_cost_signal"], true);
    assert_eq!(challenge["additional_starts"], 1359);
    assert_eq!(challenge["old_only_sha256"], two_receipt["capsule_sha256"]);
    assert_eq!(
        challenge["old_only_sha256"],
        "3793a04304cda4675e3e8adcf874f4480610295256b098c304d7b34d69ecb336"
    );
    assert_eq!(challenge["reused_first_starts"], 128);
    assert_eq!(challenge["reused_second_forks"], 422);
    assert_eq!(challenge["reused_incumbent_starts"], 128);
    assert_eq!(challenge["new_first_starts"], 48);
    assert_eq!(challenge["new_table_starts"], 48);
    assert_eq!(challenge["new_fork_starts"], 223);
    assert_eq!(challenge["new_train_replay_starts"], 400);
    assert_eq!(challenge["challenge_holdout_starts"], 288);
    assert_eq!(challenge["retention_starts"], 0);
    assert_eq!(challenge["new_only"]["rows"].as_array().unwrap().len(), 2);
    assert_eq!(challenge["pooled"]["rows"].as_array().unwrap().len(), 5);
    assert_eq!(challenge["allocation"][0]["legacy_distinct_configs"], 7340);
    assert_eq!(challenge["allocation"][1]["legacy_distinct_configs"], 7170);
    assert_eq!(challenge["allocation"][2]["legacy_distinct_configs"], 7170);
    for (i, (train, held, refined)) in [
        (
            "898d3f5251eb0d1229c346fbf71d53e530e44d5fe29f3a8d623f2d465df67af4",
            "e52d215558d7b572c140f7426cb40eb493b55b40e87457ee8766abaee11de3f3",
            "fe9cc70ff948e3257b164e4cac696c7e0d3827e4f48a44e7c7849477b9f0c336",
        ),
        (
            "a00aa4f1c735ed73401193140c3430c332202a54941e16d47f1ab82076282f5c",
            "780b3b931ba87cfa4d3fe8b45210bd645b60340097f53609bf31dc0222761192",
            "02ef37c7970c2fa25a9e0efdb0a9dd0dcfd5c1c8fd21c68c64de1940cf37d31d",
        ),
        (
            "f16e72fa7588d4cdf1a00572b0b06ada36d79f5c1aa1d3264d7fb0c1e1a77d9f",
            "66b6c682ce761384ee737bf76996672b204cc8fd256f0b5253547bc118571a89",
            "2757f193f3f63e28a0e76f9adfb07a5e7465f552abdf4eec3f5bbb81a6de10c7",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let a = &challenge["allocation"][i];
        assert_eq!(a["train_manifest_sha256"], train);
        assert_eq!(a["challenge_holdout_manifest_sha256"], held);
        assert_eq!(a["refinement_holdout_manifest_sha256"], refined);
        assert_eq!(challenge["challenge_holdout"][i]["manifest_sha256"], held);
    }

    assert_eq!(
        challenge["train"][0]["pooled_vs_incumbent"]["resolution_losses"],
        3
    );
    assert_eq!(
        challenge["train"][3]["pooled_vs_incumbent"]["resolution_losses"],
        1
    );
    for (i, (a, b, wins, losses, cost)) in [(23, 26, 3, 0, 0), (22, 25, 4, 1, 2), (25, 27, 2, 0, 2)]
        .into_iter()
        .enumerate()
    {
        let d = &challenge["challenge_holdout"][i];
        assert_eq!(d["arms"].as_array().unwrap().len(), 3); // failed candidates never see heldout
        assert_eq!(d["arms"][0]["totals"]["autonomous_resolutions"], a);
        assert_eq!(d["arms"][1]["totals"]["autonomous_resolutions"], b);
        assert_eq!(d["arms"][2]["totals"]["autonomous_resolutions"], b);
        assert_eq!(d["first_vs_table"]["resolution_wins"], wins);
        assert_eq!(d["first_vs_table"]["resolution_losses"], losses);
        assert_eq!(d["incumbent_vs_first"]["resolution_losses"], 0);
        assert_eq!(d["incumbent_vs_first"]["resolution_wins"], 0);
        assert_eq!(d["cost_incumbent_vs_first"]["pareto_wins"], cost);
        assert_eq!(d["cost_incumbent_vs_first"]["pareto_regressions"], 0);
    }
    let refinement = &challenge["refinement"];
    assert_eq!(refinement["verdict"], "train_gate_failed");
    assert_eq!(refinement["train_qualified"], false);
    assert_eq!(refinement["new_train_replay_starts"], 352);
    assert_eq!(refinement["challenge_holdout_starts"], 0);
    assert_eq!(refinement["retention_starts"], 0);
    assert_eq!(refinement["new_only"]["rows"].as_array().unwrap().len(), 6);
    assert_eq!(refinement["pooled"]["rows"].as_array().unwrap().len(), 9);
    for i in 0..3 {
        assert_eq!(
            refinement["train"][i]["pooled_vs_incumbent"]["resolution_losses"],
            0
        );
    }
    assert_eq!(
        refinement["train"][0]["arms"][4]["totals"]["autonomous_resolutions"],
        36
    );
    assert_eq!(
        refinement["train"][1]["cost_vs_incumbent"]["pareto_regressions"],
        3
    );
    assert_eq!(
        refinement["train"][2]["cost_vs_incumbent"]["pareto_regressions"],
        2
    );
    assert_eq!(
        refinement["train"][3]["pooled_vs_incumbent"]["resolution_losses"],
        1
    );
    let refined_receipt = valid(&["inspect-capsule"], Some(&refinement["pooled"]["capsule"]));
    assert_eq!(refined_receipt["backend"], "recovery.second-correction");
    assert_eq!(
        refined_receipt["parent_sha256"],
        history_receipt["capsule_sha256"]
    );
    assert_eq!(refined_receipt["active_in_core"], false);
    assert!(!invoke(
        &["run-fixture", "source", "challenge_train", "0"],
        Some(two)
    )
    .status
    .success());
    let cf = &j["contextual"];
    assert_eq!(cf["baseline_starts"], 16);
    assert_eq!(cf["branch_starts"], 120);
    assert_eq!(cf["acquisition_starts"], 136);
    assert_eq!(cf["train_replay_starts"], 16);
    assert_eq!(cf["heldout_starts"], 128);
    assert_eq!(cf["retention_starts"], 56);
    assert_eq!(cf["rows"].as_array().unwrap().len(), 16);
    assert_eq!(cf["pre_deviation_behavior"]["partition_classes"], 5544);
    assert_eq!(cf["pre_deviation_behavior"]["changed_classes"], 16);
    assert_eq!(
        cf["pre_deviation_behavior"]["changed_unsupported_classes"],
        0
    );
    assert_eq!(cf["contextual_vs_parent"]["resolution_wins"], 3);
    assert_eq!(cf["contextual_vs_parent"]["resolution_losses"], 0);
    assert_eq!(cf["contextual_vs_ordinary"]["resolution_wins"], 3);
    assert_eq!(cf["contextual_vs_ordinary"]["resolution_losses"], 0);
    assert_eq!(cf["source_retained"]["resolution_losses"], 0);
    assert_eq!(cf["target_retained"]["resolution_losses"], 0);
    assert_eq!(cf["verdict"], "fixture_transfer_signal");
    assert_eq!(cf["efficiency_signal"], false);
    assert_eq!(cf["active_in_core"], false);
    let contextual_receipt = valid(&["inspect-capsule"], Some(&cf["contextual_capsule"]));
    assert_eq!(contextual_receipt["backend"], "recovery.context-preference");
    assert_eq!(
        contextual_receipt["capsule_sha256"],
        portable["restored_capsule_sha256"]
    );
    assert_eq!(
        contextual_receipt["parent_sha256"],
        j["adapted"]["capsule_sha256"]
    );
    assert_eq!(
        cf["ordinary_control_sha256"],
        j["contextual_ordinary_control"]["capsule_sha256"]
    );
}

#[test]
fn causal_receipts_are_linked_but_not_admitted_by_legacy_training_cli() {
    // Synthetic wire fixture, not an authenticated observation or actual
    // external adapter. Exercise the exact existing CLI entry point.
    let id = |n: u128| format!("{n:032x}");
    let scope = json!({"attempt_id":id(2),"effect_id":id(3),"generation":id(4)});
    let verifier = json!({"id":"mailbox_readback","version":1});
    let observation = json!({"state":"pending","freshness":"fresh","pending_ms":0,"remaining_reads":3,"alternate_available":true});
    let initial = json!({"scope":scope,"observation_id":id(6),"channel":"primary","sample_sequence":1,"verifier":verifier,"observation":observation});
    let receipt = json!({"scope":scope,"observation_id":id(10),"channel":"primary","sample_sequence":2,"verifier":verifier,
        "observation":{"state":"confirmed","freshness":"fresh","pending_ms":180,"remaining_reads":2,"alternate_available":true}});
    let event = |seq: u64, time: u64, body: Value| json!({"scope":scope,"seq":seq,"received_ms":time,"body":body});
    let contract = valid(&["contract"], None);
    let envelope = json!({
        "schema":"reflexcore.transfer.causal-envelope.v2","run_id":id(1),
        "contract":contract["contract"],
        "binding":{"environment":"source","adapter":"memory_mailbox","adapter_version":1,
            "verifier":"mailbox_readback","verifier_version":1},
        "manifest":[{"attempt_id":id(2),"declared_events":4},{"attempt_id":id(11),"declared_events":2}],
        "attempts":[{"scope":scope,"origin_dispatch_id":id(5),"policy_sha256":"a".repeat(64),"initial":initial,
            "events":[event(1,0,json!({"kind":"submitted","decision_id":id(7),"before_observation_id":id(6),"intent":"reobserve"})),
                event(2,0,json!({"kind":"execution","decision_id":id(7),"execution_id":id(8),"disposition":"executed","effective_intent":"reobserve"})),
                event(3,0,json!({"kind":"read_requested","decision_id":id(7),"execution_id":id(8),"request_id":id(9),"after_sample_sequence":1})),
                event(4,180,json!({"kind":"readback","decision_id":id(7),"execution_id":id(8),"request_id":id(9),"receipt":receipt,"finding":"confirmed"}))],
            "terminal":{"kind":"confirmed","received_ms":180,"witness_observation_id":id(10)}}]
    });
    let r = valid(&["inspect-gamex"], Some(&envelope));
    assert_eq!(r["schema"], "reflexcore.transfer.causal-inspection.v2");
    assert_eq!(r["declared_attempts"], 2);
    assert_eq!(r["missing_attempts"], 1);
    assert_eq!(r["missing_events"], 2);
    assert_eq!(r["structurally_linked_decisions"], 1);
    assert_eq!(r["structurally_resolved_attempts"], 1);
    assert_eq!(r["trainable_decisions"], 0);
    assert_eq!(r["active_in_core"], false);
    assert_eq!(r["auto_approved"], false);
    assert!(!invoke(&["validate-corpus"], Some(&envelope))
        .status
        .success());
    assert!(!invoke(
        &["fit"],
        Some(&json!({"schema":"reflexcore.transfer.fit.v1","parent":null,"corpus":envelope}))
    )
    .status
    .success());
    let mut stale = envelope.clone();
    stale["attempts"][0]["events"][3]["body"]["receipt"]["sample_sequence"] = json!(1);
    assert!(!invoke(&["inspect-gamex"], Some(&stale)).status.success());
    let legacy = json!({"schema":"reflexcore.transfer.gamex-observation.v1","episode_id":id(1),
        "receive_time_basis":"studio_monotonic_receive_ms","attribution":"unknown",
        "events":(1..=4).map(|seq|json!({"seq":seq,"received_ms":seq,"kind":"phase_reported"})).collect::<Vec<_>>(),
        "terminal":{"kind":"unknown","received_ms":4}});
    let old = valid(&["inspect-gamex"], Some(&legacy));
    assert_eq!(old["schema"], "reflexcore.transfer.gamex-inspection.v1");
    assert_eq!(old["trainable_decisions"], 0);
    assert!(
        old.get("declared_attempts").is_none(),
        "legacy report shape unchanged"
    );
}
