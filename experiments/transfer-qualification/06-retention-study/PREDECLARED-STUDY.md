# Frozen synthetic retention study — v2 source replay

Preregistered before generating any new cases/fits/outcomes. Disposable
research, not production admission. Exact P0 from PR #321 head
fbf0894e501446ef4a9635080a7ce56482caf190 and Study 2 feature-v2 wrapper
PREDECLARED-STUDY SHA 96283bbdbf879502cf6d8eb488cb50a3cbb9c5d5356ec692266ee7486b1a12a3.
No private data, actual game/desktop input, model persistence or deployment.
Study 2 observed v2 target adaptation regress relative to frozen; this
study tests one fixed replay schedule without using any old holdout.

## Frozen independent seed families
Same two synthetic generator mechanisms and four panel distributions as
P0/Study 2, **new disjoint seed and observation ID namespace**. These are
independent seeded families, not new physical environments.

Family seeds:
- 0: 0x7261_1400_0000_0000
- 1: 0x72b9_2500_0000_0000
- 2: 0x7373_5100_0000_0000

Case RNG = family seed OR (panel tag << 32) OR ordinal.
ID shuffle RNG = family seed OR 0x0080_0000_0000 OR (tag << 32).
Observation ID = ((family index + 20) << 40) OR (tag << 32) OR shuffled ID.
Tags/count = 1 SourceTrain 256, 2 SourceTest 128, 3 TargetAdapt 32,
4 TargetTest 128. All case/legal/evidence dynamics otherwise unchanged.
Model seed 20261225 + family index. Ascending case ID; original cyclic
legal-ID training choice once per case. No unknown/interrupted label.
No old study case or prior weights reused. All fits complete before
holdout outcome evaluations. Preserve all three families and all results.

## Intervention

Same v2 8-input overflow-preserving encoding: estimate/(estimate+budget)
for effort (ticks)/resource demand, other six features unchanged. Same
P0 dense model implementation and 160 parameters / CPU-only / 12 hidden /
four independent sigmoid predictions / MSE / minibatch 16 / rate 0.25.
Same Study 2 schema wrapper; add only a replay path requiring the same v2
schema plus separate training panel provenance. Original v1 capped-feature
heuristic stays unchanged as baseline. No model fits on v1 features in
this experiment.

Six arms:
1. unchanged deterministic v1-feature heuristic
2. freshly seeded v2 untrained
3. source frozen after 64 source epochs
4. target scratch: fresh v2 model, 64 target epochs
5. target-only adapted: cloned source model, 64 target epochs (Study 2 recipe)
6. source-replay adapted: cloned same source model, 64 target epochs, with
   one additional 16-record source replay minibatch after each target epoch.

Each replay epoch e=0..63: one exact target pass in original target sample
order, then source samples indices (16*e+j) mod S for j=0..15 using the
frozen ordered verified SourceTrain batch, S its length. Call original
Model::fit on target sample slice for one epoch and source slice for one
epoch; no changes to learning rate or model. Verify exact equivalence of
64 one-epoch target-only calls with the original 64-epoch fit. No replay if
source sample set absent (fail closed, no data substitution). All 64 target
passes identical in order/content/exposure, same target sample receipt hash.
With 28 verified target samples: target-only 1,792 sample presentations /
128 minibatches; replay has the same target exposure plus 1,024 source
presentations / 64 extra minibatches. Source pretraining additional in both
adapted arms; not equal total compute. Report source replay coverage/counts
and exact schedule/hash, not infer new source exposure when only repeats.

## Metrics, accounting, fixed interpretation

Utility = progress - (time + resource)/4 - stopped; EPS=1e-6. All arms on
same frozen source/target tests; counts of verified/unknown/interrupted and
paired wins/losses/ties/unavailable, action agreement, per-metric means and
utility; weights SHA, training receipts/epochs/presentations and legal
outcome parity. Equal-family means, summed counts; no population inference.
Primary diagnostic comparisons: replay vs target-only on target and source;
replay vs frozen on target and source; replay vs unchanged heuristic on
target. Also report source learning, zero-shot, target scratch comparisons,
original target-only retention; all statuses/results incl unfavorable.

Descriptive **repair signal** is nonnegative mean paired replay vs target-only
on *both aggregate source and target* (equal-family means, tolerance EPS).
Exploratory **next-candidate** criterion (not promotion/activation): repair
signal, target replay strictly exceeds frozen and heuristic aggregate means,
and source replay vs frozen aggregate and each of the 3 families not below
zero by more than EPS. No real admission even if this criterion holds.
If one criterion fails, report it explicitly; no picking families or retuning.
Source replay may preserve old decisions while worsening target; report that
rather than changing replay budget. The next study, if any, must freeze
new heldouts and recipe first.
