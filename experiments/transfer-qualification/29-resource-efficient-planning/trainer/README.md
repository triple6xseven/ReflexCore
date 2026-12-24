# Compact replay preparation (Study 29 component)

This component reduces the transient Python memory cost of Study 27's exact prepared-row offline trainer while keeping Study 26's verified fit partition and all four model/schedule hashes. It does not change model quality, learned utility, physical adapters, execution policies, or Windows runtime inference.

## Representation and invariant

The original trainer uses the immutable 192-byte numeric row bank and decodes each row separately at every policy update. Study 27 traded memory for speed by retaining decoded row tuples and sparse support tuples across the entire bank. This variant reuses its **exact numeric step** (pinned source hash), retains only 23 bytes per row (one sparse index count and up to 22 nonzero coordinate indices), and decodes the up to three selected rows once per shared update block. The sparse indices preserve original coordinate order; zero entries still get the identical regularization update in Study 27's arithmetic. If both current-row indices happen to be equal, their decode is shared inside that block. No decoded rows or weights are globally retained.

The existing 4,096 current and 512 bounded replay row limits cap support metadata at **105,984 bytes**. The actual 2,087-row fit uses **48,001 metadata payload bytes** in addition to the unchanged 400,704-byte immutable numeric bank. The byte buffers are owned only by one training call, not by a global cache. There is no new external dependency or fitted normalization.

The candidate is a private internal trainer under the original fit admission; it is not an alternate unchecked entry point. `bind(compiled27)` returns a function with the same argument order as Study 27's private kernel. It pins the exact Study 27 source, which itself pins and validates the Study 25 ranker and Study 26 replay source/ABI.

Six focused test groups passed: exactly preserved numeric row bits and metadata indexes including signed zeros and subnormals; all-zero/full-width sparse masks; maximum row capacities; malformed/truncated/nonfinite rows; same four model vectors/digests and schedule across multiple bank sizes; counted block-sharing behavior; and wrong-reference/prior refusal.

## Benchmark protocol

Matched original Study 26, decoded-cache Study 27, and compact Study 29 kernels on the same 1,575 current fit pairs and 512 bounded replay pairs selected from the 1,560 prior fit pairs. Prior reconstruction and all benchmark input data are from those admitted fit-only pair records. No calibration/evaluation holdouts are opened. CPU and wall durations are recorded separately. Two warmups per arm, 18 timed runs per arm, all six arm orderings used equally; nearest-rank p95. Complete-fit timing invokes the exact original fitting admission and audit through isolated module copies with only the internal kernel rebound. Every timed call is compared to all four pinned coefficient model digests and the pinned schedule SHA. Traced Python-memory measurements are separate from timing windows and exclude preexisting fit inputs/banks; they are not process RSS. Representation size estimates use `sys.getsizeof` recursively on retained row tuples/metadata, counting shared Python objects once.

## Results on this cloud host

CPython 3.12.16 on Linux x86_64, single pinned CPU. Times in milliseconds:

| Scope | Original Study 26 CPU p50 / p95 | Compiled Study 27 CPU p50 / p95 | Compact Study 29 CPU p50 / p95 |
|---|---:|---:|---:|
| Kernel | 629.73 / 851.51 | 286.79 / 674.64 | 269.85 / 427.49 |
| Whole fit incl. unchanged admission/audit | 651.00 / 875.91 | 303.35 / 394.12 | 327.68 / 430.05 |

Cloud-load timing variation is appreciable; the 18-sample nearest-rank p95 is the observed maximum. The compact fit is about 1.99x faster than the original median in this matched run and about 8% slower than the decoded-cache Study 27 median. Although the kernel median here is slightly lower than the decoded-cache median, this is **not a stable dominance claim**. The compact variant is a useful low-memory option, not proof it is always fastest.

| Memory in bytes (incremental traced peak or retained representation, as marked) | Original | Compiled 27 | Compact 29 |
|---|---:|---:|---:|
| Kernel traced Python peak | 194,532 | 2,244,748 | 245,125 |
| Whole fit traced Python peak | 1,631,692 | 2,785,095 | 1,631,692 |
| Retained decoded/cache metadata incl. Python objects | 0 | 2,051,084 | 48,123 |

Kernel peak is reduced by **89.1%** versus the predecoded Study 27 alternative; the whole fit peak returns to the original exactly. The retained metadata representation is about 42.6x smaller. This is measured in Python, not a Windows device RAM claim.

The reference performs 126,000 row unpacks at 31,500 updates per arm. Full predecode performs 2,087. Compact preparation inspects 2,087 rows once and the main loop performs another 47,234 unpacks (16 identical-current-index blocks share their decode), total 49,321. That is more decode work than the predecoded alternative by design, but less than the original. The actual four model SHA and schedule digest are unchanged across every arm, timing call and memory call; no coefficients are persisted.

**Decision:** qualify as a bounded-memory option on this exact offline fit. Keep the prior predecoded variant available for speed-oriented workloads. No change to public release, learned candidate status, or physical/runtime qualification.

## Reproduce

From this component's directory:

```sh
export STUDIES=/path/to/experiments/transfer-qualification
PYTHONDONTWRITEBYTECODE=1 python -m unittest -v test_compact_replay
PYTHONDONTWRITEBYTECODE=1 python benchmark_compact.py --studies "$STUDIES" --iterations 18 --out new-measurement.json
```

`benchmark.json` contains raw timing samples, all exact coefficient/model, input and schedule digests, code hashes, memory figures and decoding counts. `fixture.py` is the unchanged fit-only Study 27 fixture reader for standalone reproduction. Compact kernel SHA-256: `b1d83d405afbf5df80565dcf3ea31100b1c551bf0094f969a1980f8ec99634bf`.
