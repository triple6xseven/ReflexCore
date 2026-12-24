# Prepared portable scorer

Research-only six-order scoring on the same owned synthetic file and SQLite
inputs and fit-derived coefficients as studies 25 and 26. No weights, panel
inputs, private runtime data, or model activation are in this directory.

## Change and invariant

The previous study25 code recalculates dependency closures, legal observation
selector, bitmasks, normalized goal counts, weights and overlaps for each of
the six permutations. It also checks the same immutable model and each linear
coefficient vector for every order. The new prepared scorer:

- validates the immutable borrowed model and channel coefficients once;
- validates each incoming case once, keeping the same 0-or-2 observation
  requirement and descending closure membership / ascending node ID tie;
- computes each goal's counts and pair intersections once, emitting all six
  unchanged 22-coordinate feature rows without heap allocation;
- retains the exact dot-product term order, expansion summation, half-tie
  correction, hidden `tanh`, and first-winner choice. The old per-product
  finite checks may be skipped only inside this typed kernel because admitted
  parameters have magnitude <=64, generated features are in [0,1], and
  hidden values in [-1,1]. Final finite checks remain.

There is no arbitrary external unchecked-feature API. Model/channel borrows
cannot be mutated whilst a prepared scorer is live. Each call recomputes
case-local validated observations; no stale across-case cache. If this
research candidate is adopted, extract one shared summation kernel behind
the existing checked public APIs instead of maintaining two hand-edited
implementations. The baseline here is the unmodified prior crate through a
relative Cargo dependency.

## Actual paired release results

Linux x86_64 cloud, AMD EPYC 9V45, rustc 1.100.1, Cargo `--release --locked`.
Both profiles use exactly the same six feature rows and base/residual/scratch
scores. Each sample is eight warm repeats of one case, 30 rounds. Pair order
alternates and task order rotates; second run reverses panel order.
The count-alloc feature measures only scoring allocations in a separate
build, not timings. Reported allocation calls include alloc, alloc_zeroed,
realloc; requested bytes are summed request sizes, not retained heap size.

| Panel/run | cases | old p50 µs | new p50 µs | old p95 µs | new p95 µs |
|---|---:|---:|---:|---:|---:|
| Study25 first | 128 | 7.058 | 5.492 | 11.473 | 8.968 |
| Study25 repeat | 128 | 7.114 | 5.498 | 10.478 | 7.844 |
| Study26 first | 512 | 7.291 | 5.680 | 11.342 | 8.532 |
| Study26 repeat | 512 | 7.337 | 5.710 | 10.338 | 7.777 |

The p50 improvement is approximately 22% in both runs. P95 varies with cloud
noise; both repetitions improve it by approximately 22–25%.
Study25: 720 -> 0 allocation calls (5,760 -> 0 bytes requested).
Study26: 2,880 -> 0 (23,040 -> 0 bytes requested).
Every 84,480 feature scalar and 11,520 score scalar was bit-equal before/after;
no choice mismatch, and scores match Python bits on this host. Independent
baseline profiles show scoring itself dominates feature construction;
avoid claiming the feature microbenchmark as full-path speedup.

Seven Rust test groups also cover 4,096 generated cases across eight bounded
random models, 10,368 valid/invalid observation pairs, malformed graphs and
parameters, cancellation-sensitive arithmetic (including tiny/subnormal and
signed-zero parameters), maximum u32 goal weights, and exact ties. These are
portable scorer tests, not Windows end-to-end task performance. No adapter
operations, file/SQL I/O, training, JSON parsing, SHA verification, or model
admission lifetime costs are included in hot latency. No physical Windows
benchmark or gain in real application FPS/task duration is claimed.
Different libm implementations may differ in tanh rounding; exact parity is
qualified here only for the measured host.

## Reproduce

Regenerate the original study25 panel using its documented
`experiment.py --rust-input OUTSIDE_GIT` and pinned weights; study26 can be
rebuilt from its published fit records, manifest and observed bits, using
the same fit-only replay module. Each panel conforms to the unchanged study25
Rust panel schema; exact SHA pins appear in the JSON reports.

```sh
cargo test --release --locked
cargo run --release --locked -- LOCAL_PANEL_JSON EXPECTED_SHA256
cargo run --release --locked --features count-alloc -- LOCAL_PANEL_JSON EXPECTED_SHA256
```

The benchmark first checks original panel/digest/shape and Python references,
then requires bit parity of both implementations. The output contains aggregate
measurements and conformance counts only.
