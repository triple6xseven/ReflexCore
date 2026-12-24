# Study 35 — portable conditional proof planning

**Research evidence, not admitted policy.** Production source at `a28c60c82c2f1230111ec80f5b9b0c763372310f`. Study 34's learned whole-order score did not qualify; Study 35 learns a smaller conditional fact-level distribution and uses one exact bounded planner for both learned and deterministic policies. This is not a new product runtime or game controller. It only uses generated, owned on-disk files and SQLite databases.

## What was implemented and verified

- 496 unique case IDs/seeds; two distinct query kinds per development route, **three required facts per held-out route** (a structural proof family shift, not merely new seeds). Two independently implemented physical adapters and independent terminal settlement; locally positive content can still be stale, mismatched or unverified. Query samples stop after F/U. The learner never fills in skipped labels; 1,835 observed training/adaptation facts (1,337 T, 306 F, 192 U) from 1,088 independent acquisition traces. Calibration excluded from training.
- 53 features, 159 finite coefficients (1,272 bytes binary64), T/F/U softmax. Matched target full-batch passes: 4,980 file and 5,740 SQL presentations per adaptation arm. Explicit history-blind ablation with identical observed labels and passes; source/native/shadow/empirical baselines retained. No test response was available before freeze SHA `7756f99f5c93690d0345da06fff400dfe3e4f89febcdc91f71bdbec707e4d831`; independent reader checked all 12 constituent hashes and outcome-free 2,240 plans before evaluation.
- Exact bounded Python/Rust planner, maximum 30 unique conditional predictions (36 native table reads without caching) and 85 policies for two three-fact routes, no heap allocations in the Rust planning core. One full route reservation at a time; stop on first non-true, fallback distinct with full remaining budget; all-T still requires independent verifier. Native parity: 1,024 varied policies and 108 independent enumerations of T/F/U paths; 3 Rust tests. This is algorithmic boundedness, not measured product latency.
- 2,240 physical heldout executions, 4,902 charged query steps, 998 actual terminal verifier calls (805 T, 90 F, 103 U across all arms). The terminal verifier does real extra work, so treating local all-T as verified would yield 193 false/unknown positives. Fixture tests cover cross-revision incompatibility, unknown and fresh receipt checks.
- Independent weight reconstruction exactly matched all 1,272 binary64 weights over eight artifacts; all frozen plans and 935 repeated same-plan executions matched full receipts, not only outcomes. The guard did not select a learned override in any of 320 heldout budget rows. See `independent_audit.py` and its reproducible audit output.

## Results

T counts and charged logical read units (80 case rows per cell). U remains separately counted; see `summary.json`.

| Domain / budget | Deterministic empirical T / work | Warm conditional T / work | History-blind T / work |
|---|---:|---:|---:|
| File / 4 | 22 / 172 | 22 / 180 | 22 / 167 |
| File / 7 | 40 / 337 | 39 / 336 | 35 / 317 |
| SQLite / 4 | 31 / 212 | 29 / 220 | 29 / 192 |
| SQLite / 7 | 43 / 347 | 44 / 367 | 45 / 356 |

Pooled warm vs empirical: 9 wins, 11 harms, utility delta −0.01171875; case-cluster bootstrap 95% [−0.041875,+0.017035], uncertainty bound [−0.208594,+0.203906]. Warm vs history-blind: 6 wins, 3 harms, 134 vs 131 T at higher work; utility −0.00171875, bootstrap [−0.020625,+0.018125]. Warm vs scratch −0.01046875. These do not establish superiority or transferable learned skill. The calibration guard rejected warm in both directions. No activation, admission, live game transfer, wall-clock speed or Windows effect claim.

Useful result: the independently verified bounded decision mechanism is reusable, but learned conditional scores are not yet better than deterministic empirical ordering. A subsequent fresh experiment must forecast **independent terminal settlement given a coherent compatible proof**, not treat marginal local T as terminal success. Integrate with current World State owner only after actual receipt provenance and independent replay/qualification, as described in `owner-boundary.md`. Do not reuse the heldout rows for threshold selection.

## Reproduction

`python3 -B reconstruct.py` restores original JSON byte-for-byte, refuses to replace nonidentical output. `python3 -B study.py audit-input` reconstructs the combined audit view. Run `python3 -B independent_audit.py audit-input.json --frozen-dir . --baseline empirical --candidate warm` and the warm vs blind comparison. All generated evidence files are compressed text under `payload/`; exact checksums in `payload-manifest.json`, freeze SHA in `freeze.json`.

`python3 -B -m unittest -v test_file_adapter test_sql_adapter test_model test_planner` (native parity test uses `rustc` on PATH or `RUSTC`), `rustc --edition 2021 --test planner.rs -o planner-tests && ./planner-tests`, `python3 -B independent_audit.py --self-test`. For fresh repeat, copy source and protocol into a new owned directory without the existing frozen/results files, run `python3 -B study.py freeze`, confirm the SHA before `python3 -B study.py evaluate`, then compare raw SHA256s. Do not remove the freeze in the archived folder. Study artifacts do not execute in the production runtime.
