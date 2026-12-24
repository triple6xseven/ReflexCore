# Study 25: fit a small correction while preserving a frozen learned skill

**REVIEW_ONLY. Clear improvement over prior learned decisions on the new cohort, but not over the strongest same-information deterministic comparator.**

Study21's exact 121 frozen parameters stay immutable. The new ranker is a 22-coefficient linear residual, trained on within-case pairs of independently verified utility values. The previous 13 input positions remain bit-identical; nine new features expose per-goal counts of observed bits/missing bits/disagreements with the historical state. Same-session bounded observation reuse from study24 is used without re-reading or giving the policy hidden state. Compare scratch with the same 22 coefficients and steps (but without frozen MLP), a residual13 ablation zeroing the extra inputs, and exact conditional marginalization with identical current observations and fixed 1/4 prior-flip assumption. No tuning on evaluation.

256 fresh owned tasks with asymmetric triangular sharing and shifted evaluation topology, 398 new base-feature prior/mixed orbits disjoint from 1,525 historical orbits (1,264 previous cases). Separate 128 historical study24 evaluation tasks for retention, not new independent evidence and never used for fit. 1,560 fit-only verified unordered pairs from 104 cases, 31,200 updates each. Original model digest unchanged, every new model digest reconstructed independently, all choices independently recomputed.

3,328 physical executions per replay: 768 fit, 768 fixed-order evaluation, 896 actual live decisions (7 arms ×128), 896 actual retention decisions. 5,760 planning and 17,689 execution logical probes summed across arms, 3,072 historical bits. Independent source/output footprint and probe/event/receipt checks for every execution, all recorded safety predicates true, unresolved outcomes never assigned a utility. Two runs agree byte-for-byte on all 11 result files, and both local Rust input files also match. Freeze pins model, source and manifest before starting evaluation code; an independent observer saw the freeze before eval receipt/report files existed (a sequencing witness, not a trusted external attestation).

| Verified common mean utility | File (52/64) | SQLite (52/64) |
|---|---:|---:|
| Weight rule | .152505 | .075101 |
| Frozen old weights, reuse | .205326 | .102321 |
| Estimated-state order | .226116 | .137804 |
| Fixed-prior marginalization | .256554 | .184347 |
| New residual22 | .253244 | .175470 |
| New scratch22 | .249506 | .182659 |
| Residual13 ablation | .252326 | .181559 |
| Physical six-order oracle | .261138 | .191300 |

New residual versus frozen: +.0479188 file and +.0731484 SQLite (11/16 beneficial changes, 3/2 harmful changes, 38/34 ties, 12/12 unresolved). Versus marginalization: −.0033094 and −.0088767. Versus matched-compute scratch: +.0037389 and −.0071895. Additional observation-mask features do not consistently improve the ablation. On the old retention panel, file residual minus frozen −.0192968; SQLite +.0090039. Preserve frozen artifact and do not activate the residual. Conclude that paired learning changes real decisions in this bounded experiment, not that retained weights are always beneficial or the new policy beats exact reasoning.

## Portable Rust scorer

Independent Rust implementation, ten tests, fixed 22-feature ABI. On 128 new heldout cases ×6 orders, all 16,896 feature scalar entries and 2,304 frozen/residual/scratch scores matched Python bit-for-bit on this host. Zero argmax mismatches. Model and full panel remain private local generated artifacts; public source and aggregate parity are included in rust-parity/. No timing or Windows-runtime claim.

## Reproduce

From this directory, set STUDIES to the qualification parent, use a unique owned scratch directory, and keep actual weights outside Git.

```sh
export STUDIES="$(cd .. && pwd)" QUALIFICATION="$(cd .. && pwd)" PYTHONDONTWRITEBYTECODE=1
D=$(mktemp -d)
export TMPDIR="$D" SQLITE_TMPDIR="$D"
python ../22-selective-arbitration/reconstruction/reconstruct.py --studies "$STUDIES" --out "$D/weights.json"
python -m unittest -v test_study test_panel25 test_residual_ranker
python ../24-reused-observation-challenge/evidence_codec.py unpack compact "$D/expanded"
python independent-review/test_verify25.py "$D/expanded" --weights "$D/weights.json"
python independent-review/verify25.py "$D/expanded" --expected-freeze "$(cat independent-review/pre-report-pin.txt)" --weights "$D/weights.json"
python experiment.py --studies "$STUDIES" --weights "$D/weights.json" --out "$D/run" --rust-input "$D/rust-input.json"
diff -qr "$D/expanded" "$D/run"
(cd rust-parity && cargo test --locked && cargo run --locked -- "$D/rust-input.json" 3f1f867beb612dbb5946cbc177ddad77ce8bba1269659fe6143cf07c3d4b125b)
```

55 test groups passed (6 admission, 10 cohort, 13 ranker, 16 independent mutation, 10 Rust parity). Source-bound receipts and fit pairs compressed losslessly as textual gzip/base64 using study24 codec, full raw file SHA and size verified on decode. All source files, exact aggregate diagnostics and tests included; weights not published. Production main and installation untouched.

**Next hypothesis:** use separate source replay plus a small calibrated correction/rejection gate; train on verified fit examples only, test on new independent challenge and retention. Treat the informed deterministic planner as a strong incumbent, and learn only where measured uncertainty actually matters. Avoid more cosmetic training on saturated cohorts.
