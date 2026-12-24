# Exact grouped marginalization (offline candidate)

Study 24's marginal baseline enumerates 2^u concrete masks for u unknown
records and loops over six goal orders. Its original integer utility
numerators and denominators are authoritative; this candidate changes the
evaluation algebra only. It never uses physical effect receipts or changes the
quarter-flip prior, observation selector, cap, utility, tie order, or fitted
weights.

## Equivalence

Partition the scoped records into seven disjoint incidence classes, indexed by
a nonempty subset of the three goal closures. Each accepted goal fills every
missing record in any class it intersects. Thus the original incremental write
count after any chosen set of goals S equals
`cost[S] = sum(count_missing[class] for class that intersects S)`.
Acceptance of a new goal x is equivalent to `cost[S ∪ {x}] <= cap`.
A possibly unchosen goal g is already complete exactly when
`cost[S ∪ {g}] == cost[S]`. These identities cover shared prerequisites,
incidental completion, all-ready and blocked-observation input states.

Missing counts in disjoint classes are independent under the old assumption.
For an unobserved, prior-present bit, integer coefficients (present,missing)
are (3,1), and for prior-missing (1,3). Fixed observed bits contribute a
constant shift. Convolution within each class yields exact weights for all
missing counts, with total denominator 4^u. Product across classes enumerates
all possible cost-relevant combinations with identical aggregate mass.
If the cost of all three goals is affordable, all six orders have one common
numerator and the group needs no per-order evaluation. Otherwise subsets
and their cached utility are evaluated in the six original permutations.
A zero-unknown input uses direct subset bit counts without building distributions.

## Reproduction

```sh
MARGINAL_STUDIES=/path/to/experiments/transfer-qualification \
 PYTHONDONTWRITEBYTECODE=1 python3 -m unittest -v test_marginal_fast
PYTHONDONTWRITEBYTECODE=1 python3 bench_marginal.py \
 --studies /path/to/experiments/transfer-qualification --out fresh-bench.json
```

The benchmark rebuilds 384 Study26 cases + 128 Study25 retention cases,
checks input-side compact observations.json SHA-256, includes the 32 cases
where the actual selector emitted no observations, checks 512 corresponding
prior-only views, and 4096 independent fixed-seed varied DAGs/weights/caps
(including ties, sparse and fully shared scopes and weights above 2^53).
No evaluation-label selection or fitting. Exact integer scores, bitwise
IEEE-754 converted ratios and selected order are checked for every case;
the original compares integer numerators so converting to float is not needed
to select a goal. 9 regression groups also independently check histograms,
all subset cost identities, observed prior correction and invalid inputs.

## Local result

| Plan input | Calls per arm | Baseline p50/p95 µs | Candidate p50/p95 µs |
|---|---:|---:|---:|
| Actual 512 views (5 repetitions) | 2560 | 303.381 / 1116.229 | 48.963 / 120.058 |
| Prior-only 512 (5 repetitions) | 2560 | 1161.291 / 1994.053 | 121.746 / 241.299 |
| Random/structural stress 4096 | 4096 | 276.966 / 1206.302 | 24.862 / 104.785 |
| 512 imputed (2 repetitions) | 1024 | 9.694 / 12.619 | 6.164 / 8.212 |

On actual views the algebraic state count shrinks from 38912 to 24160,
of which 12645 grouped states are fully affordable. Per-order outcome
computations shrink 233472 → 69090; the group-level affordable shortcut is
still charged once. 3072/3072 exact six-order rational scores and converted
float bits, 512/512 identical choices, 111 tied top-score cases (17 all
six equal). Across the full four panels: 5632 matched plan views,
33792 exact rational/float ratios and no different selected order.

Timing is a local interleaved Python experiment, not a native Windows or
actual adapter/workflow latency measurement. The counts measure algebraic
outcome enumeration, not CPU instructions; they do not imply all possible
structures have the same gain. No integration/activation or model claims.
