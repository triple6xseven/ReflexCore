# ReflexCore skill transfer: P0 adaptive replanning

**Status: experimental, synthetic-only.** The user-facing entry point is
`reflexcore learning transfer-lab`. It fits a small in-memory regression model,
then evaluates frozen policies on two separate owned synthetic workloads. It
never uses an account, private Game X history, an input controller, a model
provider, an existing experience ledger or an admitted policy. It does not
activate or persist weights. This is a feasibility study, not a second runtime.

## Architecture decision

The existing [Strategy Games observer](../games/strategy/lib.rs) already
revalidates prior choices against fresh evidence and retains a viable plan
until a better proposal wins. The pure retention operation is now shared in
[`src/replanning.rs`](../src/replanning.rs) through both the library and the
standalone reader. The [game planner](../games/strategy/planner.rs) keeps its
original comparator, geometry, reason codes and candidate eligibility.
Transfer Lab uses the same operation over normalized predictions. Ties are
resolved by stable legal candidate ID. The common operation does not confer
permission or establish that a previous proposal is still applicable.

| Existing authority | Reuse / boundary |
| --- | --- |
| [World State](WORLD-STATE.md) and [Cognitive Router](COGNITIVE-ROUTER.md) | Own freshness, identity, preconditions, budget and stop. A learned score can order only already eligible candidates; cannot override blocked, unsupported or superseded evidence. |
| [Skill Registry and SDK](SKILL-SDK.md) | Remain the single callable-skill catalogue and explicit admission authority. Existing narrow bindings and verifiers do not gain any new capabilities. The P0 contract is intentionally not an executable registry entry. |
| [Existing experience store](../src/skill_registry/experience.rs) | Preserves exact binding/implementation/verifier/environment identity and separates execution from verified effect. Its saved-text rows lack decision-time features and per-decision effect labels; do not reinterpret or migrate them as P0 samples. |
| [Local skill learning](LOCAL-SKILL-LEARNING.md) and [dense math](../src/neural_runtime/dense.rs) | Reuse the fixed-size CPU forward path. The current three-class motion model and checkpoint remain unchanged; four independent predictions require a separate compatible artifact format before admission. |
| [Neural qualification](NEURAL-EVALUATION.md) | Frozen panels, exact artifact identity, bounded fits and a separate evaluation/admission path. Existing intent-repair campaign has its own budget and dataset; P0 may not spend or reuse it. |
| [Oracle acquisition boundary](TRANSFER-ORACLE-BOUNDARY.md) | Present Game X histories are request/whole-attempt reports, not a verified per-decision training set. Missing outcome evidence remains unknown; forecasts and unselected candidates are not labels. |

## Frozen experiment

[The contract](../src/transfer_lab/contract.rs) has eight normalized pre-action
features: remaining work, recent progress, stall, freshness, effort estimate,
resource estimate, readiness and uncertainty. Only a selected legal candidate
with a verified outcome supplies four independent measured targets: progress,
time, resource usage and stopped (0 or 1). The [model](../src/transfer_lab/model.rs)
fits 160 parameters (640 raw weight bytes) with a 12-unit tanh layer and four
sigmoid outputs using deterministic minibatch regression. No LLM is involved.

[The fixtures](../src/transfer_lab/fixtures.rs) are independently implemented
single-decision synthetic tasks. Source uses additive work steps; target uses a
staged queue with a separate commit stage, bottlenecks and a resource budget.
Both measure the same defined visible quantities after an actual simulated
transition. This is not a game engine, and the synthetic outcome verifier is
not a real desktop or external game verifier. Legal candidates are declared
before selection; unknown and interrupted attempts cannot become samples.

One action per training case is logged using the same fixed legal-ID cycle.
Four disjoint seeded panels: 256 SourceTrain (229 verified), 128 SourceTest,
32 TargetAdapt (28 verified), and 128 TargetTest. Each holdout has 114 verified,
7 unknown and 7 interrupted cases. The source model fits 64 epochs; both target
arms fit the same ordered 28 verified target samples for 64 epochs. The
transferred arm therefore has additional source training; it is **equal
adaptation exposure, not equal total compute**. Source replay during target
fit is not part of this P0; old source outcomes stay immutable, and retention
is measured on the frozen source holdout. There is no improvement requirement
in the unit tests or CI; they enforce evidence integrity, not a predetermined
positive result.

## Initial result on the frozen synthetic panel

Conditional means over the 114 verified TargetTest outcomes, utility
`progress - (time + resource)/4 - stopped` (higher is better):

| Arm | Mean utility | Verified stopped |
| --- | ---: | ---: |
| Untrained | -0.30343 | 74 |
| Deterministic heuristic | -0.14298 | 62 |
| Source weights frozen | -0.14980 | 62 |
| Target trained from scratch | -0.17204 | 64 |
| Source weights adapted on target | -0.13121 | 60 |

Adapted transfer vs scratch: paired mean difference +0.04083, 9 wins, 7 losses,
98 ties, 14 unavailable pairs; descriptive fixed-panel bootstrap interval
[+0.00312, +0.08908]. Transfer vs heuristic +0.01178, interval [-0.07247,
+0.09137]; zero-shot source weights lose to the heuristic on this target.
Source retention after adaptation -0.00186, interval [-0.03524, +0.03416].
The raw target progress of the adapted model is lower than the heuristic;
not every component improved. This is one fixed synthetic experiment, not
statistical or practical evidence of generalization to real environments.
Do not tune against these holdouts or call this a passed activation gate.

The report includes exact panel identities, witnessed training receipt and
weight SHA-256 values, outcome denominators, paired wins/losses/ties and all
metric means. Tests independently reconstruct the fit from the admitted
receipts and compare hashes. Run `cargo test --locked` and
`python tasks/Test-TransferLab.py target/release/reflexcore.exe` after the
normal release build. The CLI witness verifies repeated deterministic reports,
rejects persistence flags, and checks that the disposable profile stays empty.

## Matched source replay

Run `reflexcore learning transfer-lab replay` to compare two additional schedules. The original command and its JSON remain unchanged. The new report uses `reflexcore.transfer-lab-replay.v1`. Its `replay` section contains the budget, both sets of decisions and paired comparisons on both holdouts.

All three adapted models below start from the same source weights. The original transfer arm trains on all 28 verified target rows in order. The repeated arm places the same target row in both slots of each pair. The mixed arm replaces the second slot with the next verified source row, cycling through all 229 rows. The paired schedules make 32 cycles, splitting each cycle into two passes of 28. Each arm thus takes 128 gradient updates in 64 passes of 16 + 12 samples, or 1,792 total presentations. The mixed arm spends 896 presentations on each task. This matches the optimizer budget. Wall time can differ.

| Schedule | Source utility | Target utility | Source stops | Target stops |
| --- | ---: | ---: | ---: | ---: |
| Original transfer | 0.53396 | −0.13121 | 17 | 60 |
| Repeated target | 0.53396 | −0.12966 | 17 | 60 |
| Mixed | 0.54780 | −0.14894 | 16 | 62 |

Each panel had 114 verified pairs out of 128. Against repeated target examples, mixed replay changed source utility by +0.01384 and target utility by −0.01929. The descriptive 95% bootstrap intervals were [−0.00203, +0.03860] and [−0.05742, +0.00852]. Both include zero. The measured retention gain came with lower target utility. Keep this schedule experimental. It uses no desktop data and never activates weights.

## Path to a real transferable skill (not a new platform)

1. Qualify observation and effect acquisition first on the existing owned
   WPF/Oracle generated Ready/loading fixture. Add a bounded progress/resource
   state and independent fixture truth only where current observations cannot
   express it. Measure the selected action's actual consequence, not its
   selection animation. Use the existing World State freshness and permission
   checks; delay, replace, stop and corrupt the observation in negative controls.
2. Qualify the same decision semantics in an authorized Game X instance
   via its existing private one-attempt owner. Each decision needs pre-action
   candidate and state identity, selection receipt, outcome witness with
   matching run/session/generation/sequence, units and verifier version. No
   historical backfill from whole-match scores, no capture or action without
   the existing owner, no invented counterfactual labels.
3. Freeze source and target by whole run/layout family, including failures,
   unknowns and interruption counts. Compare existing heuristic vs frozen
   source and equal target adaptation, then a clearly budgeted source-replay
   arm on a new frozen study; test retention independently. Activation needs
   independently verified target improvement and source retention with current
   bindings, resource limits, Stop and rollback. Use the existing runtime
   admission/evidence framework only after qualification.

A successful practical demo is a new, owned Windows or game QA workflow with
repeatable verified outcomes using the same learned decision method, not just
comparable pictures, many candidates, low loss or different weight hashes.

## P1 follow-up

See [synthetic skill progression](TRANSFER-PROGRESSION.md) for a separate,
three-domain study with versioned numeric exchange, cumulative verified
evidence, fixed validation-only promotion and independent final panels.
The original P0 command and measured report remain unchanged.
