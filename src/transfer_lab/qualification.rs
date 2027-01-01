//! Independent qualification of the synthetic Transfer Lab contracts.
//! These assertions test separation, witnessed labels and paired accounting,
//! not a required win rate or a claimed improvement in live software.

use super::contract::{Candidate, Episode, Observation, Outcome, Panel, Sample, Witness};
use super::{evaluation, fixtures, model::Model};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

const PANELS: [(Panel, &str); 4] = [
    (Panel::SourceTrain, "source_train"),
    (Panel::SourceTest, "source_test"),
    (Panel::TargetAdapt, "target_adapt"),
    (Panel::TargetTest, "target_test"),
];

fn feature_key(features: [f32; 8]) -> [u32; 8] {
    // Negative zero is numerically equivalent and does not create a new case.
    features.map(|v| if v == 0.0 { 0 } else { v.to_bits() })
}

fn observation_key(observation: &Observation) -> Vec<[u32; 8]> {
    // Ignore order, local IDs and legality: changing any of those cannot
    // disguise an otherwise identical panel's input feature matrix.
    let mut keys: Vec<_> = observation
        .candidates
        .iter()
        .map(|candidate| feature_key(candidate.features))
        .collect();
    keys.sort_unstable();
    keys
}

#[test]
fn fixture_panels_are_deterministic_and_case_inputs_do_not_leak() {
    let mut ids = BTreeSet::new();
    let mut inputs = BTreeMap::new();
    for (panel, name) in PANELS {
        let first = fixtures::cases(panel);
        let second = fixtures::cases(panel);
        assert!(!first.is_empty(), "empty panel {name}");
        let count = match panel {
            Panel::SourceTrain => 256,
            Panel::SourceTest | Panel::TargetTest => 128,
            Panel::TargetAdapt => 32,
        };
        assert_eq!(first.len(), count);
        assert_eq!(first.len(), second.len());
        for (one, two) in first.iter().zip(&second) {
            let a = one.observation();
            let b = two.observation();
            a.validate().expect("fixture observation is valid");
            assert_eq!(a.panel, panel);
            assert_eq!(a.id, b.id);
            assert_eq!(observation_key(a), observation_key(b));
            assert!(ids.insert(a.id), "duplicate fixture ID {}", a.id);
            let key = observation_key(a);
            if let Some(previous_panel) = inputs.insert(key, name) {
                assert_eq!(previous_panel, name, "cross-panel input feature collision");
            }
            // Rebuilding a panel must also preserve the actual action choices.
            assert_eq!(a.candidates.len(), b.candidates.len());
            for (x, y) in a.candidates.iter().zip(&b.candidates) {
                assert_eq!(x.id, y.id);
                assert_eq!(x.legal, y.legal);
                assert_eq!(x.features, y.features);
            }
        }
    }
}

fn controlled_episode(panel: Panel, chosen_id: u8, witness: Witness) -> Episode {
    Episode {
        observation: Observation {
            id: 8_771,
            panel,
            candidates: vec![
                Candidate {
                    id: 23,
                    legal: true,
                    features: [0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8],
                },
                Candidate {
                    id: 254,
                    legal: false,
                    features: [0.8, 0.7, 0.6, 0.5, 0.4, 0.3, 0.2, 0.1],
                },
            ],
        },
        chosen_id,
        witness,
    }
}

#[test]
fn only_verified_legal_observed_training_outcomes_can_label_a_sample() {
    let verified = Witness::Verified(Outcome {
        metrics: [0.32, 0.45, 0.61, 0.0],
    });
    for panel in [Panel::SourceTrain, Panel::TargetAdapt] {
        let episode = controlled_episode(panel, 23, verified);
        let sample = episode.training_sample().unwrap().unwrap();
        assert_eq!(sample.features, episode.observation.candidates[0].features);
        assert_eq!(sample.metrics, [0.32, 0.45, 0.61, 0.0]);
        for witnessed in [verified, Witness::Unknown, Witness::Interrupted] {
            for id in [42, 254] {
                assert!(controlled_episode(panel, id, witnessed)
                    .training_sample()
                    .is_err());
            }
        }
        for unwitnessed in [Witness::Unknown, Witness::Interrupted] {
            assert!(controlled_episode(panel, 23, unwitnessed)
                .training_sample()
                .unwrap()
                .is_none());
        }
        let invalid = Witness::Verified(Outcome {
            metrics: [0.3, f32::NAN, 0.4, 1.0],
        });
        assert!(controlled_episode(panel, 23, invalid)
            .training_sample()
            .is_err());
    }
    for holdout in [Panel::SourceTest, Panel::TargetTest] {
        for witness in [verified, Witness::Unknown, Witness::Interrupted] {
            assert!(controlled_episode(holdout, 23, witness)
                .training_sample()
                .is_err());
        }
        // Also cross the real fixture execution boundary for every holdout.
        for case in fixtures::cases(holdout) {
            let chosen = case
                .observation()
                .candidates
                .iter()
                .find(|candidate| candidate.legal)
                .unwrap()
                .id;
            let episode = case.execute(chosen).unwrap();
            assert_eq!(episode.observation.panel, holdout);
            assert!(episode.training_sample().is_err());
        }
    }
}

#[test]
fn verified_source_fixture_training_changes_real_weights_reproducibly() {
    let mut samples: Vec<Sample> = Vec::new();
    for case in fixtures::cases(Panel::SourceTrain) {
        let observation = case.observation();
        let chosen = observation
            .candidates
            .iter()
            .find(|candidate| candidate.legal)
            .unwrap();
        let id = observation.id;
        let chosen_id = chosen.id;
        let chosen_features = chosen.features;
        let before = observation_key(observation);
        let episode = case.execute(chosen_id).unwrap();
        assert_eq!(episode.observation.id, id);
        assert_eq!(episode.observation.panel, Panel::SourceTrain);
        assert_eq!(episode.chosen_id, chosen_id);
        assert_eq!(observation_key(&episode.observation), before);
        match (episode.witness, episode.training_sample().unwrap()) {
            (Witness::Verified(outcome), Some(sample)) => {
                assert_eq!(sample.features, chosen_features);
                assert_eq!(sample.metrics, outcome.metrics);
                samples.push(sample);
            }
            (Witness::Unknown | Witness::Interrupted, None) => {}
            _ => panic!("a sample did not match independent witness state"),
        }
    }
    assert!(
        !samples.is_empty(),
        "source had no verified training examples"
    );
    let seed = 0x7265_666c_6578_636f;
    let mut first = Model::seeded(seed);
    let mut second = Model::seeded(seed);
    let initial = first.weight_bytes();
    assert!(!initial.is_empty());
    assert_eq!(initial, second.weight_bytes());
    first.fit(&samples, 8).unwrap();
    second.fit(&samples, 8).unwrap();
    let trained = first.weight_bytes();
    assert_eq!(initial.len(), trained.len());
    assert_ne!(initial, trained, "verified source fit changed no weights");
    assert_eq!(trained, second.weight_bytes());
    for (panel, _) in PANELS {
        for case in fixtures::cases(panel) {
            for candidate in &case.observation().candidates {
                let a = first.predict(candidate.features);
                let b = second.predict(candidate.features);
                assert_eq!(a, b, "same seed and training reached different predictions");
                assert!(a.iter().all(|v| v.is_finite() && (0.0..=1.0).contains(v)));
            }
        }
    }
}

fn n(value: &Value, key: &str) -> u64 {
    value[key]
        .as_u64()
        .unwrap_or_else(|| panic!("invalid count {key}: {value}"))
}

fn digest<'a>(value: &'a Value, key: &str) -> &'a str {
    let s = value[key]
        .as_str()
        .unwrap_or_else(|| panic!("missing digest {key}: {value}"));
    assert_eq!(s.len(), 64, "invalid digest {key}");
    assert!(s.bytes().all(|b| b.is_ascii_hexdigit()));
    s
}

fn mean(value: &Value, key: &str, denominator: u64) {
    assert!(value.get(key).is_some(), "missing mean {key}");
    if denominator == 0 {
        assert!(value[key].is_null(), "undefined mean is not null: {key}");
    } else {
        assert!(
            value[key].as_f64().is_some_and(f64::is_finite),
            "nonfinite mean {key}"
        );
    }
}

// Replay only the frozen training protocol, using the public fixture
// execution boundary rather than any evaluator collection/hash helper.
// This ties reported weights to independently reconstructed legal receipts.
fn independent_training(panel: Panel, row: &Value) -> Vec<Sample> {
    let mut cases = fixtures::cases(panel);
    cases.sort_by_key(|case| case.observation().id);
    let tag = match panel {
        Panel::SourceTrain => 0u8,
        Panel::TargetAdapt => 2,
        _ => panic!("holdout in training reconstruction"),
    };
    let mut receipts = Vec::new();
    let mut samples = Vec::new();
    let mut counts = [0u64; 3];
    for (index, case) in cases.iter().enumerate() {
        let observation = case.observation();
        let mut legal: Vec<_> = observation.candidates.iter().filter(|c| c.legal).collect();
        legal.sort_by_key(|c| c.id);
        let chosen = legal[index % legal.len()];
        let episode = case.execute(chosen.id).unwrap();
        assert_eq!(episode.observation.id, observation.id);
        assert_eq!(episode.chosen_id, chosen.id);
        receipts.push(tag);
        receipts.extend_from_slice(&observation.id.to_le_bytes());
        receipts.push(observation.candidates.len() as u8);
        for candidate in &observation.candidates {
            receipts.extend_from_slice(&[candidate.id, candidate.legal.into()]);
            receipts.extend(candidate.features.iter().flat_map(|x| x.to_le_bytes()));
        }
        receipts.push(chosen.id);
        let kind = match episode.witness {
            Witness::Verified(outcome) => {
                receipts.push(0);
                receipts.extend(outcome.metrics.iter().flat_map(|x| x.to_le_bytes()));
                samples.push(Sample {
                    features: chosen.features,
                    metrics: outcome.metrics,
                });
                0
            }
            Witness::Unknown => {
                receipts.push(1);
                1
            }
            Witness::Interrupted => {
                receipts.push(2);
                2
            }
        };
        counts[kind] += 1;
    }
    assert_eq!(
        counts,
        [n(row, "verified"), n(row, "unknown"), n(row, "interrupted")]
    );
    assert_eq!(
        format!("{:x}", Sha256::digest(receipts)),
        digest(row, "episodes_sha256")
    );
    // Current fixtures deliberately provide some verified outcomes; the
    // assertion concerns evidence availability, not learned performance.
    assert!(!samples.is_empty());
    assert_eq!(n(row, "epochs"), n(row, "requested_epochs"));
    samples
}

#[test]
fn replay_keeps_the_original_batch_boundaries_and_uses_only_training_receipts() {
    let report = evaluation::run_replay().unwrap();
    let training = &report["training"];
    let replay = &report["replay"];
    let budget = &replay["budget_per_adapted_arm"];
    let source = independent_training(Panel::SourceTrain, &training["source"]);
    let target = independent_training(Panel::TargetAdapt, &training["target_transfer"]);
    let passes = n(&training["target_transfer"], "epochs") as usize;
    let slots = target.len() * passes;
    assert_eq!(n(budget, "sample_presentations"), slots as u64);
    assert_eq!(n(budget, "mixed_source_presentations"), (slots / 2) as u64);
    assert_eq!(n(budget, "mixed_target_presentations"), (slots / 2) as u64);
    assert_eq!(n(budget, "repeated_target_presentations"), slots as u64);
    assert_eq!(n(budget, "mixed_distinct_source_rows"), source.len() as u64);
    assert_eq!(n(budget, "batch_size"), 16);
    assert_eq!(
        n(budget, "optimizer_steps"),
        (passes * target.chunks(16).count()) as u64
    );
    let mut frozen = Model::seeded(n(&report, "seed"));
    frozen
        .fit(&source, n(&training["source"], "epochs") as usize)
        .unwrap();
    assert_eq!(
        digest(budget, "initial_weights_sha256"),
        digest(&training["source"], "final_weights_sha256")
    );
    for arm in ["mixed", "repeated"] {
        let mut model = frozen.clone();
        let rows: Vec<_> = (0..slots)
            .map(|i| {
                if arm == "mixed" && i % 2 == 1 {
                    source[(i / 2) % source.len()]
                } else {
                    target[(i / 2) % target.len()]
                }
            })
            .collect();
        for pass in rows.chunks(target.len()) {
            model.fit(pass, 1).unwrap();
        }
        assert_eq!(
            format!("{:x}", Sha256::digest(model.weight_bytes())),
            digest(&replay[arm], "weights_sha256")
        );
        for panel in ["source_test", "target_test"] {
            assert_eq!(
                digest(&replay[arm][panel], "case_ids_sha256"),
                digest(&report["panels"][panel], "case_ids_sha256")
            );
        }
    }
}

#[test]
fn report_preserves_paired_holdouts_denominators_and_matched_training() {
    let report = evaluation::run().unwrap();
    assert_eq!(report["schema"], "reflexcore.transfer-lab.v1");
    assert_eq!(report["scope"], "synthetic_only");
    assert_eq!(report["activation"], false);
    let panels = &report["panels"];
    for (panel, name) in PANELS {
        let mut actual: Vec<_> = fixtures::cases(panel)
            .iter()
            .map(|case| case.observation().id)
            .collect();
        let reported: Vec<_> = panels[name]["case_ids"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_u64().unwrap())
            .collect();
        actual.sort_unstable();
        assert_eq!(actual, reported, "report drifted from fixture panel {name}");
        assert_eq!(n(&panels[name], "total"), actual.len() as u64);
        let bytes: Vec<_> = actual.iter().flat_map(|id| id.to_le_bytes()).collect();
        assert_eq!(
            digest(&panels[name], "case_ids_sha256"),
            format!("{:x}", Sha256::digest(&bytes))
        );
    }
    let training = &report["training"];
    for (name, panel, display) in [
        ("source", "source_train", "SourceTrain"),
        ("target_scratch", "target_adapt", "TargetAdapt"),
        ("target_transfer", "target_adapt", "TargetAdapt"),
    ] {
        let row = &training[name];
        assert_eq!(row["panel"], display);
        assert_eq!(n(row, "total"), n(&panels[panel], "total"));
        let verified = n(row, "verified");
        assert_eq!(
            verified + n(row, "unknown") + n(row, "interrupted"),
            n(&panels[panel], "total")
        );
        assert_eq!(n(row, "samples"), verified);
        assert_eq!(n(row, "sample_presentations"), verified * n(row, "epochs"));
        digest(row, "episodes_sha256");
        let initial = digest(row, "initial_weights_sha256");
        let final_weights = digest(row, "final_weights_sha256");
        assert_eq!(row["weights_changed"], initial != final_weights);
    }
    let scratch = &training["target_scratch"];
    let transferred = &training["target_transfer"];
    for key in [
        "episodes_sha256",
        "verified",
        "unknown",
        "interrupted",
        "samples",
        "requested_epochs",
        "epochs",
        "sample_presentations",
    ] {
        assert_eq!(
            scratch[key], transferred[key],
            "unequal target adaptation budget or data: {key}"
        );
    }
    assert_eq!(
        transferred["initial_weights_sha256"],
        training["source"]["final_weights_sha256"]
    );
    let source_samples = independent_training(Panel::SourceTrain, &training["source"]);
    let target_samples = independent_training(Panel::TargetAdapt, scratch);
    let mut frozen = Model::seeded(n(&report, "seed"));
    let mut trained_scratch = frozen.clone();
    frozen
        .fit(&source_samples, n(&training["source"], "epochs") as usize)
        .unwrap();
    let mut trained_transfer = frozen.clone();
    trained_scratch
        .fit(&target_samples, n(scratch, "epochs") as usize)
        .unwrap();
    trained_transfer
        .fit(&target_samples, n(transferred, "epochs") as usize)
        .unwrap();
    for (trained, row) in [
        (&frozen, &training["source"]),
        (&trained_scratch, scratch),
        (&trained_transfer, transferred),
    ] {
        assert_eq!(
            format!("{:x}", Sha256::digest(trained.weight_bytes())),
            digest(row, "final_weights_sha256")
        );
    }
    let arms = &report["arms"];
    assert_eq!(
        training["source"]["initial_weights_sha256"],
        arms["untrained"]["weights_sha256"]
    );
    assert_eq!(
        scratch["initial_weights_sha256"],
        arms["untrained"]["weights_sha256"]
    );
    for (arm, trained) in [
        ("source_frozen", "source"),
        ("target_scratch", "target_scratch"),
        ("target_transfer", "target_transfer"),
    ] {
        assert_eq!(
            arms[arm]["weights_sha256"],
            training[trained]["final_weights_sha256"]
        );
    }
    for arm in [
        "heuristic",
        "untrained",
        "source_frozen",
        "target_scratch",
        "target_transfer",
    ] {
        for panel in ["source_test", "target_test"] {
            let row = &arms[arm][panel];
            let verified = n(row, "verified");
            let total = n(row, "total");
            assert_eq!(total, n(&panels[panel], "total"));
            assert_eq!(verified + n(row, "unknown") + n(row, "interrupted"), total);
            assert_eq!(
                digest(row, "case_ids_sha256"),
                digest(&panels[panel], "case_ids_sha256")
            );
            digest(row, "decisions_sha256");
            assert!(n(row, "verified_stopped") <= verified);
            for key in [
                "mean_utility",
                "mean_progress",
                "mean_time",
                "mean_resource",
                "mean_stopped",
            ] {
                mean(row, key, verified);
            }
            if verified > 0 {
                let m = |key| row[key].as_f64().unwrap();
                assert_eq!(
                    m("mean_stopped"),
                    n(row, "verified_stopped") as f64 / verified as f64
                );
                assert!(
                    (m("mean_utility")
                        - (m("mean_progress")
                            - (m("mean_time") + m("mean_resource")) / 4.0
                            - m("mean_stopped")))
                    .abs()
                        < 1e-12
                );
            }
        }
    }
    for (name, a, b, panel) in [
        (
            "target_transfer_vs_scratch",
            "target_transfer",
            "target_scratch",
            "target_test",
        ),
        (
            "target_transfer_vs_frozen",
            "target_transfer",
            "source_frozen",
            "target_test",
        ),
        (
            "source_retention",
            "target_transfer",
            "source_frozen",
            "source_test",
        ),
        (
            "source_learning",
            "source_frozen",
            "untrained",
            "source_test",
        ),
        (
            "zero_shot_transfer",
            "source_frozen",
            "untrained",
            "target_test",
        ),
        (
            "heuristic_vs_untrained_source",
            "heuristic",
            "untrained",
            "source_test",
        ),
        (
            "heuristic_vs_untrained_target",
            "heuristic",
            "untrained",
            "target_test",
        ),
        (
            "transfer_vs_heuristic_target",
            "target_transfer",
            "heuristic",
            "target_test",
        ),
        (
            "source_frozen_vs_heuristic_source",
            "source_frozen",
            "heuristic",
            "source_test",
        ),
    ] {
        let pair = &report["comparisons"][name];
        assert_eq!(pair["a"], a);
        assert_eq!(pair["b"], b);
        assert_eq!(
            pair["panel"],
            if panel == "source_test" {
                "SourceTest"
            } else {
                "TargetTest"
            }
        );
        let both = n(pair, "both_verified");
        let a_only = n(pair, "a_only_verified");
        let b_only = n(pair, "b_only_verified");
        let neither = n(pair, "neither_verified");
        let total = n(pair, "total");
        assert_eq!(total, n(&panels[panel], "total"));
        assert_eq!(both + a_only + b_only + neither, total);
        assert_eq!(both + a_only, n(&arms[a][panel], "verified"));
        assert_eq!(both + b_only, n(&arms[b][panel], "verified"));
        assert_eq!(n(pair, "wins") + n(pair, "losses") + n(pair, "ties"), both);
        mean(pair, "mean_paired_utility_delta", both);
        // A legitimate negative, zero, or positive delta all pass.
    }
}
