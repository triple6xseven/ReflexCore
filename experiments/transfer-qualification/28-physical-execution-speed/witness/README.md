# Independent witness: bounded full-snapshot batching

This is an offline qualification component for the owned, generated eight-record fixtures of Study 24. It changes no file or SQLite execution adapter and no decision policy. The original `integrity.py` is hash-pinned; `bind(reference)` returns a replacement for its private `pairs` function.

## Admitted narrow variant

Use **`full8/witness_fast.py`** (SHA-256 `6eb9970240638f05af538b2a4757221895ba0e06583120c31a5aef5f340f104a`). For only a full unique 0..7 request, the witness executes one bounded SQL join using `BETWEEN 0 AND 7`. The two-record planning probe, all file reads and unusual request shapes still use the original witness. Each raw read opens its own read-only connection and starts its own transaction before fetching the actual source and output BLOBs; no connection, row or result is reused across phases. Query cardinality and all requested IDs, blob type and exact 64-byte size are checked, and output is reordered into the caller's requested order. Malformed duplicate identity is rejected instead of arbitrarily returning a first row. The legal generated schema's primary keys prevent this ambiguity in every normal session. This checker is not a storage access-control or recovery mechanism. The row cap limits a malformed result's row count, not the byte size of an arbitrary externally corrupted BLOB; the fixture remains exclusively owned and generated.

The initial broader variant (`witness_fast.py` alongside this file) batched all bounded unique subsets. Its live two-point read p50 regressed from 57.27 to 65.61 us, and its total independent witness time failed to improve. It is retained as **non-promoted** experimental evidence, not the admitted variant. Broad source SHA-256 `6304f1dc030ea486e76c8cc04248abc48b157ca28e6285311ae808bb218a8996`.

## Paired independent physical regression

On the first 16 input IDs of each of the six existing Study 26 roles (96 cases, fixed pre-result selection, all six action orders), each variant ran identical owned physical sessions versus the reference. This comparison checks equivalence, not a new held-out learning result. Each variant completed 1,152 physical sessions (576 before/after matched receipt+audit pairs), including cases with Verified, Unknown, Revoked and Blocked status. Across every matched session, every independent raw read at initial, just before decision (where allowed), and final phases matched byte-for-byte, yielding 1,692 matched snapshots and 10,296 matched source/output pair rows. Both variants reproduce the same receipt/audit and raw snapshot digests.

The narrower variant's SQLite witness statement count, derived from actual recorded request shapes and checked with a separate trace test, fell from 5,148 to 1,116 SELECT statements; **846 fresh read-only transactions and 5,148 paired raw rows are unchanged**. Normal permitted execution requires 18 statements before, 4 after. Blocked execution still has two full snapshots and zero planning reads. The broad variant would use 846 statements, but that is not the selected design.

Eleven test groups pass on the narrow variant:
- Every subset and reverse request order, both adapters, current and prior materializations.
- Missing/invalid selected blobs; duplicate join ambiguity on full snapshot; oversized foreign ID outside requested 0..7; unchanged file error handling and odd-index fallback.
- Exact connection scope and SELECT count (18→4), closure on every phase.
- A generated WAL mutation committed after the first SELECT starts: both readers return coherent old snapshot, and a fresh subsequent read sees the commit.
- 144 paired physical sessions through all three observation modes, both adapters, all four declared fault regimes and six action orders.
- A deleted output after initial read fails on next fresh read rather than using cached data.

## Timing (microseconds)

CPython 3.12.16 / SQLite 3.55.0 / cloud Linux x86_64, single CPU affinity, alternating AB/BA. Warm raw timing uses each request shape from the same materialized fixture and rereads actual bytes each call (768 full snapshots, 384 small reads per arm per adapter); physical session timing includes materialization, independent witness, execution, close and cleanup (288 per arm per adapter). p95 is nearest rank. Runs occurred under variable cloud load; compare paired arms within the same run, not raw times across different runs.

| Narrow variant measurement | before p50 | after p50 | before p95 | after p95 |
|---|---:|---:|---:|---:|
| SQLite warm full snapshot (8 raw pairs) | 92.67 | 81.45 | 135.40 | 117.26 |
| SQLite summed independent phase time | 416.42 | 393.72 | 655.32 | 644.55 |
| SQLite full physical session | 7,112.51 | 7,095.81 | 16,625.04 | 18,871.85 |

Raw checker work decreased and the full session median is approximately neutral. The full-session p95 is worse; **no overall physical-session speedup claim**. The unchanged file control also showed timing variation. Preserve measured tradeoffs rather than treating statement count as browser/Windows/runtime performance. Direct row batching at the narrow boundary is structurally simpler without reducing independent effect evidence.

## Reproduce

From the narrow variant directory (or parent for broad evidence):

```sh
export STUDIES=/path/to/experiments/transfer-qualification
PYTHONDONTWRITEBYTECODE=1 python -m unittest -v test_witness_fast
PYTHONDONTWRITEBYTECODE=1 python benchmark_witness.py --studies "$STUDIES" --out new-measurement.json
```

Each `benchmark.json` contains raw timing samples, code hashes, input IDs digest, complete matched receipt/audit digest, independent raw bytes digest, outcome counts, and phase-level distributions. Raw fixture bytes were generated and retained only in short-lived owned workspaces; they are not published.
