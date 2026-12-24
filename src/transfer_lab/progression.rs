//! P1 synthetic skill progression. All checkpoints are in-memory scores for
//! already legal candidates. This module has no runtime admission, external
//! observations, dispatch, persisted experience, or live game interfaces.
use super::contract::{Candidate, Episode, Observation, Outcome, Panel, Sample, Witness, INPUTS};
use super::model::{Model, BATCH_SIZE, PARAMETER_COUNT};
use super::progression_fixtures::{cases, Domain, ProgressCase, Split};
use super::{progression_artifact, progression_gate};
use super::progression_receipts::{collect, interleave_replay, TrainingBatch};
use reflexcore::replanning::retain;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

const WAVES: u8 = 3;
const EPOCHS: usize = 24;
const MODEL_SEED: u64 = 20_261_224;
const DOMAIN_ORDER: [Domain; 3] = [Domain::ResourceBoard, Domain::QueueLab, Domain::AgentWorkflow];

pub(super) fn utility(metrics: [f32; 4]) -> f64 {
    let [progress, time, resource, stopped] = metrics.map(f64::from);
    progress - (time + resource) / 4.0 - stopped
}
fn heuristic(c: &Candidate) -> f64 {
    let [_, _, _, fresh, effort, resource, ready, uncertain] = c.features.map(f64::from);
    fresh + ready - effort - resource - uncertain
}
fn hash(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes.as_ref()))
}
pub(super) fn weight_hash(model: &Model) -> String {
    hash(model.weight_bytes())
}

#[derive(Clone)]
enum Policy {
    Heuristic,
    Learned(Model),
}
impl Policy {
    fn identity(&self) -> String {
        match self {
            Self::Heuristic => "fixed-heuristic-v1".to_string(),
            Self::Learned(model) => weight_hash(model),
        }
    }
    fn select(&self, observation: &Observation) -> Result<u8, String> {
        choose(observation, |candidate| match self {
            Self::Heuristic => Ok(heuristic(candidate)),
            Self::Learned(model) => {
                let metrics = model.predict(candidate.features);
                if !metrics.iter().all(|v| (0.0..=1.0).contains(v)) {
                    return Err("Invalid forecast".into());
                }
                Ok(utility(metrics))
            }
        })
    }
}
fn choose(
    observation: &Observation,
    score: impl Fn(&Candidate) -> Result<f64, String>,
) -> Result<u8, String> {
    observation.validate()?;
    let mut best = None;
    for candidate in observation.candidates.iter().filter(|c| c.legal) {
        let value = score(candidate)?;
        if !value.is_finite() {
            return Err("Nonfinite score".into());
        }
        best = retain(best, Some((candidate.id, value)), |a: &(u8, f64), b| {
            b.1 > a.1 || (b.1 == a.1 && b.0 < a.0)
        }).0;
    }
    best.map(|(id, _)| id).ok_or_else(|| "No legal choice".into())
}

pub(super) fn observation_bytes(observation: &Observation) -> Result<Vec<u8>, String> {
    observation.validate()?;
    // This encoding binds candidate order, exact pre-action features, IDs,
    // legality and panel. It is not a portable runtime admission certificate.
    serde_json::to_vec(observation).map_err(|error| error.to_string())
}
pub(super) fn feature_key(observation: &Observation) -> Vec<[u32; INPUTS]> {
    // IDs, candidate order and negative zero cannot hide a duplicated panel.
    let mut key: Vec<_> = observation.candidates.iter().map(|candidate| {
        candidate.features.map(|v| if v == 0.0 { 0 } else { v.to_bits() })
    }).collect();
    key.sort_unstable();
    key
}
struct FrozenPanel {
    cases: Vec<ProgressCase>,
    manifest: String,
}
fn freeze(
    domain: Domain,
    split: Split,
    wave: u8,
    seen: &mut BTreeSet<u64>,
    matrices: &mut BTreeMap<Vec<[u32; INPUTS]>, String>,
) -> Result<FrozenPanel, String> {
    let mut cases = cases(domain, split, wave)?;
    cases.sort_by_key(|case| case.observation().id);
    let count = if split == Split::Train { 64 } else { 128 };
    if cases.len() != count {
        return Err("Unexpected frozen panel size".into());
    }
    let label = format!("{domain:?}/{split:?}/{wave}");
    let expected_panel = match (domain == Domain::ResourceBoard, split == Split::Train) {
        (true, true) => Panel::SourceTrain,
        (true, false) => Panel::SourceTest,
        (false, true) => Panel::TargetAdapt,
        (false, false) => Panel::TargetTest,
    };
    let mut digest = Sha256::new();
    digest.update(b"reflexcore.transfer-progression.panel.v1");
    digest.update(label.as_bytes());
    // Bind exact frozen generator source in addition to observation evidence.
    digest.update(Sha256::digest(include_bytes!("progression_fixtures.rs")));
    for case in &cases {
        let observation = case.observation();
        observation.validate()?;
        if observation.panel != expected_panel || !seen.insert(observation.id) {
            return Err("Wrong split or duplicate case ID".into());
        }
        let feature = feature_key(observation);
        if let Some(previous) = matrices.insert(feature, label.clone()) {
            if previous != label {
                return Err("Cross-panel feature collision".into());
            }
        }
        let bytes = observation_bytes(observation)?;
        digest.update((bytes.len() as u64).to_le_bytes());
        digest.update(bytes);
    }
    Ok(FrozenPanel { cases, manifest: format!("{:x}", digest.finalize()) })
}
struct DomainPanels {
    domain: Domain,
    train: Vec<FrozenPanel>,
    validation: FrozenPanel,
    final_panel: FrozenPanel,
}
fn frozen_domains() -> Result<Vec<DomainPanels>, String> {
    let mut ids = BTreeSet::new();
    let mut matrices = BTreeMap::new();
    let mut result = Vec::new();
    for domain in DOMAIN_ORDER {
        let train = (0..WAVES).map(|wave|
            freeze(domain, Split::Train, wave, &mut ids, &mut matrices)
        ).collect::<Result<Vec<_>, _>>()?;
        let validation = freeze(domain, Split::Validation, 0, &mut ids, &mut matrices)?;
        let final_panel = freeze(domain, Split::Final, 0, &mut ids, &mut matrices)?;
        result.push(DomainPanels { domain, train, validation, final_panel });
    }
    Ok(result)
}
fn execute_checked(case: &ProgressCase, chosen: u8) -> Result<Episode, String> {
    let observation = case.observation();
    if !observation.candidates.iter().any(|c| c.id == chosen && c.legal) {
        return Err("Attempted unknown or illegal candidate".into());
    }
    let episode = case.execute(chosen)?;
    if episode.chosen_id != chosen ||
        observation_bytes(observation)? != observation_bytes(&episode.observation)? {
        return Err("Selection witness differs from frozen observation".into());
    }
    if let Witness::Verified(outcome) = episode.witness { outcome.validate()?; }
    Ok(episode)
}
fn training(panel: &FrozenPanel, seen: &mut BTreeSet<u64>) -> Result<TrainingBatch, String> {
    let mut episodes = Vec::with_capacity(panel.cases.len());
    for (index, case) in panel.cases.iter().enumerate() {
        let obs = case.observation();
        if !obs.panel.is_training() { return Err("Holdout passed to fit".into()); }
        let mut legal: Vec<_> = obs.candidates.iter().filter(|c| c.legal).map(|c| c.id).collect();
        legal.sort_unstable();
        if legal.is_empty() { return Err("No legal training choice".into()); }
        // A single, fixed behavioral choice irrespective of candidate scores.
        // Rejected/unknown episodes are not retried or replaced.
        episodes.push(execute_checked(case, legal[index % legal.len()])?);
    }
    let batch = collect(&episodes, seen)?;
    if batch.samples.is_empty() { return Err("No verified training evidence".into()); }
    Ok(batch)
}
fn batch_report(panel: &FrozenPanel, batch: &TrainingBatch) -> Value {
    json!({
        "panel_sha256": panel.manifest,
        "decisions_sha256": batch.receipt_sha256,
        "total": panel.cases.len(), "verified": batch.verified,
        "unknown": batch.unknown, "interrupted": batch.interrupted
    })
}
pub(super) fn fit(base: &Model, samples: &[Sample]) -> Result<(Model, Value), String> {
    let mut candidate = base.clone();
    let before = weight_hash(base);
    candidate.fit(samples, EPOCHS)?;
    let after = weight_hash(&candidate);
    Ok((candidate, json!({
        "base_weights_sha256": before, "weights_sha256": after,
        "changed": before != after, "epochs": EPOCHS, "batch_samples": samples.len(),
        "sample_presentations": samples.len() * EPOCHS,
        "optimizer_steps": samples.len().div_ceil(BATCH_SIZE) * EPOCHS
    })))
}
// Evaluations always rebuild transitions from original owned case states.
// No predicted value, validation label or final outcome becomes a Sample.
fn evaluate(panel: &FrozenPanel, policy: &Policy) -> Result<Vec<Episode>, String> {
    panel.cases.iter().map(|case| {
        if case.observation().panel.is_training() { return Err("Evaluate requires holdout".into()); }
        execute_checked(case, policy.select(case.observation())?)
    }).collect()
}
pub(super) fn witness_class(witness: Witness) -> u8 {
    match witness { Witness::Verified(_) => 0, Witness::Unknown => 1, Witness::Interrupted => 2 }
}
pub(super) fn witnessed(witness: Witness) -> Option<Outcome> {
    match witness { Witness::Verified(outcome) => Some(outcome), _ => None }
}
pub(super) fn pairs(incumbent: &[Episode], candidate: &[Episode]) -> Result<Vec<(Option<Outcome>, Option<Outcome>)>, String> {
    if incumbent.len() != candidate.len() { return Err("Different evaluation sizes".into()); }
    incumbent.iter().zip(candidate).map(|(before, after)| {
        if observation_bytes(&before.observation)? != observation_bytes(&after.observation)? {
            return Err("Mismatched paired observation".into());
        }
        if witness_class(before.witness) != witness_class(after.witness) {
            // Availability in these synthetic cases is action-independent.
            // Never compare only an advantageous subset if that invariant fails.
            return Err("Mismatched paired witness availability".into());
        }
        Ok((witnessed(before.witness), witnessed(after.witness)))
    }).collect()
}
fn summary(panel: &FrozenPanel, episodes: &[Episode]) -> Result<Value, String> {
    let mut sums = [0f64; 4];
    let mut verified = 0usize;
    let mut unknown = 0usize;
    let mut interrupted = 0usize;
    let mut stopped = 0usize;
    let mut total_utility = 0f64;
    let mut digest = Sha256::new();
    for episode in episodes {
        let bytes = serde_json::to_vec(episode).map_err(|e| e.to_string())?;
        digest.update((bytes.len() as u64).to_le_bytes());
        digest.update(bytes);
        match episode.witness {
            Witness::Verified(outcome) => {
                outcome.validate()?;
                verified += 1;
                stopped += usize::from(outcome.metrics[3] == 1.0);
                for (sum, metric) in sums.iter_mut().zip(outcome.metrics) { *sum += f64::from(metric); }
                total_utility += utility(outcome.metrics);
            }
            Witness::Unknown => unknown += 1,
            Witness::Interrupted => interrupted += 1,
        }
    }
    Ok(json!({
        "panel_sha256": panel.manifest, "decisions_sha256": format!("{:x}", digest.finalize()),
        "total": episodes.len(), "verified": verified, "unknown": unknown, "interrupted": interrupted,
        "mean_utility_verified": if verified == 0 { None } else { Some(total_utility / verified as f64) },
        "mean_metrics_verified": if verified == 0 { None } else { Some(sums.map(|sum| sum / verified as f64)) },
        "verified_stopped": stopped
    }))
}
pub(super) fn descriptive_delta(a: &[Episode], b: &[Episode]) -> Result<Value, String> {
    let paired = pairs(a, b)?;
    let mut verified = 0usize; let mut unavailable = 0usize;
    let mut wins = 0usize; let mut losses = 0usize; let mut ties = 0usize;
    let mut candidate_only_stopped = 0usize;
    let mut sum = 0f64;
    for pair in paired {
        match pair {
            (Some(before), Some(after)) => {
                let delta = utility(after.metrics) - utility(before.metrics);
                verified += 1; sum += delta;
                if delta > 1e-6 { wins += 1; }
                else if delta < -1e-6 { losses += 1; }
                else { ties += 1; }
                candidate_only_stopped += usize::from(before.metrics[3] == 0.0 && after.metrics[3] == 1.0);
            }
            _ => unavailable += 1,
        }
    }
    // Utility is [-1.5, 1]; unknown paired differences could be any
    // value in [-2.5, 2.5]. Report this conservative range, not imputed labels.
    let total = verified + unavailable;
    let bounds = if total == 0 { None } else {
        Some([(sum - 2.5 * unavailable as f64) / total as f64,
              (sum + 2.5 * unavailable as f64) / total as f64])
    };
    Ok(json!({
        "paired_verified": verified, "unavailable": unavailable,
        "wins": wins, "losses": losses, "ties": ties,
        "candidate_only_stopped": candidate_only_stopped,
        "mean_delta_verified": if verified == 0 { None } else { Some(sum / verified as f64) },
        "all_case_delta_bounds_without_imputation": bounds
    }))
}
fn arm_report(
    target: &FrozenPanel, source: &FrozenPanel, policy: &Policy,
    heuristic_target: &[Episode], frozen_source: &[Episode],
) -> Result<Value, String> {
    let target_outcomes = evaluate(target, policy)?;
    let source_outcomes = evaluate(source, policy)?;
    Ok(json!({
        "identity": policy.identity(),
        "target": summary(target, &target_outcomes)?,
        "source": summary(source, &source_outcomes)?,
        "target_vs_heuristic": descriptive_delta(heuristic_target, &target_outcomes)?,
        "source_vs_frozen_parent": descriptive_delta(frozen_source, &source_outcomes)?
    }))
}

pub(super) fn run() -> Result<Value, String> {
    let domains = frozen_domains()?;
    let source = &domains[0];
    let mut seen = BTreeSet::new();
    let mut source_samples = Vec::new();
    let mut source_fits = Vec::new();
    let mut receipt_digest = Sha256::new();
    receipt_digest.update(b"reflexcore.synthetic-source-receipts.v1");
    let seed_model = Model::seeded(MODEL_SEED);
    let mut source_model = seed_model.clone();
    for panel in &source.train {
        let batch = training(panel, &mut seen)?;
        source_samples.extend_from_slice(&batch.samples);
        receipt_digest.update(batch.receipt_sha256.as_bytes());
        let (candidate, fit_report) = fit(&source_model, &batch.samples)?;
        source_fits.push(json!({"evidence": batch_report(panel, &batch), "fit": fit_report}));
        source_model = candidate;
    }
    let receipt_hash = format!("{:x}", receipt_digest.finalize());
    let exported = progression_artifact::export(&source_model, &receipt_hash)?;
    let frozen_source_policy = Policy::Learned(source_model.clone());
    let source_validation = evaluate(&source.validation, &frozen_source_policy)?;
    // Source final held-out panel is executed only after all target selection.
    let mut target_studies = Vec::new();
    let mut final_checkpoints = Vec::new();
    for target in &domains[1..] {
        let (recipient_source, imported_identity) = progression_artifact::import(&exported, &receipt_hash)?;
        if recipient_source.weight_bytes() != source_model.weight_bytes() {
            return Err("Recipient checkpoint differs from source export".into());
        }
        let mut cumulative = Vec::new();
        let mut stage_reports = Vec::new();
        let mut incumbent = Policy::Heuristic;
        let mut final_arms = Vec::new();
        for (wave, panel) in target.train.iter().enumerate() {
            let batch = training(panel, &mut seen)?;
            cumulative.extend_from_slice(&batch.samples);
            // Refit from fixed initial identities at each cumulative-data
            // stage, never carrying a rejected challenger into another fit.
            let (scratch, scratch_fit) = fit(&seed_model, &cumulative)?;
            let (adapted, adapted_fit) = fit(&recipient_source, &cumulative)?;
            let replay_samples = interleave_replay(&cumulative, &source_samples, wave * 17)?;
            let (replay, replay_fit) = fit(&recipient_source, &replay_samples)?;
            let repeat_samples: Vec<_> = cumulative.iter().flat_map(|sample| [*sample, *sample]).collect();
            let (repeat, repeat_fit) = fit(&recipient_source, &repeat_samples)?;
            if replay_samples.len() != repeat_samples.len() {
                return Err("Unmatched compute-control sample count".into());
            }
            let challenger = Policy::Learned(replay.clone());
            let prior_identity = incumbent.identity();
            let prior_target = evaluate(&target.validation, &incumbent)?;
            let challenger_target = evaluate(&target.validation, &challenger)?;
            let challenger_source = evaluate(&source.validation, &challenger)?;
            let gate = progression_gate::evaluate(
                &pairs(&prior_target, &challenger_target)?,
                &pairs(&source_validation, &challenger_source)?,
            )?;
            if gate.accepted { incumbent = challenger.clone(); }
            stage_reports.push(json!({
                "wave": wave, "training": batch_report(panel, &batch),
                "cumulative_verified": cumulative.len(),
                "target_presentations_equal_scratch_adapted_replay": cumulative.len() * EPOCHS,
                "source_replay_presentations": (replay_samples.len() - cumulative.len()) * EPOCHS,
                "compute_repeat_target_presentations": repeat_samples.len() * EPOCHS,
                "scratch_fit": scratch_fit, "adapted_fit": adapted_fit,
                "replay_fit": replay_fit, "compute_repeat_fit": repeat_fit,
                "validation_prior": summary(&target.validation, &prior_target)?,
                "validation_challenger": summary(&target.validation, &challenger_target)?,
                "candidate_source_validation": summary(&source.validation, &challenger_source)?,
                "prior_identity": prior_identity, "candidate_identity": challenger.identity(),
                "selected_identity": incumbent.identity(), "gate": gate
            }));
            final_arms = vec![
                ("scratch", Policy::Learned(scratch)),
                ("source_adapted", Policy::Learned(adapted)),
                ("source_replay", challenger),
                ("source_compute_target_repeat", Policy::Learned(repeat))
            ];
        }
        final_arms.insert(0, ("heuristic", Policy::Heuristic));
        final_arms.insert(1, ("untrained", Policy::Learned(seed_model.clone())));
        final_arms.insert(2, ("frozen_source", frozen_source_policy.clone()));
        final_arms.push(("validation_selected", incumbent.clone()));
        target_studies.push(json!({"domain": target.domain, "source_artifact_import": imported_identity, "waves": stage_reports, "validation_selected_identity": incumbent.identity()}));
        final_checkpoints.push(final_arms);
    }
    // All candidate identities and validation choices have now been frozen.
    // The following evaluation is descriptive only, and cannot train or
    // replace any checkpoint (including if it reveals negative transfer).
    let source_final = evaluate(&source.final_panel, &frozen_source_policy)?;
    let mut final_reports = Vec::new();
    for (target, arms) in domains[1..].iter().zip(final_checkpoints) {
        let heuristic_final = evaluate(&target.final_panel, &Policy::Heuristic)?;
        let mut reports = serde_json::Map::new();
        for (label, policy) in arms {
            reports.insert(label.to_string(), arm_report(&target.final_panel, &source.final_panel,
                &policy, &heuristic_final, &source_final)?);
        }
        final_reports.push(json!({"domain": target.domain, "arms": reports}));
    }
    Ok(json!({
        "schema": "reflexcore.transfer-progression.v1",
        "scope": "owned_synthetic_only", "activation": false, "persistence": false,
        "model_parameters": PARAMETER_COUNT, "epochs_per_fit": EPOCHS, "waves": WAVES,
        "source_domain": source.domain, "source_fits": source_fits,
        "source_validation": summary(&source.validation, &source_validation)?,
        "source_final": summary(&source.final_panel, &source_final)?,
        "source_checkpoint": frozen_source_policy.identity(),
        "target_validation_studies": target_studies, "independent_final_reports": final_reports,
        "training_cases_observed": seen.len(),
        "interpretation": "Validation-selected synthetic checkpoints only; final reports are descriptive, not live skill activation or cross-game authorization."
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn illegal_best_score_is_never_seen_by_selector() {
        let observation = Observation { id: 1, panel: Panel::TargetAdapt, candidates: vec![
            Candidate { id: 1, legal: false, features: [1.0; INPUTS] },
            Candidate { id: 2, legal: true, features: [0.0; INPUTS] },
        ] };
        assert_eq!(choose(&observation, |candidate| {
            assert!(candidate.legal);
            Ok(candidate.features[0] as f64)
        }).unwrap(), 2);
    }
    #[test]
    fn paired_observation_and_witness_drift_are_refused() {
        let panels = frozen_domains().unwrap();
        let panel = &panels[1].validation;
        let mut a = evaluate(panel, &Policy::Heuristic).unwrap();
        let b = evaluate(panel, &Policy::Heuristic).unwrap();
        assert!(pairs(&a, &b).is_ok());
        a[0].observation.candidates[0].legal = !a[0].observation.candidates[0].legal;
        assert!(pairs(&a, &b).is_err());
        let mut a = b.clone();
        let index = a.iter().position(|e| matches!(e.witness, Witness::Verified(_))).unwrap();
        a[index].witness = Witness::Unknown;
        assert!(pairs(&a, &b).is_err());
    }
    #[test]
    fn holdout_cannot_fit_and_reports_are_repeatable() {
        let panels = frozen_domains().unwrap();
        let mut seen = BTreeSet::new();
        assert!(training(&panels[0].validation, &mut seen).is_err());
        assert!(seen.is_empty());
        let first = run().unwrap();
        let second = run().unwrap();
        assert_eq!(first, second);
        assert_eq!(first["activation"], false);
        assert_eq!(first["persistence"], false);
        assert_eq!(first["target_validation_studies"].as_array().unwrap().len(), 2);
        for study in first["target_validation_studies"].as_array().unwrap() {
            let mut selected = "fixed-heuristic-v1".to_string();
            for wave in study["waves"].as_array().unwrap() {
                assert_eq!(wave["prior_identity"], selected);
                if wave["gate"]["accepted"].as_bool().unwrap() {
                    selected = wave["candidate_identity"].as_str().unwrap().to_string();
                }
                assert_eq!(wave["selected_identity"], selected);
            }
            assert_eq!(study["validation_selected_identity"], selected);
        }
    }
}
