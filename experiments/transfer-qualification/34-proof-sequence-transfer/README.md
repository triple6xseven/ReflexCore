# Study 34 — learning a complementary proof sequence

Research evidence only. Production source **818ffb4a6892de26c8e8aa56ca924e1db98f4fa8**; previous evidence **84cd9f5742e7d412dd39c1627725f802ba9ed128**. No production, Studio, controller, game input, live observation or learned-policy registration.

Study 33 established that two individually useless read questions can together settle a proof obligation. Here two **distinct, explicitly approved** proof routes each need two complementary facts. A fixed proposal orders the questions of both routes. A route starts only with enough budget for both reads and owner permission; early non-true stops that route, and a distinct owner-authorized fallback may be considered. A positive fact from each of different routes is not a valid pair. Even two nominally positive receipts need actual owner-bound compatibility and independent terminal verification.

## Components and measured evidence

- **file/**: 200 unique generated seed episodes, both budgets / nine order proposals, 3,600 fresh physical file copies. Terminal witness reads output bytes separately. 180 unknown terminal results preserved. Original exact raw witness can be restored losslessly from compact text and canonical case rows; the full generated panel replays bit-identically.
- **sql/**: 200 unique generated seed episodes, same matched panel of 3,600 fresh physical database clones. Independent read-only verifier, 216 unknown terminal outcomes; exact initial/terminal receipt reconstruction. Owner settlement hint can be stale/invalid, so never count it as terminal evidence or permit automatic execution. No cross-bundle splice or overwrite; regenerated full receipts hash pinned.
- **policy/**: preregistered shared two-head 25-term, 50-parameter linear predictor of completion and work, with equal target update counts, source-initialized, scratch, shuffled source, native, deterministic calibrated rule and no-read controls. Freeze before scoring; all issued scopes and work preserved; no activation. Actual generators use disjoint seed holdouts **from the same designed families within each adapter**, not a changed held-out family despite initial protocol intention. Distinct file↔SQL adapters, no live transfer.
- **scorer/**: independently implemented allocation-free native Rust scorer, pinned finite artifact, cost schema, fixed eligibility, exact binary64 and frozen shadow-choice replay. It is not a proof executor.
- **contract/**: reuse Study 32 typed facts in an allocation-free route gate with full-pair reservation, exact ticket/receipt/clock/profile, early refusal, explicit safe alternative closure and independent verifier. Worst-case pair freshness/coherence span checked before paying a second query. Safe optional abstention rather than a speculative read; no execution.
- **game-x/**: actual generic read-only neutral Rust/managed checks extracted into synthetic replay; 24 managed scenarios, 73 assertions. Thirteen naive paired positives, only three qualified same-owner/current-frame combinations, ten false combinations refused. Both checks can use one ordinary owner OCR, not independent sensors, not independent task settlement or actual Game X evidence.
- **independent/**: physical counterexample for cross-bundle and cross-revision false positive, audited all 7,200 trace/cost pairs from separately recreated fixture states, independent coefficients/choices/bootstrap, independent route tests.

## Learned outcome

All four conservative model variants (warm, scratch, shuffled, native) chose the calibrated deterministic rule in **all 320 held-out budget rows** (160 unique episodes). No override/promotion. Raw point-model choices were frozen for diagnostics before outcome scoring.

| Adapter / budget | Fixed verified completion | Warm point verified completion | Fixed / point charged units |
|---|---:|---:|---:|
| File / 4 | 26/76 | 19/76 | 117 / 63 |
| File / 7 | 19/76 | 29/76 | 85 / 161 |
| SQLite / 4 | 17/74 | 20/74 | 58 / 92 |
| SQLite / 7 | 22/74 | 31/74 | 133 / 159 |

SQL / 7 raw point vs fixed improves 12 verified cases, harms 3; paired mean utility bounds +0.021875 to +0.121875, but paired seed bootstrap including unknowns crosses zero [−0.0671875,+0.203125]. File / 4 raw point loses seven previously completed cases. Higher completion at larger cost in some panels cannot justify replacing deterministic rule or claim retention. No favorable-subgroup activation; no more tuning on these rows. Declared logical work and cost normalization are adapter-specific, not actual milliseconds/CPU/RAM comparisons.

Rust matched all 4,184 numeric outputs and 640 point/conservative choices exactly from the frozen blind views. Independent weighted coefficient recovery, 4,160 policy choices, primary contrasts, bootstrap endpoints and actual trace accounting confirmed. Hindsight ceiling reveals potential utility headroom, not proof it is achievable using existing predecision features. See scorer/README.md. No result from hindsight is used as a model feature.

## Reproduce

Run `python3 reconstruct.py` first to restore byte-identical line-chunked case and compact witness files. Follow file README to restore full trace; regenerate SQL raw receipts from its deterministic fixture source. Model evidence reconstruction is in policy/README.md; reproduce stage/train/predict/score from the canonical case files and compare frozen hashes. Full blind/dev/sealed/decisions JSON are generated on demand, not redundantly committed. Rust parity runs on regenerated frozen policy files. See each component's README for current pinned source, commands and scope.

## Next milestone

The gate has not accepted a learned sequence. The useful next architectural change is a *conditional fact-level* predictor: forecast each typed query's independently witnessed outcome given admitted preceding facts, then use a bounded exact planner over a declared coherent proof route. A terminal plan label alone is not knowledge of its individual parts. Do not treat skipped questions as observed negatives or synthesize missing counterfactuals. A new task family and independent evaluation, matched budgets, deterministic lookahead and equal target updates are necessary. The existing World State and skill verification owner remain authoritative; see owner.md. No second runtime or extra Game X poller.
