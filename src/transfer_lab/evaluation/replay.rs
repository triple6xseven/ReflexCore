//! P0 matched replay. Fit from logged training samples only. Holdout fixtures
//! cannot be passed to the scheduler or affect the number of replay slots.
use super::super::{model::BATCH_SIZE, progression_receipts::interleave_replay};
use super::{
    compare, json, run_arm, weights_hash, Arm, FixtureCase, Model, Panel, TrainingBatch, Value,
    ADAPT_EPOCHS,
};

pub(super) struct Pair {
    mixed: Model,
    repeated: Model,
    budget: Value,
}

pub(super) fn fit_pair(
    frozen: &Model,
    source: &TrainingBatch,
    target: &TrainingBatch,
) -> Result<Pair, String> {
    let n = target.samples.len();
    if source.panel != Panel::SourceTrain || target.panel != Panel::TargetAdapt {
        return Err("Replay requires the two ordered training panels".into());
    }
    let repeat = interleave_replay(&target.samples, &target.samples, 0)?;
    let mut repeated = frozen.clone();
    let mut mixed = frozen.clone();
    // Two passes over N slots. Splitting at N preserves the original
    // short final minibatch even when N is not divisible by BATCH_SIZE.
    let mut source_slots = 0;
    for _ in 0..ADAPT_EPOCHS / 2 {
        let replay = interleave_replay(&target.samples, &source.samples, source_slots)?;
        if replay.len() != repeat.len() || replay.len() != 2 * n {
            return Err("Mismatched replay schedules".into());
        }
        for (pair, control) in replay.chunks(n).zip(repeat.chunks(n)) {
            mixed.fit(pair, 1)?;
            repeated.fit(control, 1)?;
        }
        source_slots += n;
    }
    if source_slots * 2 != ADAPT_EPOCHS * n {
        return Err("Replay must consume the exact adaptation budget".into());
    }
    let budget = json!({
        "initial_weights_sha256": weights_hash(frozen),
        "rows_per_pass": n, "passes": ADAPT_EPOCHS,
        "batch_size": BATCH_SIZE,
        "optimizer_steps": n.div_ceil(BATCH_SIZE) * ADAPT_EPOCHS,
        "sample_presentations": n * ADAPT_EPOCHS,
        "mixed_source_presentations": source_slots,
        "mixed_target_presentations": source_slots,
        "mixed_distinct_source_rows": source_slots.min(source.samples.len()),
        "repeated_target_presentations": n * ADAPT_EPOCHS,
        "schedule": "Each verified target row in receipt order followed by either that same row or the next verified source row. Cycle source from row zero across passes.",
    });
    Ok(Pair {
        mixed,
        repeated,
        budget,
    })
}

impl Pair {
    pub(super) fn evaluate(
        self,
        source: &[FixtureCase],
        target: &[FixtureCase],
        transfer: &Arm,
        frozen: &Arm,
    ) -> Result<Value, String> {
        let mixed = run_arm(Some(&self.mixed), source, target)?;
        let repeated = run_arm(Some(&self.repeated), source, target)?;
        let paired = |name: &str, baseline: &Arm| -> Result<Value, String> {
            Ok(json!({
                "target": compare("mixed", name, "TargetTest", &mixed.target, &baseline.target)?,
                "source": compare("mixed", name, "SourceTest", &mixed.source, &baseline.source)?,
            }))
        };
        Ok(json!({
            "budget_per_adapted_arm": self.budget,
            "mixed": mixed.report(),
            "repeated": repeated.report(),
            "vs_repeated": paired("repeated", &repeated)?,
            "vs_transfer": paired("target_transfer", transfer)?,
            "vs_frozen": paired("source_frozen", frozen)?,
        }))
    }
}
