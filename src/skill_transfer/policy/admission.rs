//! Sealed, in-process admission for the two owned research fixtures only.
//! A raw EpisodeV1, a causal v2 report, and an exported capsule are data, not
//! authority. The legacy fixture CLI remains a separate structural fitter.
//! All attempts are retained; only one verified contribution per effective
//! configuration is allowed along a single admitted policy lineage.
pub(in crate::skill_transfer) mod journal_transfer;
pub(in crate::skill_transfer) mod recipe;

use super::*;
use crate::skill_transfer::fixtures::{
    fixture_case_id, fixture_config_id, fixture_ids, issue_candidate_receipt,
    issue_teacher_receipt, Domain, OwnedReceipt, OwnedWitness, Split, TeacherPolicy,
};
use std::sync::Arc;

const MAX_BATCH: usize = 256;
const MAX_LINEAGE_STARTS: usize = 512;

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Admission {
    Credited,
    DuplicateConfiguration,
    Unresolved,
    Intervened,
}

#[derive(Debug, Serialize)]
struct AttemptAudit {
    case: u16,
    case_id: String,
    attempt_key: String,
    configuration_sha256: String,
    episode_id: String,
    episode_sha256: String,
    terminal: Outcome,
    decisions: usize,
    interventions: u16,
    actual_readback_witness: Option<OwnedWitness>,
    admission: Admission,
}
#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Collector {
    Teacher,
    Admitted {
        capsule_sha256: String,
        lineage_sha256: String,
    },
}
#[derive(Debug, Serialize)]
struct BatchAudit {
    domain: &'static str,
    policy_sha256: String,
    collector: Collector,
    attempts: Vec<AttemptAudit>,
    charged_starts: usize,
    unique_configurations: usize,
    eligible_starts: usize,
    credited_configurations: usize,
    unresolved_starts: usize,
    intervened_starts: usize,
    duplicate_eligible_starts: usize,
    full_corpus_sha256: String,
    fit_corpus_sha256: Option<String>,
}
/// Private fields and no Deserialize/Clone or raw-corpus constructor.
pub(in crate::skill_transfer) struct Batch {
    raw: CorpusV1,
    eligible: Option<SealedCorpus>,
    audit: BatchAudit,
    manifest_sha256: String,
    credited: BTreeSet<String>,
    attempted: BTreeSet<String>,
}
impl Batch {
    pub(in crate::skill_transfer) fn raw(&self) -> &CorpusV1 {
        &self.raw
    }
    pub(in crate::skill_transfer) fn manifest_sha256(&self) -> &str {
        &self.manifest_sha256
    }
    pub(in crate::skill_transfer) fn fit_corpus_sha256(&self) -> Option<&str> {
        self.audit.fit_corpus_sha256.as_deref()
    }
}

fn check_plan(ordinals: &[u16]) -> TransferResult<()> {
    if ordinals.is_empty()
        || ordinals.len() > MAX_BATCH
        || ordinals.iter().any(|&i| i > 4095)
        || ordinals.windows(2).any(|p| p[0] >= p[1])
    {
        return Err("invalid or duplicate owned training allocation".into());
    }
    Ok(())
}
fn attempt_key(domain: Domain, case: u16, revision: &str) -> TransferResult<String> {
    // Stable logical attempt identity for this deterministic fixture recipe.
    // Re-running identical policy+ordinal is not another support or ledger
    // entry. A changed policy may retry a previously unresolved config.
    attempt_key_bound(&fixture_case_id(domain, Split::Train, case), revision)
}
fn attempt_key_bound(case_id: &str, revision: &str) -> TransferResult<String> {
    canonical_digest("reflexcore.transfer.owned-attempt.v1", &(case_id, revision))
}
fn seal(
    domain: Domain,
    ordinals: &[u16],
    revision: &str,
    collector: Collector,
    receipts: Vec<OwnedReceipt>,
) -> TransferResult<Batch> {
    check_plan(ordinals)?;
    match &collector {
        Collector::Teacher if revision == TeacherPolicy.revision() => {}
        Collector::Admitted {
            capsule_sha256,
            lineage_sha256,
        } if capsule_sha256 == revision && valid_hash(lineage_sha256) => {}
        _ => return Err("owned training collector identity mismatch".into()),
    }
    if receipts.len() != ordinals.len() {
        return Err("incomplete owned training allocation".into());
    }
    let mut raw = Vec::new();
    let mut eligible = Vec::new();
    let mut attempts = Vec::new();
    let mut seen = BTreeSet::new();
    let mut credited = BTreeSet::new();
    let mut attempted = BTreeSet::new();
    let mut verified_outcomes = BTreeMap::new();
    let mut eligible_starts = 0usize;
    let mut duplicates = 0usize;
    let mut unresolved = 0usize;
    let mut intervened = 0usize;
    for (&case, r) in ordinals.iter().zip(receipts) {
        let e = r.episode();
        let witness = r.verify_train_case(domain, case, revision)?;
        let (case_id, config) = fixture_ids(domain, Split::Train, case);
        let identity = attempt_key_bound(&case_id, revision)?;
        if !attempted.insert(identity.clone()) {
            return Err("duplicate owned attempt allocation".into());
        }
        seen.insert(config.clone());
        let admission = if e.interventions > 0 {
            intervened += 1;
            Admission::Intervened
        } else if witness.is_some() {
            eligible_starts += 1;
            if verified_outcomes
                .insert(config.clone(), e.terminal)
                .is_some_and(|previous| previous != e.terminal)
            {
                return Err(
                    "conflicting owned readback across repeated effective configuration".into(),
                );
            }
            if credited.insert(config.clone()) {
                eligible.push(e.clone());
                Admission::Credited
            } else {
                duplicates += 1;
                Admission::DuplicateConfiguration
            }
        } else {
            unresolved += 1;
            Admission::Unresolved
        };
        attempts.push(AttemptAudit {
            case,
            case_id,
            attempt_key: identity,
            configuration_sha256: config,
            episode_id: e.episode_id.clone(),
            episode_sha256: e.digest()?,
            terminal: e.terminal,
            decisions: e.decisions.len(),
            interventions: e.interventions,
            actual_readback_witness: witness,
            admission,
        });
        raw.push(e.clone());
    }
    let (raw, full_corpus_sha256) = CorpusV1::new_and_digest(raw)?;
    let (eligible, fit_corpus_sha256) = if eligible.is_empty() {
        (None, None)
    } else {
        let corpus = SealedCorpus::new(eligible)?;
        let digest = corpus.digest().to_owned();
        (Some(corpus), Some(digest))
    };
    let audit = BatchAudit {
        domain: match domain {
            Domain::Source => "source",
            Domain::Target => "target",
            Domain::Journal => "journal",
        },
        policy_sha256: revision.into(),
        collector,
        charged_starts: attempts.len(),
        unique_configurations: seen.len(),
        eligible_starts,
        credited_configurations: credited.len(),
        unresolved_starts: unresolved,
        intervened_starts: intervened,
        duplicate_eligible_starts: duplicates,
        full_corpus_sha256,
        fit_corpus_sha256,
        attempts,
    };
    let manifest_sha256 = canonical_digest("reflexcore.transfer.owned-admission-batch.v1", &audit)?;
    Ok(Batch {
        raw,
        eligible,
        audit,
        manifest_sha256,
        credited,
        attempted,
    })
}

/// The teacher is a closed local issuer. No caller-supplied policy object,
/// episode labels, wire claims, or parent capsule enters this path.
pub(in crate::skill_transfer) fn collect_teacher(
    domain: Domain,
    ordinals: &[u16],
) -> TransferResult<Batch> {
    check_plan(ordinals)?;
    let receipts = crate::skill_transfer::fixtures::parallel::ordered_map(ordinals, |&i| {
        issue_teacher_receipt(domain, i)
    })?;
    seal(
        domain,
        ordinals,
        &TeacherPolicy.revision(),
        Collector::Teacher,
        receipts,
    )
}

/// Repeated fitting remains bound to actual, non-reimportable candidate
/// ancestry. A serialized CapsuleV1 is intentionally NOT an admitted parent.
struct Candidate {
    table: Arc<FittedTable>,
    credited: BTreeSet<String>,
    attempted: BTreeSet<String>,
    fitted: bool,
    last_batch_manifest: String,
    lineage_sha256: String,
    cumulative_charged_starts: usize,
    generation: usize,
}
#[derive(Debug, Serialize)]
struct CandidateAudit {
    capsule: CapsuleV1,
    capsule_sha256: String,
    batch_manifest_sha256: String,
    lineage_sha256: String,
    cumulative_credited_configurations: usize,
    cumulative_charged_starts: usize,
    cumulative_attempt_keys: usize,
    fitted: bool,
    generation: usize,
}
impl Candidate {
    fn capsule(&self) -> &CapsuleV1 {
        &self.table.capsule
    }
    fn policy(&self) -> &TablePolicy {
        &self.table.policy
    }
    fn revision(&self) -> &str {
        &self.policy().revision
    }
    fn audit(&self) -> TransferResult<CandidateAudit> {
        Ok(CandidateAudit {
            capsule: self.capsule().clone(),
            capsule_sha256: self.revision().to_owned(),
            batch_manifest_sha256: self.last_batch_manifest.clone(),
            lineage_sha256: self.lineage_sha256.clone(),
            cumulative_credited_configurations: self.credited.len(),
            cumulative_charged_starts: self.cumulative_charged_starts,
            cumulative_attempt_keys: self.attempted.len(),
            fitted: self.fitted,
            generation: self.generation,
        })
    }
}
fn collect_candidate(
    parent: &Candidate,
    domain: Domain,
    ordinals: &[u16],
) -> TransferResult<Batch> {
    check_plan(ordinals)?;
    // Reject replay allocation before spending fresh resets when it includes
    // configurations that already contributed votes to this lineage.
    if ordinals.iter().any(|&i| {
        parent
            .credited
            .contains(&fixture_config_id(domain, Split::Train, i))
    }) {
        return Err("candidate collection would reuse a credited configuration".into());
    }
    let policy = parent.policy();
    let revision = parent.revision();
    if parent
        .cumulative_charged_starts
        .checked_add(ordinals.len())
        .is_none_or(|n| n > MAX_LINEAGE_STARTS)
    {
        return Err("candidate collection exceeds remaining lineage allocation".into());
    }
    for &i in ordinals {
        if parent
            .attempted
            .contains(&attempt_key(domain, i, revision)?)
        {
            return Err("candidate collection would repeat an owned attempt".into());
        }
    }
    let receipts = ordinals
        .iter()
        .map(|&i| issue_candidate_receipt(domain, i, policy))
        .collect::<TransferResult<_>>()?;
    seal(
        domain,
        ordinals,
        revision,
        Collector::Admitted {
            capsule_sha256: revision.to_owned(),
            lineage_sha256: parent.lineage_sha256.clone(),
        },
        receipts,
    )
}
fn fit_batch(parent: Option<&Candidate>, batch: &Batch) -> TransferResult<Candidate> {
    if let Collector::Admitted {
        capsule_sha256,
        lineage_sha256,
    } = &batch.audit.collector
    {
        let p =
            parent.ok_or("autonomous evidence requires its exact admitted collector lineage")?;
        if capsule_sha256 != p.revision() || *lineage_sha256 != p.lineage_sha256 {
            return Err("autonomous batch belongs to another admitted collector lineage".into());
        }
    }
    let mut credited = parent.map(|p| p.credited.clone()).unwrap_or_default();
    let mut attempted = parent.map(|p| p.attempted.clone()).unwrap_or_default();
    if !credited.is_disjoint(&batch.credited) {
        return Err("owned training configuration already contributed to lineage".into());
    }
    if !attempted.is_disjoint(&batch.attempted) {
        return Err("owned training attempt already accounted in lineage".into());
    }
    credited.extend(batch.credited.iter().cloned());
    attempted.extend(batch.attempted.iter().cloned());
    let charged = parent
        .map_or(0, |p| p.cumulative_charged_starts)
        .checked_add(batch.audit.charged_starts)
        .filter(|&n| n <= MAX_LINEAGE_STARTS && n == attempted.len())
        .ok_or("owned training lineage allocation exhausted or mismatched")?;
    if batch.audit.fit_corpus_sha256.as_deref() != batch.eligible.as_ref().map(SealedCorpus::digest)
    {
        return Err("owned batch fit corpus does not match sealed evidence".into());
    }
    let (table, generation, fitted) = if let Some(corpus) = &batch.eligible {
        let table = fit_core(parent.map(|p| p.table.as_ref()), corpus)?;
        let expected_parent = parent.map(Candidate::revision);
        if table.capsule.parent_sha256.as_deref() != expected_parent
            || table.capsule.corpus_sha256 != corpus.digest()
        {
            return Err("owned candidate fitter returned mismatched provenance".into());
        }
        // Verify materialized support as well as digest. Each credited
        // representative is one eligible episode, regardless of trace length.
        let mut expected = if let Some(p) = parent {
            p.policy().eligible_ids.clone()
        } else {
            BTreeSet::new()
        };
        expected.extend(
            corpus
                .corpus()
                .episodes
                .iter()
                .map(|e| sha256(e.episode_id.as_bytes())),
        );
        if table.policy.eligible_ids != expected || expected.len() != credited.len() {
            return Err("owned candidate support does not match admission ledger".into());
        }
        (Arc::new(table), parent.map_or(1, |p| p.generation + 1), true)
    } else {
        // A complete no-final batch advances the in-process accounting
        // ledger, not the policy weights or capsule identity. A first batch
        // with no witnesses still cannot claim to have produced a candidate.
        let p =
            parent.ok_or("no independently resolved owned configuration for first candidate")?;
        (Arc::clone(&p.table), p.generation, false)
    };
    let lineage_sha256 = canonical_digest(
        "reflexcore.transfer.owned-admission-lineage.v1",
        &(
            parent.map(|p| &p.lineage_sha256),
            &batch.manifest_sha256,
            &credited,
            &attempted,
            charged,
            generation,
            fitted,
            &table.policy.revision,
        ),
    )?;
    Ok(Candidate {
        table,
        credited,
        attempted,
        fitted,
        last_batch_manifest: batch.manifest_sha256.clone(),
        lineage_sha256,
        cumulative_charged_starts: charged,
        generation,
    })
}
#[derive(Debug, Serialize)]
pub(in crate::skill_transfer) struct Report {
    schema: &'static str,
    scope: &'static str,
    verdict: &'static str,
    active_in_core: bool,
    auto_approved: bool,
    reused_teacher_starts: usize,
    new_autonomous_collection_starts: usize,
    source_manifest_sha256: String,
    target_manifest_sha256: String,
    autonomous_manifest_sha256: String,
    source_audit: BatchAudit,
    target_audit: BatchAudit,
    autonomous_audit: BatchAudit,
    source_candidate: CandidateAudit,
    target_only_candidate: CandidateAudit,
    adapted_candidate: CandidateAudit,
    autonomous_candidate: CandidateAudit,
    admitted_parent_vs_legacy: BehaviorComparison,
    admitted_scratch_vs_legacy: BehaviorComparison,
    admitted_adapted_vs_legacy: BehaviorComparison,
    autonomous_vs_admitted_parent: BehaviorComparison,
}

/// Reuse the two previously collected teacher allocations for both the
/// legacy compatibility study and sealed fitted candidates. Then, before
/// examining any holdout result, execute the admitted candidate on a fixed
/// next TRAIN allocation and refit only newly verified configurations.
pub(in crate::skill_transfer) fn study(
    source: Batch,
    target: Batch,
    legacy_parent: &CapsuleV1,
    legacy_scratch: &CapsuleV1,
    legacy_adapted: &CapsuleV1,
) -> TransferResult<(Report, recipe::Report, journal_transfer::Report)> {
    if source.audit.domain != "source"
        || target.audit.domain != "target"
        || !matches!(source.audit.collector, Collector::Teacher)
        || !matches!(target.audit.collector, Collector::Teacher)
        || !source.audit.attempts.iter().map(|a| a.case).eq(0..48)
        || !target.audit.attempts.iter().map(|a| a.case).eq(0..16)
        || legacy_parent.corpus_sha256 != source.audit.full_corpus_sha256
        || legacy_scratch.corpus_sha256 != target.audit.full_corpus_sha256
        || legacy_adapted.corpus_sha256 != target.audit.full_corpus_sha256
        || legacy_adapted.parent_sha256.as_deref() != Some(legacy_parent.digest()?.as_str())
    {
        return Err(
            "owned transfer fixed allocation or legacy control provenance is mismatched".into(),
        );
    }
    let parent = fit_batch(None, &source)?;
    let scratch = fit_batch(None, &target)?;
    let adapted = fit_batch(Some(&parent), &target)?;
    let admitted_parent_vs_legacy =
        compare_behavior(&load(legacy_parent)?, parent.policy(), source.raw())?;
    let admitted_scratch_vs_legacy = compare_behavior(
        &load(legacy_scratch)?,
        scratch.policy(),
        target.raw(),
    )?;
    let admitted_adapted_vs_legacy = compare_behavior(
        &load(legacy_adapted)?,
        adapted.policy(),
        target.raw(),
    )?;
    // Different artifact/corpus digests are expected: the new fit corpus
    // contains only admitted distinct configurations, while the manifest
    // separately binds every charged attempt. Do not equate this with a
    // learned performance gain.
    let next: Vec<_> = (16..24).collect();
    let autonomous = collect_candidate(&adapted, Domain::Target, &next)?;
    let successor = fit_batch(Some(&adapted), &autonomous)?;
    let autonomous_vs_admitted_parent = compare_behavior(
        adapted.policy(),
        successor.policy(),
        autonomous.raw(),
    )?;
    let source_candidate = parent.audit()?;
    let target_only_candidate = scratch.audit()?;
    let adapted_candidate = adapted.audit()?;
    let autonomous_candidate = successor.audit()?;
    let (requalified, resumed) =
        recipe::study(&source, &parent, &target, &adapted, &autonomous, &successor)?;
    let journal = journal_transfer::study(resumed)?;
    Ok((Report{schema:"reflexcore.transfer.owned-admission-report.v1",
        scope:"actual in-process owned fixture issuer only; manifest and candidate report are exported diagnostic data, not an admission capability; one verified effective configuration per lineage; no Game X data/authority; no additional holdout evaluation",
        verdict:"owned_admission_exercised_not_transfer_proof",active_in_core:false,auto_approved:false,
        reused_teacher_starts:source.audit.charged_starts+target.audit.charged_starts,new_autonomous_collection_starts:autonomous.audit.charged_starts,
        source_manifest_sha256:source.manifest_sha256,target_manifest_sha256:target.manifest_sha256,autonomous_manifest_sha256:autonomous.manifest_sha256,
        source_audit:source.audit,target_audit:target.audit,autonomous_audit:autonomous.audit,
        source_candidate,target_only_candidate,adapted_candidate,autonomous_candidate,
        admitted_parent_vs_legacy,admitted_scratch_vs_legacy,admitted_adapted_vs_legacy,autonomous_vs_admitted_parent},requalified,journal))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sealed_fit_matches_full_validation_in_all_three_domains() {
        let source = collect_teacher(Domain::Source, &(0..48).collect::<Vec<_>>()).unwrap();
        let parent = fit_batch(None, &source).unwrap();
        for (domain, ordinals) in [
            (Domain::Source, (64..80).collect::<Vec<_>>()),
            (Domain::Target, (0..16).collect::<Vec<_>>()),
            (Domain::Journal, (0..16).collect::<Vec<_>>()),
        ] {
            let mut batch = collect_teacher(domain, &ordinals).unwrap();
            let sealed = batch.eligible.as_ref().unwrap();
            assert_eq!(sealed.digest(), sealed.corpus().digest().unwrap());
            for prior in [None, Some(&parent)] {
                let fitted = fit_batch(prior, &batch).unwrap();
                // The old path revalidated and rehashed the exact corpus on
                // every fit; reference the unmodified public validation path.
                let full = fit_checked(
                    prior.map(Candidate::capsule),
                    FitInput::new(sealed.corpus()).unwrap(),
                )
                .unwrap();
                assert_eq!(
                    serde_json::to_vec(fitted.capsule()).unwrap(),
                    serde_json::to_vec(&full).unwrap()
                );
                let reloaded = load(&full).unwrap();
                assert_eq!(fitted.revision(), full.digest().unwrap());
                assert_eq!(fitted.policy().counts, reloaded.counts);
                assert_eq!(fitted.policy().eligible_ids, reloaded.eligible_ids);
                assert_eq!(
                    compare_behavior(fitted.policy(), &reloaded, sealed.corpus())
                        .unwrap().changed_classes,
                    0
                );
            }
            if domain == Domain::Journal {
                assert!(fit(None, batch.raw()).is_err());
            }
            batch.audit.fit_corpus_sha256 = Some("0".repeat(64));
            assert!(fit_batch(None, &batch)
                .err()
                .unwrap()
                .contains("does not match sealed evidence"));
        }

        let mut unresolved = collect_teacher(Domain::Source, &[5, 13]).unwrap();
        assert!(unresolved.eligible.is_none());
        unresolved.audit.fit_corpus_sha256 = Some("0".repeat(64));
        assert!(fit_batch(Some(&parent), &unresolved).is_err());
    }

    /// Opt-in, Linux/Windows release microbenchmark using real owned receipts.
    /// No new attempts, no fit admission bypass and no model activation.
    #[test]
    #[ignore = "paired research timing; run explicitly in a release build"]
    fn measure_sealed_fit() {
        use std::{hint::black_box, time::Instant};
        let batch = collect_teacher(Domain::Source, &(0..256).collect::<Vec<_>>()).unwrap();
        let corpus = batch.eligible.as_ref().unwrap();
        let parent_batch =
            collect_teacher(Domain::Target, &(0..16).collect::<Vec<_>>()).unwrap();
        let parent = fit_batch(None, &parent_batch).unwrap();
        for (name, prior) in [("scratch", None), ("adapted", Some(&parent))] {
            let repetitions = 100;
            let mut old_times = Vec::new();
            let mut new_times = Vec::new();
            let old = || {
                // Previous fit path, including the repeated post-fit corpus
                // digest comparison in the old caller.
                let fitted = fit_checked(
                    prior.map(Candidate::capsule),
                    FitInput::new(corpus.corpus()).unwrap(),
                )
                .unwrap();
                assert_eq!(fitted.corpus_sha256, corpus.corpus().digest().unwrap());
                fitted
            };
            let new = || {
                let fitted = fit_core(prior.map(|p| p.table.as_ref()), corpus)
                    .unwrap()
                    .capsule;
                assert_eq!(fitted.corpus_sha256, corpus.digest());
                fitted
            };
            assert_eq!(
                serde_json::to_vec(&old()).unwrap(),
                serde_json::to_vec(&new()).unwrap()
            );
            for i in 0..15 {
                let time = |f: &dyn Fn() -> CapsuleV1| {
                    let t = Instant::now();
                    for _ in 0..repetitions {
                        black_box(f());
                    }
                    t.elapsed().as_secs_f64() * 1_000.0 / repetitions as f64
                };
                let (a, b) = if i % 2 == 0 {
                    (time(&old), time(&new))
                } else {
                    let b = time(&new);
                    (time(&old), b)
                };
                old_times.push(a);
                new_times.push(b);
            }
            old_times.sort_by(f64::total_cmp);
            new_times.sort_by(f64::total_cmp);
            println!(
                "SEALED_FIT: {name} starts={} eligible={} decisions={} median_ms={:.4}->{:.4}",
                batch.raw.episodes.len(),
                corpus.corpus().episodes.len(),
                corpus.corpus().episodes.iter().map(|e| e.decisions.len()).sum::<usize>(),
                old_times[old_times.len() / 2],
                new_times[new_times.len() / 2],
            );
        }
    }

    #[test]
    fn actual_policy_salted_repeat_cannot_multiply_verified_configuration_support() {
        let batch = collect_teacher(Domain::Target, &[0]).unwrap();
        let parent = fit_batch(None, &batch).unwrap();
        let revision = parent.capsule().digest().unwrap();
        let policy = load(parent.capsule()).unwrap();
        assert!(
            collect_candidate(&parent, Domain::Target, &[0]).is_err(),
            "reject before spending new reset"
        );
        // Execute the otherwise-forbidden replay as a separate adversarial
        // owned test. Distinct policy-salted episode IDs fool the *legacy*
        // fixture fitter but not the admitted lineage.
        let replay = seal(
            Domain::Target,
            &[0],
            &revision,
            Collector::Admitted {
                capsule_sha256: revision.clone(),
                lineage_sha256: parent.lineage_sha256.clone(),
            },
            vec![issue_candidate_receipt(Domain::Target, 0, &policy).unwrap()],
        )
        .unwrap();
        assert_ne!(
            batch.raw.episodes[0].episode_id,
            replay.raw.episodes[0].episode_id
        );
        assert_eq!(batch.credited, replay.credited);
        assert_eq!(replay.audit.eligible_starts, 1);
        assert!(
            fit(Some(parent.capsule()), replay.raw()).is_ok(),
            "legacy descriptive compatibility deliberately remains separate"
        );
        assert!(fit_batch(Some(&parent), &replay).is_err());
        assert_eq!(parent.credited.len(), 1);
        assert_eq!(parent.cumulative_charged_starts, 1);
    }
    #[test]
    fn unresolved_attempts_are_accounted_without_weight_update_or_replay() {
        let batch = collect_teacher(Domain::Source, &[0]).unwrap();
        let parent = fit_batch(None, &batch).unwrap();
        let unresolved = collect_teacher(Domain::Source, &[5, 13]).unwrap();
        assert_eq!(unresolved.audit.charged_starts, 2);
        assert_eq!(unresolved.audit.unique_configurations, 1);
        assert_eq!(unresolved.audit.unresolved_starts, 2);
        assert_eq!(unresolved.audit.credited_configurations, 0);
        assert!(unresolved
            .audit
            .attempts
            .iter()
            .all(|a| a.actual_readback_witness.is_none()));
        assert!(fit_batch(None, &unresolved).is_err());
        let next = fit_batch(Some(&parent), &unresolved).unwrap();
        assert_eq!(
            next.capsule().digest().unwrap(),
            parent.capsule().digest().unwrap()
        );
        assert!(Arc::ptr_eq(&next.table, &parent.table));
        assert_eq!(next.revision(), next.capsule().digest().unwrap());
        // Equal capsule bytes/table identity still do not grant the old
        // collector lineage after accounting a new no-final batch.
        let from_parent = collect_candidate(&parent, Domain::Target, &[0]).unwrap();
        assert!(fit_batch(Some(&next), &from_parent)
            .err()
            .unwrap()
            .contains("another admitted collector lineage"));
        assert_ne!(next.lineage_sha256, parent.lineage_sha256);
        assert_eq!(next.generation, parent.generation);
        assert!(!next.fitted);
        assert_eq!(next.cumulative_charged_starts, 3);
        assert_eq!(next.attempted.len(), 3);
        assert!(
            fit_batch(Some(&next), &unresolved).is_err(),
            "same uncredited attempt cannot be charged twice"
        );
    }
    #[test]
    fn predeclared_allocation_and_actual_issuer_identity_are_mandatory() {
        for ordinals in [
            vec![],
            vec![0, 0],
            vec![1, 0],
            vec![4096],
            (0..257).collect(),
        ] {
            assert!(check_plan(&ordinals).is_err());
        }
        let rev = TeacherPolicy.revision();
        assert!(seal(Domain::Source, &[0], &rev, Collector::Teacher, vec![]).is_err());
        assert!(seal(
            Domain::Source,
            &[1],
            &rev,
            Collector::Teacher,
            vec![issue_teacher_receipt(Domain::Source, 0).unwrap()]
        )
        .is_err());
        assert!(seal(
            Domain::Source,
            &[0],
            &rev,
            Collector::Teacher,
            vec![issue_teacher_receipt(Domain::Target, 0).unwrap()]
        )
        .is_err());
        assert!(seal(
            Domain::Source,
            &[0],
            &"a".repeat(64),
            Collector::Teacher,
            vec![issue_teacher_receipt(Domain::Source, 0).unwrap()]
        )
        .is_err());
        let batch = collect_teacher(Domain::Target, &[4, 6]).unwrap();
        assert_eq!(batch.audit.eligible_starts, 1);
        assert_eq!(batch.audit.unresolved_starts, 1);
        assert!(batch.audit.attempts[0].actual_readback_witness.is_some());
        assert!(
            batch.audit.attempts[1].actual_readback_witness.is_none(),
            "cancelled read has no actual final witness"
        );
    }
    #[test]
    fn autonomous_batches_are_bound_to_exact_collector_lineage() {
        let a = collect_teacher(Domain::Source, &[0]).unwrap();
        let b = collect_teacher(Domain::Source, &[1]).unwrap();
        let p = fit_batch(None, &a).unwrap();
        let q = fit_batch(None, &b).unwrap();
        let batch = collect_candidate(&p, Domain::Target, &[0]).unwrap();
        assert!(
            fit_batch(None, &batch).is_err(),
            "no imported scratch reinterpretation"
        );
        assert!(
            fit_batch(Some(&q), &batch).is_err(),
            "another admitted candidate is not the collector"
        );
        let child = fit_batch(Some(&p), &batch).unwrap();
        assert_eq!(
            child.audit().unwrap().batch_manifest_sha256,
            batch.manifest_sha256
        );
        assert!(child.fitted);
        let mut capped = child;
        // Test the numerical boundary without executing 512 resets.
        capped.cumulative_charged_starts = MAX_LINEAGE_STARTS;
        assert!(collect_candidate(&capped, Domain::Target, &[8]).is_err());
    }
}
