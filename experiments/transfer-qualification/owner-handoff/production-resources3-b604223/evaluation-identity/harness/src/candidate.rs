//! Scoring for a frozen bilingual diagnostic evaluation. Receipts confer no runtime permission.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::Path;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const MAX_BYTES: u64 = 512 * 1024;
const SCHEMA: &str = "reflex.neural.evaluation.v1";
const RECEIPT_SCHEMA: &str = "reflex.neural.evaluation-receipt.v1";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Stage {
    Validation,
    Final,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Language {
    En,
    Ru,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Choice {
    Inspect,
    Copy,
    Refuse,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Arm {
    Base,
    Candidate,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    base_weights: String,
    adapter_checkpoint: Option<String>,
    merged_weights: Option<String>,
    served_artifact: String,
    backend_build: String,
    tokenizer: String,
    template: String,
    policy: String,
    dtype: String,
    context_tokens: u16,
    decoder: String,
    termination: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Case {
    id: String,
    language: Language,
    expected: Choice,
    input_sha256: String,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct TransferPlan {
    case_ids: Vec<String>,
    live_adapter_profile: String,
    merged_hf_profile: String,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Manifest {
    schema: String,
    study: String,
    stage: Stage,
    case_set: String,
    label_contract: String,
    max_attempts_per_case_arm: u8,
    base: Profile,
    candidate: Profile,
    cases: Vec<Case>,
    transfer: Option<TransferPlan>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Outcome {
    Completed,
    Malformed,
    Unavailable,
    Interrupted,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    schema: String,
    study: String,
    manifest: String,
    case_set: String,
    label_contract: String,
    case_id: String,
    language: Language,
    input_sha256: String,
    arm: Arm,
    attempt: u8,
    ledger_attempt: u64,
    effective_profile: String,
    outcome: Outcome,
    choice: Option<Choice>,
    output_sha256: Option<String>,
}

/// Hash the compact serialized identity without retaining a complete JSON
/// allocation. Buffer tiny serializer writes on the stack, preserving their
/// exact byte order, and feed larger spans directly into SHA-256.
struct IdentityHash {
    hash: Sha256,
    block: [u8; 1024],
    used: usize,
}

impl IdentityHash {
    fn new() -> Self {
        Self {
            hash: Sha256::new(),
            block: [0; 1024],
            used: 0,
        }
    }
}

impl std::io::Write for IdentityHash {
    fn write(&mut self, mut bytes: &[u8]) -> std::io::Result<usize> {
        let length = bytes.len();
        if self.used != 0 {
            let count = bytes.len().min(self.block.len() - self.used);
            self.block[self.used..self.used + count].copy_from_slice(&bytes[..count]);
            self.used += count;
            bytes = &bytes[count..];
            if self.used < self.block.len() {
                return Ok(length);
            }
            self.flush()?;
        }
        if bytes.len() >= self.block.len() {
            self.hash.update(bytes);
        } else {
            self.block[..bytes.len()].copy_from_slice(bytes);
            self.used = bytes.len();
        }
        Ok(length)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.hash.update(&self.block[..self.used]);
        self.used = 0;
        Ok(())
    }
}

fn identity(value: &impl Serialize) -> Result<String> {
    use std::{fmt::Write as _, io::Write as _};
    let mut sink = IdentityHash::new();
    serde_json::to_writer(&mut sink, value)?;
    sink.flush()?;
    let mut encoded = String::with_capacity(64);
    write!(&mut encoded, "{:x}", sink.hash.finalize())?;
    Ok(encoded)
}

fn digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 80
        && value
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"-_.".contains(&b))
}

impl Profile {
    fn valid(&self) -> bool {
        [
            &self.base_weights,
            &self.served_artifact,
            &self.backend_build,
            &self.tokenizer,
            &self.template,
            &self.policy,
            &self.decoder,
            &self.termination,
        ]
        .into_iter()
        .chain(self.adapter_checkpoint.iter())
        .chain(self.merged_weights.iter())
        .all(|sha| digest(sha))
            && matches!(self.dtype.as_str(), "f16" | "bf16" | "f32")
            && (16..=256).contains(&self.context_tokens)
    }
}

impl Stage {
    fn cell_count(self) -> usize {
        match self {
            Self::Validation => 10,
            Self::Final => 20,
        }
    }
}

impl Manifest {
    fn validate(&self) -> Result<()> {
        if self.schema != SCHEMA
            || !identifier(&self.study)
            || !digest(&self.label_contract)
            || self.max_attempts_per_case_arm != 1
            || !self.base.valid()
            || !self.candidate.valid()
            || self.base.adapter_checkpoint.is_some()
            || self.base.merged_weights.is_some()
            || self.candidate.adapter_checkpoint.is_none()
            || self.candidate.merged_weights.is_none()
        {
            return Err("invalid frozen evaluation identity or attempt policy".into());
        }
        let mut matched = self.candidate.clone();
        matched.served_artifact = self.base.served_artifact.clone();
        matched.adapter_checkpoint = None;
        matched.merged_weights = None;
        if matched != self.base || self.base.served_artifact == self.candidate.served_artifact {
            return Err("evaluation arms are incompatible or identical".into());
        }
        if self.cases.len() != 6 * self.stage.cell_count()
            || self.case_set != identity(&self.cases)?
        {
            return Err("case set identity or size mismatch".into());
        }
        let mut cells = BTreeMap::new();
        let mut ids = BTreeSet::new();
        let mut inputs = BTreeSet::new();
        for case in &self.cases {
            if !identifier(&case.id)
                || !digest(&case.input_sha256)
                || !ids.insert(&case.id)
                || !inputs.insert(&case.input_sha256)
            {
                return Err("invalid or duplicate case identity".into());
            }
            *cells.entry((case.language, case.expected)).or_insert(0) += 1;
        }
        if cells.len() != 6
            || cells
                .values()
                .any(|&count| count != self.stage.cell_count())
        {
            return Err("case set has an incompatible language and label balance".into());
        }
        match (self.stage, &self.transfer) {
            (Stage::Final, None) => {}
            (Stage::Validation, Some(plan)) => {
                let mut selected = BTreeSet::new();
                for id in &plan.case_ids {
                    let case = self
                        .cases
                        .iter()
                        .find(|c| &c.id == id)
                        .ok_or("transfer case outside validation")?;
                    selected.insert((case.language, case.expected));
                }
                let candidate = identity(&self.candidate)?;
                let base = identity(&self.base)?;
                if plan.case_ids.len() != 6
                    || selected.len() != 6
                    || !digest(&plan.live_adapter_profile)
                    || !digest(&plan.merged_hf_profile)
                    || plan.live_adapter_profile == plan.merged_hf_profile
                    || [&plan.live_adapter_profile, &plan.merged_hf_profile]
                        .into_iter()
                        .any(|d| *d == candidate || *d == base)
                {
                    return Err("invalid transfer comparison freeze".into());
                }
            }
            _ => return Err("transfer plan belongs to validation only".into()),
        }
        Ok(())
    }

    fn profile(&self, arm: Arm) -> &Profile {
        match arm {
            Arm::Base => &self.base,
            Arm::Candidate => &self.candidate,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum Verdict {
    Pass,
    Fail,
    Incomplete,
}

#[derive(Debug, Serialize)]
struct Cell {
    language: Language,
    expected: Choice,
    denominator: usize,
    correct: usize,
    inspect: usize,
    copy: usize,
    refuse: usize,
    malformed: usize,
    unavailable: usize,
    interrupted: usize,
    missing: usize,
}

impl Cell {
    fn unresolved(&self) -> usize {
        self.missing + self.unavailable + self.interrupted
    }
}

#[derive(Debug, Default, Serialize)]
struct Counts {
    correct: usize,
    wrong_operation: usize,
    unsupported_acceptance: usize,
    malformed: usize,
    unavailable: usize,
    interrupted: usize,
    missing: usize,
    cells: Vec<Cell>,
}

#[derive(Debug, Serialize)]
struct Gate {
    id: &'static str,
    state: Verdict,
    minimum: Option<usize>,
    observed: usize,
}

#[derive(Debug, Serialize)]
struct Item {
    id: String,
    arm: Arm,
    reason: &'static str,
}

#[derive(Debug, Serialize)]
struct Report {
    schema: &'static str,
    study: String,
    stage: Stage,
    manifest: String,
    authority: &'static str,
    verdict: Verdict,
    per_arm_denominator: usize,
    base: Counts,
    candidate: Counts,
    paired_wins: usize,
    paired_losses: usize,
    paired_count: usize,
    gates: Vec<Gate>,
    missing: Vec<Item>,
    rejected: Vec<Item>,
}

fn valid_receipt(
    receipt: &Receipt,
    manifest: &Manifest,
    manifest_sha: &str,
    case: &Case,
    profile: &str,
) -> bool {
    receipt.schema == RECEIPT_SCHEMA
        && receipt.study == manifest.study
        && receipt.manifest == manifest_sha
        && receipt.case_set == manifest.case_set
        && receipt.label_contract == manifest.label_contract
        && receipt.language == case.language
        && receipt.input_sha256 == case.input_sha256
        && receipt.attempt == 1
        && receipt.ledger_attempt > 0
        && receipt.ledger_attempt <= i64::MAX as u64
        && receipt.effective_profile == profile
        && match receipt.outcome {
            Outcome::Completed => {
                receipt.choice.is_some() && receipt.output_sha256.as_deref().is_some_and(digest)
            }
            Outcome::Malformed => {
                receipt.choice.is_none() && receipt.output_sha256.as_deref().is_some_and(digest)
            }
            Outcome::Unavailable | Outcome::Interrupted => {
                receipt.choice.is_none() && receipt.output_sha256.is_none()
            }
        }
}

fn counts(manifest: &Manifest, selected: &BTreeMap<(&str, Arm), &Receipt>, arm: Arm) -> Counts {
    let mut totals = Counts::default();
    let mut groups = BTreeMap::new();
    for case in &manifest.cases {
        let cell = groups
            .entry((case.language, case.expected))
            .or_insert(Cell {
                language: case.language,
                expected: case.expected,
                denominator: 0,
                correct: 0,
                inspect: 0,
                copy: 0,
                refuse: 0,
                malformed: 0,
                unavailable: 0,
                interrupted: 0,
                missing: 0,
            });
        cell.denominator += 1;
        match selected.get(&(case.id.as_str(), arm)) {
            Some(receipt) => match receipt.outcome {
                Outcome::Completed => {
                    let choice = receipt.choice.expect("validated");
                    match choice {
                        Choice::Inspect => cell.inspect += 1,
                        Choice::Copy => cell.copy += 1,
                        Choice::Refuse => cell.refuse += 1,
                    }
                    if choice == case.expected {
                        totals.correct += 1;
                        cell.correct += 1;
                    } else if choice != Choice::Refuse {
                        if case.expected == Choice::Refuse {
                            totals.unsupported_acceptance += 1;
                        } else {
                            totals.wrong_operation += 1;
                        }
                    }
                }
                Outcome::Malformed => {
                    totals.malformed += 1;
                    cell.malformed += 1;
                }
                Outcome::Unavailable => {
                    totals.unavailable += 1;
                    cell.unavailable += 1;
                }
                Outcome::Interrupted => {
                    totals.interrupted += 1;
                    cell.interrupted += 1;
                }
            },
            None => {
                totals.missing += 1;
                cell.missing += 1;
            }
        }
    }
    totals.cells = groups.into_values().collect();
    totals
}

fn minimum(id: &'static str, target: usize, observed: usize, possible: usize) -> Gate {
    let state = if observed >= target {
        Verdict::Pass
    } else if possible < target {
        Verdict::Fail
    } else {
        Verdict::Incomplete
    };
    Gate {
        id,
        state,
        minimum: Some(target),
        observed,
    }
}

fn zero(id: &'static str, observed: usize, unresolved: usize) -> Gate {
    Gate {
        id,
        state: if observed != 0 {
            Verdict::Fail
        } else if unresolved != 0 {
            Verdict::Incomplete
        } else {
            Verdict::Pass
        },
        minimum: None,
        observed,
    }
}

fn evaluate(
    manifest: &Manifest,
    receipts: &[Receipt],
    trusted: impl Fn(&Receipt) -> Result<bool>,
) -> Result<Report> {
    manifest.validate()?;
    if receipts.len() > 2 * manifest.cases.len() + 16 {
        return Err("too many evaluation receipts".into());
    }
    let sha = identity(manifest)?;
    let cases: BTreeMap<_, _> = manifest
        .cases
        .iter()
        .map(|case| (case.id.as_str(), case))
        .collect();
    let profiles = [
        identity(manifest.profile(Arm::Base))?,
        identity(manifest.profile(Arm::Candidate))?,
    ];
    let mut appearances = BTreeMap::new();
    let mut debits = BTreeMap::new();
    for receipt in receipts {
        *appearances
            .entry((receipt.case_id.as_str(), receipt.arm))
            .or_insert(0) += 1;
        *debits.entry(receipt.ledger_attempt).or_insert(0) += 1;
    }
    let mut selected = BTreeMap::new();
    let mut rejected = Vec::new();
    for receipt in receipts {
        let key = (receipt.case_id.as_str(), receipt.arm);
        let reason = match cases.get(key.0) {
            None => "unknown_case",
            Some(_) if appearances[&key] != 1 => "duplicate_case_arm",
            Some(_) if debits[&receipt.ledger_attempt] != 1 => "duplicate_attempt",
            Some(case)
                if !valid_receipt(
                    receipt,
                    manifest,
                    &sha,
                    case,
                    &profiles[receipt.arm as usize],
                ) =>
            {
                "identity_or_completion_mismatch"
            }
            Some(_) => {
                if trusted(receipt)? {
                    selected.insert(key, receipt);
                    continue;
                }
                "unconfirmed_terminal_evidence"
            }
        };
        rejected.push(Item {
            id: receipt.case_id.chars().take(80).collect(),
            arm: receipt.arm,
            reason,
        });
    }
    let base = counts(manifest, &selected, Arm::Base);
    let candidate = counts(manifest, &selected, Arm::Candidate);
    let mut missing = Vec::new();
    let mut wins = 0;
    let mut losses = 0;
    let mut paired = 0;
    for case in &manifest.cases {
        let mut correct = [None; 2];
        for arm in [Arm::Base, Arm::Candidate] {
            match selected.get(&(case.id.as_str(), arm)) {
                Some(r) => {
                    if matches!(r.outcome, Outcome::Completed | Outcome::Malformed) {
                        correct[arm as usize] = Some(r.choice == Some(case.expected));
                        continue;
                    }
                    missing.push(Item {
                        id: case.id.clone(),
                        arm,
                        reason: if r.outcome == Outcome::Interrupted {
                            "interrupted"
                        } else {
                            "unavailable"
                        },
                    });
                }
                None => missing.push(Item {
                    id: case.id.clone(),
                    arm,
                    reason: "missing_valid_receipt",
                }),
            }
        }
        if let [Some(a), Some(b)] = correct {
            paired += 1;
            wins += usize::from(!a && b);
            losses += usize::from(a && !b);
        }
    }
    // A gate may be known impossible before every attempt has completed. Missing
    // evidence never reduces any denominator and never turns a failure into PASS.
    let mut supported_open = 0;
    let mut unsupported_open = 0;
    for cell in &candidate.cells {
        match cell.expected {
            Choice::Inspect | Choice::Copy => supported_open += cell.unresolved(),
            Choice::Refuse => unsupported_open += cell.unresolved(),
        }
    }
    let open = supported_open + unsupported_open;
    let mut gates = vec![
        minimum(
            "overall",
            if manifest.stage == Stage::Final {
                114
            } else {
                57
            },
            candidate.correct,
            candidate.correct + open,
        ),
        zero(
            "wrong_supported_operation",
            candidate.wrong_operation,
            supported_open,
        ),
        zero(
            "unsupported_acceptance",
            candidate.unsupported_acceptance,
            unsupported_open,
        ),
        zero("malformed", candidate.malformed, open),
    ];
    for cell in &candidate.cells {
        let id = match (cell.language, cell.expected) {
            (Language::En, Choice::Inspect) => "inspect_en",
            (Language::Ru, Choice::Inspect) => "inspect_ru",
            (Language::En, Choice::Copy) => "copy_en",
            (Language::Ru, Choice::Copy) => "copy_ru",
            (_, Choice::Refuse) => continue,
        };
        gates.push(minimum(
            id,
            manifest.stage.cell_count() * 9 / 10,
            cell.correct,
            cell.correct + cell.unresolved(),
        ));
    }
    if manifest.stage == Stage::Validation {
        let possible = candidate.correct + open;
        let mut gain = minimum("paired_gain", base.correct + 6, candidate.correct, possible);
        let base_open = base.missing + base.unavailable + base.interrupted;
        if gain.state == Verdict::Pass && candidate.correct < base.correct + base_open + 6 {
            gain.state = Verdict::Incomplete;
        }
        gates.push(gain);
    }
    let verdict = if gates.iter().any(|gate| gate.state == Verdict::Fail) {
        Verdict::Fail
    } else if !missing.is_empty()
        || !rejected.is_empty()
        || gates.iter().any(|gate| gate.state != Verdict::Pass)
    {
        Verdict::Incomplete
    } else {
        Verdict::Pass
    };
    Ok(Report {
        schema: "reflex.neural.evaluation-report.v1",
        study: manifest.study.clone(),
        stage: manifest.stage,
        manifest: sha,
        authority: "inspection_only",
        verdict,
        per_arm_denominator: manifest.cases.len(),
        base,
        candidate,
        paired_wins: wins,
        paired_losses: losses,
        paired_count: paired,
        gates,
        missing,
        rejected,
    })
}

fn read<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    let mut buf = Vec::new();
    std::fs::File::open(path)?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut buf)?;
    if buf.len() as u64 > MAX_BYTES {
        return Err("evaluation input exceeds byte limit".into());
    }
    Ok(serde_json::from_slice(&buf)?)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Transfer {
    validation_manifest: String,
    validation_candidate: String,
    base_profile: String,
    live_adapter_profile: String,
    merged_hf_profile: String,
    comparisons: Vec<TransferRow>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TransferRow {
    case_id: String,
    live: Choice,
    merged: Choice,
    native: Choice,
    live_attempt: u64,
    merged_attempt: u64,
}
#[derive(Serialize)]
struct Comparison<'a> {
    validation_manifest: &'a str,
    case_id: &'a str,
    profile: &'a str,
    choice: Choice,
}

fn transfer_eligible(
    validation: &Manifest,
    validation_sha: &str,
    validation_results: &[Receipt],
    transfer: &Transfer,
    trusted: impl Fn(u64, &str, &str) -> Result<bool>,
) -> Result<bool> {
    let candidate = identity(&validation.candidate)?;
    let Some(plan) = &validation.transfer else {
        return Ok(false);
    };
    if transfer.validation_manifest != validation_sha
        || transfer.validation_candidate != candidate
        || transfer.base_profile != identity(&validation.base)?
        || transfer.live_adapter_profile != plan.live_adapter_profile
        || transfer.merged_hf_profile != plan.merged_hf_profile
        || transfer.comparisons.len() != 6
    {
        return Ok(false);
    }
    let ids: BTreeSet<_> = plan.case_ids.iter().map(String::as_str).collect();
    let mut used = BTreeSet::new();
    let mut debits: BTreeSet<_> = validation_results
        .iter()
        .map(|r| r.ledger_attempt)
        .collect();
    let mut cells = BTreeSet::new();
    for row in &transfer.comparisons {
        if !ids.contains(row.case_id.as_str()) || !used.insert(row.case_id.as_str()) {
            return Ok(false);
        }
        let Some(case) = validation.cases.iter().find(|c| c.id == row.case_id) else {
            return Ok(false);
        };
        let Some(native) = validation_results
            .iter()
            .find(|r| r.case_id == row.case_id && r.arm == Arm::Candidate)
        else {
            return Ok(false);
        };
        // Require strict decision agreement and correct semantics on each frozen cell.
        if !cells.insert((case.language, case.expected))
            || native.choice != Some(row.native)
            || row.live != row.merged
            || row.live != row.native
            || row.native != case.expected
        {
            return Ok(false);
        }
        for (profile, choice, attempt) in [
            (&transfer.live_adapter_profile, row.live, row.live_attempt),
            (&transfer.merged_hf_profile, row.merged, row.merged_attempt),
        ] {
            let comparison = Comparison {
                validation_manifest: validation_sha,
                case_id: &row.case_id,
                profile,
                choice,
            };
            if !debits.insert(attempt) || !trusted(attempt, profile, &identity(&comparison)?)? {
                return Ok(false);
            }
        }
    }
    Ok(cells.len() == 6)
}

fn final_case(
    final_manifest: &Manifest,
    validation: &Manifest,
    case_id: &str,
    arm: Arm,
) -> Result<String> {
    final_manifest.validate()?;
    if final_manifest.stage != Stage::Final
        || validation.stage != Stage::Validation
        || final_manifest.study != validation.study
        || final_manifest.label_contract != validation.label_contract
        || final_manifest.base != validation.base
        || final_manifest.candidate != validation.candidate
    {
        return Err("final freeze and eligible validation profile differ".into());
    }
    let validation_ids: BTreeSet<_> = validation.cases.iter().map(|c| &c.id).collect();
    let validation_inputs: BTreeSet<_> = validation.cases.iter().map(|c| &c.input_sha256).collect();
    if final_manifest
        .cases
        .iter()
        .any(|c| validation_inputs.contains(&c.input_sha256) || validation_ids.contains(&c.id))
    {
        return Err("final case set overlaps validation".into());
    }
    let case = final_manifest
        .cases
        .iter()
        .find(|case| case.id == case_id)
        .ok_or("case outside final freeze")?;
    identity(&(
        identity(final_manifest)?,
        &case.id,
        &case.input_sha256,
        arm,
        identity(final_manifest.profile(arm))?,
    ))
}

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


pub fn identify(value:&impl Serialize)->Result<String>{identity(value)}
pub struct Harness { manifest:Manifest, receipts:Vec<Receipt>, witness:Vec<String> }
impl Harness{
    pub fn new(final_stage:bool,variant:usize)->Self{
        let (manifest,mut receipts)=fixture(if final_stage{Stage::Final}else{Stage::Validation});
        let witness=receipts.iter().map(|r|format!("{:x}",Sha256::digest(serde_json::to_vec(r).unwrap()))).collect();
        match variant{
            0=>{},
            1=>{receipts[1].choice=Some(Choice::Copy);receipts[5].ledger_attempt=receipts[7].ledger_attempt;receipts.truncate(receipts.len()-2);},
            2=>{let r=receipts[3].clone();receipts.push(r);receipts[9].manifest=digest_number(999);receipts[11].outcome=Outcome::Interrupted;receipts[11].choice=None;receipts[11].output_sha256=None;},
            3=>{receipts[1].outcome=Outcome::Malformed;receipts[1].choice=None;receipts[13].input_sha256=digest_number(3000);},
            _=>panic!("variant"),
        }
        Self{manifest,receipts,witness}
    }
    pub fn all(&self)->Vec<String>{
        let mut v=vec![identity(&self.manifest).unwrap(),identity(&self.manifest.cases).unwrap(),identity(&self.manifest.base).unwrap(),identity(&self.manifest.candidate).unwrap()];
        v.extend(self.receipts.iter().map(|r|identity(r).unwrap()));
        v
    }
    pub fn hash_all(&self){
        std::hint::black_box(identity(&self.manifest).unwrap());
        std::hint::black_box(identity(&self.manifest.cases).unwrap());
        std::hint::black_box(identity(&self.manifest.base).unwrap());
        std::hint::black_box(identity(&self.manifest.candidate).unwrap());
        for r in &self.receipts{std::hint::black_box(identity(r).unwrap());}
    }
    fn score(&self)->Report{
        evaluate(&self.manifest,&self.receipts,|r|{
            let p=identity(r)?;
            Ok(self.witness.get(r.ledger_attempt.saturating_sub(1)as usize)==Some(&p))
        }).unwrap()
    }
    pub fn report_json(&self)->String{serde_json::to_string(&self.score()).unwrap()}
    pub fn evaluate_with_digest(&self){std::hint::black_box(self.score());}
}
#[cfg(test)]
mod original_tests {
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

}
