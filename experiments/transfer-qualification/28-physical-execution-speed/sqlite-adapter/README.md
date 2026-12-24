# SQLite owned-session read-only handle reuse

## Scope and invariants

Experimental, offline source-fixture adapter only. It subclasses the existing
Study16 adapter and changes its reader connection lifecycle inside the
explicitly single-owner, freshly materialized Study24/26 fixture session.
No public product SQLite integration, Windows test, or durability claim.
Unchanged:

- `mode=ro` separate from the writer, new explicit `BEGIN` and `COMMIT` for
  every read; rollback and discard on any failure or stop.
- Each read checks the complete original schema first, retained stage second,
  and actual requested BLOBs third, in the same snapshot. No shared payload
  cache, schema-check cache, uncommitted view, or extra allowed rows.
- Exact original direct/staged write transaction, payload validation and
  independent witness reads. Never replace SQL write with memory state or
  consume one phase's read transaction in a later phase.
- Identity captured after exclusive creation; before each read, after payload
  query, and after commit, verify same regular file/database and containing
  directory identity via device/inode. Missing/replaced path or unusable
  inode rejects rather than reads stale open file. Check also before and after
  repairs; verify original commit and throw on subsequent path mismatch.
- Reader closed on any exception; next explicitly invoked read may reopen
  it against the original identity. Final close releases both distinct handles.

This is not a generic mutable/shared-path API; there is a race against hostile
concurrent path replacement/ABA (the entire study explicitly excludes shared
mutable targets/callbacks). Baseline retains a fresh connection per read for
out-of-scope uses. SQLite itself can cache pages; actual fresh SELECTs and
the separately opened independent verifier still check committed data.

## Reproduce

From this directory, set environment variables to point at the
`experiments/transfer-qualification` directory in the same repository:

```sh
P=/path/to/experiments/transfer-qualification
SQLITE_STUDIES="$P" PYTHONPATH="$P/16-goal-order-transfer" \
 PYTHONDONTWRITEBYTECODE=1 python3 -m unittest -v test_sqlite_candidate
PYTHONDONTWRITEBYTECODE=1 python3 bench_sqlite.py --studies "$P" --out fresh-bench.json
PYTHONPATH="$P/16-goal-order-transfer" PYTHONDONTWRITEBYTECODE=1 \
 python3 micro_sqlite.py --out fresh-micro.json
```

All inputs are generated, owned SQLite fixtures. 17/17 regression tests:
8 new targeted reader lifecycle guards and 9 inherited original adapter
contract tests including direct and staged repair, writing staged rows,
read-only visibility, repair rollback on SQL error and invalid inputs.
New cases include committed external updates vs uncommitted changes,
unexpected schema, retained stage, failed read COMMIT, interruption without
retry, replacement/disappearance, and closed lifecycle. POSIX file replacement
tests skip on Windows; no native Windows acceptance assertion.

## Physical session evaluation

On SQLite 3.55.0, execute original session/independent verifier and a fixed
permutation in each of two separately reset fixtures (no model/scoring/fitting
changes). All six orders of every case: 192 fresh Study26 SQLite cases +
64 Study25 retention cases, 3072 timed physical runs; plus 512 instrumented
physical runs (one paired order per case), and 256 prior observation fixtures.

- 1792/1792 paired full receipts and audits identical, including event order,
  pre-witness, post hash, writes/settled/probes/effect reads, utility and statuses.
- Timed panel: 1266 Verified, 96 Blocked, 84 Revoked, 90 Unknown per arm.
  No unresolved outcome imputation, retry or scope change.
- Whole session p50 5.814 → 5.246 ms, p95 12.427 → 11.833 ms, interleaved
  alternate first arm. The instrumented telemetry is a separate pass and
  excluded from these timings.
- 256 paired instrumented orders: adapter reader opens 2445 → 240. All
  2445 read transactions and 7335 adapter SELECTs per arm preserved;
  independent witness 752 opens and 4576 SELECTs per arm; actual 630
  writer UPDATEs per arm. 16 blocked cases never opened an adapter reader.
- Linux procfs process read syscall counts 20970 → 12405; read-character
  bytes 49716379 → 23445321; physical read_bytes 0 in both due warmed kernel
  cache. Write syscall counts 7836 and wchar 14990568 identical. Process
  write_bytes 21782528 vs 21774336 (filesystem accounting noise, no durable
  write improvement asserted). All counters include the rest of each physical
  session, not just the adapter connection.

## Rejected alternative and isolated timing

A first independent implementation fused stage and payload into one guarded
compound statement per fresh read-only handle; its extra preparation and
compound SELECT work outweighed eliminating a SQL round trip. It remains
rejected; never use it for the candidate. A 2048-call interleaved static
fixture per method confirms the result, with fresh and reused handles reading
the same committed rows:

| Method | Baseline p50/p95 µs | Reused reader p50/p95 µs | Rejected fusion p50/p95 µs |
|---|---:|---:|---:|
| probe | 55.55 / 145.17 | 22.80 / 60.60 | 72.91 / 176.60 |
| read_current | 53.57 / 111.05 | 22.60 / 42.34 | 71.01 / 145.67 |
| read_source | 57.80 / 115.94 | 24.44 / 49.80 | 79.92 / 154.09 |

These local Python/SQLite regular-fixture timings are not production
Windows/Studio or application-wide speedups. No protected-main edits,
installation, release, or autonomous policy activation.
