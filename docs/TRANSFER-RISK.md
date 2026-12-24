# ReflexCore skill transfer: P3 paired-risk prediction

**Status: measured synthetic-only study; no candidate promoted.** Source
reference: P2 #370 at `53f0438704e6a9f2f58dbad6245e75d30e301ee8`, tree
`4ad18425eade9bc663697b36e8b6de8c49286ef8`.
[P1 progression](TRANSFER-PROGRESSION.md) established numeric transfer but
qualified no challenger. [P2 selective adaptation](TRANSFER-SELECTIVE.md)
also refused every calibrated rule: favorable aggregate final utility did
not erase new stopped cases or insufficient evidence. P3 tests a different
transferable object: a small predictor of **paired improvement and new-stop
risk**, not an absolute outcome score alone. No previous final panel may be
used to tune this study.

## New controlled study

Build the frozen raw absolute-outcome predictors only from the existing P2
**Train** cases, with their witnessed training receipts and the predeclared
fit procedure: source fits its three verified batches successively for
24 epochs each; target reconstructs the final source-initialized replay fit
(24 epochs on cumulative P2 target-training pairs with 1:1 source replay).
Never use P2 calibration, validation, final outcomes or selected rules in
their fitting. Freeze weights and identities before any P3 observations.
These predictors supply the learned proposal and its pre-action forecasts;
P3 does not refit them or promote the previously unselected raw policy.

The new pair-risk experiment uses only three fresh, owned, in-memory
synthetic domains. None is a game, installed queue or application adapter.

| Domain | Role | Independently observed consequence |
|---|---|---|
| StockBench | Source: stock/work allocation (frozen ResourceWorkshop predictor) | Completed work, time, spent budget and verified unfinished work |
| DispatchBench | Recipient A: staged work (frozen DispatchQueue raw predictor) | Settled progress, time, resource use and incomplete work |
| ProofBench | Recipient B: dependent verification tasks (frozen VerifiedWorkflow raw predictor) | Checked goal progress, time, resource use and incomplete work |

Each domain receives three 64-case pair-training waves and 128-case
calibration, validation and final panels: 1,728 distinct case allocations
in total, not a count of successful paired outcomes. The source calibration
panel is reserved; rule calibration is target-only. Freeze the P3 case and
feature manifests, scenario families, seeds, fit budgets and gate criteria
before fitting. Reject cross-panel overlap and exact case/observable matrix
overlap with P0/P1/P2. Keep the two recipient studies independent; neither
inherits a fitted target from the other. The source-stage data and model
remain immutable during target adaptation.

## Verified paired observations and risk labels

Retain the [absolute decision contract](../src/transfer_lab/contract.rs),
its eight normalized pre-action features and utility
`progress - (time + resource)/4 - stopped`. The heuristic selects one legal
alternative and the frozen learned predictor proposes one legal alternative
from that same initial observation, as in
[P2 proposal comparison](../src/transfer_lab/selective_policy.rs).
Legality, freshness, candidate identity and effect truth remain external to
the predictor: no learned score can grant a capability or override a refusal.

For each paired evidence case, execute the heuristic and learned proposal
from two independent synthetic resets. Measure both actual settled
consequences. Record the exact observation and choice identities, witnessed
outcome classes and pair receipt before fitting. This is possible in a
disposable simulator; it is not permission to repeat a real action or guess
its counterfactual. Unknown, interrupted, mismatched, illegal or damaged
evidence does not supply a label. A pair whose choices are identical also
supplies no risk label; report these attempted pairs separately.

The pair-risk predictor has a distinct 18-feature pre-action contract:

- the heuristic candidate's eight normalized features, followed by the
  learned candidate's eight normalized features;
- normalized frozen raw predicted utility difference (learned minus
  heuristic, range -2.5 to +2.5) and predicted stopped-score difference
  (range -1 to +1), scaled as (lift + 2.5)/5 and (stop delta + 1)/2.
  Domain/action IDs and outcomes are not predictor inputs.

For a **changed** pair with two independently verified outcomes, the target
values are actual utility lift in [-2.5, 2.5] and binary `new_stop` (1 if
the learned choice is stopped and the heuristic is not; 0 otherwise).
These are joint observations of two real simulated transitions, not the
difference between two model predictions. The model's predicted lift and
risk score are not verified effects. Enforce finite, bounded features and
labels and retain precise counts of unchanged, verified changed, unknown
and interrupted cases. The
[P1 training-receipt boundary](../src/transfer_lab/progression_receipts.rs)
is the precedent for identity and training-panel checks; the new pair label
requires a distinct contract, not reinterpretation of P1/P2 single-decision
receipts or their historical outcomes.

## Source transfer and comparable fits

Fit the separate small numeric pair-risk model on the verified changed
StockBench training pairs, successively for 32 epochs per wave. The
18-input, 12-unit tanh, two-output model has 254 parameters (1,016 bytes of
little-endian f32 weights). Its signed lift head and independent sigmoid
new-stop score are not a calibrated probability or an execution receipt. Transfer exact bounded weight bytes
inside a bounded 16 KiB versioned in-memory JSON envelope with SHA-256
identity, the 18-feature/two-outcome contract, source origin and source
training-receipt identity. Each recipient verifies envelope and exact
weight digest. No external import endpoint or persistence exists. Follow the
[P1 artifact integrity boundary](../src/transfer_lab/progression_artifact.rs)
without accepting its incompatible absolute-predictor checkpoint as a risk
model. Each recipient independently decodes and verifies the unchanged
source risk bytes before its fit; reject nonfinite/invalid weights, wrong
size or altered identity. The numeric checkpoint contains no action
identifier, command, permission, live state or execution slot.

For each target wave, use cumulative fresh verified changed target pairs
and 32 epochs per fit. Refit from the declared seed or immutable source
risk checkpoint, not a rejected challenger. Compare target scratch,
source-initialized target-only and source-initialized risk with deterministic
bounded 1:1 source-training pair replay, plus the compute-matched
source-initialized target-repeat control. Replay only the
immutable verified source **numeric pairs**, never the original action.
Control target exposure, update counts, epochs and extra replay
presentations; the repeat arm matches replay's additional sample
presentations. Inherited source fitting is an additional training cost;
equal fit budgets are not a claim of equal wall-clock cost.

Report discrimination and forecast errors on independent, verified changed
pairs: MAE of the predicted actual lift and Brier score of the new-stop
score versus its binary observed event. Compare against the fixed raw
forecast lift and stop-delta proxy (not a calibrated probability) and
scratch/other declared controls on identical cases.
Report separate event counts, paired coverage and unavailable evidence.
A lower error does not by itself prove a better decision, safety or
transferable execution authority.

## Calibrate a selective risk rule

Keep model fitting on pair-train data and rule selection on calibration
data. Raw proposals remain fixed, so collect one actual paired calibration
log per target (128 cases × two resets each, 512 planned resets total) and
reuse it for the three predeclared wave rule fits, not as three independent
replications. For each wave, score the nine fixed rules formed by
predicted actual lift at least 0.02, 0.05 or 0.10 and predicted new-stop
risk at most 0.05, 0.10 or 0.20. Apply a rule only when the two candidates
differ and remain legal; otherwise retain the fixed heuristic. Rules are
scored from the already measured independent calibration pairs, not from
predictions alone or new actions on those cases.

Eligibility requires at least 16 paired verified changed selections,
conditional mean measured lift at least +0.02, strictly positive paired
bootstrap lower bound and no newly stopped learned case. A recovered stop
cannot offset a new one. Use the fixed paired-bootstrap convention and
preserve unavailable pairs in the denominator audit. Select the eligible
rule with the highest full-panel mean actual gain; exact ties retain fixed
grid order (increasing lift threshold, then increasing risk maximum). On verified pairs where the rule keeps the heuristic the gain
is zero, but an unavailable pair is not an observed zero. If no rule
qualifies, abstain to the heuristic. Calibration fits a decision rule,
never additional risk-model labels. Repeated looks across thresholds and
waves are descriptive for these frozen panels, not independent statistical
generalization evidence.

## Promotion on validation only and source retention

Freeze the risk model identity and calibrated rule before validation.
Compare the complete resulting target policy against its current selected
incumbent, initially the heuristic. Collect one separate validation pair
log per domain for risk metrics (768 planned resets total). On the target,
execute fresh owned transitions for each policy's legal pre-action
choice; the separate pair log supplies diagnostic risk metrics only.
Those outcomes do not influence the choice. Each wave's validation decision
is separate from calibration evidence; retain the exact older incumbent on
refusal. Apply the unchanged
[P1 progression gate](../src/transfer_lab/progression_gate.rs): at least
64 verified paired outcomes per required comparison, target mean lift at
least +0.02 with bootstrap lower bound strictly greater than zero, source
retention lower bound at least -0.02, and no increased stopped count or
candidate-only newly stopped outcome on either required validation panel.
Malformed/asymmetric evidence is refused; symmetric unavailable pairs
remain counted and insufficient paired evidence fails the gate.

Keep the immutable raw source policy and its source-panel anchor separate
from the target rule. Measure raw source retention of the raw target
predictor against that source anchor, not against an abstention-blended
target report. The additional source-risk
retention gate requires at least 16 paired verified changed source cases,
recipient new-stop Brier at most immutable source risk Brier +0.02 and
recipient lift MAE at most immutable source risk MAE +0.05. Additionally
require positive and negative new-stop labels in the source and cumulative
target training pairs, and both classes in the source and target validation
changed pairs; insufficient class support is not demonstrated risk
discrimination. Report both
source risk errors separately. A target that abstains does not demonstrate
retention of its underlying numeric predictions. The immutable source skill
itself is never replaced. Risk forecast
retention, paired utility improvement and eligibility for model/skill
activation are different observations. There is no live activation.

## Independent final and measured report (portable Rust; native Windows pending)

Freeze model/rule/incumbent identities and all promotion decisions before
using the final panels. Collect the independent final pair log once per
domain (768 planned resets in total). Evaluate selected and control policies,
raw source retention and pair-risk errors separately on fresh final cases. Final
measurements are for evidence only and cannot choose a new rule, promote
a rejected model, weaken a threshold or justify tuning P1/P2 final
panels. A failed or inconclusive result remains visible.

Record source revision and panel/family digests; raw checkpoint training
provenance and hashes; pair receipts; all attempted baseline/learned
executions and verified/unchanged/unknown/interrupted counts; risk-envelope
identity, fit counts, replay/target exposures, calibration coverage and
nine-rule choices; wave validation decisions/selected hashes; final paired
utility and separate outcome metrics, new stops, risk Brier/MAE and source
retention. Report two simulated executions per measured pair: 1,152
planned pair-train resets, 512 calibration, 768 validation pair-log and 768
final pair-log
resets, plus any additional raw-anchor/control executions. These are
planned costs, not measurements. Reusing an exact pair log for scoring does
not create a new experiment or execution. Include fitting cost; do not
assume a data-, compute- or latency-saving result. Report paired verified
denominators separately from fixed panel allocations.

Run `reflexcore learning transfer-risk` without other arguments. P3
reconstructed the exact P2 raw source and both raw replay weight hashes from
P2 Train only. Fresh source risk training supplied 150 verified changed
pairs in three batches of 50; the in-memory risk envelope was 4,030 bytes,
with 1,016 raw weight bytes. Both recipients decoded the same exact source
risk model. Across the new study there were 1,152 training pair resets,
512 calibration pair resets, 768 validation pair-log resets, and 768 final
pair-log resets, in addition to independent policy/anchor test executions.
Unavailable and unchanged pairs did not create risk labels.

| Recipient | Verified changed pair-train waves | Cumulative | Calibrated rule / promoted |
|---|---:|---:|---|
| DispatchBench | 22 / 23 / 22 | 67 | None / 0 of 3 |
| ProofBench | 25 / 24 / 31 | 80 | None / 0 of 3 |

All 54 fixed calibration-rule evaluations refused eligibility. Dispatch
wave 2 had at most seven selected verified changes, below the fixed 16
minimum; ProofBench rules introduced new stops. The actual target policies
abstained and the prior checkpoints remained unchanged. The separate
source risk noninferiority metrics passed, but the raw adapted source
policy also introduced new stopped cases on independent validation.
No gate was relaxed.

On the independent final changed-pair risk metrics:

| Recipient | Verified changed / positive new-stop | Replay risk Brier | Scratch Brier | Training-only prior Brier | Replay lift MAE / raw lift MAE |
|---|---:|---:|---:|---:|---:|
| DispatchBench | 49 / 6 | 0.11542 | 0.11264 | 0.10920 | 0.64907 / 0.57874 |
| ProofBench | 61 / 3 | 0.04825 | 0.04722 | 0.04735 | 0.74458 / 0.70160 |

The replay risk Brier is slightly below the raw stop-delta proxy
(0.12247 / 0.04918), but does not beat scratch or the training-only
constant prior. At the diagnostic risk threshold 0.1, the replay head
flags only 1 of 6 DispatchBench new stops and 0 of 3 ProofBench new stops.
That is insufficient evidence of risk discrimination. For the unselected
raw target policy, independent verified-only utility lift vs heuristic
is +0.04673 and +0.25358, with 6 and 3 candidate-only stops respectively
(120/128 verified pairs in each final panel). The validation-selected
policies have zero delta and zero new stops because they retained the
heuristic, not because the learned risk model became safe.

The frozen source risk predictor's final changed-only Brier/MAE were
0.01908/0.35634 on 96 verified changed pairs (2 new stops).
Adapted replay risk Brier/MAE were 0.02366/0.25632 for DispatchBench
and 0.02046/0.28661 for ProofBench; the source itself was never replaced.
These metrics are descriptive and separate from policy qualification.
The next study needs informative new verified examples and improved
pre-action risk discrimination, not a threshold change on this final panel.

Exact portable module suite: 113/113 tests. Four deterministic CLI-contract
witnesses, no persisted state, P0/P1/P2 output byte-identical to their prior
runs. Native Windows qualification remains pending.

Acceptance checks independently verify fresh panel separation, exact paired
evidence and changed-case label filtering, finite/bounded numeric envelope,
immutable source identity, replay and fit bounds, calibrated-rule eligibility,
strict validation (including the separate source-risk retention gate) and
rejected-selection preservation. Passing these
integrity checks does not prove a quality gain.

The [World State](WORLD-STATE.md), [Cognitive Router](COGNITIVE-ROUTER.md)
and [Skill Registry/SDK](SKILL-SDK.md) retain their existing authority.
The [Oracle/Game X evidence boundary](TRANSFER-ORACLE-BOUNDARY.md) still
requires a separately qualified, authorized observation and independent
settled effect before any future real-environment sample could be admitted.
P3 uses no real CoC/game, desktop, external agent or model, private
history, screenshots, coordinates, click replay, permission transfer or
persistent experience/weight store. It adds no executable skill, control
mechanism, live policy or installation claim.

Follow-up [P4 evidence acquisition](TRANSFER-ACQUISITION.md) compares
label-blind targeted sampling against uniform collection at matched reset
and optimizer budgets on fresh synthetic task families. It does not
retroactively tune P3 thresholds or change the incumbent.
