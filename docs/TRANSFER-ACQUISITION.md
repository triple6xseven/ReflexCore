# ReflexCore skill transfer: P4 label-blind evidence acquisition

For live Windows decision receipts see [Replay decision qualification](REPLAY-DECISIONS.md). Those observations use a separate search task and have no place in this synthetic sampling comparison.

**Status: predeclared synthetic study; measurements pending.** Source:
P3 at `8cfbbf6c238edbd5d50779648362d5ae559865f1`, tree
`a23015270eba4ad0e5d688333a7841b72d210a2b`.
[P3 paired-risk prediction](TRANSFER-RISK.md) separated actual utility lift
from the risk of a newly stopped case. No P3 challenger was promoted. P4 asks
whether selecting informative, unlabeled observations can improve scarce
new-stop evidence and prediction at the same acquisition and fit budget as
uniform sampling. This is a forecast/evidence study, not policy qualification.

## Frozen study design

Reconstruct the same frozen P3 **source pair-risk model from P3 source Train
only**, preserving the [numeric risk model](../src/transfer_lab/risk_model.rs)
contract and exact weights identity. Reconstruct the frozen P2 raw target
predictors only from P2 **Train**, as in the
[P3 study](../src/transfer_lab/risk_study.rs). No earlier calibration,
validation, final outcomes, chosen rule or private history is used in
fitting or choosing evidence. Both acquisition arms in a target domain
start from identical source-risk bytes; the same immutable raw predictor
proposes the learned alternative in each family throughout.

Use two fresh, separate, owned in-memory families: **AssemblyQueue** (bounded
abstract assembly/queue work) and **ReceiptDesk** (dependent abstract work
with receipt checks). Neither is an installed Studio queue or real file
workflow. Each domain has three disjoint 256-case acquisition pools (one per
wave), then a separate 512-case holdout. Freeze their source/case/feature
identities, seed schedule and acquisition/fit budgets before fitting; exclude
overlap with earlier studies or any other P4 split. The same pool is available
to both arms at a wave. These are case allocations, not witnessed labels.

From each pool, consider only changed, legal heuristic/learned proposals
using the [P2 proposal comparison](../src/transfer_lab/selective_policy.rs)
and [P3 pair features](../src/transfer_lab/risk_evidence.rs). The eligible
set is established **without** observing effects, witness availability,
new-stop labels or simulator hidden state. An unchanged proposal does not
consume the pair-acquisition budget. If fewer than 48 eligible cases exist,
refuse that comparison rather than silently shrink it.

## Matched acquisition and training

At each wave both arms choose exactly 48 distinct eligible pairs, with no
within-arm replacement. The uniform arm uses predeclared seeded ranks.
The targeted arm selects three disjoint groups of 16: highest predicted
new-stop risk; greatest uncertainty (risk closest to 0.5); then
farthest-first diversity, maximizing the minimum normalized Euclidean
feature distance to the entire already selected cohort. Ties use seeded
rank then case ID. Scores use only the arm's preceding-stage risk model
and eligible pre-action observations. The active scores update after each
arm's fit, not after unobserved evidence. Selection can overlap between arms, but an overlap is counted
as an acquisition in both. The selector cannot access the held-out panel or
actual paired outcomes for unselected cases.

For each selected pair, independently reset and execute the heuristic and
frozen learned alternative in the disposable simulator, twice per pair.
Verify the identical initial observation, legal choices and both actual
settled effects. Record exact pair identities and witness classes. For a
verified changed pair, the P3 label is actual utility difference and binary
`new_stop` (learned stopped, heuristic did not). Unknown/interrupted pairs
provide no label. Invalid/asymmetric evidence is refused. No replacement
case is sought after a lost label: the attempted pair still uses its budget.

Report pool size and eligible count; selected and unique attempted pair IDs;
verified changed, unknown, interrupted and invalid counts; positive and
negative new-stop labels and event fraction. Do not equate repeated samples
with additional independent evidence.

The selected verified labels receive exactly 48 training presentations
per epoch, using deterministic cyclic repeats of the verified labels of that
wave if fewer than 48 are available. Each arm fits for 32 epochs from its
own preceding checkpoint. Empty verified evidence fails the study comparison closed, not a
fabricated label or an extra request. Thus both arms have identical
planned acquisition cost (48 pairs × two resets per wave) and nominal fit
exposure (48 presentations × 32 epochs). Compare unique verified labels,
actual fit steps, repeats and measured costs separately. Different verified
label counts or class proportions are part of the observed acquisition
result, not a reason to top-up or tune the budget.

## Holdout-only forecast comparison

Freeze all three wave checkpoints and the unchanged source prior before
evaluating the separate holdout. This fixed 512-case panel per domain is
never used in acquisition, training, sample/budget tuning, threshold
selection or deciding which checkpoint to keep. Independently execute all 512 paired synthetic cases in each domain once
and use that same witnessed pair log for all frozen checkpoints. Score
only verified changed pairs, reporting coverage, positive/negative labels
and unavailable/unchanged counts against the fixed panel denominator. No imputed labels.

The predeclared primary comparison is **wave-3 new-stop Brier score** on
the same independently verified holdout pairs, targeted minus uniform
(negative favors targeted), for each domain separately. Also report
paired Brier difference versus the unchanged frozen source predictor,
source training prevalence and a common uniform-training prevalence
constant comparator (active training prevalence is descriptive only), and the same
measurements after waves 1 and 2 as descriptive progression. Use the fixed
2,000-replicate paired bootstrap 95% interval, resampling complete per-case
score differences rather than independent arm means. Preserve losses and
ties as well as improvements. Do not select the best-looking wave afterward.

At fixed risk-score threshold 0.1, report recall and precision, with
denominators; report area under the precision-recall curve (AUPRC,
step-weighted average precision with equal-score ties grouped) across
thresholds and actual-lift MAE. Retain null/unknown where the measured class
or denominator cannot support a statistic. Brier is squared forecast error
against the binary event; it and other discrimination metrics on these
finite synthetic panels do not establish calibrated real-world
probabilities, safer execution or skill admission. Multiple wave/domain
looks remain descriptive evidence.

## Measured report (portable exact source)

Record exact revision, frozen source/raw checkpoint and pair-feature
identities; each domain and wave's pool/selection digest and actual
acquisition resets; unique verified labels by class, repeat counts and fit
steps; holdout verified/unknown/interrupted/unchanged counts; prior, uniform
and targeted metrics; per-wave paired Brier differences and intervals,
fixed-threshold recall/precision, AUPRC and lift MAE. Include exact fit updates
and simulator reset counts (not nondeterministic wall-clock timings), and refuse empty/invalid comparisons. Preserve all
negative or inconclusive outcomes.

| Domain | Wave 1 | Wave 2 | Wave 3 primary Brier difference / interval |
|---|---|---|---|
| AssemblyQueue | +0.03672 | −0.00062 | +0.10728 [0.04464, 0.16844] |
| ReceiptDesk | −0.00185 | +0.00341 | +0.00093 [−0.00014, 0.00233] |

**The targeted acquisition hypothesis is not supported.** Each domain
consumed 288 selected pairs across both arms (576 independent resets),
with 4,608 presentations / 288 optimizer updates per arm. Separate
holdout execution consumed 1,024 resets per domain. Initial source risk
checkpoint and all three source-training receipts match P3 exactly; only
five positive examples were available in its 150 changed verified pairs.

| Domain/arm | Unique verified training pairs | New-stop labels | Final Brier | Final AP | Final lift MAE | Recall / precision at .1 |
|---|---:|---:|---:|---:|---:|---:|
| AssemblyQueue frozen source | — | — | 0.31316 | 0.39043 | 0.75650 | 1/56 / 1/1 |
| AssemblyQueue uniform | 130 | 52 | 0.18354 | 0.66111 | 0.59636 | 53/56 / 53/120 |
| AssemblyQueue targeted | 130 | 56 | 0.29082 | 0.61802 | 0.78962 | 56/56 / 56/171 |
| ReceiptDesk frozen source | — | — | 0.02902 | 0.02470 | 0.54636 | 0/6 / undefined |
| ReceiptDesk uniform | 138 | 8 | 0.02853 | 0.19988 | 0.63753 | 1/6 / 1/20 |
| ReceiptDesk targeted | 136 | 5 | 0.02946 | 0.10672 | 0.52062 | 1/6 / 1/15 |

AssemblyQueue holdout had 171 verified changed pairs (56 positive),
324 unchanged, 9 changed unknown and 8 changed interrupted. ReceiptDesk
had 206 verified changed pairs (6 positive), 286 unchanged, 9 changed
unknown and 11 changed interrupted. Uniform adaptation on AssemblyQueue
improved over frozen source and the shared uniform-training prevalence
Brier (0.22550); the targeted arm did not beat uniform and scored worse
than that simple prior. ReceiptDesk's rare class remains insufficiently
identified: both arms caught only one of six new stops and the Brier
interval spans zero. Neither changed selection or promoted a policy.

All 139 portable Rust tests passed (26 new), including exact frozen panel
separation, invalid and unavailable evidence, score ties, matched optimizer
budgets and independent acquisition. Five deterministic CLI-contract
witnesses passed; P0–P3 outputs byte-identical to their prior runs. P4
report SHA-256 `97d9f990d0a6d9a20785a5efaf02e6016153d41217f179a590addeb3375f9714`.
The portable run does not qualify the native Windows CLI; its CI is pending.
No live model or runtime was changed. The results favor investigating
more informative pre-action observations and an explicit prior/calibration
method instead of using uncertain risk rankings as the sole acquisition
signal. No threshold, cohort or budget was changed after this holdout.

Acceptance checks verify label-blind selection and non-overlap, exact
acquisition/repetition budgets, independent paired receipts, deterministic
checkpoint identities and no holdout use before final evaluation. Passing
integrity checks does not prove the targeted arm improves. This study has
no promotion decision, no admission or activation, and no implication for
real gameplay or desktop control.

The [Oracle/Game X evidence boundary](TRANSFER-ORACLE-BOUNDARY.md),
[World State](WORLD-STATE.md), [Cognitive Router](COGNITIVE-ROUTER.md) and
[Skill Registry/SDK](SKILL-SDK.md) remain unchanged. The experiment uses no
actual game, account, application action, coordinates, screenshots, private
history, live runtime files, external agent or persistence; it grants no
new permission. Any later real evidence acquisition would require its
own explicit authorization and independent verified effect.
