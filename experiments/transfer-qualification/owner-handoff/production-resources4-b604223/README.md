# Resource pass 4: bounded file sampling, durable Shelf writes, Bridge, memory and desktop pixels

Combined source base `b604223f92fa3badcb3fac6b9eb2aa2946b49032`.
Five recommended Rust source files (six independent changes, with two
non-overlapping Bridge hunks in the same file) applied to an isolated
copy. Current full Windows GNU target `cargo check --offline --locked
--tests` passed, 11.82s after forcing a rebuild of a stale shared
library cache (source bytes unchanged). The generic WGC helper is also
crosschecked independently. A separate bounded C# ModelPanel reader also passes exact-method .NET host compile and actual child-process pipe tests, not a native Windows WinForms build. No production merge, release or installation.

| Candidate | Measured representative before to after | Decision |
|---|---|---|
| [Content sample](content-sample/) | 995,999-entry full host Content query: dense text sample CPU 348.58 to 0.616 ms; late 337.99 to 80.27 ms; absent 245.86 to 47.35 ms. | Recommend current schema; preserves limit, exact first joined row order, physical witness and cancellation. Requalify if new scope-extension index introduced. |
| [Shelf envelope](shelf-envelope/) | 4 MiB staged encrypted-envelope write/sync/readback: extra heap 12,582,912 B to 0 (+32 KiB stack), p50 5.351 to 4.262 ms. | Recommend; exact complete byte/EOF check, interrupted reads retry; small latency mixed. |
| [Bridge inventory](bridge-revision/) | 384 shared-parent owned file revision: CPU 4.096 to 3.226 ms; requested allocation bytes 3,212,241 to 265,029. | Recommend, not whole Git retrieval; 64-parent memo and <=64KiB retained capacity bounded to one revision. |
| [Bridge packet compaction](independent-review/compaction/) | 8.8KB packet CPU 64.535 to 11.373 us; incremental heap 12,032 to 40 B. | Recommend; same compaction output and omission rules, no attempt to change existing malformed-shape behavior. |
| [Goal memory](goal-memory/) | Valid 2,048-skill guarded manifest key temporary heap 2,097,152 to 32 B; per-skill key batch 10,240 to 0 allocations; actual apply CPU 4.554 to 3.438 ms. | Recommend for guarded goals; unguarded throughput approximately tied, some tails worse. Exact stored BLOB keys unchanged. |
| [Desktop WGC scaling](desktop-scale/) | 1920×1080 to 640×360 scaler CPU 380 to 120 us; 3840×2160 to 1280×720 1.94 to 1.24 ms. | Recommend, exact source pixels, no allocated heap change or native frame-rate claim. |
| [IPC frame coalescing](ipc-optional/) | Small 512 pipe round trips: writes 2048 to 1024, CPU 15.53 to 14.39 ms. | REVIEW_ONLY, mixed large tails, no RAM gain, not included in combined build. |
| [ModelPanel bounded pipe drain](model-panel-pipes/) | 16 MiB stdout + 32 MiB discarded stderr flood, cumulative managed alloc 201.84 to 3.70 MB, host CPU 65.3 to 7.47 ms. Four actual concurrent child-process pairs, exit/timeout parity. | Recommend as resilience fix, normal small-output costs mixed, native WinForms owner acceptance pending. |
| [Model GET connection pooling](rejected-model-pooling/) | Warm loopback throughput improved, but former provider socket can remain accepted after listener replacement. Even Connection: close can be ignored. | REJECT BOTH pooling variants; no lifecycle authority shortcut. |

**Bridge owner:** use [bridge-combined.patch](bridge-combined.patch) as one
single file change, OR its two individual hunks; never apply both forms.
Earlier independent owner handoffs are distinct and require reconciliation
before integration. Individual fixture evidence is pinned to source, not a
claim that native Windows or NTFS acceptance is complete.

All measurements cover generated benign software/filesystem/desktop
fixtures. Actual physical Linux files, SQLite page-cache misses, CPU
and Rust heap allocation counters are distinct from native Windows
latency, storage-device I/O, RSS, end-to-end agent speed or FPS. No game,
model weights, user content, private logs, source authorization, effect
verification or Stop behavior was added to the handoff. No external
provider connection made. Additional independent falsification results
and adverse controls are retained in [independent-review](independent-review/).
