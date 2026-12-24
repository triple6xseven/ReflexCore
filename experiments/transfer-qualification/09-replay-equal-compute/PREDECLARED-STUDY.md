# Frozen synthetic source replay vs extra target compute control

Preregistered before generating any new cases, outcomes or fits. One
independent follow-up to retention Study 3. No retuning old panels. No
promotion threshold or real-world transfer claim; no model admission,
production edits, private data, actual game/desktop input or persistence.

Exact P0 fbf0894e501446ef4a9635080a7ce56482caf190 (PR #321), v2
representation and replay wrapper from previous frozen studies. Retention
preregistration SHA eac4b7d28a4c5d4e1427da0c9f8385beb90d5a5fdc1bd737b6e024ce7832f055.
Previous replay improvement exposed a compute confound: same target
exposure but +1,024 source sample presentations. Estimate that confound
with one equal-total-compute extra-target control, not a replay sweep.

## Fixed independent synthetic families

Same two synthetic generator mechanisms and four panel sizes/distributions as
previous studies, but disjoint seed and observation ID namespace. These are
independent seeded families, not new physical environments.

Family seeds:
- 0: 0x8357_1600_0000_0000
- 1: 0x83a1_2a00_0000_0000
- 2: 0x845d_3400_0000_0000

Case RNG = family seed OR (panel tag << 32) OR ordinal.
ID shuffle RNG = family seed OR 0x0080_0000_0000 OR (tag << 32).
Observation ID = ((family index + 30) << 40) OR (tag << 32) OR shuffled ID.
Tags/count = 1 SourceTrain 256, 2 SourceTest 128, 3 TargetAdapt 32,
4 TargetTest 128. All case/legal/evidence dynamics otherwise unchanged.
Model seed 20261226 + family index. Ascending ID and original cyclic legal
choice, one selected legal independently verified label per train case.
Unknown/interrupted never labels. All fits complete before test evaluation.
No prior study case or weights reused. All results of all three fixed families
reported. No alternative recipes, seeds or hyperparameter tuning.

## Seven arms and identical compute accounting

Same eight v2 features (overflow-preserving estimate/(estimate+budget) for
effort and demand), same model and unchanged v1 heuristic. Same CPU-only 160
parameters, 12 tanh hidden, four sigmoid outputs, MSE, minibatch 16 and
rate 0.25. No source/target raw hidden counterfactual labels enter training.

1. Unchanged v1-feature deterministic heuristic.
2. V2 untrained identically seeded.
3. Source frozen after 64 source epochs.
4. Target scratch: fresh model, 64 target epochs.
5. Target-only base: source clone, 64 target epochs.
6. Source replay: source clone, 64 target epochs, with one additional
   16-record cyclic SourceTrain minibatch after each target pass. **Exact
   prior replay recipe**. Source replay indices (16*e+j) mod S, j=0..15,
   e=0..63, S = ordered verified source training sample count.
7. Target-repeat extra compute: identical source clone, same 64 target
   passes, then one additional 16-record cyclic TargetAdapt minibatch after
   each target pass. Extra indices (16*e+j) mod T, T = ordered verified
   target training sample count. Same Model::fit(...,1), same placement,
   learning rate, model and batch size as replay. Only extra minibatch data
   differ (source vs target). No unknown/empty batch substitution.

For usual 28 target verified samples, base/target scratch = 1,792 target
sample presentations/128 minibatches; both replay and target-repeat
= 2,816 sample presentations/192 minibatches in adaptation. Replay =
1,792 target + 1,024 source; target-repeat = 2,816 target + zero source extra.
Same source pretraining exposure in base/replay/target-repeat. Equal sample
presentation count and update/batch shape in replay vs target-repeat, not
claimed equal wall clock. Target exposure equal in replay vs base, not
replay vs target-repeat. Verify bit-identical one-epoch target pass structure
vs original 64-epoch base fit as before. Report extra compute and unique
case coverage/receipt hashes for both; never call repeats new data.

## Outcome accounting and interpretation

Utility = progress - (time + resource)/4 - stopped; EPS=1e-6 (unchanged).
All arm metrics, unknown/interrupted counts, action agreement, paired wins/
losses/ties/unavailable, source retention, per-family and equal-family means,
same verifier/outcomes. No population inference. Source/target label and
all legal counterfactual receipt parity after fitting; no counterfactual
labels to fit. Compare prior retention positive signal against exactly
same-target base and exactly same-total-update target repeat.

Predeclared primary comparison: replay - target-repeat on target; report
source comparison alongside. A **directional equal-compute advantage** only
means aggregate target paired delta > EPS; source retention delta must be
>= -EPS to call this "advantage without additional source deterioration"
relative to target-repeat. If target improves and source worsens, report the
tradeoff. If target aggregate <= EPS, no equal-compute target advantage.
Also report per-family signs and all negative or null outcomes. Separately
report replay vs base, target-repeat vs base, both vs frozen and heuristic,
source retention vs frozen, and scratch baselines. No promotional threshold
or action granted by this test, even if directional advantage holds. No
adjusting this criterion after evaluating any new case.
