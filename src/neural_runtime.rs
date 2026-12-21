pub(crate) mod campaign;
pub(crate) mod dense;
pub(crate) mod evaluation;
pub(crate) mod llama;
pub(crate) mod ollama;
mod owned;
pub(crate) use owned::headroom as local_resource_headroom;
use serde::{Deserialize, Serialize};

#[derive(Serialize)]
pub(crate) struct ModelDescriptor {
    id: &'static str,
    kind: &'static str,
    interface: &'static str,
    inputs: &'static [&'static str],
    outputs: &'static [&'static str],
    runtime: &'static str,
    version_source: &'static str,
    artifact_license: &'static str,
    resource_control: &'static str,
}

pub(crate) const MODELS: &[ModelDescriptor] = &[
    ModelDescriptor {
        id: "vision.yolox_tiny",
        kind: "visual_object_detector",
        interface: "reflexvision worker protocol",
        inputs: &["bounded client frame"],
        outputs: &["person boxes", "confidence"],
        runtime: "ReflexVision OpenCV DNN CPU",
        version_source: "official ONNX artifact SHA-256 verified by worker",
        artifact_license: "verify the selected export against upstream release terms",
        resource_control: "two CPU threads; ends with preview worker; no GPU",
    },
    ModelDescriptor {
        id: "vision.ollama",
        kind: "vision_language_model",
        interface: "loopback /api/generate and /api/ps",
        inputs: &["bounded image", "prompt", "output schema"],
        outputs: &["validated response", "inference timings"],
        runtime: "existing Ollama inference and lease manager",
        version_source: "installed model manifest and digest",
        artifact_license: "per installed Ollama model",
        resource_control: "bounded options and keep-alive lease; residency reported by /api/ps",
    },
    ModelDescriptor {
        id: "motion.mlp",
        kind: "lightweight_movement_policy",
        interface: "motion checkpoint JSON format 1",
        inputs: &["remaining distance", "measured gain", "observation delay"],
        outputs: &["one of three pulse classes"],
        runtime: "native Rust CPU laboratory",
        version_source: "checkpoint SHA-256",
        artifact_license: "locally generated from synthetic trajectories",
        resource_control:
            "87 parameters; a separate CPU training invocation; no active core weights",
    },
];

pub(crate) const PULSES: [f32; 3] = [0.18, 0.43, 0.83];
const WIDTH: usize = 12;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Model {
    input: [[f32; 3]; WIDTH],
    hidden_bias: [f32; WIDTH],
    output: [[f32; WIDTH]; 3],
    output_bias: [f32; 3],
}

impl Model {
    pub(crate) fn seeded(random: &mut impl FnMut() -> f32) -> Self {
        Self {
            input: std::array::from_fn(|_| std::array::from_fn(|_| (random() - 0.5) * 1.2)),
            hidden_bias: [0.0; WIDTH],
            output: std::array::from_fn(|_| std::array::from_fn(|_| (random() - 0.5) * 0.7)),
            output_bias: [0.0; 3],
        }
    }

    fn forward(&self, x: [f32; 3]) -> ([f32; WIDTH], [f32; 3]) {
        dense::forward(
            &self.input,
            &self.hidden_bias,
            &self.output,
            &self.output_bias,
            x,
        )
    }

    pub(crate) fn choose(&self, x: [f32; 3]) -> usize {
        let (_, y) = self.forward(x);
        (0..3).max_by(|&a, &b| y[a].total_cmp(&y[b])).unwrap_or(1)
    }

    pub(crate) fn train_batch(&mut self, batch: &[([f32; 3], usize)]) {
        dense::train_batch(
            &mut self.input,
            &mut self.hidden_bias,
            &mut self.output,
            &mut self.output_bias,
            batch,
        );
    }
}
