//! An additional owned transaction-journal adapter, admitted through the
//! exact same typed producer and learner as the two previous environments.
use super::recipe::Requalified;
use super::*;

#[derive(Debug, Serialize)]
pub(in crate::skill_transfer) struct Report {
    schema: &'static str,
    scope: &'static str,
    active_in_core: bool,
    auto_approved: bool,
    additional_train_starts: usize,
    frozen_parent_sha256: String,
    teacher_manifest_sha256: String,
    teacher_audit: BatchAudit,
    scratch: CandidateAudit,
    adapted: CandidateAudit,
    extended_recipe: recipe::Export,
    behavior: BehaviorComparison,
    evaluation: crate::skill_transfer::evaluation::journal::Report,
    contextual: crate::skill_transfer::evaluation::forks::contextual::Report,
    contextual_requalification: recipe::contextual::Report,
    contextual_cost: crate::skill_transfer::evaluation::forks::contextual::cost::Report,
    multidomain_cost:
        crate::skill_transfer::evaluation::forks::contextual::cost::multidomain::Report,
    contextual_ordinary_control: CandidateAudit,
    contextual_ordinary_recipe: recipe::Export,
}
pub(super) fn study(parent: Requalified) -> TransferResult<Report> {
    // Every arm is fitted before opening the fresh journal or retention
    // panels. The two fit arms get exactly the same 16 paid teacher attempts.
    let parent_capsule = parent.capsule().clone();
    let ordinals: Vec<_> = (0..16).collect();
    let batch = collect_teacher(Domain::Journal, &ordinals)?;
    let teacher_manifest_sha256 = batch.manifest_sha256.clone();
    let scratch = fit_batch(None, &batch)?;
    let scratch_audit = scratch.audit()?;
    // The raw legacy fitter must not accept even a genuine serialized
    // journal corpus: only the sealed issuer can enter the new domain.
    if fit(None, batch.raw()).is_ok() {
        return Err("legacy fitter accepted a sealed-only journal binding".into());
    }
    let actual_train_configs: BTreeSet<_> = batch
        .audit
        .attempts
        .iter()
        .map(|a| a.configuration_sha256.clone())
        .collect();
    let actual_fit_sha = batch
        .audit
        .fit_corpus_sha256
        .clone()
        .ok_or("journal training produced no admissible corpus")?;
    let continuation = parent.adapt_teacher_batch(batch, 16)?;
    let evaluation = crate::skill_transfer::evaluation::journal::study(
        &parent_capsule,
        scratch.capsule(),
        continuation.state.capsule(),
        &continuation.behavior,
        &actual_train_configs,
        &actual_fit_sha,
    )?;
    let extended_recipe = continuation.state.export_snapshot();
    let frozen = continuation.state.capsule().clone();
    let baseline = continuation.state.collect_research_baseline(
        Domain::Journal,
        &(16..32).collect::<Vec<_>>(),
        16,
    )?;
    let mut prepared =
        crate::skill_transfer::evaluation::forks::contextual::prepare(&frozen, &baseline)?;
    let cost_prepared =
        crate::skill_transfer::evaluation::forks::contextual::cost::prepare(&frozen, &prepared)?;
    let contextual_export = recipe::contextual::freeze(&continuation.state, &prepared)?;
    let baseline_manifest = baseline.manifest_sha256().to_owned();
    let ordinary = continuation.state.fit_research_baseline(baseline)?;
    if ordinary.candidate_audit.batch_manifest_sha256 != baseline_manifest {
        return Err(
            "ordinary contextual control did not consume the exact sealed baseline batch".into(),
        );
    }
    let multidomain_cost =
        crate::skill_transfer::evaluation::forks::contextual::cost::multidomain::study(
            &frozen, &prepared,
        )?;
    prepared.release_training_scratch();
    let contextual_requalification = recipe::contextual::study(contextual_export, &prepared)?;
    let contextual_cost = crate::skill_transfer::evaluation::forks::contextual::cost::study(
        cost_prepared,
        &frozen,
        prepared.capsule(),
    )?;
    let contextual = crate::skill_transfer::evaluation::forks::contextual::study(
        prepared,
        &frozen,
        ordinary.state.capsule(),
    )?;
    let contextual_ordinary_control = ordinary.candidate_audit;
    let contextual_ordinary_recipe = ordinary.state.export_snapshot();
    Ok(Report{schema:"reflexcore.transfer.owned-journal-transfer.v1",
        scope:"actual scope-bound append-only transaction journal with separate independent read handle; scenario clock/transport obstructions synthetic; no production database, game, or activation",
        active_in_core:false,auto_approved:false,additional_train_starts:continuation.audit.charged_starts,
        frozen_parent_sha256:parent_capsule.digest()?,teacher_manifest_sha256,teacher_audit:continuation.audit,
        scratch:scratch_audit,adapted:continuation.candidate_audit,extended_recipe,
        behavior:continuation.behavior,evaluation,contextual,contextual_requalification,contextual_cost,multidomain_cost,contextual_ordinary_control,contextual_ordinary_recipe})
}
