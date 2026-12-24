//! P2: selective transfer on freshly frozen owned synthetic cases. The
//! calibrated rule only chooses between legal abstract candidates; it never
//! confers permission, launches a tool, or consumes a live observation.
use super::contract::{Episode, Observation, Panel, Sample, Witness};
use super::model::{Model, PARAMETER_COUNT};
use super::progression::{descriptive_delta, feature_key, fit, observation_bytes, pairs, utility, weight_hash, witness_class, witnessed};
use super::progression_artifact::{self, Origin};
use super::progression_gate;
use super::progression_receipts::{collect, interleave_replay, TrainingBatch};
use super::selective_calibration::{calibrate, CalibrationCase, Rule};
use super::selective_fixtures::{cases, Domain, SelectiveCase, Split};
use super::selective_policy::{baseline, learned, propose};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

const WAVES: u8 = 3;
const SEED: u64 = 20_261_224_02;
const DOMAINS: [Domain; 3] = [Domain::ResourceWorkshop, Domain::DispatchQueue, Domain::VerifiedWorkflow];

fn hash(bytes: impl AsRef<[u8]>) -> String { format!("{:x}", Sha256::digest(bytes.as_ref())) }
#[derive(Clone)]
enum Policy {
    Heuristic,
    Raw(Model),
    Selective(Model, Option<Rule>),
}
impl Policy {
    fn select(&self, observation: &Observation) -> Result<u8, String> {
        match self {
            Self::Heuristic => baseline(observation),
            Self::Raw(model) => learned(model, observation),
            Self::Selective(model, rule) => {
                let proposal = propose(model, observation)?;
                if rule.as_ref().is_some_and(|rule| rule.permits(
                    proposal.baseline_id != proposal.learned_id,
                    proposal.predicted_lift, proposal.predicted_stop_delta
                )) { Ok(proposal.learned_id) } else { Ok(proposal.baseline_id) }
            }
        }
    }
    fn identity(&self) -> Result<String, String> {
        match self {
            Self::Heuristic | Self::Selective(_, None) => Ok("fixed-heuristic-v1".into()),
            Self::Raw(model) => Ok(weight_hash(model)),
            Self::Selective(model, Some(rule)) => {
                let payload = serde_json::to_vec(&json!({
                    "schema": "reflexcore.synthetic-selective-policy.v1",
                    "model": weight_hash(model), "rule": rule,
                    "fallback": "fixed-heuristic-v1",
                    "fixture_source_sha256": hash(include_bytes!("selective_fixtures.rs")),
                    "feature_contract": "normalized-observation-v1"
                })).map_err(|e| e.to_string())?;
                Ok(hash(payload))
            }
        }
    }
    // A target abstention does not replace the source model. Inspect the
    // underlying adapted predictor on source separately from the target rule.
    fn source_policy(&self, frozen: &Model) -> Policy {
        match self {
            Self::Heuristic | Self::Selective(_, None) => Self::Raw(frozen.clone()),
            Self::Raw(model) | Self::Selective(model, Some(_)) => Self::Raw(model.clone()),
        }
    }
}
struct FrozenPanel {
    split: Split,
    cases: Vec<SelectiveCase>,
    digest: String,
}
fn freeze(
    domain: Domain, split: Split, wave: u8,
    seen: &mut BTreeSet<u64>, fingerprints: &mut BTreeMap<Vec<[u32; 8]>, String>,
) -> Result<FrozenPanel, String> {
    let mut cases = cases(domain, split, wave)?;
    cases.sort_by_key(|case| case.observation().id);
    let count = if split == Split::Train { 64 } else { 128 };
    if cases.len() != count { return Err("Wrong frozen case count".into()); }
    let label = format!("{domain:?}/{split:?}/{wave}");
    let expected = match (domain == Domain::ResourceWorkshop, split == Split::Train) {
        (true, true) => Panel::SourceTrain,
        (true, false) => Panel::SourceTest,
        (false, true) => Panel::TargetAdapt,
        (false, false) => Panel::TargetTest,
    };
    let mut digest = Sha256::new();
    digest.update(b"reflexcore.selective-transfer.panel.v1");
    digest.update(label.as_bytes());
    digest.update(Sha256::digest(include_bytes!("selective_fixtures.rs")));
    for case in &cases {
        let o = case.observation();
        o.validate()?;
        if o.panel != expected || !seen.insert(o.id) {
            return Err("Wrong split or duplicate case ID".into());
        }
        if let Some(previous) = fingerprints.insert(feature_key(o), label.clone()) {
            if previous != label { return Err("Overlapping frozen feature matrices".into()); }
        }
        let bytes = observation_bytes(o)?;
        digest.update((bytes.len() as u64).to_le_bytes());
        digest.update(bytes);
    }
    Ok(FrozenPanel { split, cases, digest: format!("{:x}", digest.finalize()) })
}
struct Panels {
    domain: Domain,
    train: Vec<FrozenPanel>,
    calibration: FrozenPanel,
    validation: FrozenPanel,
    final_panel: FrozenPanel,
}
fn frozen_panels() -> Result<Vec<Panels>, String> {
    let mut ids = BTreeSet::new();
    let mut fingerprints = BTreeMap::new();
    // Reject cross-study exact observable overlap, not just re-labelled IDs.
    // These are pre-action observation fingerprints only, never holdout labels.
    for panel in [Panel::SourceTrain, Panel::SourceTest, Panel::TargetAdapt, Panel::TargetTest] {
        for case in super::fixtures::cases(panel) {
            ids.insert(case.observation().id);
            fingerprints.insert(feature_key(case.observation()), "P0".into());
        }
    }
    use super::progression_fixtures::{Domain as P1Domain, Split as P1Split};
    for domain in [P1Domain::ResourceBoard, P1Domain::QueueLab, P1Domain::AgentWorkflow] {
        for split in [P1Split::Train, P1Split::Validation, P1Split::Final] {
            let waves = if split == P1Split::Train { 3 } else { 1 };
            for wave in 0..waves {
                for case in super::progression_fixtures::cases(domain, split, wave)? {
                    ids.insert(case.observation().id);
                    fingerprints.insert(feature_key(case.observation()), "P1".into());
                }
            }
        }
    }
    DOMAINS.iter().map(|&domain| {
        let train = (0..WAVES).map(|wave|
            freeze(domain, Split::Train, wave, &mut ids, &mut fingerprints)
        ).collect::<Result<Vec<_>, _>>()?;
        Ok(Panels {
            domain, train,
            calibration: freeze(domain, Split::Calibration, 0, &mut ids, &mut fingerprints)?,
            validation: freeze(domain, Split::Validation, 0, &mut ids, &mut fingerprints)?,
            final_panel: freeze(domain, Split::Final, 0, &mut ids, &mut fingerprints)?,
        })
    }).collect()
}
fn execute(case: &SelectiveCase, chosen: u8) -> Result<Episode, String> {
    let o = case.observation();
    if !o.candidates.iter().any(|c| c.id == chosen && c.legal) {
        return Err("Unknown or illegal candidate".into());
    }
    let e = case.execute(chosen)?;
    if e.chosen_id != chosen || observation_bytes(o)? != observation_bytes(&e.observation)? {
        return Err("Synthetic effect does not match observed and selected identity".into());
    }
    if let Witness::Verified(outcome) = e.witness { outcome.validate()?; }
    Ok(e)
}
fn collect_training(panel: &FrozenPanel, seen: &mut BTreeSet<u64>) -> Result<TrainingBatch, String> {
    if panel.split != Split::Train { return Err("Only training panels can fit".into()); }
    let mut episodes = Vec::new();
    for (index, case) in panel.cases.iter().enumerate() {
        let o = case.observation();
        o.validate()?;
        if !o.panel.is_training() { return Err("Only training cases can fit".into()); }
        let mut legal: Vec<_> = o.candidates.iter().filter(|c| c.legal).map(|c| c.id).collect();
        legal.sort_unstable();
        episodes.push(execute(case, legal[index % legal.len()])?);
    }
    let result = collect(&episodes, seen)?;
    if result.samples.is_empty() { return Err("No verified training evidence".into()); }
    Ok(result)
}
fn training_summary(panel: &FrozenPanel, batch: &TrainingBatch) -> Value {
    json!({"panel_sha256":panel.digest, "receipt_sha256":batch.receipt_sha256,
        "total":panel.cases.len(), "verified":batch.verified, "unknown":batch.unknown,
        "interrupted":batch.interrupted})
}
fn evaluate(panel: &FrozenPanel, policy: &Policy) -> Result<Vec<Episode>, String> {
    if !matches!(panel.split, Split::Validation | Split::Final) { return Err("Wrong evaluation split".into()); }
    panel.cases.iter().map(|case| {
        if case.observation().panel.is_training() { return Err("Evaluation needs independent panel".into()); }
        execute(case, policy.select(case.observation())?)
    }).collect()
}
fn calibrate_policy(panel: &FrozenPanel, model: &Model) -> Result<(super::selective_calibration::CalibrationReport, Value), String> {
    if panel.split != Split::Calibration { return Err("Only calibration panels can select a rule".into()); }
    let mut evidence = Vec::new();
    let mut digest = Sha256::new();
    digest.update(b"reflexcore.selective-calibration-pairs.v1");
    digest.update(weight_hash(model).as_bytes());
    let mut changed_attempted = 0usize;
    let mut verified_pairs = 0usize;
    let mut unknown_pairs = 0usize;
    let mut interrupted_pairs = 0usize;
    for case in &panel.cases {
        let o = case.observation();
        if o.panel.is_training() { return Err("Calibration cannot use training panel".into()); }
        let proposal = propose(model, o)?;
        // Actual independently reset synthetic baseline and candidate runs.
        // No guessed counterfactual, no model prediction as target.
        let incumbent = execute(case, proposal.baseline_id)?;
        let candidate = execute(case, proposal.learned_id)?;
        if witness_class(incumbent.witness) != witness_class(candidate.witness) {
            return Err("Calibration pair availability differs".into());
        }
        let changed = proposal.baseline_id != proposal.learned_id;
        changed_attempted += usize::from(changed);
        match incumbent.witness {
            Witness::Verified(_) => verified_pairs += 1,
            Witness::Unknown => unknown_pairs += 1,
            Witness::Interrupted => interrupted_pairs += 1,
        }
        // Bind the pre-action prediction and both complete actual receipts.
        digest.update(o.id.to_le_bytes());
        digest.update([proposal.baseline_id, proposal.learned_id]);
        digest.update(proposal.predicted_lift.to_le_bytes());
        digest.update(proposal.predicted_stop_delta.to_le_bytes());
        for episode in [&incumbent, &candidate] {
            let bytes = serde_json::to_vec(episode).map_err(|e| e.to_string())?;
            digest.update((bytes.len() as u64).to_le_bytes()); digest.update(bytes);
        }
        evidence.push(CalibrationCase {
            case_id: o.id, changed,
            predicted_lift: proposal.predicted_lift, predicted_stop_delta: proposal.predicted_stop_delta,
            baseline: witnessed(incumbent.witness), challenger: witnessed(candidate.witness),
        });
    }
    // Only the rule is calibrated. Fitting samples never receive these outcomes.
    let report = calibrate(&evidence)?;
    Ok((report, json!({
        "panel_sha256": panel.digest, "paired_decisions_sha256":format!("{:x}", digest.finalize()),
        "attempted_pairs": evidence.len(), "independent_resets": evidence.len()*2,
        "changed_attempted":changed_attempted, "verified_pairs":verified_pairs,
        "unknown_pairs":unknown_pairs, "interrupted_pairs":interrupted_pairs
    })))
}
fn summary(panel: &FrozenPanel, episodes: &[Episode]) -> Result<Value, String> {
    let mut verified = 0; let mut unknown = 0; let mut interrupted = 0; let mut stopped = 0;
    let mut metrics = [0f64;4]; let mut sum = 0.0;
    let mut digest = Sha256::new();
    for e in episodes {
        let bytes = serde_json::to_vec(e).map_err(|e| e.to_string())?;
        digest.update((bytes.len() as u64).to_le_bytes());
        digest.update(bytes);
        match e.witness {
            Witness::Unknown => unknown += 1,
            Witness::Interrupted => interrupted += 1,
            Witness::Verified(outcome) => {
                outcome.validate()?; verified += 1;
                stopped += usize::from(outcome.metrics[3] == 1.0); sum += utility(outcome.metrics);
                for (total, value) in metrics.iter_mut().zip(outcome.metrics) { *total += f64::from(value); }
            }
        }
    }
    Ok(json!({
        "panel_sha256":panel.digest, "decisions_sha256":format!("{:x}",digest.finalize()),
        "total":episodes.len(),"verified":verified,"unknown":unknown,"interrupted":interrupted,
        "verified_stopped":stopped,
        "mean_utility_verified":(verified>0).then(|| sum/verified as f64),
        "mean_metrics_verified":(verified>0).then(||metrics.map(|x|x/verified as f64)),
    }))
}
fn arm(
    target: &FrozenPanel, source: &FrozenPanel, policy: &Policy, frozen: &Model,
    heuristic: &[Episode], source_anchor: &[Episode],
) -> Result<Value,String> {
    let t = evaluate(target, policy)?;
    let source_policy = policy.source_policy(frozen);
    let s = evaluate(source, &source_policy)?;
    let changed = heuristic.iter().zip(&t).filter(|(a,b)|a.chosen_id != b.chosen_id).count();
    Ok(json!({"identity":policy.identity()?, "source_predictor_identity":source_policy.identity()?,
        "changed_vs_heuristic":changed,
        "target":summary(target,&t)?, "source":summary(source,&s)?,
        "target_vs_heuristic":descriptive_delta(heuristic,&t)?,
        "source_vs_frozen_parent":descriptive_delta(source_anchor,&s)?}))
}

pub(super) fn run() -> Result<Value,String> {
    let domains=frozen_panels()?;
    let source=&domains[0];
    let mut seen=BTreeSet::new();
    let mut source_samples=Vec::new();
    let mut source_reports=Vec::new();
    let seed=Model::seeded(SEED);
    let mut source_model=seed.clone();
    let mut receipts=Sha256::new();
    receipts.update(b"reflexcore.selective-source-receipts.v1");
    for panel in &source.train {
        let batch=collect_training(panel,&mut seen)?;
        source_samples.extend_from_slice(&batch.samples);
        receipts.update(batch.receipt_sha256.as_bytes());
        let (candidate,report)=fit(&source_model,&batch.samples)?;
        source_reports.push(json!({"training":training_summary(panel,&batch),"fit":report}));
        source_model=candidate;
    }
    let receipt_hash=format!("{:x}",receipts.finalize());
    let exported=progression_artifact::export_for(&source_model,&receipt_hash,Origin::ResourceWorkshop)?;
    let frozen=Policy::Raw(source_model.clone());
    let source_validation=evaluate(&source.validation,&frozen)?;
    let mut studies=Vec::new();
    let mut final_arms=Vec::new();
    for target in &domains[1..] {
        let (imported,identity)=progression_artifact::import_for(&exported,&receipt_hash,Origin::ResourceWorkshop)?;
        if imported.weight_bytes()!=source_model.weight_bytes() { return Err("Recipient import mismatch".into()); }
        let mut cumulative=Vec::new();
        let mut selected=Policy::Heuristic;
        let mut waves=Vec::new();
        let mut last_arms=Vec::new();
        for (wave,panel) in target.train.iter().enumerate() {
            let batch=collect_training(panel,&mut seen)?;
            cumulative.extend_from_slice(&batch.samples);
            let (scratch,scratch_fit)=fit(&seed,&cumulative)?;
            let (adapted,adapted_fit)=fit(&imported,&cumulative)?;
            let replay_samples=interleave_replay(&cumulative,&source_samples,wave*17)?;
            let (candidate,replay_fit)=fit(&imported,&replay_samples)?;
            let repeat_samples:Vec<Sample>=cumulative.iter().flat_map(|s|[*s,*s]).collect();
            let (repeat,repeat_fit)=fit(&imported,&repeat_samples)?;
            if replay_samples.len()!=repeat_samples.len() { return Err("Unmatched fit budget".into()); }
            let (calibration,calibration_evidence)=calibrate_policy(&target.calibration,&candidate)?;
            let challenger=Policy::Selective(candidate.clone(),calibration.chosen);
            let prior_identity=selected.identity()?;
            let old=evaluate(&target.validation,&selected)?;
            let new=evaluate(&target.validation,&challenger)?;
            let new_source=evaluate(&source.validation,&Policy::Raw(candidate.clone()))?;
            let gate=progression_gate::evaluate(&pairs(&old,&new)?,&pairs(&source_validation,&new_source)?)?;
            let promoted=calibration.chosen.is_some() && gate.accepted;
            if promoted { selected=challenger.clone(); }
            waves.push(json!({
                "wave":wave,"training":training_summary(panel,&batch),"cumulative_verified":cumulative.len(),
                "scratch_fit":scratch_fit,"adapted_fit":adapted_fit,"replay_fit":replay_fit,"compute_repeat_fit":repeat_fit,
                "calibration":calibration,"calibration_evidence":calibration_evidence,
                "gate":gate,"promoted":promoted,"prior_identity":prior_identity,
                "candidate_identity":challenger.identity()?,"selected_identity":selected.identity()?,
                "target_incumbent":summary(&target.validation,&old)?,
                "target_challenger":summary(&target.validation,&new)?,
                "source_challenger":summary(&source.validation,&new_source)?
            }));
            last_arms=vec![
                ("scratch",Policy::Raw(scratch)),("source_adapted",Policy::Raw(adapted)),
                ("source_compute_target_repeat",Policy::Raw(repeat)),
                ("raw_replay",Policy::Raw(candidate)),("selective_candidate",challenger)
            ];
        }
        last_arms.insert(0,("heuristic",Policy::Heuristic));
        last_arms.insert(1,("untrained",Policy::Raw(seed.clone())));
        last_arms.insert(2,("frozen_source",frozen.clone()));
        last_arms.push(("validation_selected",selected.clone()));
        studies.push(json!({"domain":target.domain,"source_artifact_import":identity,
            "waves":waves,"validation_selected_identity":selected.identity()?}));
        final_arms.push(last_arms);
    }
    // Frozen validation selections never change after this point. Final
    // panels are used for independent descriptive evidence, not threshold tuning.
    let source_final=evaluate(&source.final_panel,&frozen)?;
    let mut final_reports=Vec::new();
    for (target,arms) in domains[1..].iter().zip(final_arms) {
        let heuristic=evaluate(&target.final_panel,&Policy::Heuristic)?;
        let mut reports=serde_json::Map::new();
        for (label,p) in arms {
            reports.insert(label.to_string(),arm(&target.final_panel,&source.final_panel,&p,&source_model,&heuristic,&source_final)?);
        }
        final_reports.push(json!({"domain":target.domain,"arms":reports}));
    }
    Ok(json!({
        "schema":"reflexcore.transfer-selective.v1","scope":"owned_synthetic_only",
        "activation":false,"persistence":false,"model_parameters":PARAMETER_COUNT,"waves":WAVES,
        "source_domain":source.domain,"source_fits":source_reports,"source_checkpoint":weight_hash(&source_model),
        "source_validation":summary(&source.validation,&source_validation)?,
        "source_calibration_reserved_not_used": {"total":source.calibration.cases.len(),"panel_sha256":source.calibration.digest},
        "source_final":summary(&source.final_panel,&source_final)?,
        "target_validation_studies":studies,"independent_final_reports":final_reports,
        "training_cases_observed":seen.len(),
        "allocated_cases":1728, "calibration_independent_resets":2 * 128 * WAVES as usize * 2,
        "interpretation":"Calibrated synthetic abstention; final evidence descriptive only. No permissions, execution, runtime admission or live game transfer."
    }))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unavailable_rule_abstains_exactly_and_keeps_source_anchor() {
        let panels=frozen_panels().unwrap();
        let model=Model::seeded(SEED);
        assert!(calibrate_policy(&panels[1].final_panel,&model).is_err());
        assert!(calibrate_policy(&panels[1].validation,&model).is_err());
        assert!(calibrate_policy(&panels[1].train[0],&model).is_err());
        let mut seen=BTreeSet::new();
        assert!(collect_training(&panels[1].calibration,&mut seen).is_err());
        assert!(seen.is_empty());
        let policy=Policy::Selective(model.clone(),None);
        for case in &panels[1].validation.cases {
            assert_eq!(policy.select(case.observation()).unwrap(),baseline(case.observation()).unwrap());
        }
        assert_eq!(policy.identity().unwrap(),Policy::Heuristic.identity().unwrap());
        assert_eq!(policy.source_policy(&model).identity().unwrap(),weight_hash(&model));
    }
    #[test]
    fn apparently_safe_prediction_does_not_override_adverse_validation() {
        let rule = Rule { min_lift: 0.02, max_stop_delta: 0.0 };
        assert!(rule.permits(true, 0.10, -0.01));
        let good = super::super::contract::Outcome { metrics: [1.0, 0.2, 0.2, 0.0] };
        let adverse = super::super::contract::Outcome { metrics: [0.2, 1.0, 1.0, 1.0] };
        let target = vec![(Some(good), Some(adverse)); 64];
        let source = vec![(Some(good), Some(good)); 64];
        assert!(!progression_gate::evaluate(&target, &source).unwrap().accepted);
    }
    #[test]
    fn report_deterministic_selection_never_changes_on_refusal() {
        let a=run().unwrap();let b=run().unwrap();assert_eq!(a,b);
        assert_eq!(a["activation"],false);assert_eq!(a["persistence"],false);
        for study in a["target_validation_studies"].as_array().unwrap() {
            let mut selected="fixed-heuristic-v1".to_string();
            for wave in study["waves"].as_array().unwrap() {
                assert_eq!(wave["prior_identity"],selected);
                if wave["promoted"].as_bool().unwrap() {
                    assert!(wave["gate"]["accepted"].as_bool().unwrap());
                    assert!(!wave["calibration"]["chosen"].is_null());
                    selected=wave["candidate_identity"].as_str().unwrap().to_string();
                }
                assert_eq!(wave["selected_identity"],selected);
                assert_eq!(wave["calibration_evidence"]["independent_resets"],256);
            }
            assert_eq!(study["validation_selected_identity"],selected);
        }
    }
}
