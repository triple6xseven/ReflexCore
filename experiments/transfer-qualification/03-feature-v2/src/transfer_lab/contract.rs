//! Typed boundary for the isolated synthetic transfer lab.
//!
//! Observations are pre-action features, never post-action labels or runtime
//! input such as screenshots, user text, identifiers from external systems,
//! credentials or private keys. An observed outcome can become a sample only
//! through the training gate below. Neither a proposed action nor an unknown
//! result is evidence of progress.

use serde::Serialize;

pub const INPUTS: usize = 8;
pub const OUTPUTS: usize = 4;
const MIN_CANDIDATES: usize = 2;
const MAX_CANDIDATES: usize = 8;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
pub enum Panel {
    SourceTrain,
    SourceTest,
    TargetAdapt,
    TargetTest,
}

impl Panel {
    pub fn is_training(self) -> bool {
        matches!(self, Self::SourceTrain | Self::TargetAdapt)
    }
}

/// Candidate IDs are local to one observation. All features are normalized
/// to [0, 1], in this exact order:
/// remaining, recent progress, stall, freshness, candidate estimated effort,
/// candidate resource demand, readiness, uncertainty.
///
/// The candidate's legality is supplied by the synthetic environment and is
/// independent of any learned score.
#[derive(Clone, Debug, Serialize)]
pub struct Candidate {
    pub id: u8,
    pub legal: bool,
    pub features: [f32; INPUTS],
}

#[derive(Clone, Debug, Serialize)]
pub struct Observation {
    pub id: u64,
    pub panel: Panel,
    pub candidates: Vec<Candidate>,
}

/// Independently witnessed, normalized metrics in this exact order:
/// progress, time, resource, stopped. Stopped is a binary indicator, not a
/// probability or a model's prediction that the action would finish.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Outcome {
    pub metrics: [f32; OUTPUTS],
}

#[derive(Clone, Copy, Debug, Serialize)]
pub enum Witness {
    Verified(Outcome),
    Unknown,
    Interrupted,
}

#[derive(Clone, Debug, Serialize)]
pub struct Episode {
    pub observation: Observation,
    pub chosen_id: u8,
    pub witness: Witness,
}

/// A label paired with the feature vector actually presented to the policy.
/// Contains neither panel identifiers nor model predictions.
#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub features: [f32; INPUTS],
    pub metrics: [f32; OUTPUTS],
}

fn normalized(value: f32) -> bool {
    value.is_finite() && (0.0..=1.0).contains(&value)
}

impl Observation {
    pub fn validate(&self) -> Result<(), String> {
        if !(MIN_CANDIDATES..=MAX_CANDIDATES).contains(&self.candidates.len()) {
            return Err("An observation requires two to eight candidates".into());
        }

        // IDs span all u8 values; the separate count bound limits the work.
        let mut seen = [false; 256];
        let mut has_legal = false;
        for candidate in &self.candidates {
            if std::mem::replace(&mut seen[usize::from(candidate.id)], true) {
                return Err("An observation contains duplicate candidate IDs".into());
            }
            if !candidate.features.iter().copied().all(normalized) {
                return Err("Candidate features must be finite values in [0, 1]".into());
            }
            has_legal |= candidate.legal;
        }
        if !has_legal {
            return Err("An observation requires at least one legal candidate".into());
        }
        Ok(())
    }
}

impl Outcome {
    pub fn validate(&self) -> Result<(), String> {
        if !self.metrics.iter().copied().all(normalized) {
            return Err("Outcome metrics must be finite values in [0, 1]".into());
        }
        if !matches!(self.metrics[OUTPUTS - 1], 0.0 | 1.0) {
            return Err("Stopped must be zero or one".into());
        }
        Ok(())
    }
}

impl Episode {
    /// Holdout episodes are refused, not silently added to training or
    /// treated as unlabeled training cases. Unknown/interrupted training
    /// outcomes contribute no target vector; malformed attempts are errors.
    pub fn training_sample(&self) -> Result<Option<Sample>, String> {
        self.observation.validate()?;
        if !self.observation.panel.is_training() {
            return Err("Holdout episodes cannot become training samples".into());
        }
        let chosen = self
            .observation
            .candidates
            .iter()
            .find(|candidate| candidate.id == self.chosen_id)
            .ok_or("The chosen candidate was not in the observation")?;
        if !chosen.legal {
            return Err("An illegal candidate cannot become a training sample".into());
        }

        let Witness::Verified(outcome) = self.witness else {
            return Ok(None);
        };
        outcome.validate()?;
        Ok(Some(Sample {
            features: chosen.features,
            metrics: outcome.metrics,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(id: u8, legal: bool, value: f32) -> Candidate {
        Candidate {
            id,
            legal,
            features: [value; INPUTS],
        }
    }

    fn observation(panel: Panel) -> Observation {
        Observation {
            id: 17,
            panel,
            candidates: vec![candidate(0, false, 0.0), candidate(255, true, 1.0)],
        }
    }

    fn episode(panel: Panel, witness: Witness) -> Episode {
        Episode {
            observation: observation(panel),
            chosen_id: 255,
            witness,
        }
    }

    fn outcome() -> Outcome {
        Outcome {
            metrics: [0.2, 0.3, 0.4, 1.0],
        }
    }

    #[test]
    fn only_training_panels_produce_samples_and_exactly_the_chosen_pair() {
        for panel in [Panel::SourceTrain, Panel::TargetAdapt] {
            assert!(panel.is_training());
            let mut observed = episode(panel, Witness::Verified(outcome()));
            let features = [0.0, 0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 1.0];
            observed.observation.candidates[1].features = features;
            let sample = observed.training_sample().unwrap().unwrap();
            assert_eq!(sample.features, features);
            assert_eq!(sample.metrics, outcome().metrics);
        }
        for panel in [Panel::SourceTest, Panel::TargetTest] {
            assert!(!panel.is_training());
            for witness in [
                Witness::Verified(outcome()),
                Witness::Unknown,
                Witness::Interrupted,
            ] {
                assert!(episode(panel, witness).training_sample().is_err());
            }
        }
    }

    #[test]
    fn unknown_and_interrupted_have_no_labels_but_malformed_attempts_are_errors() {
        for panel in [Panel::SourceTrain, Panel::TargetAdapt] {
            for witness in [Witness::Unknown, Witness::Interrupted] {
                let mut observed = episode(panel, witness);
                assert!(observed.training_sample().unwrap().is_none());
                observed.chosen_id = 0;
                assert!(observed.training_sample().is_err());
                observed.chosen_id = 1;
                assert!(observed.training_sample().is_err());
            }
        }
    }

    #[test]
    fn verified_illegal_absent_or_ambiguous_chosen_candidate_is_refused() {
        for id in [0, 1] {
            let mut observed = episode(Panel::SourceTrain, Witness::Verified(outcome()));
            observed.chosen_id = id;
            assert!(observed.training_sample().is_err());
        }
        let mut observed = episode(Panel::SourceTrain, Witness::Verified(outcome()));
        observed.observation.candidates[0].id = 255;
        assert!(observed.training_sample().is_err());
    }

    #[test]
    fn candidate_count_legality_and_unique_ids_are_enforced_at_boundaries() {
        for count in 0..=9 {
            let observation = Observation {
                id: 0,
                panel: Panel::TargetTest,
                candidates: (0..count).map(|id| candidate(id, id == 0, 0.5)).collect(),
            };
            assert_eq!(observation.validate().is_ok(), (2..=8).contains(&count));
        }

        let mut observed = observation(Panel::TargetTest);
        assert!(observed.validate().is_ok());
        observed.candidates[1].legal = false;
        assert!(observed.validate().is_err());
        observed.candidates[0].legal = true;
        observed.candidates[1].id = observed.candidates[0].id;
        assert!(observed.validate().is_err());
        observed.candidates[1].legal = true;
        assert!(observed.validate().is_err());
    }

    #[test]
    fn every_feature_and_metric_rejects_nonfinite_and_out_of_range_values() {
        let invalid = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.01, 1.01];
        for value in invalid {
            for index in 0..INPUTS {
                for candidate in 0..2 {
                    let mut observed = episode(Panel::SourceTrain, Witness::Verified(outcome()));
                    observed.observation.candidates[candidate].features[index] = value;
                    assert!(observed.observation.validate().is_err());
                    assert!(observed.training_sample().is_err());
                }
            }
            for index in 0..OUTPUTS {
                let mut bad = outcome();
                bad.metrics[index] = value;
                assert!(bad.validate().is_err());
                assert!(
                    episode(Panel::TargetAdapt, Witness::Verified(bad))
                        .training_sample()
                        .is_err()
                );
            }
        }
        for stopped in [0.0, 1.0] {
            let exact = Outcome {
                metrics: [0.0, 1.0, 0.5, stopped],
            };
            assert!(exact.validate().is_ok());
            assert!(
                episode(Panel::SourceTrain, Witness::Verified(exact))
                    .training_sample()
                    .unwrap()
                    .is_some()
            );
        }
        for stopped in [0.001, 0.5, 0.999] {
            let invalid = Outcome {
                metrics: [0.0, 0.5, 1.0, stopped],
            };
            assert!(invalid.validate().is_err());
        }
    }
}
