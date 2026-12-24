# Independent audit of same-session observation reuse

Read-only, offline, scoped to generated exclusive fixtures. The simulator is not a planner and must not feed its readback of hidden initial bytes back into policies. The verifier derives the expected planning and execution reads, checked state, physical write footprint and remaining budget from the case manifest, separately from the study executor. It checks the full synthetic receipt, read counts, event digest, post-state digest, planning readbacks, fitting feature-label rows, all-order coverage, and selected trial agreement. It also recomputes policy means, changed choices, pair denominators, and post-hoc headroom over the weight rule, separately for challenge and historical ordinary panels. It does not independently retrain each model, prove the fixture represents real users, or attest execution against a malicious producer. See the parent study for physical independent readback.

The run-a freeze hash was observed while the eval-receipts and report files did not yet exist. It pins the manifest, methods, training record and source, not a predeclared action for each case. Actions depend on live observations. A local sequencing witness is not a guarantee about when every syscall occurred.

Run on expanded output (Python standard library):

    python -B -m unittest -v test_independent_session
    python -B verify_study24.py /path/to/expanded-run --expected-freeze "$(cat pre-report-pin.txt)"

The 11 test groups include 4,608 generated three-mode counterfactuals, typed-field tampering, an exhausted budget, an untriggered fault, and an early unknown result before the execution ever needs either pre-read node. For the latter, moving two reads earlier saves zero against reread and costs two against stale; unresolved utility remains null. For a fully verified execution that actually visits the whole scope, reuse saves the redundant calls without waiving effect verification. On eight pre-existing generated controls (file and SQLite, all four statuses), the standalone checker matched 144 actual executions across the three modes and all six orders.

In the 24 challenge/retention run, 4,608 physical receipts were checked. Same-order warm reuse vs warm reread saved 233 logical reads across 128 evaluation selections; seven pre-read values were not consumed before an interruption. This is measured in logical adapter reads, not OS operations or wall-clock time. No promotion or native performance claim.
