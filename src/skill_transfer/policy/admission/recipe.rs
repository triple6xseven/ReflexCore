//! A portable *recipe*, not an authenticated checkpoint. Restore reissues
//! only known local TRAIN allocations, checks exact actual manifests and
//! candidate lineage at every stage, then returns a new in-process token.
//! Imported reports, capsules and expected hashes are never authority.
use super::*;
use std::io::Read;
pub(super) mod contextual;

const SCHEMA: &str = "reflexcore.transfer.owned-recipe.v1";
const PROTOCOL: &str = "owned.pending-effect.fixture-admission.table.v1";
const MAX_RECIPE_BYTES: usize = 256 * 1024;
const MAX_STAGES: usize = 32;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum WireDomain {
    Source,
    Target,
    Journal,
}
impl WireDomain {
    fn domain(self) -> Domain {
        match self {
            Self::Source => Domain::Source,
            Self::Target => Domain::Target,
            Self::Journal => Domain::Journal,
        }
    }
    fn from_label(s: &str) -> TransferResult<Self> {
        match s {
            "source" => Ok(Self::Source),
            "target" => Ok(Self::Target),
            "journal" => Ok(Self::Journal),
            _ => Err("invalid owned recipe domain".into()),
        }
    }
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Acquisition {
    Teacher,
    PreviousAdmitted,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct CaseRef {
    ordinal: u16,
    case_id: String,
    configuration_sha256: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Stage {
    domain: WireDomain,
    acquisition: Acquisition,
    cases: Vec<CaseRef>,
    collector_policy_sha256: String,
    parent_capsule_sha256: Option<String>,
    parent_lineage_sha256: Option<String>,
    batch_manifest_sha256: String,
    full_corpus_sha256: String,
    fit_corpus_sha256: Option<String>,
    credited_configurations: Vec<String>,
    expected_capsule_sha256: String,
    expected_lineage_sha256: String,
    cumulative_credited_configurations: usize,
    cumulative_charged_starts: usize,
    generation: usize,
    fitted: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Recipe {
    schema: String,
    protocol: String,
    contract_sha256: String,
    issuer_implementation_sha256: String,
    stages: Vec<Stage>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Export {
    recipe: Recipe,
    recipe_sha256: String,
}
impl Export {
    fn new(recipe: Recipe) -> TransferResult<Self> {
        let recipe_sha256 = canonical_digest(SCHEMA, &recipe)?;
        Ok(Self {
            recipe,
            recipe_sha256,
        })
    }
}
// This is an implementation-change indicator, not an authenticity secret.
// A changed build must replay and match every exact stage before restoring;
// an incompatible protocol/contract refuses before any fixture reset.
fn implementation_sha256() -> TransferResult<String> {
    canonical_digest(
        "reflexcore.transfer.recipe-issuer-implementation.v1",
        &[
            sha256(include_bytes!("../../fixtures.rs")),
            sha256(include_bytes!("../../fixtures/journal.rs")),
            sha256(include_bytes!("../../contract.rs")),
            sha256(include_bytes!("../../policy.rs")),
            sha256(include_bytes!("../admission.rs")),
            sha256(include_bytes!("../../capsule.rs")),
            sha256(include_bytes!("../../corpus.rs")),
            sha256(include_bytes!("recipe.rs")),
        ],
    )
}
fn stage(
    parent: Option<&Candidate>,
    batch: &Batch,
    candidate: &Candidate,
) -> TransferResult<Stage> {
    let mut expected_credited = parent.map(|p| p.credited.clone()).unwrap_or_default();
    let mut expected_attempted = parent.map(|p| p.attempted.clone()).unwrap_or_default();
    if !expected_credited.is_disjoint(&batch.credited)
        || !expected_attempted.is_disjoint(&batch.attempted)
    {
        return Err("cannot export repeated owned recipe stage".into());
    }
    expected_credited.extend(batch.credited.iter().cloned());
    expected_attempted.extend(batch.attempted.iter().cloned());
    let parent_digest = parent.map(|p| p.capsule.digest()).transpose()?;
    if candidate.last_batch_manifest != batch.manifest_sha256
        || candidate.credited != expected_credited
        || candidate.attempted != expected_attempted
        || candidate.cumulative_charged_starts != expected_attempted.len()
        || candidate.generation
            != parent.map_or(0, |p| p.generation) + usize::from(candidate.fitted)
        || candidate.fitted != batch.eligible.is_some()
        || (candidate.fitted
            && (candidate.capsule.parent_sha256 != parent_digest
                || Some(candidate.capsule.corpus_sha256.as_str())
                    != batch.audit.fit_corpus_sha256.as_deref()))
        || (!candidate.fitted
            && parent_digest.as_deref() != Some(candidate.capsule.digest()?.as_str()))
    {
        return Err("candidate does not belong to exported owned recipe stage".into());
    }
    Ok(Stage {
        domain: WireDomain::from_label(batch.audit.domain)?,
        acquisition: match batch.audit.collector {
            Collector::Teacher => Acquisition::Teacher,
            Collector::Admitted { .. } => Acquisition::PreviousAdmitted,
        },
        cases: batch
            .audit
            .attempts
            .iter()
            .map(|a| CaseRef {
                ordinal: a.case,
                case_id: a.case_id.clone(),
                configuration_sha256: a.configuration_sha256.clone(),
            })
            .collect(),
        collector_policy_sha256: batch.audit.policy_sha256.clone(),
        parent_capsule_sha256: parent.map(|p| p.capsule.digest()).transpose()?,
        parent_lineage_sha256: parent.map(|p| p.lineage_sha256.clone()),
        batch_manifest_sha256: batch.manifest_sha256.clone(),
        full_corpus_sha256: batch.audit.full_corpus_sha256.clone(),
        fit_corpus_sha256: batch.audit.fit_corpus_sha256.clone(),
        credited_configurations: batch.credited.iter().cloned().collect(),
        expected_capsule_sha256: candidate.capsule.digest()?,
        expected_lineage_sha256: candidate.lineage_sha256.clone(),
        cumulative_credited_configurations: candidate.credited.len(),
        cumulative_charged_starts: candidate.cumulative_charged_starts,
        generation: candidate.generation,
        fitted: candidate.fitted,
    })
}
fn make_recipe(stages: Vec<Stage>) -> TransferResult<Export> {
    Export::new(Recipe {
        schema: SCHEMA.into(),
        protocol: PROTOCOL.into(),
        contract_sha256: super::super::super::contract::Contract::pending().digest()?,
        issuer_implementation_sha256: implementation_sha256()?,
        stages,
    })
}
/// Strict, bounded recipe parser. The expected digest is separately supplied
/// by the caller. A coherent caller-created alternate recipe still is not
/// proof that any prior execution occurred.
fn read(input: impl Read, pinned_sha: &str, max_starts: usize) -> TransferResult<Export> {
    let mut bytes = Vec::new();
    input
        .take((MAX_RECIPE_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| "could not read owned replay recipe".to_owned())?;
    if bytes.len() > MAX_RECIPE_BYTES {
        return Err("owned recipe exceeds byte limit".into());
    }
    let export: Export =
        serde_json::from_slice(&bytes).map_err(|_| "invalid owned recipe format".to_owned())?;
    preflight(&export, pinned_sha, max_starts)?;
    Ok(export)
}
fn preflight(export: &Export, pinned_sha: &str, max_starts: usize) -> TransferResult<()> {
    let r = &export.recipe;
    if r.schema != SCHEMA
        || r.protocol != PROTOCOL
        || r.contract_sha256 != super::super::super::contract::Contract::pending().digest()?
        || !valid_hash(&r.issuer_implementation_sha256)
        || !valid_hash(pinned_sha)
        || export.recipe_sha256 != pinned_sha
        || canonical_digest(SCHEMA, r)? != pinned_sha
        || !(1..=MAX_STAGES).contains(&r.stages.len())
        || max_starts == 0
        || max_starts > MAX_LINEAGE_STARTS
    {
        return Err("unsupported, mismatched or unbounded owned recipe".into());
    }
    let mut charged = 0usize;
    let mut credited = BTreeSet::new();
    let mut attempted = BTreeSet::new();
    let mut previous: Option<&Stage> = None;
    for s in &r.stages {
        let ordinals: Vec<_> = s.cases.iter().map(|c| c.ordinal).collect();
        check_plan(&ordinals)?;
        charged = charged
            .checked_add(ordinals.len())
            .filter(|&n| n <= max_starts && n <= MAX_LINEAGE_STARTS)
            .ok_or("owned recipe exceeds explicitly permitted replay allocation")?;
        if s.cumulative_charged_starts != charged
            || s.parent_capsule_sha256.as_deref()
                != previous.map(|p| p.expected_capsule_sha256.as_str())
            || s.parent_lineage_sha256.as_deref()
                != previous.map(|p| p.expected_lineage_sha256.as_str())
            || s.collector_policy_sha256
                != match s.acquisition {
                    Acquisition::Teacher => TeacherPolicy.revision(),
                    Acquisition::PreviousAdmitted => previous
                        .ok_or("first recipe stage cannot use an admitted collector")?
                        .expected_capsule_sha256
                        .clone(),
                }
            || ![
                &s.batch_manifest_sha256,
                &s.full_corpus_sha256,
                &s.expected_capsule_sha256,
                &s.expected_lineage_sha256,
                &s.collector_policy_sha256,
            ]
            .iter()
            .all(|x| valid_hash(x))
            || s.fit_corpus_sha256.as_ref().is_some_and(|x| !valid_hash(x))
            || s.credited_configurations.windows(2).any(|p| p[0] >= p[1])
            || s.fitted != !s.credited_configurations.is_empty()
            || s.fitted != s.fit_corpus_sha256.is_some()
            || s.generation != previous.map_or(0, |p| p.generation) + usize::from(s.fitted)
            || previous.is_none() && !s.fitted
            || previous.is_some_and(|p| p.expected_lineage_sha256 == s.expected_lineage_sha256)
            || (s.fitted
                && previous.is_some_and(|p| p.expected_capsule_sha256 == s.expected_capsule_sha256))
            || (!s.fitted
                && previous.is_none_or(|p| p.expected_capsule_sha256 != s.expected_capsule_sha256))
        {
            return Err("owned recipe stage order, provenance or accounting mismatch".into());
        }
        let mut configs = BTreeSet::new();
        for c in &s.cases {
            if c.case_id != fixture_case_id(s.domain.domain(), Split::Train, c.ordinal)
                || c.configuration_sha256
                    != fixture_config_id(s.domain.domain(), Split::Train, c.ordinal)
                || !attempted.insert(attempt_key(
                    s.domain.domain(),
                    c.ordinal,
                    &s.collector_policy_sha256,
                )?)
                || (s.acquisition == Acquisition::PreviousAdmitted
                    && credited.contains(&c.configuration_sha256))
            {
                return Err("owned recipe contains foreign or repeated allocation".into());
            }
            configs.insert(c.configuration_sha256.clone());
        }
        for c in &s.credited_configurations {
            if !configs.contains(c) || !credited.insert(c.clone()) {
                return Err(
                    "owned recipe claims unsupported or repeated configuration credit".into(),
                );
            }
        }
        if credited.len() != s.cumulative_credited_configurations {
            return Err("owned recipe cumulative credit mismatch".into());
        }
        previous = Some(s);
    }
    Ok(())
}
/// New local capability only after actual execution of every stage. No
/// Deserialize/Clone or raw capsule constructor.
pub(in crate::skill_transfer) struct Requalified {
    candidate: Candidate,
    export: Export,
    replayed_starts: usize,
    replayed_decisions: usize,
    current_implementation_sha256: String,
}
pub(in crate::skill_transfer) struct Continuation {
    pub(in crate::skill_transfer) state: Requalified,
    pub(super) audit: BatchAudit,
    pub(super) candidate_audit: CandidateAudit,
    pub(super) behavior: BehaviorComparison,
}
impl Requalified {
    pub(in crate::skill_transfer) fn capsule(&self) -> &CapsuleV1 {
        &self.candidate.capsule
    }
    pub(in crate::skill_transfer) fn recipe_json(&self) -> TransferResult<Vec<u8>> {
        let bytes = serde_json::to_vec(&self.export).map_err(|e| e.to_string())?;
        if bytes.len() > MAX_RECIPE_BYTES {
            return Err("owned recipe export exceeds byte limit".into());
        }
        Ok(bytes)
    }
    /// Explicit new allocation after exact replay; a rejected prefix never
    /// reaches this function. Same capsule with a different lineage cannot
    /// be substituted. Consumes the old capability; the extended recipe is
    /// a distinct export, not a mutation of the original file.
    pub(in crate::skill_transfer) fn resume_owned(
        self,
        domain: Domain,
        ordinals: &[u16],
        allowed_new_starts: usize,
    ) -> TransferResult<Continuation> {
        if ordinals.len() > allowed_new_starts || self.export.recipe.stages.len() >= MAX_STAGES {
            return Err("new owned allocation exceeds resume budget".into());
        }
        let batch = collect_candidate(&self.candidate, domain, ordinals)?;
        self.continue_batch(batch)
    }
    // A shared predeclared teacher batch permits a fair target-only fit and
    // adaptation on exactly the same paid demonstrations.
    pub(super) fn adapt_teacher_batch(
        self,
        batch: Batch,
        allowed_new_starts: usize,
    ) -> TransferResult<Continuation> {
        if !matches!(batch.audit.collector, Collector::Teacher)
            || batch.audit.charged_starts > allowed_new_starts
            || self.export.recipe.stages.len() >= MAX_STAGES
        {
            return Err("invalid owned teacher adaptation allocation".into());
        }
        self.continue_batch(batch)
    }
    pub(super) fn export_snapshot(&self) -> Export {
        self.export.clone()
    }
    // Actual candidate-collected TRAIN batch, reused as the frozen baseline
    // of an additional research fork study; ordinary refit is a separate
    // controlled continuation on exactly these paid cases.
    pub(super) fn collect_research_baseline(
        &self,
        domain: Domain,
        ordinals: &[u16],
        limit: usize,
    ) -> TransferResult<Batch> {
        if ordinals.len() > limit || self.export.recipe.stages.len() >= MAX_STAGES {
            return Err("research baseline budget exceeded".into());
        }
        collect_candidate(&self.candidate, domain, ordinals)
    }
    pub(super) fn fit_research_baseline(self, batch: Batch) -> TransferResult<Continuation> {
        if !matches!(batch.audit.collector, Collector::Admitted { .. })
            || self.export.recipe.stages.len() >= MAX_STAGES
        {
            return Err("invalid research baseline admission".into());
        }
        self.continue_batch(batch)
    }
    fn continue_batch(self, batch: Batch) -> TransferResult<Continuation> {
        let candidate = fit_batch(Some(&self.candidate), &batch)?;
        let behavior = compare_behavior(
            &load(&self.candidate.capsule)?,
            &load(&candidate.capsule)?,
            batch.raw(),
        )?;
        let candidate_audit = candidate.audit()?;
        let mut r = self.export.recipe;
        r.issuer_implementation_sha256 = self.current_implementation_sha256.clone();
        r.stages
            .push(stage(Some(&self.candidate), &batch, &candidate)?);
        let export = Export::new(r)?;
        preflight(&export, &export.recipe_sha256, MAX_LINEAGE_STARTS)?;
        Ok(Continuation {
            state: Requalified {
                candidate,
                export,
                replayed_starts: self.replayed_starts,
                replayed_decisions: self.replayed_decisions,
                current_implementation_sha256: self.current_implementation_sha256,
            },
            audit: batch.audit,
            candidate_audit,
            behavior,
        })
    }
}
/// Requalification is a bounded explicit owned-fixture operation, never a
/// side effect of inspect-capsule, raw fit, or causal inspection.
pub(in crate::skill_transfer) fn replay(
    input: impl Read,
    pinned_sha: &str,
    max_starts: usize,
) -> TransferResult<Requalified> {
    let export = read(input, pinned_sha, max_starts)?;
    let mut candidate = None;
    let mut replayed_starts = 0usize;
    let mut replayed_decisions = 0usize;
    for (index, expected) in export.recipe.stages.iter().enumerate() {
        let ordinals: Vec<_> = expected.cases.iter().map(|c| c.ordinal).collect();
        let acquisition = match expected.acquisition {
            Acquisition::Teacher => collect_teacher(expected.domain.domain(), &ordinals),
            Acquisition::PreviousAdmitted => collect_candidate(
                candidate.as_ref().ok_or("missing replay parent")?,
                expected.domain.domain(),
                &ordinals,
            ),
        };
        let batch=acquisition.map_err(|_|format!("owned recipe stage {} acquisition aborted after {} complete prior starts; partial stage cost not certified",index+1,replayed_starts))?;
        replayed_starts += batch.audit.charged_starts;
        replayed_decisions += batch
            .raw
            .episodes
            .iter()
            .map(|e| e.decisions.len())
            .sum::<usize>();
        // Fail closed on changed actual evidence BEFORE fitting or opening the
        // next allocation. In particular, a valid digest string isn't proof.
        if batch.manifest_sha256 != expected.batch_manifest_sha256
            || batch.audit.full_corpus_sha256 != expected.full_corpus_sha256
            || batch.audit.fit_corpus_sha256 != expected.fit_corpus_sha256
        {
            return Err(format!(
                "owned recipe actual readback manifest diverged at stage {}; {} physical starts completed",
                index + 1,replayed_starts
            ));
        }
        let next = fit_batch(candidate.as_ref(), &batch).map_err(|_| {
            format!(
                "owned recipe fit refused at stage {}; {} physical starts completed",
                index + 1,
                replayed_starts
            )
        })?;
        if stage(candidate.as_ref(), &batch, &next)? != *expected {
            return Err(format!(
                "owned recipe actual capsule or lineage diverged at stage {}; {} physical starts completed",
                index + 1,replayed_starts
            ));
        }
        candidate = Some(next);
    }
    Ok(Requalified {
        candidate: candidate.ok_or("empty owned replay")?,
        export,
        replayed_starts,
        replayed_decisions,
        current_implementation_sha256: implementation_sha256()?,
    })
}

#[derive(Debug, Serialize)]
pub(in crate::skill_transfer) struct Report {
    schema: &'static str,
    scope: &'static str,
    verdict: &'static str,
    active_in_core: bool,
    auto_approved: bool,
    original_recipe: Export,
    replayed_capsule_sha256: String,
    replayed_lineage_sha256: String,
    replayed_physical_starts: usize,
    replayed_decisions: usize,
    reconstructed_logical_starts: usize,
    issuer_implementation_changed: bool,
    new_resume_starts: usize,
    resume_audit: BatchAudit,
    resumed_recipe: Export,
    resumed_candidate: CandidateAudit,
    resume_vs_requalified: BehaviorComparison,
}
pub(super) fn study(
    source: &Batch,
    parent: &Candidate,
    target: &Batch,
    adapted: &Candidate,
    autonomous: &Batch,
    successor: &Candidate,
) -> TransferResult<(Report, Requalified)> {
    let original_recipe = make_recipe(vec![
        stage(None, source, parent)?,
        stage(Some(parent), target, adapted)?,
        stage(Some(adapted), autonomous, successor)?,
    ])?;
    let input = serde_json::to_vec(&original_recipe).map_err(|e| e.to_string())?;
    // The exported recipe alone is supplied on restore; no original capsule
    // or sealed batch enters the replay path.
    let restored = replay(input.as_slice(), &original_recipe.recipe_sha256, 72)?;
    let replayed_capsule_sha256 = restored.capsule().digest()?;
    let replayed_lineage_sha256 = restored.candidate.lineage_sha256.clone();
    if replayed_capsule_sha256 != successor.capsule.digest()?
        || replayed_lineage_sha256 != successor.lineage_sha256
        || restored.candidate.credited != successor.credited
        || restored.candidate.attempted != successor.attempted
    {
        return Err("owned recipe reconstruction did not reproduce exact candidate ledger".into());
    }
    let issuer_implementation_changed = original_recipe.recipe.issuer_implementation_sha256
        != restored.current_implementation_sha256;
    let replayed_physical_starts = restored.replayed_starts;
    let replayed_decisions = restored.replayed_decisions;
    let reconstructed_logical_starts = restored.candidate.cumulative_charged_starts;
    // Serialize the independently rebuilt recipe through the actual API,
    // before any further collection.
    if read(
        restored.recipe_json()?.as_slice(),
        &original_recipe.recipe_sha256,
        72,
    )?
    .recipe_sha256
        != original_recipe.recipe_sha256
    {
        return Err("requalified recipe export identity changed".into());
    }
    let Continuation {
        state: resumed,
        audit: resume_audit,
        candidate_audit: resumed_candidate,
        behavior: resume_vs_requalified,
    } = restored.resume_owned(Domain::Target, &(24..32).collect::<Vec<_>>(), 8)?;
    let resumed_recipe = resumed.export.clone();
    Ok((Report{schema:"reflexcore.transfer.owned-requalification-report.v1",
        scope:"actual local owned TRAIN re-execution only; external recipe/hashes do not authenticate historic execution, or grant authority; replay physical starts are not new logical support; resumed candidate remains inactive; no additional holdout evaluation",
        verdict:"exact_owned_recipe_replayed_and_resumed_not_transfer_proof",active_in_core:false,auto_approved:false,
        issuer_implementation_changed,
        original_recipe,replayed_capsule_sha256,replayed_lineage_sha256,replayed_physical_starts,replayed_decisions,
        reconstructed_logical_starts,new_resume_starts:resume_audit.charged_starts,
        resume_audit,resumed_recipe,resumed_candidate,resume_vs_requalified},resumed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    /// Actual minimal zero-fit stage proves equal capsule != equal lineage.
    /// No held-out allocations or external user data.
    fn tiny() -> Export {
        let a = collect_teacher(Domain::Source, &[0]).unwrap();
        let p = fit_batch(None, &a).unwrap();
        let b = collect_teacher(Domain::Source, &[5, 13]).unwrap();
        let q = fit_batch(Some(&p), &b).unwrap();
        assert_eq!(p.capsule.digest().unwrap(), q.capsule.digest().unwrap());
        assert_ne!(p.lineage_sha256, q.lineage_sha256);
        let c = collect_candidate(&q, Domain::Target, &[0, 4]).unwrap();
        let r = fit_batch(Some(&q), &c).unwrap();
        make_recipe(vec![
            stage(None, &a, &p).unwrap(),
            stage(Some(&p), &b, &q).unwrap(),
            stage(Some(&q), &c, &r).unwrap(),
        ])
        .unwrap()
    }
    fn bytes(e: &Export) -> Vec<u8> {
        serde_json::to_vec(e).unwrap()
    }
    #[test]
    fn exact_replay_checks_every_manifest_and_lineage_and_refuses_tampering() {
        let original = tiny();
        let raw = bytes(&original);
        let result = replay(raw.as_slice(), &original.recipe_sha256, 5).unwrap();
        assert_eq!(result.replayed_starts, 5);
        assert_eq!(result.candidate.cumulative_charged_starts, 5);
        assert_eq!(result.candidate.credited.len(), 3);
        assert_eq!(
            result.capsule().digest().unwrap(),
            original.recipe.stages[2].expected_capsule_sha256
        );
        // Same capsule but omitted no-fit stage cannot retain prior lineage.
        let mut r = original.recipe.clone();
        r.stages.remove(1);
        let forged = Export::new(r).unwrap();
        assert!(read(bytes(&forged).as_slice(), &original.recipe_sha256, 5).is_err());
        assert!(read(bytes(&forged).as_slice(), &forged.recipe_sha256, 5).is_err());
        let mut r = original.recipe.clone();
        r.stages.swap(0, 1);
        let forged = Export::new(r).unwrap();
        assert!(read(bytes(&forged).as_slice(), &forged.recipe_sha256, 5).is_err());
        let mut r = original.recipe.clone();
        r.stages[0].cases[0].configuration_sha256 = "b".repeat(64);
        let forged = Export::new(r).unwrap();
        assert!(read(bytes(&forged).as_slice(), &forged.recipe_sha256, 5).is_err());
        assert!(
            read(raw.as_slice(), &original.recipe_sha256, 4).is_err(),
            "budget checked before execution"
        );
        let mut r = original.recipe.clone();
        r.stages[2].parent_lineage_sha256 = Some(r.stages[0].expected_lineage_sha256.clone());
        let forged = Export::new(r).unwrap();
        assert!(
            read(bytes(&forged).as_slice(), &forged.recipe_sha256, 5).is_err(),
            "same capsule but wrong collector lineage"
        );
        let mut r = original.recipe.clone();
        r.stages[2].collector_policy_sha256 = TeacherPolicy.revision();
        let forged = Export::new(r).unwrap();
        assert!(read(bytes(&forged).as_slice(), &forged.recipe_sha256, 5).is_err());
        let mut json = serde_json::to_value(&original).unwrap();
        json["recipe"]["stages"][0]["raw_capsule"] = serde_json::json!({});
        assert!(read(
            serde_json::to_vec(&json).unwrap().as_slice(),
            &original.recipe_sha256,
            5
        )
        .is_err());
        assert!(read(
            vec![b' '; MAX_RECIPE_BYTES + 1].as_slice(),
            &original.recipe_sha256,
            5
        )
        .is_err());
        let mut r = original.recipe.clone();
        r.stages[0].batch_manifest_sha256 = "b".repeat(64);
        let forged = Export::new(r).unwrap();
        let err = replay(bytes(&forged).as_slice(), &forged.recipe_sha256, 5)
            .err()
            .unwrap();
        assert!(
            err.contains("stage 1; 1 physical starts completed"),
            "{err}"
        );
        let mut r = original.recipe.clone();
        r.stages[2].expected_capsule_sha256 = "b".repeat(64);
        let forged = Export::new(r).unwrap();
        let err = replay(bytes(&forged).as_slice(), &forged.recipe_sha256, 5)
            .err()
            .unwrap();
        assert!(
            err.contains("stage 3; 5 physical starts completed"),
            "{err}"
        );
        let mut r = original.recipe.clone();
        r.protocol = "unsupported".into();
        let forged = Export::new(r).unwrap();
        assert!(read(bytes(&forged).as_slice(), &forged.recipe_sha256, 5).is_err());
        let mut r = original.recipe.clone();
        r.issuer_implementation_sha256 = "b".repeat(64);
        let alternate = Export::new(r).unwrap();
        // Compatible implementation changes still require *full* fresh
        // exact replay; a fingerprint alone cannot recover trust.
        let restored = replay(bytes(&alternate).as_slice(), &alternate.recipe_sha256, 5).unwrap();
        assert_ne!(
            restored.current_implementation_sha256,
            alternate.recipe.issuer_implementation_sha256
        );
        assert_eq!(
            restored.candidate.lineage_sha256,
            original.recipe.stages[2].expected_lineage_sha256
        );
    }
    #[test]
    fn recipe_replay_in_fresh_process_then_resume() {
        let original = tiny();
        let expected = original.recipe.stages.last().unwrap().clone();
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "skill_transfer::policy::admission::recipe::tests::owned_replay_child_process",
                "--nocapture",
            ])
            .env("REFLEXCORE_RECIPE_TEST_PIN", &original.recipe_sha256)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(&bytes(&original))
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let text = String::from_utf8(out.stdout).unwrap();
        let record = text
            .lines()
            .find_map(|s| s.strip_prefix("OWNED_RECIPE_CHILD_RESULT:"))
            .expect("fresh process emitted actual replay proof");
        let record: serde_json::Value = serde_json::from_str(record).unwrap();
        assert_eq!(record["capsule_sha256"], expected.expected_capsule_sha256);
        assert_eq!(record["lineage_sha256"], expected.expected_lineage_sha256);
        assert_eq!(record["physical_replay_starts"], 5);
        assert_eq!(record["logical_starts_before_resume"], 5);
        assert_eq!(record["logical_starts_after_resume"], 6);
        assert_eq!(record["new_resume_starts"], 1);
        assert_ne!(
            record["resumed_lineage_sha256"],
            expected.expected_lineage_sha256
        );
    }
    #[test]
    fn owned_replay_child_process() {
        let Ok(pin) = std::env::var("REFLEXCORE_RECIPE_TEST_PIN") else {
            return;
        };
        let restored = replay(std::io::stdin().lock(), &pin, 5).unwrap();
        let capsule = restored.capsule().digest().unwrap();
        let lineage = restored.candidate.lineage_sha256.clone();
        let physical = restored.replayed_starts;
        let logical = restored.candidate.cumulative_charged_starts;
        let result = restored.resume_owned(Domain::Target, &[8], 1).unwrap();
        let new_starts = result.audit.charged_starts;
        let next = result.state;
        println!(
            "OWNED_RECIPE_CHILD_RESULT:{}",
            serde_json::json!({"capsule_sha256":capsule,"lineage_sha256":lineage,
            "physical_replay_starts":physical,"logical_starts_before_resume":logical,"logical_starts_after_resume":next.candidate.cumulative_charged_starts,
            "new_resume_starts":new_starts,"resumed_lineage_sha256":next.candidate.lineage_sha256})
        );
    }
}

#[cfg(test)]
mod journal_compat_tests {
    use super::*;
    #[test]
    fn archived_v9_recipe_requalifies_after_new_adapter_and_shared_fit() {
        // Captured from the previous actual benchmark. It has a different
        // issuer implementation fingerprint but identical old stage claims.
        let bytes = include_bytes!("../../../../tests/fixtures/skill-transfer-recipe-v9.json");
        let archive: Export = serde_json::from_slice(bytes).unwrap();
        assert_eq!(
            archive.recipe_sha256,
            "723f01b97fbc29c1a23bdc93af1aed46df47573bfadcbc289e046261a8b6644a"
        );
        let recovered = replay(
            bytes.as_slice(),
            "723f01b97fbc29c1a23bdc93af1aed46df47573bfadcbc289e046261a8b6644a",
            72,
        )
        .unwrap();
        assert_eq!(recovered.replayed_starts, 72);
        assert_ne!(
            recovered.current_implementation_sha256,
            archive.recipe.issuer_implementation_sha256
        );
        assert_eq!(
            recovered.capsule().digest().unwrap(),
            "50a0cd2aa90349df8a64827529f58fa560c74b0ed8720ecd67771e1e770aee39"
        );
        assert_eq!(recovered.candidate.credited.len(), 45);
    }
    #[test]
    fn joint_journal_recipe_replays_and_raw_fit_remains_closed() {
        let source = collect_teacher(Domain::Source, &[0]).unwrap();
        let parent = fit_batch(None, &source).unwrap();
        let journal = collect_teacher(Domain::Journal, &[0, 4]).unwrap();
        assert!(!journal.credited.is_empty());
        assert!(
            fit(None, journal.raw()).is_err(),
            "no legacy JSON binding admission"
        );
        let child = fit_batch(Some(&parent), &journal).unwrap();
        let e = make_recipe(vec![
            stage(None, &source, &parent).unwrap(),
            stage(Some(&parent), &journal, &child).unwrap(),
        ])
        .unwrap();
        let rebuilt = replay(
            serde_json::to_vec(&e).unwrap().as_slice(),
            &e.recipe_sha256,
            3,
        )
        .unwrap();
        assert_eq!(rebuilt.candidate.lineage_sha256, child.lineage_sha256);
        assert_eq!(
            rebuilt.capsule().digest().unwrap(),
            child.capsule.digest().unwrap()
        );
        assert_eq!(rebuilt.replayed_starts, 3);
    }
}
