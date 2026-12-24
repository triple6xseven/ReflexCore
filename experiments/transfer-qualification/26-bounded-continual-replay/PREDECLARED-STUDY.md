# Study 26 — bounded continual residual replay

The study is offline and review-only. It uses generated, owned file and SQLite workspaces, never a game or desktop session. Prior residual22 and base121 are reconstructed from previously authorized fit-only evidence, and pinned. No weight file is published.

- Fixed cohort: 64 cases per adapter per fit, calibration, evaluation role; all input-view orbit decontamination happens before physical executions; fault cases retained. Study25 evaluation serves only as retention diagnostic.
- Compare immutable base, immutable prior residual, fixed marginal order, warm current-only, warm replay, reset residual replay and scratch replay. All four fitted arms have the same SGD budget; mixed arms use half new data, half historical fit pairs, and the same new examples in shared update positions. Replay buffer selected by hash of case ID and pair (not label), 256 per adapter.
- Gate candidate is warm replay over fixed marginal, with thresholds 0,.005,.01,.02,.04,.08,.16,.32; select first admitted per adapter, at least 12 verified overrides, no unresolved overrides, zero harmful overrides, net gain per attempt >.001. No evaluation outcome available to calibration. Missing effects are unknown, not zero utility.
- Freeze source, model and calibration pins before final evaluation; independent reviewer observes freeze before release. Read the prior heldout for retention only after fitting. Every evaluated policy actually executes in an owned fresh work area, with the same two independent current-bit observations reused by all arms; each result independently verified. All-order references are reporting only.
- Study remains REVIEW_ONLY even when other arms appear better. No integration, model activation, or extrapolation to real desktop tasks.

This document restates the rules implemented in the pre-evaluation source pinned in freeze.json.
