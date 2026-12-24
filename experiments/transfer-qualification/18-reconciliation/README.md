# 18 — Atomic effect reconciliation versus a split-resource receipt

The goal is not to retry an unknown desktop effect. It is to distinguish effects whose outcome can be independently established from effects that must remain unknown after interruption. This extends study 17 without changing production authority.

## Fixed panel

48 physical, disposable roots (2 adapters × 6 boundaries × 4 repetitions); 40 real child process self-exits with code 73. Two fresh read-only inspections per root, no domain mutation. SQLite WAL/synchronous FULL. File arm performs exclusive creation, file fsync and directory fsync, then records exact file identity, size, timestamps and digest. Atomic arm writes the generated effect and the exact operation-bound receipt in the same SQLite transaction. Authority is reserved separately before the effect.

| Result at read snapshot | Atomic DB | File + DB |
|---|---:|---:|
| NotStarted | 4 | 4 |
| NoCommittedEffect | 12 | 0 |
| Unknown | 0 | 12 |
| Verified | 8 | 8 |

Eight file cases had expected bytes after the file effect but before receipt commit, and a weak digest-only observer would wrongly treat them as verified despite the missing receipt. Independently generated identical bytes after a crash before any file effect provide a decisive false-positive example. A published-and-later-removed file and a never-created file also share the same weak observation. These are provenance counterexamples, not evidence that a different stronger witness is impossible.

Final source SHA256 67a4056cbd7f7fdb70573854402f5ac17c08e85a0807f5858f6378ade15c1d18. Final result SHA256 e06889559959c63a92e69f3809a967aab6417d2e04e48505c8cc326330cfe06f; two complete final panels were byte-identical. 43 unit test groups (25 implementation, 10 independent skeptic, 8 independent resource witness) passed, including live held-open writer and competing read/dispatch, stale second readback, altered declaration, physical replacement and nonregular path, malformed receipt, duplicate rows and no replay. The independent history witness also reproduced byte-identically.

## Independent review and repair

The initial source is retained as reconcile-prequalification.py. Independent review identified that a self-consistent caller could alter namespace/op or adapter without violating the root/DB identity and reserve a second operation. Fixed by persisting the complete fixture authority and checking it inside the same writer transaction before reserve and again before effect. The negative control proved changed namespace/adapter cannot write. Additional review identified implicit database creation if the path disappeared and a dangling symlink evading the foreign-file check; existing DB connections now require mode=rw, and a dangling symlink fails closed. All final tests were rerun, not merely the original panel.

NoCommittedEffect means **at the committed read snapshot**, not proof of process death or future absence (a live writer can still commit); it is not replay authorization. NotStarted is equally a snapshot label. All existing reservations refuse dispatch, regardless of classification. No grants are extended; all authority and data are generated for the experiments. Independent controls use their own generated roots and schemas. Read-only here refers to domain objects; SQLite can create ephemeral shared-memory bookkeeping.

## Reproduce

    python -m unittest -q test_reconcile independent_skeptic independent_resource_witness
    python experiment.py --out run-a.json
    python experiment.py --out run-b.json
    cmp run-a.json run-b.json
    cmp run-a.json result.json
    python independent_counterexample.py > control.json
    cmp control.json independent-result.json

No Windows native execution, production adoption, training, power-cut simulation, malicious same-root database rollback or hostile concurrent path writer qualification. File+DB is not made atomic by the database receipt. This is a cooperative owner prototype; no signature/authorization or sandbox claim. Integration action: choose the effect adapter's actual transactional boundary; preserve Unknown for independent resources and expose read-only classifications only.
