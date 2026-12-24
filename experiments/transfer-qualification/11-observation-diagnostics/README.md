# Storage-repair-v3 frozen target holdout: post-hoc diagnostic only

This separate audit does not train/retrain a model, tune a representation,
choose a new policy, reclassify missing/interrupted results or create new
heldout evidence. It revisits the already evaluated fixed target holdout.
No source/SQLite holdout is re-executed; the target uses actual owned Linux
file bytes. No production files or user data.

Input: exact original cross-adapter study directory and `result-4`. The
script imports the exact original study/readback verifier without writing
bytecode or modifying originals. `study.cases()` must reconstruct the
previous committed manifest exactly. Frozen observation, training, choice,
receipt and preregistration commitment IDs checked. Before/after SHA-256
snapshots of original Python/predeclared materials and result-4 JSON match.
Each of the six legal alternatives executes in a fresh owned temporary
FileAdapter root using the original executor/verifier. An independent
mask-arithmetic calculation corroborates logical counts/effect metrics;
no pure estimate is accepted as an actual witness. The same bytes/case
state are reset between alternatives.

Reproduce from this directory:

```sh
mkdir -p owned-temp
PYTHONDONTWRITEBYTECODE=1 TMPDIR="$PWD/owned-temp" python3 diagnose.py ORIGINAL_STUDY_DIR > diagnostic-report.json
python3 diagnostic-marginals.py ORIGINAL_STUDY_DIR diagnostic-report.json > diagnostic-marginals.json
sha256sum -c SHA256SUMS
```

Measured repeat: both runs of `diagnose.py` on this host produce exact
matching report bytes (SHA dee7b6db8bc95960686d14332cdd61502c64b73ac51364d3776ff59894cee6b7).
Across 128 frozen target cases × 6 actions (768 action receipts):
684 Verified, 48 Unknown, 36 Interrupted. 114 cases have all six
verified effects; 14 remain unavailable. Every one of 684 verified
effect metrics agrees with independent analytical mask/tick check.
All 640 original frozen selected receipt records (5 arms × 128) exactly
match their fresh diagnostic action replay witness; no old evidence changed.

## Oracle and frozen choices

Oracle is the per-case max actual verified utility across all six alternatives,
available only after executing them. It is not a deployable chooser (the
current true byte state is not in the inference input). "Reachable oracle"
restricts each group of bit-identical f32 candidate features to its lowest
ID because the frozen deterministic model/heuristic ties by lower ID.
This is a tie-rule upper bound, not a proof of learnability by P0's MLP.

All trained and heuristic arms choose identical actions on all 128 target
cases: action 4 in 124, action 2 in 4. In 114 verified cases: 111 action 4,
3 action 2. Same actual utility and progress for all four arms.

| Diagnostic | Result |
|---|---:|
| Full oracle mean utility | 0.758361 |
| Tie-rule reachable oracle mean utility | 0.758361 |
| Frozen trained / heuristic mean utility | -0.017901 |
| Mean complete/reachable oracle regret | 0.776262 |
| Frozen utility differs from reachable optimum | 76/114 |
| Frozen reaches oracle-optimal utility | 38/114 |
| Largest single-case regret | 1.5375 |
| Untrained mean utility / oracle regret | -0.190245 / 0.948606 |

Full oracle lower-ID choices 0:4, 1:1, 2:74, 4:35; some equal-utility
cases have multiple optimum actions. Tie-rule restricted oracle identical.
Every frozen choice is the lower-ID member of its duplicate group.

All 128 observations include some feature-identical candidates, notably
2/3 (direct rewrite order). There are 14 verified cases with different
actual outcomes within a duplicate group (2 conflict in stopped),
but zero losses of the highest-achievable utility due to lower-ID tie.
Thus the measured large regret is **not forced by exact feature aliases**.

For post-hoc mechanism control only, actual verified means of each fixed
alternative (none promoted or selected as a new policy):

| ID | Mean utility | Progress | Stopped count (114 verified) | Cases tied for best utility |
|---|---:|---:|---:|---:|
| 0 | -0.174661 | 0.787282 | 79 | 4 |
| 1 | -0.148963 | 0.795755 | 77 | 5 |
| 2 | 0.735015 | 1.000000 | 0 | 75 |
| 3 | 0.735015 | 1.000000 | 0 | 75 |
| 4 | -0.017901 | 0.832428 | 76 | 38 |
| 5 | -0.387043 | 0.718906 | 96 | 0 |

## Mechanism and training-label diagnostic

The frozen target workload is bounded to 8–16 records with a 16-tick budget,
so direct rewrite IDs 2/3 cover every record by construction. Fresh
independent effects confirm all 114 available cases finish exactly.
Stale-selective ID 4 only repairs prior-observed incomplete records, so
any prior-complete but now-incomplete record is omitted. Independent
check: **all 76 verified cases with stale false-complete records stop on ID4,
and no other case does**. This does not require inventing labels.

Exact f32 heuristic ranks reconstructed 128/128 frozen choices. Its
old-mask coverage is equal for ID2/ID4, cheap estimated effort/resource
strongly favors ID4 on 124 cases (including every one of those 76 stale
false-complete cases). In the only 4 cases where all old records were
incomplete the descriptors tie and lower ID2 is chosen. The learned arms
make identical selections; we have not reconstructed model forecasts or
diagnosed a particular optimizer failure (that would require refitting).
Existing selected training witnesses do include positive direct repair
effects, so missing training exposure alone does not explain the collapse:

| Training panel | Direct IDs 2/3 verified | Direct stopped | ID4 verified | ID4 stopped |
|---|---:|---:|---:|---:|
| SourceTrain | 76 | 0 | 36 | 23 |
| TargetAdapt | 20 | 0 | 8 | 6 |

Direct source mean utility ID2/ID3 +0.801535/+0.804825; target
+0.743750/+0.752083. Selective ID4 source +0.003147, target -0.147434.
These are unadjusted action-specific marginals across different training
cases, not paired causal action comparisons.

Worst frozen case 274945015856: age 5, 10 records, prior incomplete 7,
current incomplete 5 (3 falsely complete). ID2 witnessed
[1, 0.625, 0.208333, 0], utility 0.791667. ID4 witnessed
[0.4, 0.4375, 0.145833, 1], utility -0.745833. Both estimate old coverage
1, heuristic scores ID2 0.19297 and ID4 0.31838. Regret 1.5375.
See diagnostic-marginals.json for the exact features and other examples.

Interpretation: cross-adapter acquisition works on owned fixtures but
the current learned selector does not distinguish the valuable direct
repair action from the cheaper risky stale-selective action with sufficient
quality. Descriptor ties do not force the observed optimum loss. This
particular task also has a simple complete-rewrite mechanism because the
budget covers all records; its quality as a discriminative *general transfer*
task is limited. Do not select ID2 from these heldouts as a new evaluated
policy. If a separate future study is authorized, predeclare a new
observation schema handling stale coverage risk/current-state evidence and
a fixture family with meaningful budget tradeoffs, include cheap direct
baseline, and freeze new cases before fitting. No new training performed
or policy promoted by this diagnostic.

## Independent minimal partial-observability control

`partial-observability/alias_witness.py` and its `report.json`: two separately generated pairs, SQLite six records and file eight records, identical prior complete mask and age, same candidate features and actual independent prior readback; actual current incomplete record differs. All 24 candidate effects verified. Old incomplete record correctly selected in A; in B the old record is complete and a different actual record is incomplete. Best action differs (manifest-only vs fresh probe). Irreducible equal-weight mean oracle regret for a single feature-only action: .046875 SQLite, .0625 files. This is a deliberately constructed counterexample, not frequency estimation. One fresh probe of the previously incomplete record distinguishes the pair, but does not reveal the entire missing state. Charge that probe and preserve Unknown in future experiments. No training or old holdout tuning.

## Historical review

`historical-review/`: exact storage-repair-v3 report/phase/choices/receipts independently re-evaluated, all 1,280 selections matched receipt IDs. Both actual regression groups pass. Historical decision DECLINED (not retroactive preregistration): all strongest baselines tie all 128 target decisions; 114 verified ties and 14 unavailable, so no strict improvement or admission despite changed artifact hashes. Original evaluator's REVIEW_ONLY is not eligible activation. Use prior cross-adapter report files, not private or product state.
