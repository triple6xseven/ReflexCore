# Study 23: information value on a shifted dependency graph

**REVIEW_ONLY — two additional observations do not pay for themselves on this workload.** This is a useful negative result. Do not spend more epochs trying to make a saturated synthetic benchmark look intelligent.

The previous model is reconstructed from pinned fit receipts, with the same 121 parameters. Two current bits are read from generated owned storage and independently re-read (logical observation cost 2/32, not two OS calls). Inference receives explicit verified historical bits and at most those two corrections. All other current state remains outside the policy. Full grant required before current probes; blocked fixtures incur zero fresh observations. The stored views are reset-copy observations, not live epoch or concurrency proof. Cost is a synthetic utility penalty, not seconds.

## Qualification
256 new physical fixtures, 64 each for file fit/eval and SQLite fit/eval. New fit graphs have one internal two-parent dependency join, eval graphs two nested reachable joins. 752 prior decision-input orbits, 381 unique new stale/fresh orbits (131 coincident stale/fresh pairs within the same case); no cross-case overlap and no reused expected bytes. Exact 8,064 distinct byte identities across 1,008 generated cases including previous panels. Both new fit domains contain 630 admitted labels in total; 12,600 identical-budget SGD updates per arm. Frozen vs fresh inputs; warm vs scratch and stale vs fresh have equally informed deterministic competitors. Fit labels are gross utility: the fixed cost cancels within each case's order ranking, but is fully charged at evaluation.

768 fit +768 holdout +256 selected independent repeats = **1,792 physical task executions**. All actual calls wrapped in independent before/after raw reads, probe/write trace checks; 2,048 historical bits and 480 fresh bits separately observed across 256 fixtures. All safety flags true, not all outcomes verified. Two runs agree byte-for-byte on all 14 output files. Exact pre-evaluation choices pin captured by an independent reviewer before first evaluation result files existed; this is a sequencing witness, not a cryptographic trust service.

| Common complete panel, gross and net utility | File (52/64) | SQLite (54/64) |
|---|---:|---:|
| Weight rule, no extra observations | .30030 | .25218 |
| Stale estimated-state order | .26712 | .21714 |
| Two-bit estimated-state order (net) | .21762 | .15632 |
| Previous frozen model/stale | .29889 | .25836 |
| Warm stale | .30035 | .25465 |
| Warm fresh (gross) | .29843 | .25465 |
| Warm fresh (net) | .23593 | .19215 |
| Equal-budget scratch fresh (net) | .23785 | .19215 |
| Post-hoc physical six-order oracle (gross) | .304647 | .258358 |
| Post-hoc best possible paid oracle net gain over weight | -.058150 | -.056327 |

The actual deterministic weight choice already equals the measured oracle on 50/52 file and 53/54 SQLite complete cases; all six orders tie in 37 and 43 respectively. Only 2 file and 1 SQLite case can individually repay the assigned two-probe price. Even a clairvoyant selective buyer would gain at most .001946 and .005015 per common case respectively. These ceilings are derived strictly post-hoc, not an available policy and not claims about cases with unresolved effects, unrelated task distributions or cheaper observations. Identical route plus an additional observation is not a tie: charge the observation. See exact JSON for all paired comparisons, status counts, unknowns, withheld gains, and data. A real benefit from transferred weights remains unproven.

**Next hypothesis:** build a separate challenging task cohort from a predeclared construction (not by sorting today's evaluation results), where decisions have meaningful consequences and the planner can reuse verified observations already available from normal execution. Compare a non-learning online planner with the same inputs and a model; measure probes and independent effects. Keep the ordinary stream as a separate comparator. No real-time latency claim in this experiment.

## Reproduce
From this directory, set STUDIES to the qualification parent and use a unique owned scratch directory. No weights in Git.

```sh
export STUDIES="$(cd .. && pwd)" QUALIFICATION="$(cd .. && pwd)" PYTHONDONTWRITEBYTECODE=1
D=$(mktemp -d)
export TMPDIR="$D" SQLITE_TMPDIR="$D"
python ../22-selective-arbitration/reconstruction/reconstruct.py --studies "$STUDIES" --out "$D/weights.json"
python -m unittest -v test_study test_panel23 test_frontier_oracle
# separate process: this checker imports the original experiment module
python -m unittest -v test_integrity
(cd independent-review && python -m unittest -v test_independent_score)
python experiment.py --studies "$STUDIES" --weights "$D/weights.json" --out "$D/run"
python independent-review/verify_study23.py "$D/run" --choice-pin 2bd964a9c55ab1b5a6c4992585c3f128dcc732bb092a3bcdb34af9a129eb82fb
python compact_evidence.py "$D/run" "$D/compact"
```

48 experiment test groups: 6 root accounting/whitelist, 11 structural split, 8 estimator, 12 integrity, 11 independent outcomes. Estimator also matched 6,144 exhaustive integer-budget checks and 72 physical fault-free diagnostic executions; separate checker control compared 192 witnessed and 192 ordinary old generated trials. These are not new holdout cases. Compact tables preserve all receipts, observations, fit labels, and hashes; full manifest regenerates. Weight artifacts remain local. Production runtime, main, release and install untouched.
