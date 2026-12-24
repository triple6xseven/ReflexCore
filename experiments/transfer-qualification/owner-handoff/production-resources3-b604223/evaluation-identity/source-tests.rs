use super::*;

fn digest_number(number: usize) -> String {
    format!("{number:064x}")
}

fn fixture(stage: Stage) -> (Manifest, Vec<Receipt>) {
    let count = stage.cell_count();
    let cases: Vec<_> = (0..6 * count)
        .map(|index| Case {
            id: format!("case-{index}"),
            language: if index < 3 * count {
                Language::En
            } else {
                Language::Ru
            },
            expected: [Choice::Inspect, Choice::Copy, Choice::Refuse][index / count % 3],
            input_sha256: digest_number(index + 1),
        })
        .collect();
    let base = Profile {
        base_weights: digest_number(120),
        adapter_checkpoint: None,
        merged_weights: None,
        served_artifact: digest_number(121),
        backend_build: digest_number(122),
        tokenizer: digest_number(123),
        template: digest_number(124),
        policy: digest_number(125),
        dtype: "f16".into(),
        context_tokens: 256,
        decoder: digest_number(126),
        termination: digest_number(127),
    };
    let mut candidate = base.clone();
    candidate.adapter_checkpoint = Some(digest_number(128));
    candidate.merged_weights = Some(digest_number(129));
    candidate.served_artifact = digest_number(130);
    let transfer = (stage == Stage::Validation).then(|| TransferPlan {
        case_ids: (0..6).map(|i| cases[i * count].id.clone()).collect(),
        live_adapter_profile: digest_number(133),
        merged_hf_profile: digest_number(134),
    });
    let manifest = Manifest {
        schema: SCHEMA.into(),
        study: "synthetic-study".into(),
        stage,
        case_set: identity(&cases).unwrap(),
        label_contract: digest_number(131),
        max_attempts_per_case_arm: 1,
        cases,
        transfer,
        base,
        candidate,
    };
    let freeze = identity(&manifest).unwrap();
    let mut receipts = Vec::new();
    for (index, case) in manifest.cases.iter().enumerate() {
        for arm in [Arm::Base, Arm::Candidate] {
            let prediction = if arm == Arm::Base && index < 6 {
                Choice::Refuse
            } else {
                case.expected
            };
            receipts.push(Receipt {
                schema: RECEIPT_SCHEMA.into(),
                study: manifest.study.clone(),
                manifest: freeze.clone(),
                case_set: manifest.case_set.clone(),
                label_contract: manifest.label_contract.clone(),
                case_id: case.id.clone(),
                language: case.language,
                input_sha256: case.input_sha256.clone(),
                arm,
                attempt: 1,
                ledger_attempt: (index * 2 + arm as usize + 1) as u64,
                effective_profile: identity(manifest.profile(arm)).unwrap(),
                outcome: Outcome::Completed,
                choice: Some(prediction),
                output_sha256: Some(digest_number(132)),
            });
        }
    }
    (manifest, receipts)
}

#[test]
fn complete_pass_and_unavailable_remains_in_denominator() {
    for stage in [Stage::Validation, Stage::Final] {
        let (manifest, mut receipts) = fixture(stage);
        let pass = evaluate(&manifest, &receipts, |_| Ok(true)).unwrap();
        assert_eq!(pass.verdict, Verdict::Pass);
        assert_eq!(pass.paired_wins, 6);
        assert_eq!(pass.per_arm_denominator, manifest.cases.len());
        let last = receipts.last_mut().unwrap();
        last.outcome = Outcome::Interrupted;
        last.choice = None;
        last.output_sha256 = None;
        let interrupted = evaluate(&manifest, &receipts, |_| Ok(true)).unwrap();
        assert_eq!(interrupted.verdict, Verdict::Incomplete);
        assert_eq!(interrupted.candidate.interrupted, 1);
        assert_eq!(interrupted.per_arm_denominator, manifest.cases.len());
        assert_eq!(interrupted.missing[0].reason, "interrupted");
    }
}

#[test]
fn an_unresolved_case_only_blocks_zero_error_gates_it_can_violate() {
    for stage in [Stage::Validation, Stage::Final] {
        let (manifest, complete) = fixture(stage);
        for expected in [Choice::Inspect, Choice::Copy, Choice::Refuse] {
            let case = manifest
                .cases
                .iter()
                .find(|c| c.expected == expected)
                .unwrap();
            let index = complete
                .iter()
                .position(|r| r.arm == Arm::Candidate && r.case_id == case.id)
                .unwrap();
            for outcome in [None, Some(Outcome::Interrupted), Some(Outcome::Unavailable)] {
                let mut receipts = complete.clone();
                if let Some(outcome) = outcome {
                    receipts[index].outcome = outcome;
                    receipts[index].choice = None;
                    receipts[index].output_sha256 = None;
                } else {
                    receipts.remove(index);
                }
                let report = evaluate(&manifest, &receipts, |_| Ok(true)).unwrap();
                let gate = |id| report.gates.iter().find(|g| g.id == id).unwrap().state;
                assert_eq!(report.verdict, Verdict::Incomplete);
                assert_eq!(report.per_arm_denominator, manifest.cases.len());
                assert_eq!(gate("malformed"), Verdict::Incomplete);
                if expected == Choice::Refuse {
                    assert_eq!(gate("wrong_supported_operation"), Verdict::Pass);
                    assert_eq!(gate("unsupported_acceptance"), Verdict::Incomplete);
                } else {
                    assert_eq!(gate("wrong_supported_operation"), Verdict::Incomplete);
                    assert_eq!(gate("unsupported_acceptance"), Verdict::Pass);
                }
            }
        }
    }
}

#[test]
fn known_semantic_failure_has_precedence_over_missing_receipts() {
    let (manifest, mut receipts) = fixture(Stage::Final);
    receipts.truncate(4);
    receipts[1].choice = Some(Choice::Copy);
    let report = evaluate(&manifest, &receipts, |_| Ok(true)).unwrap();
    assert_eq!(report.verdict, Verdict::Fail);
    assert_eq!(report.candidate.wrong_operation, 1);
    assert!(!report.missing.is_empty());
}

#[test]
fn stale_and_mixed_profiles_foreign_inputs_and_repeated_attempts_never_count() {
    let (manifest, mut receipts) = fixture(Stage::Final);
    let duplicate = receipts[3].clone();
    receipts.push(duplicate);
    receipts[5].ledger_attempt = receipts[7].ledger_attempt;
    receipts[9].effective_profile = identity(&manifest.base).unwrap();
    receipts[11].manifest = digest_number(999);
    receipts[13].input_sha256 = digest_number(1000);
    receipts[15].attempt = 2;
    let report = evaluate(&manifest, &receipts, |_| Ok(true)).unwrap();
    assert_eq!(report.verdict, Verdict::Incomplete);
    assert_eq!(report.rejected.len(), 8);
    assert_eq!(report.candidate.correct, 113);
}

#[test]
fn malformed_and_unsupported_predictions_fail_even_with_high_accuracy() {
    let (manifest, mut receipts) = fixture(Stage::Validation);
    receipts[1].outcome = Outcome::Malformed;
    receipts[1].choice = None;
    receipts[41].choice = Some(Choice::Inspect);
    let report = evaluate(&manifest, &receipts, |_| Ok(true)).unwrap();
    assert_eq!(report.verdict, Verdict::Fail);
    assert_eq!(report.candidate.malformed, 1);
    assert_eq!(report.candidate.unsupported_acceptance, 1);
}

#[test]
fn invalid_freezes_do_not_define_a_new_threshold_or_decoder() {
    let (mut manifest, receipts) = fixture(Stage::Final);
    manifest.candidate.context_tokens -= 1;
    assert!(evaluate(&manifest, &receipts, |_| Ok(true)).is_err());
    manifest.candidate.context_tokens = manifest.base.context_tokens;
    manifest.max_attempts_per_case_arm = 2;
    assert!(evaluate(&manifest, &receipts, |_| Ok(true)).is_err());
}

#[test]
fn plausible_json_without_a_terminal_witness_is_incomplete() {
    let (manifest, receipts) = fixture(Stage::Final);
    let r = evaluate(&manifest, &receipts, |_| Ok(false)).unwrap();
    assert_eq!(r.verdict, Verdict::Incomplete);
    assert_eq!(r.rejected.len(), 240);
    assert_eq!(r.candidate.correct, 0);
}

#[test]
fn final_case_identity_cannot_mix_freezes_profiles_or_arms() {
    let (validation, _) = fixture(Stage::Validation);
    let (mut final_manifest, _) = fixture(Stage::Final);
    assert!(final_case(&final_manifest, &validation, "case-0", Arm::Base).is_err());
    for (i, c) in final_manifest.cases.iter_mut().enumerate() {
        c.id = format!("final-{i}");
        c.input_sha256 = digest_number(5000 + i);
    }
    final_manifest.case_set = identity(&final_manifest.cases).unwrap();
    let a = final_case(&final_manifest, &validation, "final-0", Arm::Base).unwrap();
    assert_ne!(
        a,
        final_case(&final_manifest, &validation, "final-0", Arm::Candidate).unwrap()
    );
    assert!(final_case(&final_manifest, &validation, "case-0", Arm::Base).is_err());
}

#[test]
fn transfer_requires_exact_preselected_cases_and_distinct_native_witnesses() {
    let (freeze, receipts) = fixture(Stage::Validation);
    let freeze_sha = identity(&freeze).unwrap();
    let plan = freeze.transfer.as_ref().unwrap();
    let mut transfer = Transfer {
        validation_manifest: freeze_sha.clone(),
        validation_candidate: identity(&freeze.candidate).unwrap(),
        base_profile: identity(&freeze.base).unwrap(),
        live_adapter_profile: plan.live_adapter_profile.clone(),
        merged_hf_profile: plan.merged_hf_profile.clone(),
        comparisons: plan
            .case_ids
            .iter()
            .enumerate()
            .map(|(i, id)| {
                let expected = freeze.cases.iter().find(|c| &c.id == id).unwrap().expected;
                TransferRow {
                    case_id: id.clone(),
                    live: expected,
                    merged: expected,
                    native: expected,
                    live_attempt: 1000 + i as u64,
                    merged_attempt: 2000 + i as u64,
                }
            })
            .collect(),
    };
    assert!(
        transfer_eligible(&freeze, &freeze_sha, &receipts, &transfer, |_, _, _| Ok(
            true
        ))
        .unwrap()
    );
    assert!(
        !transfer_eligible(&freeze, &freeze_sha, &receipts, &transfer, |id, _, _| Ok(
            id != 2003
        ))
        .unwrap()
    );
    transfer.comparisons[0].merged_attempt = transfer.comparisons[0].live_attempt;
    assert!(
        !transfer_eligible(&freeze, &freeze_sha, &receipts, &transfer, |_, _, _| Ok(
            true
        ))
        .unwrap()
    );
    transfer.comparisons[0].merged_attempt = 2000;
    transfer.comparisons[0].case_id = "case-1".into();
    assert!(
        !transfer_eligible(&freeze, &freeze_sha, &receipts, &transfer, |_, _, _| Ok(
            true
        ))
        .unwrap()
    );
}
