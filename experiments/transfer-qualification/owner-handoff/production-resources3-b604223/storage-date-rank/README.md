# Shipping File Intelligence: defer directory projection in date-ranked storage

Owner handoff against b604223f92fa3badcb3fac6b9eb2aa2946b49032. Proposed file: src/file_intelligence.rs only. Patch SHA-256 500725ddeb134b1a9147edfd2f023c8f768961f4519d27cfa5b81aa1d05ac30d. This optimizes the shipping Storage tab and corresponding metadata skill, not the experimental FIDX backend. No schema/index, wire, type/size/date interpretation, physical source path admission, controller or Stop change.

Storage returns three top-20 lists. The existing size ranking already has an ordered index and is unchanged. For recently modified/created, the previous SQL joined each considered row to its directory before ordering. The candidate materializes just the top 20 entry IDs by the identical date ordering, NULL-last rule and ascending entry-ID tie break, then looks up directory and row projection for only those candidate IDs. In a one-scope database the date rank uses a sequential table read rather than random lookups through an unrelated ordering index; multi-scope requests retain scope-index access. The original size rank, directories/type totals, scope metadata and capacity lookup are untouched.

The resulting row set is equivalent when all selected IDs have a valid joined parent in the selected scope: the top 20 of the larger entry domain is also its top 20 after restricting to valid parents. The separate scope and parent foreign keys alone do not prove parent scope agreement. A left join explicitly checks every selected candidate's parent, and if even one has no valid scoped parent the original joined ranking is run instead. This preserves results for old damaged metadata, including cross-scope parent references or missing directories, and avoids dropping a high invalid candidate without replenishing the result from below the limit. The fallback can cost an extra bounded rank pass for damaged data; it is deliberately not a shortcut for that case.

Each request retains the same read transaction, root pin and physical root identity check via live_scope, and capacity observation. No individual ranked file is opened: these are cached snapshot rows, not fresh file-content or directory verification.

## Measured real SQLite host workload

Bundled SQLite 3.54.1 with the production 8 MiB page cache, temp_store=1 and file-backed WAL. Two controlled panels: 995,999 generated entries across 4,001 directories in one scope (approximately one million entries/directories), and 200,000 selected plus 200,000 other-scope entries. Each uses actual source-derived Storage query/decoding/projection and full result construction, one warm-up, 11 alternating-order pairs. Root metadata is checked against an actual owned host folder; a host statvfs sample is retained solely to keep free-space values stable during comparison. The Windows root pin/creation and capacity APIs themselves are not emulated. Generated metadata has nullable dates and sizes, varied extensions/ties and directory records; synthetic stored directory rollups/scope totals are held constant and not claims about a real NTFS index.

| Complete response | Before → after |
| --- | ---: |
| Single scope, thread CPU p50/p95 | 1187.051/1784.685 → 569.697/1133.277 ms |
| Single scope, wall p50/p95 | 1199.841/1806.077 → 569.707/1143.950 ms |
| Single scope, 1,000 SQLite VM hooks | 52,480 → 44,616 |
| Single scope, logical cache hits | 7,822,116 → 1,950,047 |
| Single scope, page-cache misses p50 | 136,408 → 87,776 |
| Single scope, Rust allocator requested bytes | 261,691 → 242,681 |
| Single scope, Rust allocator peak live delta | 195,136 → 192,256 |
| Multi scope, thread CPU p50/p95 | 168.699/224.113 → 153.083/199.117 ms |
| Multi scope, wall p50/p95 | 168.695/227.807 → 153.079/199.213 ms |
| Multi scope, 1,000 SQLite VM hooks | 10,542 → 8,958 |
| Multi scope, logical cache hits | 1,314,609 → 1,178,705 |
| Multi scope, page-cache misses p50 | 23,742 → 23,756 |

Each branch executes precisely one host root acquisition, one object identity check and one capacity call per successful request. SQLite heap high-water delta is unchanged, approximately 8.51 MB single scope and 8.49 MB multi scope, because the fixed page cache and unchanged aggregates dominate. Rust allocation/reallocation events 2,330→2,322 per request. Counts are SQLite logical page-cache hits/misses, not physical storage-device reads; Linux host OS cache/WAL/page residency can differ from NTFS. Timing includes query, root/capacity host calls and response construction, not database opening, actual Studio UI/IPC or Windows runtime. With 11 repeats p95 is the slowest observed sample; the result shows a workload-specific improvement, not a universal bound.

## Qualification

    python3 qualify.py /path/to/ReflexCore /new/empty-fixture-path
    cd /new/empty-fixture-path
    cargo test --release --offline
    cargo run --release --offline -- ./out 11
    # non-timing qualification
    cargo run --release --offline -- ./qualification-only 0

The driver extracts exact storage ranking/query, entry/scope decoding, live_scope, root ID formatting, production schema and SQL interruption/rollback wrapper for both revisions. Host wrappers acquire a real owned directory handle, reject symlinks, and use actual device/inode identity. They hold the handle for the request and do not claim Windows no-rename sharing. The fixture compares 108 complete response/error pairs at 0/1/19/20/21/64 rows, legacy/indexed schemas, both scope layouts, NULL dates/ties, malformed date types, cross-scope top candidates and orphaned parents. A separate Rust full-sort oracle on the joined row domain confirms all three ranking IDs for the valid cases. The native embedded unit test explicitly checks fallback and restored lower-ranked candidates. It passed in the portable compilation.

During two actual WAL tests, a separate writer commits a new generation and modified date after the reader loaded its scope; both versions return the original snapshot, and the next request observes the update. Two SQL progress-interrupt tests refuse the interrupted response and leave autocommit. The fixture uses the existing interruptible SQL wrapper to test that property; the Storage command itself gains no new Stop channel. An actual replaced root at the same path yields missing capacity in both branches, with the original cached rows and no capacity query after identity mismatch. Native Windows x64 GNU locked tests target type-check of actual patched source succeeded (13.98s); no Windows UI or runtime performance claimed.

Integrator: apply the one-file patch and rerun Storage/metadata-skill qualification on owned Windows NTFS scopes including multi-scope and damaged-index fallback, retaining existing physical root/capacity checks. Capture actual cold/warm disk and Studio latency independently. No real user names, metadata or content were accessed.
