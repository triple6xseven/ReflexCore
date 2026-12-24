# Shipping File Intelligence: bound the location-only search domain

Owner handoff against `86a7f616e5687d5d364f6625624a842770183b58`. The sole proposed production change is `src/file_intelligence.rs`. Patch SHA-256 `4bceae3cd9da9ad44ff4aa0591e459858896f2850349d89f4a0432debec713fc`. This is the current shipping SQLite path, not experimental FIDX. No new index, migration, write, physical lookup or effect.

When the selected folder is searched by **Location contains** alone, the original code uses `instr(d.path_key, ...)` on a directory join for every scanned entry. Even if only one directory matches, the name/size ORDER BY plans may scan most entries, and the path-order plan can visit the whole scope. The previous indexed-parent shortcut requires an extension. An existing covering `entry_parent_extension(scope,parent,extension)` index can also walk the (scope,parent) prefix without an extension.

The candidate uses one bounded join of directory-to-entry, admitting only location-only requests when the existing index is present and the recorded scope has at most 4,096 directories. A probe that returns fewer than 8,193 rows proves the complete location result count; the page then uses the parent index to restrict sorting/scanning to that small domain. The exact count is reused within the same transaction. At or above the cap the original page strategy remains in use, and the complete count uses the same covering join without a LIMIT. Older schemas, additional filters, and high directory-count scopes retain their previous plans.

A directory contributes only if it matches the folded path and belongs to the selected scope; the entry must have that exact parent and scope. This preserves the original join's domain even for representable cross-scope parent references (the schema's separate foreign keys do not by themselves prove scope agreement). The probe is interrupted by the same progress handler. Both the probe and page are read under one SQLite transaction, with the original final Stop/deadline gate. A new generation is never inferred from cached rows. No file paths are authorized for physical access or selection by this optimization.

## Measured host performance

Bundled SQLite 3.54.1, actual generated file-backed WAL database: 995,999 generated entries, 4,001 directories (approximately one million entries/directories), plus one adversarial cross-scope row and independent scope control. Page size 50, warmed SQLite cache: one warm-up per branch, 15 alternating-order pairs. Actual Rust query, request/response, row decoder and SQLite transaction logic were extracted from the base and candidate. Times include typed JSON request construction and first/terminal JSON construction, not external IPC, filesystem verification or Windows UI work.

| Whole response | Before p50 / p95 ms | After p50 / p95 ms | SQLite 1,000-VM-operation hooks, before → after |
| --- | ---: | ---: | ---: |
| Sparse location, name sorted | 76.517 / 88.134 | 1.380 / 1.549 | 8,552 → 55 |
| Sparse location, path sorted | 421.811 / 498.157 | 1.445 / 1.605 | 14,945 → 55 |
| Sparse location, size sorted | 130.848 / 201.382 | 1.545 / 2.322 | 8,475 → 56 |
| Absent location | 155.043 / 174.103 | 0.745 / 0.981 | 14,940 → 48 |
| Broad prefix | 60.077 / 86.209 | 1.783 / 3.054 | 7,093 → 283 |
| Whole root | 58.212 / 62.003 | 31.614 / 38.632 | 11,953 → 8,078 |
| Exact-name control | 0.031 / 0.107 | 0.031 / 0.069 | 0 → 0 |
| Extension+path control | 48.224 / 54.220 | 46.759 / 50.082 | 4,401 → 4,401 |

Sparse, path-sorted first-page p50/p95 were 368.853/444.631 → 1.321/1.502 ms. Tradeoff: broad-prefix first-page p50/p95 **0.255/0.369 → 0.611/1.308 ms**, whole-root **0.309/0.340 → 0.624/0.861 ms** (bounded probe before an otherwise direct ordered page). Both complete responses are faster. Narrow-path sort uses a little extra SQLite peak allocator memory (sparse-name 13,552→216,416 bytes, sparse-path 114,968→216,480), while sampled Rust allocation/reallocation counts are 2,772→2,770 or unchanged for controls. Broad root uses 13,552 peak-delta bytes both. Every measured warm query had zero SQLite page-cache misses; cache hits (logical page accesses, not device I/O) for sparse path sort fell 2,995,242→636. All per-workload first-page/terminal, allocation, peak-memory, cache and VM-hook metrics are in `result.json`. The fixture does not establish cold disk or physical Windows latency; elapsed timings are one cloud host sample, not a laptop claim. VM callbacks are rounded in units of 1,000 instructions.

## Verification

Run the exact source-derived fixture. It generates metadata only in new owned local DBs, no actual user files.

```sh
python3 qualify.py /path/to/ReflexCore /new/empty-fixture-path
cd /new/empty-fixture-path
cargo test --release --offline
cargo run --release --offline -- ./out 995999 15
# non-timing qualification only
cargo run --release --offline -- ./qualification-only 0
```

All eight extracted native unit tests passed (including unchanged search request contracts and prior path/range count-plan tests). 481 paired preview and one-shot comparisons match complete projected results and totals (ignoring only elapsed fields): 8,192 versus 8,193 row boundary, Unicode path and slash folding, zero and late offsets, duplicate names, NULL metadata, five sorts/directions, additional filters, older index absence, high-directory-count fallback, cross-scope parent exclusion. Twelve pre-stop/deadline/after-publication controls refused a terminal result and left autocommit. A second WAL writer inserted a result after first-page publication in each implementation: the terminal count stayed within the first read snapshot, and a subsequent query observed the new row. The real patched Windows x64 GNU target type check (`cargo check --offline --locked --tests --target x86_64-pc-windows-gnu`) succeeded. No native Windows execution or Studio deployment.

Integrator: apply the reviewed patch and rerun the shipping Windows persistent preview/session acceptance plus existing File Intelligence benchmarks, particularly broad first-page latency, old DB fallback and cancellation on a large path. The earlier short/exhausted path-page count proposal is independent; do not combine without rerunning the paired checks.
