# Exact prepared-row replay kernel (Study 27 component)

This component optimizes the **offline fitting arithmetic** qualified in Study 26, not the physical file/SQLite adapter, evaluation outcomes, model quality, or runtime inference. No held-out rows, new fit data, model activation, or changes to the immutable Study 26 evidence are required.

## Why this change

The reference trainer visits the same fixed-width row bank repeatedly; each of four policy arms separately unpacks a row and checks float types. On the 1,575 current fit pairs and 512 bounded replay pairs selected from the 1,560 prior fit pairs, the trainer makes 126,000 updates with 2,772,000 calls to `_finite`. The mean pair has only 8.805 nonzero entries out of 22 differences.

The candidate compiles each immutable numeric row into a tuple and an ordered sparse index mask exactly once per fit. It reuses these rows across the policy arms, drops zero products from the finite dot product without reordering other products, and checks all resulting float coefficients with `math.isfinite`. The error, regularization (including zero-difference entries), learning rate, RNG streams, key trace, arm dependencies, update count, data allocation and model schema are unchanged. No warm/scratch arm shares mutable weights. This is a private kernel behind the reference fit admission; it is **not** an alternate unchecked fit entry point. The reference source hashes and ABI are explicitly pinned.

## Paired fit benchmark

CPython 3.12.16 on the cloud Linux x86_64 host, single CPU affinity, 2 warmed runs per arm then 20 samples per arm alternating AB/BA. The timer includes preparation of the candidate decoded cache. Full-fit timing executes exactly the old admission/row-bank/audit code with the candidate kernel in an isolated module instance. Each result was checked against all four reference SHA-256 model pins and the exact schedule digest. Wall timing uses monotonic `perf_counter_ns`; CPU timing is separately recorded. Median represents p50; p95 is nearest rank. No profiler/tracemalloc is enabled during the timing windows.

| measured scope | before p50 | after p50 | before p95 | after p95 |
|---|---:|---:|---:|---:|
| Training kernel wall | 557.18 ms | 220.50 ms (2.53x) | 639.98 ms | 289.05 ms |
| Fit incl. unchanged admission/audit wall | 574.74 ms | 264.88 ms (2.17x) | 636.14 ms | 318.76 ms |

Exact numeric unpack count fell from 126,000 to 2,087 (60.37x reduction in unpack count, **not** in total time). The immutable numeric bank remains 400,704 bytes. Separately measured peak traced Python allocations inside the fitting kernel increased from 194,532 B to 2,244,748 B (+2,050,216 B). This excludes preallocated bank memory, is not process RSS, and is the cost of the ephemeral decoded cache. The existing 4,096 current/512 historical row limits cap preparation at 4,608 rows. Cache lifetime is only one kernel call; no session/global retention. This does not establish a Windows or another Python version speedup.

Seven test groups passed: 10,000 bit-exact individual updates at fixed seed including signed zeros and subnormal values, a cancellation-sensitive dot counterexample, nonfinite failures, all-coordinate regularization, multiple whole-schedule bitwise/digest comparisons, bank bounds, and reference source/ABI guards. Model coefficients were reconstructed in memory from admitted fit-only pair records and never written.

## Reproduction

From this component directory, set the path of the parent qualification evidence tree:

```sh
export STUDIES=/path/to/experiments/transfer-qualification
PYTHONDONTWRITEBYTECODE=1 python -m unittest -v test_compiled_replay
PYTHONDONTWRITEBYTECODE=1 python benchmark.py --studies "$STUDIES" --iterations 20 --out new-measurement.json
PYTHONDONTWRITEBYTECODE=1 python profile_baseline.py
```

`benchmark.json` contains raw timing samples, input/source/bank/model/schedule digests, counts and separate traced-memory figures. Historical source files are read as-is. The fixture loader decodes only `pair-rows.json` from each prior compact index, checks transport and canonical data pins, and admits IDs only from the fixed fitting allocation. It does not open calibration/evaluation/retention receipts. The isolated benchmark module has the same original `fit` code; only its private `_train` function is bound to the candidate kernel.
