# Shipping File Intelligence Content: bound earliest text sample by rowid

Owner handoff against b604223f92fa3badcb3fac6b9eb2aa2946b49032. Proposed file only src/file_intelligence/content.rs. Patch SHA-256 58f184afb3d23daa9cb6e4b3b4973b3a464de9d59bcca92d214f60a18ae5e784. This changes only the shipping SQLite metadata sample selection, not the content keyword engine, physical read/admission, index/schema, wire, controller or Stop policy.

## Exact sample domain

Content samples the first 16 indexed eligible TXT/MD files in ascending entry-ID order; a seventeenth eligible row sets truncated. Before the patch, SQLite could scan a large selected scope through an unrelated ordering index and sort even when 17 eligible text rows were present among the first few hundred globally ordered entry records.

For a large recorded scope (at least 4,096 files), the candidate obtains the actual next rowid after the first 8,192 table rows, then scans at most that prefix in rowid order. It retains the exact original scope, directory join, file-type and extension predicates. It returns a prefix only if (a) the table was exhausted or (b) there are already 17 joined matching rows before the cutoff, which proves they are the first 17 globally within the selected scope. The cutoff comes from an actual rowid, not subtraction or addition on sparse IDs. If insufficient, the prefix is discarded and the exact full joined query runs in the same read transaction, using the existing parent-extension index when available to reject irrelevant extensions before loading file metadata. Old schemas without that index use the original joined plan; small scopes use the original plan. No row-size, file-ID or read feasibility filter was introduced: unverified but indexed sample rows still count toward sampled and truncated as before.

The exact same selected-scope/generation/root binding, SQLite progress interruption, capture of one read snapshot, parent/file pin, object identity, unique-link, size/date/attribute check, bounded content read, post-read metadata check, term matching/hash and final scope check remain. The patch does not change Windows APIs or add a new Stop/cancel channel.

The pinned current index schema is important. Independent review additionally found a hypothetical future scope+extension ordering index can make the original query only about 0.011/0.003 ms for late/absent text in a 32,768-row fixture, whereas the forced prefix/old parent index candidate took approximately 0.882/0.806 ms. That alternative index is not present at this base, and we do not introduce it. Requalify the selection strategy if a future index or schema is adopted; this is not a universal optimizer recommendation.

## Host results, full Content request

Real bundled SQLite 3.54.1 file-backed WAL databases, shipping 8 MiB SQLite cache, 995,999 generated indexed entries (sparse rowids), and a separate 200,000 selected + 200,000 other-scope panel where the other scope comes first globally. For each nonempty workload the actual first 17 generated fixture files are written and their identity/timestamps/sizes captured in metadata. The first 16 are physically read. Complete source-derived logical Content query (selection, root/parent checks, file metadata-before/read/after checks, keyword and SHA-256 evidence, final response), with only Windows physical handle APIs substituted by Linux host descriptors. One warm-up, 11 alternating-order pairs. Database generation/open, Studio and IPC excluded.

| Workload | CPU p50/p95 before → after | Wall p50/p95 before → after | SQLite page-cache misses p50 before → after |
| --- | ---: | ---: | ---: |
| Dense early TXT/MD | 348.579/403.715 → 0.616/0.976 ms | 348.587/403.726 → 0.615/0.975 ms | 47,199 → 176 |
| Late text (near end) | 337.988/344.204 → 80.269/126.832 ms | 338.120/345.243 → 80.277/126.830 ms | 47,767 → 5,729 |
| Absent text | 245.860/452.068 → 47.348/75.807 ms | 246.014/454.138 → 47.446/75.863 ms | 47,255 → 4,925 |
| Multi, selected after other scope | 41.102/64.964 → 18.319/31.759 ms | 41.130/64.989 → 18.344/31.827 ms | 8,601 → 5,047 |

Sampling-only SQLite 1,000-operation callbacks respectively 9,033→18, 8,040→6,130, 7,938→6,073, 1,861→1,504. Dense SQLite allocator peak delta 106,480→14,352 bytes; late/absent/multi peak about 106 KB unchanged (64-byte increase). Requested Rust allocator peak unchanged in every workload (dense 141,897 bytes, late/multi 142,129, absent 1,825). Cumulative Rust allocator requests drop slightly dense (185,981→185,849 bytes) and rise by 660 bytes on fallback; this is CPU and logical IO work reduction, not a general RAM peak reduction.

Full response matches exactly. Dense, late and multi workloads each retain identical host physical counts before/after: 17 root/parent pins, 49 identity checks, 16 inspected attribute opens, 16 descriptor reopens, 48 metadata checks, 48 unique-link checks, and 470 bytes read. Absent completes only one root pin and identity check, no source files reopened or read. The dramatic dense gain is from eliminating unnecessary metadata scan/sort, not faster native file content IO. Reported misses are logical SQLite page-cache misses, not storage-device reads; these host timings are neither cold-disk nor Windows end-to-end measurements. With 11 repeats p95 is the slowest observed sample.

## Verification

    python3 qualify.py /path/to/ReflexCore /new/empty-fixture-path
    cd /new/empty-fixture-path
    cargo test --release --offline
    cargo run --release --offline -- ./out 11
    # non-timing qualification
    cargo run --release --offline -- ./qualification-only 0

The driver extracts the pinned query, selected-scope binding, old/new SQL sample selection, actual metadata matcher, actual bounded read and post-read matcher, production filename/parent admission, keyword/hash engine, row decoder/schema, and SQL interrupt wrapper. Windows share/open/reopen and metadata acquisition are the host seam: real Linux descriptors and dev/inode identity, no-follow open and unique link, and reopening the held descriptor through /proc [not an emulation of Windows rename/share restrictions]. The root and parent acquisition calls and actual source matcher logic are retained.

All three extracted native unit tests pass (the new sparse-ID prefix/index fallback and two unchanged keyword tests). 144 own exact projected sample/oracle comparisons across 0/1/16/17/100/4,096/8,192/8,300 rows, legacy/current indexes, sparse IDs, dense, late, absent, scope joins and invalid cross-scope or absent parent witnesses. Independent review separately checked 1,600 raw SQL row pairs and future-index behavior. In the actual physical mixed-readback fixture both versions initially verify 16 files, then exactly eight after introducing unsupported UTF-8, oversize, same-name replacement, symlink, hard link, missing path, mismatched identity and changed size/metadata. Sampled stays 16 and truncated remains true; the seventeenth file is not read. Both pre-Stop/expired-deadline requests refuse terminal success; generation changes during physical read cause the actual final selected-scope check to refuse stale output; a physical root replacement fails before content read. The production Windows-target locked tests type check succeeded (13.08s). No real user files or Windows run were involved.

Integrator: apply this one-file patch and rerun Windows Content acceptance over real owned folders (dense/sparse/no text, multi-scope, prior index schema, denied identity/changed file, generation/Stop), plus the existing File Intelligence search/session tests. Keep all physical witness and cancellation gates independent of metadata search performance.
