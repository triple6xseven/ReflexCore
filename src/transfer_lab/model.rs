//! Small CPU-only multi-output regressor for synthetic transfer experiments.
//! No environment, action authority, model service, or persistent weights.

use super::contract::{Sample, INPUTS, OUTPUTS};
use crate::neural_runtime::dense;

const HIDDEN: usize = 12;
const MAX_SAMPLES: usize = 4096;
const MAX_EPOCHS: usize = 256;
pub(super) const BATCH_SIZE: usize = 16;
const RATE: f32 = 0.25;

pub const PARAMETER_COUNT: usize = HIDDEN * INPUTS + HIDDEN + OUTPUTS * HIDDEN + OUTPUTS;

#[derive(Clone)]
pub struct Model {
    input: [[f32; INPUTS]; HIDDEN],
    hidden_bias: [f32; HIDDEN],
    output: [[f32; HIDDEN]; OUTPUTS],
    output_bias: [f32; OUTPUTS],
}

fn valid_features(features: &[f32; INPUTS]) -> bool {
    features.iter().all(|v| (0.0..=1.0).contains(v))
}

fn unit_interval(metrics: &[f32; OUTPUTS]) -> bool {
    metrics.iter().all(|v| (0.0..=1.0).contains(v))
}

fn sigmoid(z: f32) -> f32 {
    // Stable for both signs; each metric is an independent regression, not
    // a category of a softmax distribution.
    if z >= 0.0 {
        1.0 / (1.0 + (-z).exp())
    } else {
        let exp = z.exp();
        exp / (1.0 + exp)
    }
}

// SplitMix64 with fixed integer operations, including for a zero seed.
fn random_symmetric(state: &mut u64, radius: f32) -> f32 {
    *state = state.wrapping_add(0x9e3779b97f4a7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    z ^= z >> 31;
    let unit = (z >> 40) as f32 / 16_777_216.0;
    (2.0 * unit - 1.0) * radius
}

impl Model {
    pub fn seeded(seed: u64) -> Self {
        let mut state = seed;
        let input_radius = (6.0 / (INPUTS + HIDDEN) as f32).sqrt();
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

    fn forward(&self, x: [f32; INPUTS]) -> ([f32; HIDDEN], [f32; OUTPUTS]) {
        let (hidden, logits) = dense::forward(
            &self.input,
            &self.hidden_bias,
            &self.output,
            &self.output_bias,
            x,
        );
        (hidden, logits.map(sigmoid))
    }

    /// All four predictions are in [0, 1] for valid normalized features.
    /// A nonfinite result is an invalid-input indicator, never a prediction
    /// eligible for a metric or action selection.
    pub fn predict(&self, x: [f32; INPUTS]) -> [f32; OUTPUTS] {
        if !valid_features(&x) {
            return [f32::NAN; OUTPUTS];
        }
        self.forward(x).1
    }

    /// Fit by deterministic, fixed-order mini-batch gradient descent on
    /// squared error. Validate every sample before training. Commit the
    /// candidate only if the entire requested fit succeeds.
    pub fn fit(&mut self, samples: &[Sample], epochs: usize) -> Result<(), String> {
        if samples.is_empty() || samples.len() > MAX_SAMPLES || !(1..=MAX_EPOCHS).contains(&epochs)
        {
            return Err("Invalid transfer fit sample or epoch budget".into());
        }
        if samples
            .iter()
            .any(|sample| !valid_features(&sample.features) || !unit_interval(&sample.metrics))
        {
            return Err("Invalid transfer fit feature or metric value".into());
        }
        let mut candidate = self.clone();
        for _ in 0..epochs {
            for batch in samples.chunks(BATCH_SIZE) {
                candidate.train_batch(batch)?;
            }
        }
        *self = candidate;
        Ok(())
    }

    fn train_batch(&mut self, batch: &[Sample]) -> Result<(), String> {
        let mut grad_input = [[0.0; INPUTS]; HIDDEN];
        let mut grad_hidden_bias = [0.0; HIDDEN];
        let mut grad_output = [[0.0; HIDDEN]; OUTPUTS];
        let mut grad_output_bias = [0.0; OUTPUTS];
        for sample in batch {
            let (hidden, prediction) = self.forward(sample.features);
            if !unit_interval(&prediction) {
                return Err("Nonfinite transfer fit prediction".into());
            }
            // d(sum of squared residuals)/d(logits) via sigmoid derivative.
            let error: [f32; OUTPUTS] = std::array::from_fn(|i| {
                let p = prediction[i];
                2.0 * (p - sample.metrics[i]) * p * (1.0 - p)
            });
            for (i, delta) in error.into_iter().enumerate() {
                grad_output_bias[i] += delta;
                for (gradient, activation) in grad_output[i].iter_mut().zip(hidden) {
                    *gradient += delta * activation;
                }
            }
            for j in 0..HIDDEN {
                // All gradients are computed with pre-update weights.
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
        if !self.parameters().all(|value| value.is_finite()) {
            return Err("Nonfinite transfer fit parameter".into());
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

    /// Decode only the fixed synthetic regressor's numeric parameters. This
    /// does not accept a callable skill, action, runtime slot or admission.
    pub(super) fn from_weight_bytes(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() != PARAMETER_COUNT * 4 {
            return Err("Wrong synthetic model shape".into());
        }
        let mut values = bytes.chunks_exact(4).map(|part| {
            f32::from_le_bytes(part.try_into().expect("fixed four-byte chunk"))
        });
        if !values.clone().all(|v| v.is_finite() && v.abs() <= 64.0) {
            return Err("Invalid synthetic parameter".into());
        }
        let mut model = Self::seeded(0);
        for value in model.input.iter_mut().flatten()
            .chain(&mut model.hidden_bias).chain(model.output.iter_mut().flatten())
            .chain(&mut model.output_bias) {
            *value = values.next().expect("validated parameter count");
        }
        debug_assert!(values.next().is_none());
        Ok(model)
    }

    /// Exact row-major f32 little-endian parameters (including both bias
    /// vectors), suitable for hashing or comparing in-memory model states.
    /// Fixed order: hidden input weights, hidden bias, output weights, output bias.
    pub fn weight_bytes(&self) -> Vec<u8> {
        self.parameters().flat_map(f32::to_le_bytes).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Vec<Sample> {
        (0..32)
            .map(|index| {
                let a = (index % 8) as f32 / 7.0;
                let b = (index / 8) as f32 / 3.0;
                Sample {
                    features: [a, b, a * b, 0.0, 1.0, 0.5, 0.2, 0.8],
                    metrics: [0.1 + 0.8 * a, 0.9 - 0.8 * b, 0.2 + 0.4 * a * b, b],
                }
            })
            .collect()
    }

    fn mean_squared_error(model: &Model, samples: &[Sample]) -> f32 {
        samples
            .iter()
            .map(|sample| {
                model
                    .predict(sample.features)
                    .iter()
                    .zip(sample.metrics)
                    .map(|(prediction, target)| (prediction - target).powi(2))
                    .sum::<f32>()
            })
            .sum::<f32>()
            / (samples.len() * OUTPUTS) as f32
    }

    #[test]
    fn seeded_clone_and_fitting_are_deterministic_and_learn_actual_weights() {
        let samples = fixture();
        let mut first = Model::seeded(0);
        let mut matched = Model::seeded(0);
        let original = first.weight_bytes();
        assert_eq!(original.len(), PARAMETER_COUNT * 4);
        assert_eq!(original, matched.weight_bytes());
        assert_eq!(original, first.clone().weight_bytes());
        assert_ne!(original, Model::seeded(1).weight_bytes());
        let initial_loss = mean_squared_error(&first, &samples);
        first.fit(&samples, 128).unwrap();
        matched.fit(&samples, 128).unwrap();
        assert_ne!(first.weight_bytes(), original);
        assert_eq!(first.weight_bytes(), matched.weight_bytes());
        let trained_loss = mean_squared_error(&first, &samples);
        assert!(
            trained_loss < initial_loss * 0.25,
            "fixture loss {initial_loss} -> {trained_loss}"
        );
        for sample in samples {
            assert!(unit_interval(&first.predict(sample.features)));
            assert_eq!(
                first.predict(sample.features),
                matched.predict(sample.features)
            );
        }
    }

    #[test]
    fn does_not_normalize_independent_metrics_as_a_softmax() {
        let samples = vec![Sample {
            features: [0.0; INPUTS],
            metrics: [0.9; OUTPUTS],
        }];
        let mut model = Model::seeded(3);
        model.fit(&samples, 128).unwrap();
        let prediction = model.predict([0.0; INPUTS]);
        assert!(prediction.iter().all(|&value| value > 0.7 && value <= 1.0));
    }

    #[test]
    fn invalid_or_out_of_budget_input_never_changes_parameters() {
        let mut model = Model::seeded(7);
        let original = model.weight_bytes();
        let samples = fixture();
        assert!(model.fit(&[], 1).is_err());
        assert!(model.fit(&samples, 0).is_err());
        assert!(model.fit(&samples, MAX_EPOCHS + 1).is_err());
        let too_many: Vec<_> = (0..MAX_SAMPLES + 1)
            .map(|_| Sample {
                features: [0.0; INPUTS],
                metrics: [0.0; OUTPUTS],
            })
            .collect();
        assert!(model.fit(&too_many, 1).is_err());
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1.01, -0.01] {
            let mut bad = fixture();
            bad.last_mut().unwrap().features[0] = value;
            assert!(model.fit(&bad, 1).is_err());
            assert!(model
                .predict(bad.last().unwrap().features)
                .iter()
                .all(|v| v.is_nan()));
        }
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1.01, -0.01] {
            let mut bad = fixture();
            bad.last_mut().unwrap().metrics[0] = value;
            assert!(model.fit(&bad, 1).is_err());
        }
        assert_eq!(model.weight_bytes(), original);
    }
}
