# Study 36 — terminal settlement as a learning target

**Research only.** Six independent roles; baseline 68c574d64f5add0b9310dc356f22b5ad91626eb4. No production modification, activation, real user/game inputs, or Windows native execution. [Protocol](PROTOCOL.md) was frozen before acquisition. [Owner boundary](owner-boundary.md) identifies the real missing provenance contract.

Study35 optimized estimated probability of positive local fact receipts. Independent settlement can still fail after every local receipt is positive. Study36 predicts P(verified T/F/U | all local T, predecision context), multiplies the terminal T probability with the common conditional fact chain, and still performs a separate independent terminal readback. The candidate cannot authorize execution. The planner reserves the whole route and never runs a fallback after all local T even if settlement fails. Actual F/U labels are not fabricated for unqueried or incomplete routes.

## Data and controls

672 cases, 1,536 acquisition trajectories, 2,695 recorded local query observations, 461 unique canonical terminal observations (309 T / 73 F / 79 U). File and SQLite materialize different physical receipt artifacts. The public coherence hint affects independent settlement production, not local query artifacts; it is imperfect, not an actual verifier. Training/validation cases are disjoint within each adapter. New seeds are disjoint from Study35; display IDs are reused study-locally and must be qualified by study + ID + seed when combining archives. Independent review found no shared test public route/fact signature even when ignoring coherence; one shared legacy signature across all splits. No old heldout outcomes were used. This is a new task cohort with 2→3 required facts, still within designed fixture families, not evidence of arbitrary real-game transfer.

The 36 binary64 parameters (288 B per terminal model) train only actual terminal rows. 40 pretrain and 20 target adaptation gradient updates; equal target exposure 1,480 file or 1,500 SQLite row presentations per warm/scratch/native/blind candidate. Native initializations and source initializations have different pretrain counts; no equal-total-compute claim. Fixed common empirical local fact model shared by all arms; empirical terminal table, constant terminal prior, all-T assumption, blind coherence ablation, guard, and no-read control. Native exact Rust policy enumerator uses no heap, <=85 policies and <=30 distinct local plus 2 terminal predictions; 1,024 Python/Rust exact policy matches and 108 independent exhaustive local+terminal T/F/U branch panels.

Before evaluation, independent auditor confirmed all 17 pinned files and absence of evaluation, census and summary. Freeze SHA-256 `fc4a71d5197cadc7303e9ee6a69c99a721f71d3f6989d44e12b03e86f0689181`.

## Heldout

3,456 physically executed fixed plans, 7,157 local queries, 1,529 independent terminal calls (across arms, not unique tasks); additionally 384 isolated canonical route census executions. In census, 172 routes reached all local T: 106 T, 44 F, 22 U. Thus 66/172 positive-local routes did not independently verify. The remaining 212 do not have a terminal label and are not treated as failure in the conditional scorer.

| Arm | Verified T (out of 384 budget-case pairs) | Charged units |
|---|---:|---:|
| all-T assumption | 116 | 1249 |
| constant terminal prior | 117 | 1209 |
| empirical terminal | 122 | 1214 |
| warm transfer | 121 | 1157 |
| scratch | 120 | 1214 |
| native | 121 | 1168 |
| blind coherence | 122 | 1243 |
| guard | 122 | 1214 |

The terminal-aware empirical control improves file verified T from 41 to 48 with 582→584 charged units (8 paired wins / 1 loss, utility difference +0.03594 with case bootstrap interval +0.00755 to +0.06797, unresolved-label sensitivity −0.16719 to +0.23906). In SQLite it gives 75→74 T and 667→630 units, case bootstrap crossing zero. Pooled evidence is promising for accounting for terminal risk, not universal superiority.

Frozen census (Brier summed over T/F/U, lower better, on identical observed support):

| Adapter (n) | constant | empirical | warm | scratch | native | blind |
|---|---:|---:|---:|---:|---:|---:|
| File (82) | .6310 | .5684 | .5510 | .5657 | .5727 | .6394 |
| SQLite (90) | .4566 | .4393 | .4607 | .4693 | .4775 | .4756 |

Warm transfer is promising on file prediction, but worse than empirical in SQLite. Pooled Brier warm−empirical +.00284 (worse; descriptive case-stratified bootstrap [−.02317,+.03134]). Warm saves 57 units relative to empirical, loses one confirmed T pooled; paired utility uncertainty crosses zero in both domains. The predeclared guard admits neither direction: 0/384 overrides, complete guard results exactly equal empirical. No active learned model justified. Units are logical work, not runtime/RAM.

The native owner must distinguish verifier invoked vs not attempted (e.g. stop before check), actual witnessed F vs unreadable U, and tie receipt to same admitted run and coherent prior ticket. There is no new runtime or skill admission here.

## Reproduction

`python3 reconstruct.py` restores hash-checked raw artifacts. `python3 audit.py` independently checks receipts, coefficients, policy, exposure and summary. `python3 -m unittest -v test_file_adapter test_sql_adapter test_settlement_model test_settlement_planner test_audit`; run Rust tests with `rustc --edition=2021 --test settlement_planner.rs -o planner-tests && ./planner-tests`. To rerun acquisition/evaluation, copy only the frozen source files and protocol into a new owned directory (no prior artifacts), then `python3 study.py freeze` and `python3 study.py evaluate`. A new run is not an independent experiment unless its predeclared cohort is changed before outcomes.

The original audit reproduced all 288 terminal coefficients and all 3,456 heldout choices bit-for-bit without importing the producer, and verified all exposure, receipt, frozen probability and summary records. 35 adapter/model/planner Python tests, 4 standalone Rust tests and 20 independent audit/mutation tests passed (59 total). See [audit-result.json](audit-result.json).

The default audit still requires exact reproduction. On a host with different math libraries, run `python3 audit.py --portable` to report exact coefficient counts and maximum absolute error. This explicit replay mode allows four binary64 machine epsilons of absolute roundoff only in recomputed coefficients and forecast probabilities. It checks the original frozen file hashes first. All 3,456 choices, labels, receipts and budgets must still agree exactly. Run the tests on a scratch copy after reconstruction.
