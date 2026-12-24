# Exact bounded Rust marginal scorer (offline candidate)

## Contract

Dependency-free Rust for the generated, owned 8-record file/SQLite dependency
fixtures. It accepts a typed, fixed-size problem and outputs six exact integer
rational scores and the original first-maximal order. It reads no files, models,
training labels, or effects and performs no actions. This is not a Windows
runtime integration, learned policy, or public deployment.

- `score(&Input) -> Result<Scores, Error>` validates before doing arithmetic.
- Input: eight parent masks (only earlier prerequisite bits), three positive
  weights supplied as u64 but explicitly bounded to u32::MAX, cap in [1,8],
  eight prior bits, 0 or 2 distinct in-scope observed bits, values only within
  observed mask, and an impute-only flag. A serializer from parent ID lists
  must reject duplicate/noninteger/out-of-range IDs before creating masks.
- Output: `numerators:[i64;6]`, common positive `denominator:i64`,
  `best:usize` indexing the lexicographic `ORDERS` array. Comparing integers
  with strict > preserves ties exactly; no f64 conversion is used for choice.
- Beyond-domain positive Python arbitrary integers are refused. No saturation,
  truncation, wraparound or normalization. Maximum denominator
  `32*8*(3*(2^32-1))*4^8 = 216172782063550464 < 2^58`.
  Each constituent utility lies in [-1,1], and probability coefficients have
  total mass 4^u <= 4^8, so the signed i64 sums and all intermediates fit.
- Stack-only bounded arrays: closure bit masks, seven incidence distributions
  of up to nine coefficients, seven mixed-radix counters, six totals.
  No dynamic allocation, external dependencies or cross-problem result cache.

## Equivalence

Study24 independently flips each unobserved, scoped bit with probability 1/4;
observed bits are held fixed. The original visits all 2^u concrete masks and
six orders. Study27 proved that counts of missing records in each disjoint
nonempty goal-incidence class suffice: each selected goal fills the missing
members of every intersected class. For accepted subset S, total writes are
`cost[S]`; accepting x is affordable iff `cost[S | x] <= cap`, and even an
unchosen goal g is already complete iff `cost[S | g] == cost[S]`.
Convolution of integer coefficients (3,1) or (1,3), shifted by fixed observed
missing bits, preserves the exact mass. The Rust implementation ports these
same identities and the same utility coefficients. It evaluates all original
fixed choices, never chooses a separate hindsight order for a latent state.
Fully affordable groups have an identical value for all six orders.
For imputation (zero unknown bits), direct bit counts suffice.

## Reproduce

```sh
cargo test --locked --offline
cargo build --release --locked --offline
PYTHONDONTWRITEBYTECODE=1 python3 compare.py \
  --studies /path/to/experiments/transfer-qualification \
  --binary target/release/bench-marginal --out reproduced.json
```

No local weights, effect labels or nonpublic records needed. The Python
comparison rebuilds 384 new Study26 cases +128 Study25 retention cases from
their public generators, loads only the pinned compact *input observations*
(32 have no observed bits), evaluates those 512 actual and 512 prior-only
views, 4096 independent fresh-seed stress views, and 512 imputed views.
The stress panel includes sparse, dense, chain, intersecting and joined
closures, extreme u32 weights, equal weights and varied cap/readiness. All
5632 views/33792 exact rational scores, converted IEEE-754 ratio bits and
selected orders match both original and grouped Python. Actual 111 top ties,
17 all six equal. Four positive big-integer cases accepted by Python (2^32,
2^64-1, 2^64, 2^1000) are expressly refused by the Rust scorer/text boundary;
max-u32 succeeds and zero refuses. Nine Rust test groups also cover 4096
deterministic direct-mask enumeration comparisons, maximal arithmetic,
validation, measured prior corrections, and all 256 eight-bit distribution
masses. No in-scope test failed.

## Local resource results

Rust 1.100.1, release profile, fixed typed values preloaded. Timing is local
host microbenchmark per call including typed validation, excluding text
parse, process launch, cross-language transport, model or effect I/O.
Python arms interleaved; Rust measured in separate process with preallocated
timing array. The separately enabled counting allocator measures score calls
only, once per accepted input (5632 total), not text parsing or timing buffers:
**0 allocations, 0 reallocations, 0 allocated bytes** in every panel. Rust
timing uses 50 repetitions per input. The original baseline's comparison
is integer; matching converted float bits are an additional diagnostic.

| Panel | Original Python p50/p95 µs | Grouped Python p50/p95 µs | Rust p50/p95 µs |
|---|---:|---:|---:|
| Actual 512 | 450.655 / 1210.950 | 54.501 / 158.676 | 0.500 / 1.082 |
| Prior-only 512 | 1337.898 / 2320.628 | 141.581 / 292.044 | 1.472 / 2.263 |
| New stress 4096 | 319.089 / 1374.073 | 27.446 / 110.354 | 0.230 / 0.782 |
| Imputed 512 | 9.739 / 11.227 | 6.265 / 7.742 | 0.050 / 0.070 |

These are planner-only timings under local machine load, not a Windows
application/agent or external execution latency improvement. No activation,
training, action adapter, production edit or merge.
