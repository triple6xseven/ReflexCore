//! Small independent numeric pair-risk regressor for the owned synthetic lab.
//! Samples contain only normalized pre-choice pair features and already
//! verified counterfactual labels. Unknown/interrupted cases cannot be labels.
//! No domain/case IDs, runtime action, model service, or persistence participate.

use crate::neural_runtime::dense;
use serde::Serialize;

pub const PAIR_INPUTS: usize = 18;
const HIDDEN: usize = 12;
const OUTPUTS: usize = 2;
pub const BATCH_SIZE: usize = 16;
pub const MAX_SAMPLES: usize = 4096;
pub const MAX_EPOCHS: usize = 256;
pub const PARAMETER_COUNT: usize = HIDDEN * PAIR_INPUTS + HIDDEN + OUTPUTS * HIDDEN + OUTPUTS;
const RATE: f32 = 0.15;
const LIFT_LIMIT: f64 = 2.5;
const WEIGHT_LIMIT: f32 = 64.0;

#[derive(Clone, Copy, Debug)]
pub struct RiskSample {
    pub features: [f32; PAIR_INPUTS],
    /// Verified candidate-minus-incumbent utility from the same reset case.
    pub actual_lift: f32,
    /// Verified candidate stopped while the incumbent did not.
    pub new_stop: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct RiskPrediction {
    pub lift: f64,
    /// Independent sigmoid score; probability calibration on unseen data
    /// is not established by this regressor or its training loss.
    pub new_stop_probability: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct RiskLoss {
    pub samples: usize,
    /// Squared error in the original utility units.
    pub lift_mse: f64,
    /// Squared error after dividing the utility by 2.5.
    pub normalized_lift_mse: f64,
    pub new_stop_log_loss: f64,
    /// Mean of normalized squared lift residual plus binary log loss.
    pub mean_loss: f64,
}

#[derive(Clone)]
pub struct RiskModel {
    input: [[f32; PAIR_INPUTS]; HIDDEN],
    hidden_bias: [f32; HIDDEN],
    output: [[f32; HIDDEN]; OUTPUTS],
    output_bias: [f32; OUTPUTS],
}

fn valid_features(features: &[f32; PAIR_INPUTS]) -> bool {
    features
        .iter()
        .all(|value| value.is_finite() && (0.0..=1.0).contains(value))
}

fn valid_sample(sample: &RiskSample) -> bool {
    valid_features(&sample.features)
        && sample.actual_lift.is_finite()
        && (-LIFT_LIMIT as f32..=LIFT_LIMIT as f32).contains(&sample.actual_lift)
}

fn validate_samples(samples: &[RiskSample]) -> Result<(), String> {
    if samples.is_empty() || samples.len() > MAX_SAMPLES {
        return Err("invalid pair-risk sample budget".into());
    }
    if samples.iter().any(|sample| !valid_sample(sample)) {
        return Err("invalid normalized pair-risk feature or verified lift".into());
    }
    Ok(())
}

fn valid_weight(value: f32) -> bool {
    value.is_finite() && value.abs() <= WEIGHT_LIMIT
}

fn sigmoid(z: f64) -> f64 {
    if z >= 0.0 {
        1.0 / (1.0 + (-z).exp())
    } else {
        let exp = z.exp();
        exp / (1.0 + exp)
    }
}

// SplitMix64; fixed arithmetic including seed zero. No external randomness.
fn random_symmetric(state: &mut u64, radius: f32) -> f32 {
    *state = state.wrapping_add(0x9e3779b97f4a7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    z ^= z >> 31;
    let unit = (z >> 40) as f32 / 16_777_216.0;
    (2.0 * unit - 1.0) * radius
}

impl RiskModel {
    pub fn seeded(seed: u64) -> Self {
        let mut state = seed;
        let input_radius = (6.0 / (PAIR_INPUTS + HIDDEN) as f32).sqrt();
        let output_radius = (6.0 / (HIDDEN + OUTPUTS) as f32).sqrt();
        Self {
            input: std::array::from_fn(|_| {
                std::array::from_fn(|_| random_symmetric(&mut state, input_radius))
            }),
            hidden_bias: [0.0; HIDDEN],
            output: std::array::from_fn(|_| {
                std::array::from_fn(|_| random_symmetric(&mut state, output_radius))
            }),
            output_bias: [0.0; OUTPUTS],
        }
    }

    fn forward(
        &self,
        features: [f32; PAIR_INPUTS],
    ) -> Result<([f32; HIDDEN], [f32; OUTPUTS]), String> {
        let (hidden, logits) = dense::forward(
            &self.input,
            &self.hidden_bias,
            &self.output,
            &self.output_bias,
            features,
        );
        if !hidden.iter().chain(&logits).all(|value| value.is_finite()) {
            return Err("nonfinite pair-risk activation".into());
        }
        Ok((hidden, logits))
    }

    fn prediction(logits: [f32; OUTPUTS]) -> RiskPrediction {
        RiskPrediction {
            // Different heads for a signed utility and a binary event.
            // Neither is a softmax class competing with the other.
            lift: LIFT_LIMIT * f64::from(logits[0].tanh()),
            new_stop_probability: sigmoid(f64::from(logits[1])),
        }
    }

    pub fn predict(&self, features: [f32; PAIR_INPUTS]) -> Result<RiskPrediction, String> {
        if !valid_features(&features) {
            return Err("invalid normalized pair-risk prediction features".into());
        }
        let (_, logits) = self.forward(features)?;
        Ok(Self::prediction(logits))
    }

    /// Diagnostic on the explicitly supplied verified dataset only. Stable
    /// log-loss uses logits directly, including saturated sigmoid scores.
    pub fn loss(&self, samples: &[RiskSample]) -> Result<RiskLoss, String> {
        validate_samples(samples)?;
        let mut squared = 0.0;
        let mut normalized_squared = 0.0;
        let mut binary = 0.0;
        for sample in samples {
            let (_, logits) = self.forward(sample.features)?;
            let prediction = Self::prediction(logits);
            let residual = prediction.lift - f64::from(sample.actual_lift);
            squared += residual * residual;
            normalized_squared += (residual / LIFT_LIMIT).powi(2);
            let stop_logit = f64::from(logits[1]);
            let label = if sample.new_stop { 1.0 } else { 0.0 };
            // max(z,0)-y*z+log1p(exp(-abs(z))) avoids log(0).
            binary += stop_logit.max(0.0) - label * stop_logit + (-stop_logit.abs()).exp().ln_1p();
        }
        let count = samples.len() as f64;
        let lift_mse = squared / count;
        let normalized_lift_mse = normalized_squared / count;
        let new_stop_log_loss = binary / count;
        let mean_loss = normalized_lift_mse + new_stop_log_loss;
        if ![lift_mse, normalized_lift_mse, new_stop_log_loss, mean_loss]
            .iter()
            .all(|value| value.is_finite() && *value >= 0.0)
        {
            return Err("nonfinite pair-risk loss".into());
        }
        Ok(RiskLoss {
            samples: samples.len(),
            lift_mse,
            normalized_lift_mse,
            new_stop_log_loss,
            mean_loss,
        })
    }

    /// Validate the complete dataset and budget before any update. Fit a
    /// clone in fixed input order; commit only after every batch and final
    /// finite/bounded loss check succeeds. A fit is not a promotion decision.
    pub fn fit(&mut self, samples: &[RiskSample], epochs: usize) -> Result<(), String> {
        if !(1..=MAX_EPOCHS).contains(&epochs) {
            return Err("invalid pair-risk epoch budget".into());
        }
        validate_samples(samples)?;
        if !self.parameters().all(valid_weight) {
            return Err("invalid initial pair-risk parameter".into());
        }
        let mut candidate = self.clone();
        for _ in 0..epochs {
            for batch in samples.chunks(BATCH_SIZE) {
                candidate.train_batch(batch)?;
            }
        }
        candidate.loss(samples)?;
        *self = candidate;
        Ok(())
    }

    fn train_batch(&mut self, batch: &[RiskSample]) -> Result<(), String> {
        let mut grad_input = [[0.0; PAIR_INPUTS]; HIDDEN];
        let mut grad_hidden_bias = [0.0; HIDDEN];
        let mut grad_output = [[0.0; HIDDEN]; OUTPUTS];
        let mut grad_output_bias = [0.0; OUTPUTS];
        for sample in batch {
            let (hidden, logits) = self.forward(sample.features)?;
            let lift = f64::from(logits[0].tanh());
            let target = f64::from(sample.actual_lift) / LIFT_LIMIT;
            let probability = sigmoid(f64::from(logits[1]));
            let stop_label = if sample.new_stop { 1.0 } else { 0.0 };
            // d(normalized lift residual squared)/d(logit) and
            // d(binary cross-entropy)/d(logit), independently.
            let error = [
                (2.0 * (lift - target) * (1.0 - lift * lift)) as f32,
                (probability - stop_label) as f32,
            ];
            for (i, delta) in error.into_iter().enumerate() {
                grad_output_bias[i] += delta;
                for (gradient, activation) in grad_output[i].iter_mut().zip(hidden) {
                    *gradient += delta * activation;
                }
            }
            // Both head gradients use exactly the same pre-update weights.
            for j in 0..HIDDEN {
                let delta = (1.0 - hidden[j] * hidden[j])
                    * (0..OUTPUTS)
                        .map(|i| self.output[i][j] * error[i])
                        .sum::<f32>();
                grad_hidden_bias[j] += delta;
                for (gradient, feature) in grad_input[j].iter_mut().zip(sample.features) {
                    *gradient += delta * feature;
                }
            }
        }
        let rate = RATE / batch.len() as f32;
        for (weights, gradient) in self.input.iter_mut().zip(grad_input) {
            for (weight, delta) in weights.iter_mut().zip(gradient) {
                *weight -= rate * delta;
            }
        }
        for (bias, delta) in self.hidden_bias.iter_mut().zip(grad_hidden_bias) {
            *bias -= rate * delta;
        }
        for (weights, gradient) in self.output.iter_mut().zip(grad_output) {
            for (weight, delta) in weights.iter_mut().zip(gradient) {
                *weight -= rate * delta;
            }
        }
        for (bias, delta) in self.output_bias.iter_mut().zip(grad_output_bias) {
            *bias -= rate * delta;
        }
        if !self.parameters().all(valid_weight) {
            return Err("pair-risk fit parameter exceeded finite weight bound".into());
        }
        Ok(())
    }

    fn parameters(&self) -> impl Iterator<Item = f32> + '_ {
        self.input
            .iter()
            .flatten()
            .chain(&self.hidden_bias)
            .chain(self.output.iter().flatten())
            .chain(&self.output_bias)
            .copied()
    }

    /// Exact row-major f32 little-endian numeric parameters. Order:
    /// input weights, hidden bias, output weights (lift then stop), output bias.
    /// No callable skill, action, runtime slot or admission is decoded.
    pub fn from_weight_bytes(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() != PARAMETER_COUNT * 4 {
            return Err("wrong pair-risk model shape".into());
        }
        let mut values = bytes
            .chunks_exact(4)
            .map(|part| f32::from_le_bytes(part.try_into().expect("fixed four-byte chunk")));
        if !values.clone().all(valid_weight) {
            return Err("invalid pair-risk parameter".into());
        }
        let mut model = Self::seeded(0);
        for value in model
            .input
            .iter_mut()
            .flatten()
            .chain(&mut model.hidden_bias)
            .chain(model.output.iter_mut().flatten())
            .chain(&mut model.output_bias)
        {
            *value = values.next().expect("validated parameter count");
        }
        debug_assert!(values.next().is_none());
        Ok(model)
    }

    pub fn weight_bytes(&self) -> Vec<u8> {
        self.parameters().flat_map(f32::to_le_bytes).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn features(gain: f32, risk: f32) -> [f32; PAIR_INPUTS] {
        let mut x = [0.0; PAIR_INPUTS];
        x[0] = gain;
        x[8] = risk;
        x[17] = 0.5;
        x
    }

    fn fixture() -> Vec<RiskSample> {
        (0..8)
            .flat_map(|i| {
                (0..8).map(move |j| {
                    let gain = i as f32 / 7.0;
                    let risk = j as f32 / 7.0;
                    RiskSample {
                        features: features(gain, risk),
                        actual_lift: 2.0 * gain - 1.0,
                        new_stop: risk >= 0.5,
                    }
                })
            })
            .collect()
    }

    #[test]
    fn independent_heads_learn_signed_lift_and_positive_negative_stop_concurrently() {
        let samples = fixture();
        let mut model = RiskModel::seeded(20_261_223);
        let before = model.loss(&samples).unwrap();
        model.fit(&samples, 128).unwrap();
        let after = model.loss(&samples).unwrap();
        assert_eq!(after.samples, samples.len());
        assert!(
            after.lift_mse < before.lift_mse * 0.25,
            "lift loss {before:?} -> {after:?}"
        );
        assert!(
            after.new_stop_log_loss < before.new_stop_log_loss * 0.35,
            "stop loss {before:?} -> {after:?}"
        );
        assert!(after.mean_loss < before.mean_loss);

        // These combinations were not exact training rows. Both positive
        // utility and high risk can coexist; neither head steals mass from
        // the other as it would under a softmax.
        for risk in [0.1, 0.9] {
            let low = model.predict(features(0.1, risk)).unwrap();
            let high = model.predict(features(0.9, risk)).unwrap();
            assert!(low.lift < -0.5, "{low:?}");
            assert!(high.lift > 0.5, "{high:?}");
        }
        for gain in [0.1, 0.9] {
            let low = model.predict(features(gain, 0.1)).unwrap();
            let high = model.predict(features(gain, 0.9)).unwrap();
            assert!(low.new_stop_probability < 0.2, "{low:?}");
            assert!(high.new_stop_probability > 0.8, "{high:?}");
        }
    }

    #[test]
    fn seed_fit_and_exact_numeric_weight_roundtrip_are_deterministic() {
        let samples = fixture();
        let mut first = RiskModel::seeded(0);
        let mut second = first.clone();
        let initial = first.weight_bytes();
        assert_eq!(PARAMETER_COUNT, 254);
        assert_eq!(initial.len(), PARAMETER_COUNT * 4);
        assert_eq!(initial, RiskModel::seeded(0).weight_bytes());
        assert_ne!(initial, RiskModel::seeded(1).weight_bytes());
        first.fit(&samples, 32).unwrap();
        second.fit(&samples, 32).unwrap();
        assert_ne!(initial, first.weight_bytes());
        assert_eq!(first.weight_bytes(), second.weight_bytes());
        let mut restored = RiskModel::from_weight_bytes(&first.weight_bytes()).unwrap();
        assert_eq!(first.weight_bytes(), restored.weight_bytes());
        assert_eq!(first.loss(&samples).unwrap(), restored.loss(&samples).unwrap());
        for sample in &samples {
            assert_eq!(first.predict(sample.features), restored.predict(sample.features));
        }
        first.fit(&samples, 1).unwrap();
        restored.fit(&samples, 1).unwrap();
        assert_eq!(first.weight_bytes(), restored.weight_bytes());
    }

    #[test]
    fn one_batch_gradient_agrees_with_independent_finite_differences_of_both_heads() {
        let sample = RiskSample {
            features: features(0.7, 0.3),
            actual_lift: -0.75,
            new_stop: true,
        };
        let model = RiskModel::seeded(17);
        let before = model.weight_bytes();
        let mut updated = model.clone();
        updated.fit(&[sample], 1).unwrap();
        let after = updated.weight_bytes();

        let value_at = |bytes: &[u8], index: usize| {
            f32::from_le_bytes(bytes[index * 4..index * 4 + 4].try_into().unwrap())
        };
        let mut indices = vec![0, PAIR_INPUTS * 3 + 8, HIDDEN * PAIR_INPUTS];
        let head_start = HIDDEN * PAIR_INPUTS + HIDDEN;
        indices.extend([
            head_start,
            head_start + HIDDEN,
            PARAMETER_COUNT - 2,
            PARAMETER_COUNT - 1,
        ]);
        for index in indices {
            let value = value_at(&before, index);
            let mut plus = before.clone();
            let mut minus = before.clone();
            let upper = value + 0.001;
            let lower = value - 0.001;
            plus[index * 4..index * 4 + 4].copy_from_slice(&upper.to_le_bytes());
            minus[index * 4..index * 4 + 4].copy_from_slice(&lower.to_le_bytes());
            let high = RiskModel::from_weight_bytes(&plus)
                .unwrap()
                .loss(&[sample])
                .unwrap()
                .mean_loss;
            let low = RiskModel::from_weight_bytes(&minus)
                .unwrap()
                .loss(&[sample])
                .unwrap()
                .mean_loss;
            let numerical = (high - low) / (f64::from(upper) - f64::from(lower));
            let analytic = (f64::from(value) - f64::from(value_at(&after, index))) / f64::from(RATE);
            assert!(
                (analytic - numerical).abs() < 0.002,
                "parameter {index}: analytic {analytic}, numerical {numerical}"
            );
        }
    }

    #[test]
    fn prediction_and_fit_refuse_malformed_inputs_without_writes() {
        let samples = fixture();
        let mut model = RiskModel::seeded(0);
        let original = model.weight_bytes();
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.01, 1.01] {
            for index in 0..PAIR_INPUTS {
                let mut bad = samples.clone();
                bad.last_mut().unwrap().features[index] = value;
                assert!(model.predict(bad.last().unwrap().features).is_err());
                assert!(model.loss(&bad).is_err());
                assert!(model.fit(&bad, 2).is_err());
                assert_eq!(model.weight_bytes(), original);
            }
        }
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -2.51, 2.51] {
            let mut bad = samples.clone();
            bad.last_mut().unwrap().actual_lift = value;
            assert!(model.loss(&bad).is_err());
            assert!(model.fit(&bad, 2).is_err());
            assert_eq!(model.weight_bytes(), original);
        }
    }

    #[test]
    fn budgets_and_label_boundaries_are_exact() {
        let mut model = RiskModel::seeded(1);
        let sample = RiskSample {
            features: [0.0; PAIR_INPUTS],
            actual_lift: -2.5,
            new_stop: false,
        };
        let original = model.weight_bytes();
        assert!(model.fit(&[], 1).is_err());
        assert!(model.fit(&[sample], 0).is_err());
        assert!(model.fit(&[sample], MAX_EPOCHS + 1).is_err());
        assert!(model.loss(&[]).is_err());
        let oversize = vec![sample; MAX_SAMPLES + 1];
        assert!(model.fit(&oversize, 1).is_err());
        assert!(model.loss(&oversize).is_err());
        assert_eq!(model.weight_bytes(), original);

        let maximum = vec![sample; MAX_SAMPLES];
        assert_eq!(model.loss(&maximum).unwrap().samples, MAX_SAMPLES);
        model.fit(&[sample], MAX_EPOCHS).unwrap();
        let positive = RiskSample {
            features: [1.0; PAIR_INPUTS],
            actual_lift: 2.5,
            new_stop: true,
        };
        model.fit(&[positive], 1).unwrap();
        let prediction = model.predict(positive.features).unwrap();
        assert!((-2.5..=2.5).contains(&prediction.lift));
        assert!((0.0..=1.0).contains(&prediction.new_stop_probability));
    }

    #[test]
    fn decoder_refuses_invalid_shape_and_parameters() {
        let bytes = RiskModel::seeded(0).weight_bytes();
        assert!(RiskModel::from_weight_bytes(&bytes[..bytes.len() - 1]).is_err());
        let mut long = bytes.clone();
        long.push(0);
        assert!(RiskModel::from_weight_bytes(&long).is_err());
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -64.01, 64.01] {
            let mut bad = bytes.clone();
            bad[..4].copy_from_slice(&value.to_le_bytes());
            assert!(RiskModel::from_weight_bytes(&bad).is_err());
        }

        // Decoder bound also establishes finite logits and stable binary
        // loss even where a sigmoid is saturated.
        let extreme: Vec<_> = (0..PARAMETER_COUNT)
            .flat_map(|index| (if index % 2 == 0 { 64.0f32 } else { -64.0 }).to_le_bytes())
            .collect();
        let model = RiskModel::from_weight_bytes(&extreme).unwrap();
        assert_eq!(model.weight_bytes(), extreme);
        for label in [false, true] {
            let sample = RiskSample {
                features: [1.0; PAIR_INPUTS],
                actual_lift: -2.5,
                new_stop: label,
            };
            let prediction = model.predict(sample.features).unwrap();
            assert!((-2.5..=2.5).contains(&prediction.lift));
            assert!((0.0..=1.0).contains(&prediction.new_stop_probability));
            assert!(model.loss(&[sample]).unwrap().mean_loss.is_finite());
        }
    }

    #[test]
    fn a_valid_import_whose_update_exceeds_weight_bound_preserves_original_bytes() {
        let mut model = RiskModel {
            input: [[0.0; PAIR_INPUTS]; HIDDEN],
            hidden_bias: [0.0; HIDDEN],
            output: [[0.0; HIDDEN]; OUTPUTS],
            output_bias: [0.0; OUTPUTS],
        };
        // One positive hidden activation and negative stop logit, with
        // its corresponding stop-head weight at the positive bound.
        model.hidden_bias[0] = 0.5;
        model.output[1][0] = WEIGHT_LIMIT;
        model.output_bias[1] = -WEIGHT_LIMIT;
        let bytes = model.weight_bytes();
        let mut imported = RiskModel::from_weight_bytes(&bytes).unwrap();
        let sample = RiskSample {
            features: [0.0; PAIR_INPUTS],
            actual_lift: 1.0,
            new_stop: true,
        };
        assert!(imported.predict(sample.features).unwrap().new_stop_probability < 0.1);
        assert!(imported.fit(&[sample], 1).is_err());
        assert_eq!(imported.weight_bytes(), bytes);
    }
}
