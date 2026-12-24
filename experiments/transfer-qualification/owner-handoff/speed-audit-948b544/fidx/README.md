# FIDX: compare validated keys as byte slices

Owner handoff against `948b54412b53c85e5e79190c6c8f917cc3157e3b`. This is the native experimental FIDX backend, **not** Studio's shipping SQLite index. Patch SHA-256 `0885bd99181dec8de520b2fdb70b0fac6d7a84935b804bceeaf2d2f30b66a3d6`.

The immutable read-only mapping is pinned and checksummed; `Snapshot::validate` checks the UTF-8 of all referenced strings and folded keys, key bounds and sorted order before admitting a query. Previously the substring finder, extension matcher, path matcher and path-sort comparator repeatedly invoked `str::from_utf8`, including during deep-page selection where a row could be decoded repeatedly.

Use ordinary safe slices for operations that compare or search bytes. The UTF-8 of projected strings remains checked; the same checked offset/length logic serves both byte and string access. Byte lexical ordering is the same as Rust `str` lexical ordering. The substring finder was already bytewise; the query folding, metadata, NULL order, row-id ties, generation binding, validation, cancellation polling and page/result schema are unchanged. No new unsafe conversion, cache, persistent index, memory overhead, format/schema change or effect authorization. Corrupt UTF-8 is still rejected at opening, not silently accepted as a searchable string.

## Measured host performance

One million generated rows, 8,192 directories, 149,011,151-byte generated RCFIDX02 snapshot. The extracted production reader performs its checksum and all validations; the fixture replaces only native Windows file admission/mapping with ordinary local read-only file loads. The benchmark excludes opening/validation, data generation, Windows mapping page faults and IPC. One warm-up, then 21 alternating-order paired queries for each case. Times include typed request decoding, query logic and first/terminal JSON construction; no wire serialization. `result.json` contains all seven workloads, both first page and complete result, allocation instrumentation and read counts.

| Complete response | Before p50 / p95, ms | After p50 / p95, ms |
| --- | ---: | ---: |
| Missing substring | 21.780 / 36.193 | 5.943 / 12.334 |
| Russian substring, count included | 26.968 / 43.982 | 7.924 / 15.822 |
| Combined path, name, extension | 43.706 / 62.308 | 24.250 / 32.534 |
| Extension-only | 6.942 / 12.660 | 3.250 / 5.886 |
| Path sorted page, offset 500,000 | 629.887 / 771.524 | 184.695 / 320.068 |
| Size-sorted deep page (negative control) | 49.895 / 72.773 | 49.110 / 73.333 |
| Exact name (negative/control-scale query) | 0.005498 / 0.005838 | 0.004767 / 0.005949 |

There is no general first-page gain on tiny/easy queries: e.g. extension-only median first page 0.133→0.158 ms, and combined-path p95 first page 0.725→0.940 ms. All seven allocations and allocated byte medians agree exactly, including deep path (5,174 allocation/reallocation events, 8,876,975 requested bytes). The two paired opens each read the same 149,011,151 bytes (one observed read call per host open); zero further explicit snapshot reads per warm query. This measures a CPU hot path, not physical disk or Windows performance. Timing is one cloud host run; no extrapolation to the laptop.

## Reproduce

```sh
python3 qualify.py /path/to/ReflexCore /new/empty-fixture-path
cd /new/empty-fixture-path
cargo test --release --offline
cargo run --release --offline -- ./out 1000000 21
# non-timing independent oracle / signed corrupt records / cancellation only:
cargo run --release --offline -- ./qualification-only 0
```

The Python driver extracts the pinned store and search sources and applies the exact patch for the second build. The generated differential fixture uses identical snapshot bytes; it keeps the production checksum, row parser, key-order validation, metadata, search implementation and request/cancellation contracts on both sides. Test fixture bytes are synthetic and not published as data. Host portability substitutions are limited to file acquisition/mapping, the unavailable Windows attributes, and the unused physical-root validation path (only generated unbound legacy snapshots are accepted). It deliberately does not emulate Windows identity.

The timed run independently compared 327 first-page and terminal responses (excluding only timing fields), including duplicate names, signed timestamp bounds, nullable metadata, non-ASCII text, both sort directions, deep offsets, and multiple filters. Four pre-cancellation/deadline/after-publication scenarios passed. A second non-timing pass passed all 320 independent full-sort oracle comparisons, seven malformed snapshot rejections (including six structurally invalid, re-signed records) and four cancellation/deadline scenarios; results are separate from the benchmark.

Integrator: apply the two-file patch together, run native Windows locked tests and the existing owned FIDX-vs-SQLite acceptance benchmark against actual NTFS. Compare warm and cold first-page/full timings with unchanged row/total order, corrupted snapshot refusals, cancellation, peak working set and file pinning. This patch neither switches the shipping index nor changes publication, write, revalidation or physical verification operations.
