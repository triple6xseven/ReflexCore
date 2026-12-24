//! Same batched, one-hidden-layer CPU classifier as the existing motion policy.
//! Dimensions are compile-time parameters. No weight selection, storage or IO.
pub(crate) fn forward<const INPUT: usize, const WIDTH: usize, const N: usize>(
    input: &[[f32; INPUT]; WIDTH],
    hidden_bias: &[f32; WIDTH],
    output: &[[f32; WIDTH]; N],
    output_bias: &[f32; N],
    x: [f32; INPUT],
) -> ([f32; WIDTH], [f32; N]) {
    let h = std::array::from_fn(|i| {
        (hidden_bias[i] + input[i].iter().zip(x).map(|(w, a)| w * a).sum::<f32>()).tanh()
    });
    let y = std::array::from_fn(|i| {
        output_bias[i] + output[i].iter().zip(h).map(|(w, a)| w * a).sum::<f32>()
    });
    (h, y)
}

pub(crate) fn train_batch<const INPUT: usize, const WIDTH: usize, const N: usize>(
    input: &mut [[f32; INPUT]; WIDTH],
    hidden_bias: &mut [f32; WIDTH],
    output: &mut [[f32; WIDTH]; N],
    output_bias: &mut [f32; N],
    batch: &[([f32; INPUT], usize)],
) {
    // An empty batch contributes no gradient and must leave the model unchanged.
    if batch.is_empty() {
        return;
    }

    let mut d_input = [[0.0; INPUT]; WIDTH];
    let mut d_hidden_bias = [0.0; WIDTH];
    let mut d_output = [[0.0; WIDTH]; N];
    let mut d_output_bias = [0.0; N];
    for &(x, desired) in batch {
        let (h, y) = forward(input, hidden_bias, output, output_bias, x);
        let high = y.into_iter().fold(f32::NEG_INFINITY, f32::max);
        let exp = y.map(|value| (value - high).exp());
        let denominator = exp.iter().sum::<f32>();
        let error: [f32; N] =
            std::array::from_fn(|i| exp[i] / denominator - if i == desired { 1.0 } else { 0.0 });
        for (i, e) in error.into_iter().enumerate() {
            d_output_bias[i] += e;
            for (gradient, activation) in d_output[i].iter_mut().zip(h) {
                *gradient += e * activation;
            }
        }
        for j in 0..WIDTH {
            let e = (1.0 - h[j] * h[j]) * (0..N).map(|i| output[i][j] * error[i]).sum::<f32>();
            d_hidden_bias[j] += e;
            for (gradient, feature) in d_input[j].iter_mut().zip(x) {
                *gradient += e * feature;
            }
        }
    }
    let rate = 0.13 / batch.len() as f32;
    for (weights, gradient) in input.iter_mut().zip(d_input) {
        for (weight, delta) in weights.iter_mut().zip(gradient) {
            *weight -= rate * delta;
        }
    }
    for (bias, delta) in hidden_bias.iter_mut().zip(d_hidden_bias) {
        *bias -= rate * delta;
    }
    for (weights, gradient) in output.iter_mut().zip(d_output) {
        for (weight, delta) in weights.iter_mut().zip(gradient) {
            *weight -= rate * delta;
        }
    }
    for (bias, delta) in output_bias.iter_mut().zip(d_output_bias) {
        *bias -= rate * delta;
    }
}
