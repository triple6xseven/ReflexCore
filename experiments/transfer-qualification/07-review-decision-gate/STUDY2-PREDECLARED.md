# Frozen synthetic Study 2 — feature schema only

Frozen before executing generated fixtures, fits or outcomes. Research artifact,
not production changes. Source snapshot exact P0 PR #321 head
fbf0894e501446ef4a9635080a7ce56482caf190. No private game, user data, actual
desktop actions, replay, activation, policy admission or deployment.

## Question
Does a bounded, overflow-preserving encoding of two estimated budgets reduce
observational aliases, and what happens to fixed matched policy evaluation?
Do not select a favorable seed, revise these panels or hide negative results.

## Intervention and controls
- P0 v1 model, forward math, fitting algorithm, utility and hyperparameters
  remain unchanged, including 160 parameters / CPU-only / 12 tanh hidden /
  4 sigmoid regression outputs / minibatch 16 / learning rate 0.25.
- Feature schema v1: original effort and resource estimates clamp
  estimate / budget into [0,1].
- Feature schema v2: exactly same estimates, use estimate / (estimate + budget)
  for those two fields; both use known units (ticks, resource), 16 and 48
  budget references respectively. Other six features unchanged. Unknown or
  zero budget is incompatible, not zero. f32 bounded, no universal strict
  injectivity assertion for arbitrary magnitudes.
- Train each schema's model from fresh identically seeded initialization.
  No v1 weights cross into v2. Model wrapper checks schema on fit/select;
  unequal schemas rejected before scoring/fitting. No new raw features,
  hidden simulator facts or post-action labels in inference.
- Same case dynamics, candidate ID and legal mask, one identical chosen ID
  per logged training case, same witnessed statuses and labels (verify
  separately between schemas). All alternatives enumerated only after fitting
  in the descriptive audit, never used for fit, seed choice or promotion.
- Heuristic remains the original v1 capped-feature heuristic in both reports,
  not a modified heuristic with v2 scaling.
- Five arms per schema: unchanged v1 heuristic, untrained, source-frozen,
  target-scratch, target-transfer. Source fit 64 epochs; both adaptation
  fits 64 epochs on exact same verified target receipts within matched family.
  Equal target training budget, not equal source exposure or total compute.
  No replay. All unknown/interrupted outcomes remain ungraded.
- Final evaluation only after all fits. Descriptive report includes each
  paired comparison and all per-arm verified mean outcomes (progress/time/
  resource/stopped, utility), counts, decisions, action agreement, source
  retention, duplicate-feature cases, conflicting verified outcomes, and
  unreachable-best-choice ties. No positive promotion criterion.

## Frozen independent panels — 3 predeclared synthetic families

For each family 0,1,2, use distinct seeds for 4 panels (the original P0
panel sizes and distributions, but *none* of the original P0 case seed
namespace). Original source/target dynamics unchanged, same generators
and within-panel workload shifts. Family ID and panel tag are included in
case identities. Full replicate reports plus the equal-family arithmetic mean
of relevant displayed metrics; no population inference or cherry-picking.

Family seeds:
- 0: 0x6145_0200_0000_0000
- 1: 0x61d3_1200_0000_0000
- 2: 0x628a_3e00_0000_0000

For each family, case RNG seed =
family seed OR (panel tag << 32) OR ordinal. Tags 1=SourceTrain 256,
2=SourceTest 128, 3=TargetAdapt 32, 4=TargetTest 128.
ID shuffle RNG = family seed OR 0x0080_0000_0000 OR (tag << 32).
Observation ID = ((family index + 10) << 40) OR (tag << 32) OR shuffled ID.
Identical IDs across the two representation arms only. Same original
missing/interrupted ordinal schedule (no selection-dependent missingness).
Model seed = 20261224 + family index, identical between schemas.
Case order sorted by ID. One deterministic cyclic legal ID choice per
training case exactly as P0.

Metric: utility = progress - (time + resource)/4 - stopped, with EPS=1e-6.
Report paired utility difference over both independently verified arms,
wins/losses/ties/unavailable and action agreement. No inferential confidence
or real-world transfer claim.

No holdout fine tuning. Do not change the study after observing outcomes.
If code defects block execution, record exact repair; no changing seeded
data/model/utility to derive favorable results.
