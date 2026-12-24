# ReflexCore skill transfer: P2 selective adaptation

**Status: measured synthetic-only selective experiment; no rule or checkpoint promoted.** Source reference:
P1 #367 at `24499ab9503d1a44ee09be39e76b5fee2a1d8889`, tree
`2f49f1af80a86d109bbdd636f8794862bfbf07b9`.
[P1 progression](TRANSFER-PROGRESSION.md) demonstrated exact numeric transfer
between two isolated recipients, but none of its challengers passed the
validation promotion gate. Favorable final outcomes did not overturn that
result. P2 asks whether selecting learned proposals only when a separately
calibrated rule predicts an advantage reduces negative transfer. The prior P0
and P1 fixtures and results remain unchanged.

## Fresh domains and transfer contract

P2 uses three new, owned, in-memory environments, not application adapters:

| Domain | Role | Independently observed consequence |
|---|---|---|
| ResourceWorkshop | Source: abstract resource/work planning | Completed work, elapsed ticks, spent resources and verified unfinished work |
| DispatchQueue | Recipient A: abstract staged dispatch | Settled queue progress, time, resource use and incomplete work |
| VerifiedWorkflow | Recipient B: abstract dependent and verified goal steps | Checked goal progress, time, resource use and incomplete work |

Each domain receives three 64-case training waves and 128-case calibration,
validation and final panels, with a frozen case/feature manifest and disjoint
scenario families. These are allocation counts, not measured success counts. The source
calibration panel is reserved but not executed; rule fitting occurs only in
the two target domains. There are 1,728 disjoint case allocations in total.
The recipients adapt independently from the same immutable source model,
never from one another. Use a new P2 panel-manifest identity and reject
exact case or observable feature-matrix overlap with P0/P1. The frozen
calibration and validation panels are reused for the three predeclared
waves, not regenerated or tuned after an unfavorable result. No evaluation
panel supplies model-fit labels.

Reuse the eight normalized pre-action features, legal-candidate and
four-outcome [contract](../src/transfer_lab/contract.rs), the bounded
[dense predictor](../src/transfer_lab/model.rs) and pure
[retain/replace operation](../src/replanning.rs). The fixture alone owns
legality, units and effect verification. One verified training attempt labels
only its selected legal candidate. Missing, interrupted or invalid outcomes
do not produce invented targets. The
[training receipt boundary](../src/transfer_lab/progression_receipts.rs)
provides the P1 precedent for consuming exact case identities and preventing
holdout data from entering the fit.

Export the source checkpoint as a bounded versioned **numeric envelope**,
following the [P1 artifact contract](../src/transfer_lab/progression_artifact.rs).
Bind the distinct P2 ResourceWorkshop source origin, exact feature and
outcome contracts, source training-receipt digest, weight bytes and SHA-256
integrity identities. A ResourceBoard envelope from P1 is not this source.
Each recipient independently decodes and validates the envelope before
adaptation. Reject malformed or foreign contracts/receipt hashes, nonfinite
weights, unknown fields, wrong size or corrupted bytes. A checksum is not an
execution grant. No action identifiers, commands, permissions, session state,
live import, persistent weights or runtime activation participate.

Keep source replay at 1:1 verified source-training pairs to verified
target-training pairs, with a fixed bounded order. Keep the exact source
checkpoint and training corpus unchanged. Use 24 epochs per fit and refit
each target wave on cumulative verified target training pairs from the
immutable initial checkpoint, not a rejected challenger. Compare heuristic,
untrained, frozen source, target scratch, source-initialized target-only,
source-initialized compute-matched target repeat, raw source replay,
selective challenger and validation-selected policies on identical panels.
The repeat control matches replay's extra presentations with target samples.
Disclose both matched target exposure and total fit presentations; measured
wall-clock cost remains distinct from nominal fit counts.

## Calibrate a selective decision, not a new training label

Keep fitting, calibration, validation and final evaluation separate.
At each target wave, freeze the fitted numeric challenger. On its calibration
panel, the fixed target heuristic and learned proposal each choose a legal candidate from
the same initial observation. Obtain the model predictions for both choices
before either transition. Execute **two independent synthetic resets** per
case and read both actual settled outcomes, even if the choices agree.
Never infer how the unselected choice would have performed from one
execution or a model prediction. This extra paired experiment is possible
only in the disposable simulator, not an instruction to repeat an actual
game or application action.

Use the P1 normalized utility `progress - (time + resource)/4 - stopped`.
The fixed six-rule grid combines predicted learned-minus-baseline utility
lift at least 0.02, 0.05 or 0.10 with predicted learned-minus-baseline stopped
delta at most -0.05 or 0.00. For a changed candidate, when both conditions
pass, the rule selects the learned legal proposal; otherwise it abstains to
the fixed heuristic. Predicted
stopped values are score components, not verified evidence of cancellation.

For each rule, replay **no actions** while checking its fit: derive the rule's
choices from the already collected paired calibration evidence. To qualify,
the changed-choice subset must contain at least 16 paired verified
observations, mean actual utility lift at least +0.02 and a strictly positive
descriptive paired-bootstrap lower bound. No selected learned change may
introduce a newly stopped case (baseline completed, learned stopped).
A recovered stopped case cannot pay for a new one. Unknown and interrupted
pairs remain counted; invalid or asymmetric evidence is refused, not
selected away to improve the score.

Among qualified rules, select the greatest full-panel mean actual gain
against the baseline. Ties use stable grid order: increasing lift threshold
(0.02, 0.05, 0.10), then stop-delta maximum (-0.05, 0.00).
For verified pairs where the rule keeps the baseline, the gain is zero;
an unavailable pair is not a fabricated zero. Report changed, accepted,
abstained, unknown, interrupted and paired counts; both conditional changed
lift and full-panel gain; thresholds, bootstrap bounds and newly stopped
counts. If no rule qualifies, choose the abstaining baseline. The calibration
selection fits a small decision gate, **not** a model label or gradient
update. No validation or final outcomes may tune it. Repeated looks across
thresholds and waves make the paired bootstrap descriptive for these frozen
synthetic panels, not an independent statistical generalization test.

## Promotion on validation only

Freeze the challenger model hash and calibrated rule before opening the
target validation panel. Start with the target heuristic as the incumbent,
and at each wave compare the selective challenger against the exact
previously selected incumbent. Run only the policy's selected legal action
per validation arm; no actual outcome of a competing action may influence
that selection. Retain the incumbent model/rule identity if the gate fails.

Evaluate source retention separately using the **underlying adapted numeric
model**, not the target's abstention rule. Compare it to the immutable frozen
ResourceWorkshop source model on the source validation panel; abstaining on
the target cannot mask forgetting on the source. The selected source skill
itself remains the frozen source model. Apply the unchanged
[P1 progression gate](../src/transfer_lab/progression_gate.rs):

- minimum 64 paired verified observations in each required comparison;
- paired target mean utility lift at least +0.02 and paired bootstrap lower
  bound strictly greater than zero;
- source retention bootstrap lower bound at least -0.02;
- no increased stopped count and no candidate-only newly stopped outcome
  on either target or source validation panel.

Asymmetric/invalid evidence fails closed. Symmetric unavailable pairs remain
audited against the fixed panel denominator; insufficient coverage cannot
pass. Include independent nonfinite/illegal candidate, identity mismatch,
cross-panel leakage, insufficient pair, new-stop and rejected-promotion
tests. These thresholds are fixed research gates, not measured results.
There is no requirement that transfer win or that a challenger be promoted.
The [frozen neural evaluation](NEURAL-EVALUATION.md) design likewise
separates selection from final evidence; P2 uses none of its campaign data or
budget.

## Independent final and measured report (portable Rust; native Windows pending)

Freeze all selected and control identities, rule thresholds, promotion
decisions and panel hashes before evaluating the separate final panels.
Evaluate the selected policy, unselected raw transfer and declared controls
as frozen comparisons, including source retention. If target selection remains
the heuristic, its source skill is still the frozen source model; inspect
the raw adapted control separately for forgetting. Final outcomes are
descriptive evidence, never a new promotion or tuning input. A negative or
inconclusive result is retained; a subsequent design requires fresh panels.

Report the exact revision and case/family digests; training and replay
receipts; per-arm fits, weights and numeric envelope identities; calibration
pairs and six-rule comparison; validation refusal/acceptance reason and
selected identity in every wave; final paired utility, separate metrics,
stopped and uncertainty counts. Report the extra calibration cost explicitly:
two simulator executions per case (planned 256 resets per target wave), plus
validation/final/control executions. Rule scoring on the frozen pairs does
not add extra executions. Measure rather than assume time or memory savings.

Run `reflexcore learning transfer-selective` without flags. The source
and both recipients verified an identical 2,810-byte numeric envelope
for the ResourceWorkshop origin. The isolated simulator recorded all 576
training attempts and 1,536 calibration resets, including unavailable and
interrupted evidence that supplied no label. The
source calibration panel (128 cases) was reserved, not used.

| Target | Wave 1 changed/verified | Wave 2 | Wave 3 | Selected rule / checkpoint |
|---|---:|---:|---:|---|
| DispatchQueue | 25 | 29 | 31 | None; prior heuristic retained |
| VerifiedWorkflow | 31 | 41 | 46 | None; prior heuristic retained |

All 36 grid-rule evaluations (6 rules × 3 waves × 2 targets) refused
promotion. Every DispatchQueue rule introduced one or more newly stopped
cases. In VerifiedWorkflow wave 1 the strictest two rules avoided new
stops on calibration but had only four paired verified selections,
below the fixed minimum of 16; later rules introduced new stops. The
target selective challengers abstained on all validation cases, giving
zero paired utility lift. Source raw-model retention also rejected
multiple candidates. No validation gate was weakened to force a positive
result.

Final independent verified-only means (119/128 in both targets):

| Policy | DispatchQueue | VerifiedWorkflow |
|---|---:|---:|
| Heuristic / validation-selected | -0.01232 | -0.45655 |
| Untrained | -0.81240 | -1.02297 |
| Frozen source | -0.33496 | -0.61454 |
| Target scratch | +0.06520 | -0.43995 |
| Source adapted target-only | +0.09396 | -0.39256 |
| Compute-matched target repeat | +0.09275 | -0.35772 |
| Raw source replay (not selected) | +0.10628 | -0.32247 |
| Selective candidate (abstained) | -0.01232 | -0.45655 |

Raw replay improved verified-only target utility over the heuristic by
+0.11860 / +0.13408, but introduced 1 / 2 new target stops respectively.
The raw model's final source retention delta was -0.00712 / +0.08015,
with 8 / 0 new source stops. Nine target pairs were unavailable in each
domain. Without imputing outcomes, the conservative all-case delta bounds
are [-0.06552,+0.28604] and [-0.05113,+0.30043]. The unselected raw
candidate cannot be promoted on these results. The actual target fallback
and frozen source identities remained unchanged.

The exact portable Rust harness passed 80/80 tests (55 prior and 25 new),
all three CLI-contract witnesses, and byte-identical P0/P1 reports. P2 was
also deterministic and left the disposable profile empty. Native Windows
CLI qualification remains pending. These findings point to insufficient
risk discrimination, not a basis for loosening the gate: a subsequent
study needs new independently frozen families and improved pre-action
risk evidence, never tuning the P2 final panel.

The policy only orders legal alternatives. Actual execution boundaries remain
owned by [World State](WORLD-STATE.md), [Cognitive Router](COGNITIVE-ROUTER.md)
and [Skill Registry/SDK](SKILL-SDK.md). The
[Oracle/Game X evidence boundary](TRANSFER-ORACLE-BOUNDARY.md) still requires
fresh, explicitly authorized per-decision observation and independent settled
effect evidence before any future real adapter could admit a sample.
P2 does not open a game, use a real desktop, call an external agent/model,
read private history, replay clicks/coordinates/screenshots, change
permissions or grant a model new authority. Synthetic qualification cannot
establish a live-game skill, runtime or deployment result.

## P3 follow-up

See [paired-risk prediction](TRANSFER-RISK.md) for a separate fresh
experiment on verified paired risk evidence, with the original P2 model
reconstructed only from P2 Train. The P2 report and panels remain unchanged.
