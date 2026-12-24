//! Counterfactual forecast comparison in the synthetic transfer lab only.
//! A proposal neither admits a policy nor establishes an outcome. The
//! selection margin and stop constraint belong to the separate calibrated rule.

use super::contract::{Candidate, Observation, OUTPUTS};
use super::model::Model;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Proposal {
    pub baseline_id: u8,
    pub learned_id: u8,
    pub predicted_lift: f64,
    pub predicted_stop_delta: f64,
}

fn heuristic(candidate: &Candidate) -> f64 {
    let [_, _, _, fresh, effort, resource, ready, uncertain] =
        candidate.features.map(f64::from);
    fresh + ready - effort - resource - uncertain
}

fn better(id: u8, score: f64, best_id: u8, best_score: f64) -> bool {
    // Keep the P1 exact-score ordering; only an actual tie uses the ID.
    score > best_score || (score == best_score && id < best_id)
}

fn baseline_valid(observation: &Observation) -> Result<u8, String> {
    let mut best: Option<(u8, f64)> = None;
    for candidate in observation.candidates.iter().filter(|c| c.legal) {
        let score = heuristic(candidate);
        if !score.is_finite() {
            return Err("Invalid selective baseline score".into());
        }
        if best.is_none_or(|(id, prior)| better(candidate.id, score, id, prior)) {
            best = Some((candidate.id, score));
        }
    }
    best.map(|(id, _)| id)
        .ok_or_else(|| "No legal selective baseline choice".into())
}

#[derive(Clone, Copy)]
struct Forecast {
    id: u8,
    utility: f64,
    stopped: f64,
}

fn forecast(candidate_id: u8, metrics: [f32; OUTPUTS]) -> Result<Forecast, String> {
    if !metrics
        .iter()
        .all(|v| v.is_finite() && (0.0..=1.0).contains(v))
    {
        return Err("Invalid selective model forecast".into());
    }
    let [progress, time, resource, stopped] = metrics.map(f64::from);
    let utility = progress - (time + resource) / 4.0 - stopped;
    if !utility.is_finite() {
        return Err("Invalid selective forecast utility".into());
    }
    // Unlike a witnessed outcome, the predicted stop metric is continuous.
    Ok(Forecast {
        id: candidate_id,
        utility,
        stopped,
    })
}

fn rank_valid(
    observation: &Observation,
    baseline_id: Option<u8>,
    mut predict: impl FnMut(&Candidate) -> [f32; OUTPUTS],
) -> Result<(Forecast, Option<Forecast>), String> {
    let mut best: Option<Forecast> = None;
    let mut reference = None;
    // Validate every legal forecast, even when it cannot win. Never call
    // either scoring function on an illegal candidate.
    for candidate in observation.candidates.iter().filter(|c| c.legal) {
        let current = forecast(candidate.id, predict(candidate))?;
        if baseline_id == Some(current.id) {
            reference = Some(current);
        }
        if best.is_none_or(|prior| better(current.id, current.utility, prior.id, prior.utility)) {
            best = Some(current);
        }
    }
    best.map(|winner| (winner, reference))
        .ok_or_else(|| "No legal selective learned choice".into())
}

/// Original fixed P1 heuristic over legal, independently supplied candidates.
pub fn baseline(observation: &Observation) -> Result<u8, String> {
    observation.validate()?;
    baseline_valid(observation)
}

/// Unconditional learned comparator using the same P1 utility and ID tie rule.
pub fn learned(model: &Model, observation: &Observation) -> Result<u8, String> {
    observation.validate()?;
    let (winner, _) = rank_valid(observation, None, |candidate| {
        model.predict(candidate.features)
    })?;
    Ok(winner.id)
}

fn propose_with(
    observation: &Observation,
    predict: impl FnMut(&Candidate) -> [f32; OUTPUTS],
) -> Result<Proposal, String> {
    observation.validate()?;
    let baseline_id = baseline_valid(observation)?;
    let (winner, reference) = rank_valid(observation, Some(baseline_id), predict)?;
    let reference = reference.ok_or("Missing selective baseline forecast")?;
    // One prediction per legal candidate. Compare the learned proposal
    // against the same model's prediction for the fixed baseline action.
    let (predicted_lift, predicted_stop_delta) = if winner.id == baseline_id {
        (0.0, 0.0)
    } else {
        (
            winner.utility - reference.utility,
            winner.stopped - reference.stopped,
        )
    };
    Ok(Proposal {
        baseline_id,
        learned_id: winner.id,
        predicted_lift,
        predicted_stop_delta,
    })
}

/// Return an auditable proposal, with lift and stop delta purely forecast
/// quantities. No threshold, fallback decision, or hidden outcome is used.
pub fn propose(model: &Model, observation: &Observation) -> Result<Proposal, String> {
    propose_with(observation, |candidate| model.predict(candidate.features))
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::contract::{Panel, INPUTS};

    fn observation() -> Observation {
        Observation {
            id: 33,
            panel: Panel::TargetTest,
            candidates: vec![
                Candidate {
                    id: 9,
                    legal: true,
                    features: [0.2, 0.3, 0.4, 0.8, 0.1, 0.2, 0.9, 0.1],
                },
                Candidate {
                    id: 1,
                    legal: false,
                    features: [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0],
                },
                Candidate {
                    id: 3,
                    legal: true,
                    features: [0.8, 0.7, 0.6, 0.4, 0.8, 0.5, 0.6, 0.2],
                },
            ],
        }
    }

    #[test]
    fn proposal_matches_independent_formula_for_actual_model_forecasts() {
        let observation = observation();
        let model = Model::seeded(20_261_224);
        let weights = model.weight_bytes();
        let mut legal: Vec<_> = observation.candidates.iter().filter(|c| c.legal).collect();
        legal.sort_by_key(|c| c.id);
        let manual_baseline = legal.iter().fold(None, |best: Option<(u8, f64)>, c| {
            let f = c.features.map(f64::from);
            let score = f[3] + f[6] - f[4] - f[5] - f[7];
            if best.is_none_or(|(_, prior)| score > prior) {
                Some((c.id, score))
            } else {
                best
            }
        }).unwrap().0;
        let values = |candidate: &Candidate| {
            let y = model.predict(candidate.features).map(f64::from);
            (y[0] - (y[1] + y[2]) / 4.0 - y[3], y[3])
        };
        let mut expected = legal[0];
        for &candidate in &legal[1..] {
            if values(candidate).0 > values(expected).0 {
                expected = candidate;
            }
        }
        let reference = legal.iter().find(|c| c.id == manual_baseline).unwrap();
        let (u_ref, stop_ref) = values(reference);
        let (u_best, stop_best) = values(expected);
        let proposal = propose(&model, &observation).unwrap();
        assert_eq!(manual_baseline, 9);
        assert_eq!(proposal.baseline_id, manual_baseline);
        assert_eq!(proposal.learned_id, expected.id);
        assert_eq!(proposal.predicted_lift, u_best - u_ref);
        assert_eq!(proposal.predicted_stop_delta, stop_best - stop_ref);
        assert_eq!(baseline(&observation).unwrap(), manual_baseline);
        assert_eq!(learned(&model, &observation).unwrap(), expected.id);
        assert_eq!(model.weight_bytes(), weights);
    }

    #[test]
    fn illegal_best_candidates_are_never_scored_and_reference_is_predicted_once() {
        let observation = observation();
        let mut visits = Vec::new();
        let result = propose_with(&observation, |candidate| {
            assert!(candidate.legal, "illegal action was forecast");
            visits.push(candidate.id);
            match candidate.id {
                // Baseline utility: .5 - (.25+.25)/4 - .125 = .25.
                9 => [0.5, 0.25, 0.25, 0.125],
                // Learned utility: 1 - (.25+.25)/4 - .25 = .625.
                3 => [1.0, 0.25, 0.25, 0.25],
                _ => panic!("unexpected candidate"),
            }
        }).unwrap();
        // The illegal option's fixed heuristic score is 2.0, higher than
        // either legal score, and the predictor must never receive it.
        assert_eq!(visits, vec![9, 3]);
        assert_eq!(result, Proposal {
            baseline_id: 9,
            learned_id: 3,
            predicted_lift: 0.375,
            predicted_stop_delta: 0.125,
        });
    }

    #[test]
    fn stable_lowest_legal_id_only_breaks_exact_ties() {
        let mut observation = observation();
        let identical = [0.5; INPUTS];
        for candidate in &mut observation.candidates {
            if candidate.legal {
                candidate.features = identical;
            }
        }
        for _ in 0..2 {
            let result = propose_with(&observation, |_| [0.5; OUTPUTS]).unwrap();
            assert_eq!(baseline(&observation).unwrap(), 3);
            assert_eq!(result.baseline_id, 3);
            assert_eq!(result.learned_id, 3);
            assert_eq!(result.predicted_lift.to_bits(), 0.0f64.to_bits());
            assert_eq!(result.predicted_stop_delta.to_bits(), 0.0f64.to_bits());
            observation.candidates.reverse();
        }
        // A representable f32 score increment must not be rounded to an ID tie.
        let more = f32::from_bits(0.5f32.to_bits() + 1);
        observation.candidates.iter_mut().find(|c| c.id == 9).unwrap().features[3] = more;
        let result = propose_with(&observation, |c| {
            [if c.id == 9 { more } else { 0.5 }, 0.0, 0.0, 0.0]
        }).unwrap();
        assert_eq!(result.baseline_id, 9);
        assert_eq!(result.learned_id, 9);
    }

    #[test]
    fn equal_utility_does_not_hide_changed_stop_forecast() {
        let observation = observation();
        let result = propose_with(&observation, |c| match c.id {
            9 => [0.5, 0.0, 0.0, 0.25],
            3 => [0.75, 0.0, 0.0, 0.5],
            _ => panic!("illegal candidate scored"),
        }).unwrap();
        assert_eq!(result.baseline_id, 9);
        assert_eq!(result.learned_id, 3);
        assert_eq!(result.predicted_lift, 0.0);
        assert_eq!(result.predicted_stop_delta, 0.25);
        let result = propose_with(&observation, |c| match c.id {
            9 => [0.5, 0.0, 0.0, 0.75],
            3 => [0.5, 0.0, 0.0, 0.25],
            _ => panic!("illegal candidate scored"),
        }).unwrap();
        assert_eq!(result.learned_id, 3);
        assert_eq!(result.predicted_lift, 0.5);
        assert_eq!(result.predicted_stop_delta, -0.5);
    }

    #[test]
    fn tampered_invalid_observation_refused_before_any_forecast() {
        let model = Model::seeded(0);
        for variant in 0..10 {
            let mut invalid = observation();
            match variant {
                0 => invalid.candidates.truncate(1),
                1 => {
                    let mut extra = invalid.candidates[0].clone();
                    for id in 20..26 {
                        extra.id = id;
                        invalid.candidates.push(extra.clone());
                    }
                }
                2 => invalid.candidates[0].id = invalid.candidates[1].id,
                3 => invalid.candidates.iter_mut().for_each(|c| c.legal = false),
                4 => invalid.candidates[0].features[0] = f32::NAN,
                5 => invalid.candidates[1].features[0] = f32::NAN,
                6 => invalid.candidates[0].features[7] = f32::INFINITY,
                7 => invalid.candidates[1].features[2] = f32::NEG_INFINITY,
                8 => invalid.candidates[2].features[4] = -0.01,
                9 => invalid.candidates[2].features[6] = 1.01,
                _ => unreachable!(),
            }
            assert!(baseline(&invalid).is_err());
            assert!(learned(&model, &invalid).is_err());
            assert!(propose(&model, &invalid).is_err());
            assert!(propose_with(&invalid, |_| panic!("invalid observation forecast")).is_err());
        }
    }

    #[test]
    fn all_forecast_metrics_checked_even_on_nonwinning_legal_candidate() {
        let observation = observation();
        for metric in 0..OUTPUTS {
            for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.01, 1.01] {
                let mut visits = Vec::new();
                let result = propose_with(&observation, |c| {
                    visits.push(c.id);
                    if c.id == 9 {
                        [1.0, 0.0, 0.0, 0.0]
                    } else {
                        let mut prediction = [0.0, 1.0, 1.0, 1.0];
                        prediction[metric] = value;
                        prediction
                    }
                });
                assert!(result.is_err());
                assert_eq!(visits, vec![9, 3]);
            }
        }
    }
}
