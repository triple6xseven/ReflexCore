//! Fixed, synthetic-only transfer experiment. No runtime, game adapter,
//! persistent policy, external model, or user action participates in this lab.
use super::contract::{Candidate, Episode, Panel, Sample, Witness};
use super::fixtures::{cases, FixtureCase};
use super::model::{Model, PARAMETER_COUNT};
use reflexcore::replanning::retain;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

mod replay;

const SEED: u64 = 20_261_223;
const SOURCE_EPOCHS: usize = 64;
const ADAPT_EPOCHS: usize = 64;
const TIE_EPSILON: f64 = 1e-6;
const BOOTSTRAP_REPLICATES: usize = 4096;
const BOOTSTRAP_SEED: u64 = 202_612_231;

fn utility(metrics: [f32; 4]) -> f64 {
    let [progress, time, resource, stopped] = metrics.map(f64::from);
    progress - (time + resource) / 4.0 - stopped
}

fn heuristic(candidate: &Candidate) -> f64 {
    // Predeclared unit coefficients on observed candidate attributes only.
    let [_, _, _, freshness, effort, resource, readiness, uncertainty] =
        candidate.features.map(f64::from);
    freshness + readiness - effort - resource - uncertainty
}

fn choose(
    observation: &super::contract::Observation,
    score: impl Fn(&Candidate) -> Result<f64, String>,
) -> Result<u8, String> {
    observation.validate()?;
    let mut best: Option<(u8, f64)> = None;
    for candidate in observation.candidates.iter().filter(|c| c.legal) {
        let value = score(candidate)?;
        if !value.is_finite() {
            return Err("Invalid candidate score".into());
        }
        // Reuse the same retain/replace transition as the current strategy
        // planner, with this lab's declared strictly better utility or lower
        // ID tie rule. The game-specific margins and actions stay outside.
        best = retain(best, Some((candidate.id, value)), |prior, proposed| {
            proposed.1 > prior.1 || (proposed.1 == prior.1 && proposed.0 < prior.0)
        })
        .0;
    }
    best.map(|(id, _)| id)
        .ok_or_else(|| "No legal candidate".into())
}

fn choose_model(model: &Model, observation: &super::contract::Observation) -> Result<u8, String> {
    choose(observation, |candidate| {
        let prediction = model.predict(candidate.features);
        if !prediction.iter().all(|v| (0.0..=1.0).contains(v)) {
            return Err("Model returned an invalid forecast".into());
        }
        Ok(utility(prediction))
    })
}

fn ordered_cases(panel: Panel, seen: &mut BTreeSet<u64>) -> Result<Vec<FixtureCase>, String> {
    let mut fixtures = cases(panel);
    fixtures.sort_by_key(|case| case.observation().id);
    if fixtures.is_empty() {
        return Err("Empty fixture panel".into());
    }
    for case in &fixtures {
        let observation = case.observation();
        observation.validate()?;
        if observation.panel != panel || !seen.insert(observation.id) {
            return Err("Fixture panel or globally unique case identity is invalid".into());
        }
    }
    Ok(fixtures)
}

fn execute_checked(case: &FixtureCase, chosen_id: u8) -> Result<Episode, String> {
    let expected = case.observation();
    if !expected
        .candidates
        .iter()
        .any(|candidate| candidate.id == chosen_id && candidate.legal)
    {
        return Err("Policy attempted an illegal or unknown candidate".into());
    }
    // The policy never supplies its estimated metrics to the environment.
    let episode = case.execute(chosen_id)?;
    let actual = &episode.observation;
    actual.validate()?;
    if episode.chosen_id != chosen_id
        || actual.id != expected.id
        || actual.panel != expected.panel
        || actual.candidates.len() != expected.candidates.len()
        || !actual
            .candidates
            .iter()
            .zip(&expected.candidates)
            .all(|(a, b)| a.id == b.id && a.legal == b.legal && a.features == b.features)
    {
        return Err("Environment returned a different observation or chosen action".into());
    }
    if let Witness::Verified(outcome) = episode.witness {
        outcome.validate()?;
    }
    Ok(episode)
}

fn case_ids_sha256(ids: impl IntoIterator<Item = u64>) -> String {
    let mut hash = Sha256::new();
    for id in ids {
        hash.update(id.to_le_bytes());
    }
    format!("{:x}", hash.finalize())
}

fn panel_report(cases: &[FixtureCase]) -> Value {
    let ids: Vec<_> = cases.iter().map(|case| case.observation().id).collect();
    json!({
        "total": ids.len(),
        "case_ids": ids,
        "case_ids_sha256": case_ids_sha256(ids.iter().copied())
    })
}

fn episode_hash(episodes: &[Episode]) -> String {
    // Canonical numeric evidence: exact observed candidate features and actual
    // selected ID, followed by witnessed status and (only when verified) labels.
    let mut hash = Sha256::new();
    for episode in episodes {
        let obs = &episode.observation;
        let panel = match obs.panel {
            Panel::SourceTrain => 0u8,
            Panel::SourceTest => 1,
            Panel::TargetAdapt => 2,
            Panel::TargetTest => 3,
        };
        hash.update([panel]);
        hash.update(obs.id.to_le_bytes());
        hash.update([obs.candidates.len() as u8]);
        for candidate in &obs.candidates {
            hash.update([candidate.id, u8::from(candidate.legal)]);
            for value in candidate.features {
                hash.update(value.to_le_bytes());
            }
        }
        hash.update([episode.chosen_id]);
        match episode.witness {
            Witness::Verified(outcome) => {
                hash.update([0]);
                for value in outcome.metrics {
                    hash.update(value.to_le_bytes());
                }
            }
            Witness::Unknown => hash.update([1]),
            Witness::Interrupted => hash.update([2]),
        }
    }
    format!("{:x}", hash.finalize())
}

fn weights_hash(model: &Model) -> String {
    format!("{:x}", Sha256::digest(model.weight_bytes()))
}

#[derive(Default)]
struct Counts {
    verified: usize,
    unknown: usize,
    interrupted: usize,
    stopped: usize,
    sum: [f64; 4],
    sum_utility: f64,
}

impl Counts {
    fn observe(&mut self, witness: Witness) {
        match witness {
            Witness::Verified(outcome) => {
                self.verified += 1;
                self.stopped += usize::from(outcome.metrics[3] == 1.0);
                for (sum, metric) in self.sum.iter_mut().zip(outcome.metrics) {
                    *sum += f64::from(metric);
                }
                self.sum_utility += utility(outcome.metrics);
            }
            Witness::Unknown => self.unknown += 1,
            Witness::Interrupted => self.interrupted += 1,
        }
    }

    fn from_episodes(episodes: &[Episode]) -> Self {
        let mut counts = Self::default();
        for episode in episodes {
            counts.observe(episode.witness);
        }
        counts
    }

    fn mean(&self, sum: f64) -> Option<f64> {
        (self.verified > 0).then(|| sum / self.verified as f64)
    }
}

struct TrainingBatch {
    panel: Panel,
    episodes: Vec<Episode>,
    samples: Vec<Sample>,
}

fn collect_training(panel: Panel, cases: &[FixtureCase]) -> Result<TrainingBatch, String> {
    if !panel.is_training() {
        return Err("Cannot collect training from a held-out panel".into());
    }
    let mut batch = TrainingBatch {
        panel,
        episodes: Vec::with_capacity(cases.len()),
        samples: Vec::with_capacity(cases.len()),
    };
    for (index, case) in cases.iter().enumerate() {
        let observation = case.observation();
        observation.validate()?;
        if observation.panel != panel {
            return Err("Training case belongs to another panel".into());
        }
        let mut legal: Vec<u8> = observation
            .candidates
            .iter()
            .filter(|candidate| candidate.legal)
            .map(|candidate| candidate.id)
            .collect();
        legal.sort_unstable();
        // One deterministic, cyclic choice among the legal candidates (not
        // all their hidden outcomes). Never collect a replacement for a miss.
        let episode = execute_checked(case, legal[index % legal.len()])?;
        if let Some(sample) = episode.training_sample()? {
            batch.samples.push(sample);
        }
        batch.episodes.push(episode);
    }
    Ok(batch)
}

fn fit(model: &mut Model, batch: &TrainingBatch, epochs: usize) -> Result<Value, String> {
    let initial_weights = model.weight_bytes();
    let counts = Counts::from_episodes(&batch.episodes);
    if counts.verified != batch.samples.len() {
        return Err("Training evidence and sample counts disagree".into());
    }
    // A lack of verified outcomes is not a successful fit or weight change.
    let applied = if batch.samples.is_empty() { 0 } else { epochs };
    if applied != 0 {
        model.fit(&batch.samples, applied)?;
    }
    let final_weights = model.weight_bytes();
    Ok(json!({
        "panel": batch.panel,
        "total": batch.episodes.len(),
        "verified": counts.verified,
        "unknown": counts.unknown,
        "interrupted": counts.interrupted,
        "samples": batch.samples.len(),
        "requested_epochs": epochs,
        "epochs": applied,
        "sample_presentations": applied * batch.samples.len(),
        "episodes_sha256": episode_hash(&batch.episodes),
        "initial_weights_sha256": format!("{:x}", Sha256::digest(&initial_weights)),
        "final_weights_sha256": format!("{:x}", Sha256::digest(&final_weights)),
        "weights_changed": initial_weights != final_weights,
    }))
}

struct Arm {
    weights: Option<String>,
    source: Vec<Episode>,
    target: Vec<Episode>,
}

impl Arm {
    fn report(&self) -> Value {
        json!({
            "weights_sha256": self.weights,
            "source_test": test_report(&self.source),
            "target_test": test_report(&self.target),
        })
    }
}

fn evaluate(
    cases: &[FixtureCase],
    select: &impl Fn(&super::contract::Observation) -> Result<u8, String>,
) -> Result<Vec<Episode>, String> {
    cases
        .iter()
        .map(|case| {
            if case.observation().panel.is_training() {
                return Err("A test arm cannot evaluate a training panel".into());
            }
            execute_checked(case, select(case.observation())?)
        })
        .collect()
}

fn run_arm(
    model: Option<&Model>,
    source: &[FixtureCase],
    target: &[FixtureCase],
) -> Result<Arm, String> {
    let select = |observation: &super::contract::Observation| match model {
        Some(model) => choose_model(model, observation),
        None => choose(observation, |candidate| Ok(heuristic(candidate))),
    };
    Ok(Arm {
        weights: model.map(weights_hash),
        source: evaluate(source, &select)?,
        target: evaluate(target, &select)?,
    })
}

fn test_report(episodes: &[Episode]) -> Value {
    let counts = Counts::from_episodes(episodes);
    json!({
        "total": episodes.len(),
        "verified": counts.verified,
        "unknown": counts.unknown,
        "interrupted": counts.interrupted,
        "case_ids_sha256": case_ids_sha256(episodes.iter().map(|e| e.observation.id)),
        "decisions_sha256": episode_hash(episodes),
        "mean_utility": counts.mean(counts.sum_utility),
        "mean_progress": counts.mean(counts.sum[0]),
        "mean_time": counts.mean(counts.sum[1]),
        "mean_resource": counts.mean(counts.sum[2]),
        "mean_stopped": counts.mean(counts.sum[3]),
        "verified_stopped": counts.stopped,
    })
}

// Descriptive uncertainty on the fixed synthetic panel, not a population
// confidence claim. Resample paired (not independent arm) verified deltas.
// Keep the seed and replicate count fixed independently of observed scores.
fn paired_interval(deltas: &[f64]) -> Option<[f64; 2]> {
    if deltas.is_empty() {
        return None;
    }
    let mut state = BOOTSTRAP_SEED;
    let mut means = Vec::with_capacity(BOOTSTRAP_REPLICATES);
    for _ in 0..BOOTSTRAP_REPLICATES {
        let mut sum = 0.0;
        for _ in deltas {
            state = state.wrapping_add(0x9e3779b97f4a7c15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
            let index = ((z ^ (z >> 31)) % deltas.len() as u64) as usize;
            sum += deltas[index];
        }
        means.push(sum / deltas.len() as f64);
    }
    means.sort_by(f64::total_cmp);
    let last = means.len() - 1;
    Some([means[last * 25 / 1000], means[last * 975 / 1000]])
}

fn compare(
    a: &str,
    b: &str,
    panel: &str,
    first: &[Episode],
    second: &[Episode],
) -> Result<Value, String> {
    if first.len() != second.len() {
        return Err("Paired evaluations ran different numbers of cases".into());
    }
    let mut wins = 0usize;
    let mut losses = 0usize;
    let mut ties = 0usize;
    let mut a_only = 0usize;
    let mut b_only = 0usize;
    let mut neither = 0usize;
    let mut delta_total = 0.0;
    let mut deltas = Vec::with_capacity(first.len());
    for (left, right) in first.iter().zip(second) {
        if left.observation.id != right.observation.id
            || left.observation.panel != right.observation.panel
        {
            return Err("Paired evaluations used different ordered cases".into());
        }
        match (left.witness, right.witness) {
            (Witness::Verified(left), Witness::Verified(right)) => {
                let delta = utility(left.metrics) - utility(right.metrics);
                delta_total += delta;
                deltas.push(delta);
                if delta > TIE_EPSILON {
                    wins += 1;
                } else if delta < -TIE_EPSILON {
                    losses += 1;
                } else {
                    ties += 1;
                }
            }
            (Witness::Verified(_), _) => a_only += 1,
            (_, Witness::Verified(_)) => b_only += 1,
            _ => neither += 1,
        }
    }
    let both_verified = wins + losses + ties;
    Ok(json!({
        "a": a, "b": b, "panel": panel,
        "total": first.len(),
        "both_verified": both_verified,
        "a_only_verified": a_only,
        "b_only_verified": b_only,
        "neither_verified": neither,
        "wins": wins, "losses": losses, "ties": ties,
        "non_ties": wins + losses,
        "descriptive_bootstrap_95pct": paired_interval(&deltas),
        "mean_paired_utility_delta": (both_verified > 0)
            .then(|| delta_total / both_verified as f64),
    }))
}

/// Run the fixed experiment. No holdout result is available during any fit.
pub fn run() -> Result<Value, String> {
    study(false)
}

pub fn run_replay() -> Result<Value, String> {
    study(true)
}

fn study(include_replay: bool) -> Result<Value, String> {
    let mut seen = BTreeSet::new();
    let source_train = ordered_cases(Panel::SourceTrain, &mut seen)?;
    let source_test = ordered_cases(Panel::SourceTest, &mut seen)?;
    let target_adapt = ordered_cases(Panel::TargetAdapt, &mut seen)?;
    let target_test = ordered_cases(Panel::TargetTest, &mut seen)?;

    let source_log = collect_training(Panel::SourceTrain, &source_train)?;
    let target_log = collect_training(Panel::TargetAdapt, &target_adapt)?;
    let fresh = Model::seeded(SEED);
    let mut frozen = fresh.clone();
    let source_training = fit(&mut frozen, &source_log, SOURCE_EPOCHS)?;
    let mut scratch = fresh.clone();
    let mut transfer = frozen.clone();
    // Identical logged target episodes, order and number of adaptation passes
    // in both arms. Only their initial weights differ. Source exposure is
    // reported separately, not silently counted as target adaptation.
    let scratch_training = fit(&mut scratch, &target_log, ADAPT_EPOCHS)?;
    let transfer_training = fit(&mut transfer, &target_log, ADAPT_EPOCHS)?;
    let replay = include_replay
        .then(|| replay::fit_pair(&frozen, &source_log, &target_log))
        .transpose()?;

    let rules = run_arm(None, &source_test, &target_test)?;
    let initial = run_arm(Some(&fresh), &source_test, &target_test)?;
    let zero_shot = run_arm(Some(&frozen), &source_test, &target_test)?;
    let adapted_scratch = run_arm(Some(&scratch), &source_test, &target_test)?;
    let adapted_transfer = run_arm(Some(&transfer), &source_test, &target_test)?;

    let mut report = json!({
        "schema": "reflexcore.transfer-lab.v1",
        "scope": "synthetic_only",
        "activation": false,
        "seed": SEED,
        "model": {"parameters": PARAMETER_COUNT, "weight_bytes": PARAMETER_COUNT * std::mem::size_of::<f32>(), "input_features": 8, "hidden": 12, "output_metrics": 4, "fit": "deterministic minibatch CPU regression"},
        "utility": {
            "formula": "progress - (time + resource) / 4 - stopped",
            "tie_epsilon": TIE_EPSILON,
            "verified_only": true,
        },
        "protocol": {
            "training_policy": "cycle over sorted legal candidate IDs once per input case in ascending case-ID order; no replacement for unknown/interrupted",
            "selection": "shared retain/replace policy transition, maximum predicted utility (legal candidates only), lowest candidate ID on equal scores",
            "heuristic": "freshness + readiness - effort - resource demand - uncertainty",
            "holdout": "SourceTest and TargetTest evaluated only after all training is complete; no tuning or replay",
            "target_adaptation": "same ordered witnessed dataset and requested epochs for scratch and transfer; transferred arm has additional source training; no source replay during target fit",
            "metrics": ["progress", "time", "resource", "stopped"],
            "denominator": "arithmetic means only over verified episodes; paired delta only where both outcomes verified",
            "descriptive_paired_bootstrap": {
                "replicates": BOOTSTRAP_REPLICATES,
                "seed": BOOTSTRAP_SEED,
                "method": "paired verified utility deltas resampled with replacement at their original count; sorted replicate means at floor((replicates-1)*0.025) and floor((replicates-1)*0.975)",
                "limitation": "descriptive of this fixed synthetic panel only, not a population or generalization confidence guarantee"
            },
            "digest_encoding": "case IDs: concatenated little-endian u64. Episode digests: panel tag (0,1,2,3), case ID u64 LE, candidate count u8, each candidate id u8, legal u8, eight f32 LE, chosen ID u8, witness tag (0 verified,1 unknown,2 interrupted), four f32 LE only if verified",
            "limitations": "Synthetic one-step fixture outcomes only; no learned live capability, no model activation, no file persistence, no cross-game or desktop claims",
        },
        "panels": {
            "source_train": panel_report(&source_train),
            "source_test": panel_report(&source_test),
            "target_adapt": panel_report(&target_adapt),
            "target_test": panel_report(&target_test),
        },
        "training": {
            "source": source_training,
            "target_scratch": scratch_training,
            "target_transfer": transfer_training,
        },
        "arms": {
            "heuristic": rules.report(),
            "untrained": initial.report(),
            "source_frozen": zero_shot.report(),
            "target_scratch": adapted_scratch.report(),
            "target_transfer": adapted_transfer.report(),
        },
        "comparisons": {
            "target_transfer_vs_scratch": compare("target_transfer", "target_scratch", "TargetTest", &adapted_transfer.target, &adapted_scratch.target)?,
            "target_transfer_vs_frozen": compare("target_transfer", "source_frozen", "TargetTest", &adapted_transfer.target, &zero_shot.target)?,
            "source_retention": compare("target_transfer", "source_frozen", "SourceTest", &adapted_transfer.source, &zero_shot.source)?,
            "source_learning": compare("source_frozen", "untrained", "SourceTest", &zero_shot.source, &initial.source)?,
            "zero_shot_transfer": compare("source_frozen", "untrained", "TargetTest", &zero_shot.target, &initial.target)?,
            "heuristic_vs_untrained_source": compare("heuristic", "untrained", "SourceTest", &rules.source, &initial.source)?,
            "heuristic_vs_untrained_target": compare("heuristic", "untrained", "TargetTest", &rules.target, &initial.target)?,
            "transfer_vs_heuristic_target": compare("target_transfer", "heuristic", "TargetTest", &adapted_transfer.target, &rules.target)?,
            "source_frozen_vs_heuristic_source": compare("source_frozen", "heuristic", "SourceTest", &zero_shot.source, &rules.source)?,
        },
    });
    if let Some(pair) = replay {
        report["schema"] = json!("reflexcore.transfer-lab-replay.v1");
        report["protocol"]["target_adaptation"] = json!(
            "Original arms unchanged. Extra arms start from the same frozen source and share the target-transfer update budget."
        );
        report["replay"] = pair.evaluate(&source_test, &target_test, &adapted_transfer, &zero_shot)?;
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::super::contract::{Observation, Outcome};
    use super::*;

    fn test_observation(id: u64) -> Observation {
        Observation {
            id,
            panel: Panel::TargetTest,
            candidates: vec![
                Candidate {
                    id: 3,
                    legal: true,
                    features: [0.0; 8],
                },
                Candidate {
                    id: 1,
                    legal: true,
                    features: [0.25; 8],
                },
                Candidate {
                    id: 0,
                    legal: false,
                    features: [1.0; 8],
                },
            ],
        }
    }

    fn episode(id: u64, witness: Witness) -> Episode {
        Episode {
            observation: test_observation(id),
            chosen_id: 1,
            witness,
        }
    }

    fn witnessed(progress: f32, stopped: f32) -> Witness {
        Witness::Verified(Outcome {
            metrics: [progress, 0.5, 0.25, stopped],
        })
    }

    #[test]
    fn illegal_candidates_are_never_scored_and_ties_use_lowest_legal_id() {
        let obs = test_observation(1);
        assert_eq!(
            choose(&obs, |candidate| {
                assert!(candidate.legal);
                Ok(1.0)
            })
            .unwrap(),
            1
        );
        assert!(choose(&obs, |_| Ok(f64::NAN)).is_err());
    }

    #[test]
    fn verified_stop_differs_from_unknown_and_interrupted() {
        let receipts = [
            episode(1, witnessed(0.5, 1.0)),
            episode(2, witnessed(0.75, 0.0)),
            episode(3, Witness::Interrupted),
            episode(4, Witness::Unknown),
        ];
        let report = test_report(&receipts);
        assert_eq!(report["total"], 4);
        assert_eq!(report["verified"], 2);
        assert_eq!(report["unknown"], 1);
        assert_eq!(report["interrupted"], 1);
        assert_eq!(report["verified_stopped"], 1);
        assert_eq!(report["mean_stopped"], 0.5);
        assert_eq!(report["mean_progress"], 0.625);
        assert_eq!(report["mean_utility"], -0.0625);
        let empty = test_report(&receipts[2..]);
        assert!(empty["mean_progress"].is_null() && empty["mean_utility"].is_null());
    }

    #[test]
    fn paired_delta_counts_only_independently_verified_pairs_and_rejects_reordering() {
        let left = [
            episode(1, witnessed(0.75, 0.0)), // win
            episode(2, witnessed(0.5, 1.0)),  // loss
            episode(3, witnessed(0.5, 0.0)),  // tie
            episode(4, witnessed(0.5, 0.0)),  // a only
            episode(5, Witness::Unknown),     // b only
            episode(6, Witness::Interrupted), // neither
        ];
        let mut right = [
            episode(1, witnessed(0.5, 0.0)),
            episode(2, witnessed(0.5, 0.0)),
            episode(3, witnessed(0.5, 0.0)),
            episode(4, Witness::Unknown),
            episode(5, witnessed(1.0, 0.0)),
            episode(6, Witness::Unknown),
        ];
        let row = compare("a", "b", "TargetTest", &left, &right).unwrap();
        for field in [
            "wins",
            "losses",
            "ties",
            "a_only_verified",
            "b_only_verified",
            "neither_verified",
        ] {
            assert_eq!(row[field], 1, "{field}");
        }
        assert_eq!(row["both_verified"], 3);
        assert_eq!(row["non_ties"], 2);
        assert_eq!(row["mean_paired_utility_delta"], -0.25);
        let interval = row["descriptive_bootstrap_95pct"].as_array().unwrap();
        assert!(interval[0].as_f64().unwrap() <= -0.25);
        assert!(interval[1].as_f64().unwrap() >= -0.25);
        right.swap(0, 1);
        assert!(compare("a", "b", "TargetTest", &left, &right).is_err());
    }

    #[test]
    fn descriptive_interval_does_not_invent_pairs_or_variation() {
        assert_eq!(paired_interval(&[]), None);
        assert_eq!(paired_interval(&[0.125; 12]), Some([0.125, 0.125]));
    }

    #[test]
    fn holdout_panels_are_refused_before_any_training() {
        assert!(collect_training(Panel::TargetTest, &[]).is_err());
        assert!(collect_training(Panel::SourceTest, &[]).is_err());
    }

    #[test]
    fn full_experiment_is_deterministic_and_target_training_is_matched() {
        let result = run().unwrap();
        assert_eq!(result, run().unwrap());
        assert_eq!(result["schema"], "reflexcore.transfer-lab.v1");
        assert_eq!(result["activation"], false);
        let scratch = &result["training"]["target_scratch"];
        let transfer = &result["training"]["target_transfer"];
        for field in [
            "samples",
            "epochs",
            "sample_presentations",
            "episodes_sha256",
        ] {
            assert_eq!(scratch[field], transfer[field]);
        }
        assert_eq!(
            scratch["initial_weights_sha256"],
            result["arms"]["untrained"]["weights_sha256"]
        );
        assert_eq!(
            transfer["initial_weights_sha256"],
            result["arms"]["source_frozen"]["weights_sha256"]
        );
        assert_eq!(
            result["training"]["source"]["final_weights_sha256"],
            result["arms"]["source_frozen"]["weights_sha256"]
        );
        for arm in result["arms"].as_object().unwrap().values() {
            for panel in ["source_test", "target_test"] {
                let row = &arm[panel];
                assert_eq!(
                    row["case_ids_sha256"],
                    result["panels"][panel]["case_ids_sha256"]
                );
                let n = |field: &str| row[field].as_u64().unwrap();
                assert_eq!(n("total"), n("verified") + n("unknown") + n("interrupted"));
            }
        }
    }
}
