# 14 — Owner-gated storage repair under a write cap

This independent fixture study is a follow-up to 13, where the unrestricted authorized rewrite baseline dominated. It asks a narrower question: does current-state observation help when writing even a correct record consumes a limited authorization budget?

All 192 cases were frozen before execution. Six arms reset the same exact case independently, using actual SQLite files or actual POSIX files in disposable owned directories (1,152 workspaces). The 144 cases per arm with known independent outcome are the same cohort. Each arm has 12 Blocked, 12 Revoked, 12 Unknown, 12 Interrupted. All arms triggered every scheduled fault. Unknown is never a label even when the diagnostic readback can see a write. No source, protected or unexpected output changes; no duplicate or unauthorized writes; every final witness available. The gate is a trusted in-process fixture, not an OS ACL or concurrent/crash-safe production authorization.

| Frozen policy | Complete / 144 verified | Mean utility | Mean verified writes | Mean verified ticks |
|---|---:|---:|---:|---:|
| Stale selective | 14 | -0.867017 | 3.0764 | 7.0764 |
| Authorized rewrite | 26 | -0.643651 | 4.0000 | 8.0000 |
| Static scan | 79 | -0.037239 | 3.0139 | 13.1597 |
| Prior-first scan | 80 | -0.029779 | 3.0069 | 13.0903 |
| Adaptive scan | 79 | -0.033382 | 3.0208 | 12.9653 |
| Observe then repair | 63 | -0.219211 | 2.7639 | 14.0417 |

Prior-first versus rewrite: +54 fully repaired, +0.613871 paired utility, 0.993 fewer write units, 5.09 more logical ticks. Adaptive versus prior-first: -1 complete, -0.003602 paired utility, 0.125 fewer ticks but 0.013889 more writes. Prior-first wins overall, but plain static scan is better on the inverted-prior family. This supports measuring before expensive changes and retaining simple baselines; it does not establish a learning or generalization win. The utility is predeclared, not money or physical time. No performance claim, real user file, gameplay, model fit or activation.

## Reproduce

Python 3 standard library only. Run from this directory:

```sh
python -m unittest -q test_cases test_policies test_owner_gate test_evaluate test_independent
python verify_negative.py --study-source . --expect-fixed
python study.py --out run-a
python study.py --out run-b
diff -qr run-a run-b
python compact_evidence.py run-a reproduced
diff -qr compact reproduced
```

44 unit-test groups passed (including 10 independent real-adapter controls) plus the three independent forged-receipt negative controls. Six complete generated JSON outputs matched byte-for-byte across two full runs; the initial frozen execution's complete rows also matched. The compact table retains every exact row and null value, including all refusals; full manifest, independently observed prior fingerprints, full evaluator and comparison subgroup outputs are reproducible from the included source. The compact summary omits redundant negative rows and subgroup comparison matrices, not underlying observations. Output hashes in compact/full-output-sha256.json bind full files; case_sha256 on each row was checked against the exact generated manifest. The frozen preregistration is unchanged; clarifications were made before recording outcomes.

Disposition: REVIEW_ONLY. No promotion or authority. Future tests should use the measured prior-first and static baselines in genuinely different owned tasks; split observations, permission, and verified effects instead of treating old memory as current truth.
