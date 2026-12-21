// Standard-library-only contract tests for the shared CPU trainer.
// On systems without the Windows runtime: rustc --edition 2021 --test tests/dense_contract.rs
#[path = "../src/neural_runtime/dense.rs"]
mod dense;

#[test]
fn empty_batch_preserves_every_parameter_bit() {
    let mut input = [[0.125_f32, -0.0], [1.25, -0.5]];
    let mut hidden_bias = [0.25_f32, -0.0];
    let mut output = [[0.375_f32, -0.25], [-0.75, -0.0]];
    let mut output_bias = [-0.0_f32, 0.125];
    let before = (
        input.map(|row| row.map(f32::to_bits)),
        hidden_bias.map(f32::to_bits),
        output.map(|row| row.map(f32::to_bits)),
        output_bias.map(f32::to_bits),
    );

    dense::train_batch(&mut input, &mut hidden_bias, &mut output, &mut output_bias, &[]);

    let after = (
        input.map(|row| row.map(f32::to_bits)),
        hidden_bias.map(f32::to_bits),
        output.map(|row| row.map(f32::to_bits)),
        output_bias.map(f32::to_bits),
    );
    assert_eq!(after, before);
}

#[test]
fn nonempty_batch_improves_the_target_class_margin() {
    let mut input = [[0.25_f32]];
    let mut hidden_bias = [0.125_f32];
    let mut output = [[0.25_f32], [-0.25]];
    let mut output_bias = [0.0_f32; 2];
    let x = [1.0_f32];
    let (_, before) = dense::forward(&input, &hidden_bias, &output, &output_bias, x);

    dense::train_batch(&mut input, &mut hidden_bias, &mut output, &mut output_bias, &[(x, 1)]);

    let (_, after) = dense::forward(&input, &hidden_bias, &output, &output_bias, x);
    assert!(after.iter().all(|score| score.is_finite()));
    assert!(after[1] - after[0] > before[1] - before[0]);
}
