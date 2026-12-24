# File Intelligence scanner: remove per-entry temporary allocations

Owner handoff against 65b6f6cc73829d8c43834f1a9244beb88e55a288. Proposed files only src/local_files.rs and src/file_intelligence/windows.rs. Final patch SHA-256 c4c1856e86b8cf595a39784221ce83182b2dcb8e38265a29ec534766dc6dc8ae. Applies to the shipping scanner and shared name/identity helpers, also used by native FIDX. No index/schema, path admission, observed metadata, source permissions, notification policy or Stop changes.

## What was wasteful

Each decoded entry owned a String but then duplicated it to retain a second spelling for the final guards. The device-name check allocated an uppercase stem on every ordinary file, excluded-directory detection allocated a lowercase copy, and each 16-byte identity was formatted byte by byte through fmt. Ordinary ASCII folded keys also took the per-character Unicode mapping path. The candidate uses one owned name, allocation-free ASCII-insensitive comparisons against the exact prior reserved spellings, direct lowercase hex nibble conversion, and the ASCII fast path only for strings that are entirely ASCII. The non-ASCII folded-key algorithm is unchanged (in particular, a scalar that expands to multiple uppercase scalars is still kept unchanged).

The device guard still trims the stem before checking DOS names, reserves single ASCII digits and exactly superscript 1/2/3 for COM/LPT, refuses the same forbidden characters and trailing dots/spaces, and preserves every other Unicode spelling. Excluded names remain exact ASCII-insensitive equality, not prefixes or locale/Unicode approximations. The observation's name, directory flag, size, attributes, timestamps and zero/nonzero ID handling are identical. The Windows enumeration buffer, UTF-16 checks, alignment/bounds, fallback selection and metadata access, reparse/offline/recall screening, recursive directory identity pinning, exclusion accounting, parent handle, per-entry cancellation and scan limits are untouched.

## Host results (15 alternating pairs)

An owned physical fixture contains 4,096 generated multilingual files plus valid/adverse names, symlink, invalid UTF-8 entry, a private-store subtree, and an excluded subtree. Total admitted files/logical bytes/directories/skips: 4,098 / 131,086 / 9 / 13. For the physical fixture, actual recursive ScanWork source is extracted; only the Windows native directory provider is replaced with actual Linux directory entries and physical metadata. A separate hot-loop benchmark replays one million materializations from the 4,096 real captured host records (not one million disk operations). Both versions include the same folded keys, extension, metadata/ID materialization and digest-of-fields sink. No SQLite insertion, Windows syscall or FIDX publication cost is represented by the replay timing.

| Metric | Before → after |
| --- | ---: |
| 1M replay thread CPU p50/p95 | 750.309/939.546 → 385.614/429.998 ms (1.95× median) |
| 1M replay wall p50/p95 | 750.586/940.481 → 385.701/447.300 ms |
| 1M replay allocation/reallocation events | 8,900,394 → 4,505,854 |
| 1M replay cumulative requested allocation bytes | 177,562,736 → 87,687,500 |
| 1M replay measured temporary heap peak | 104 → 87 B |
| Physical walk thread CPU p50/p95 | 8.978/9.982 → 7.745/8.877 ms |
| Physical walk wall p50/p95 | 9.031/9.981 → 7.744/8.900 ms |
| Physical walk allocation/reallocation events | 49,028 → 30,939 |
| Physical walk cumulative requested allocation bytes | 1,643,049 → 1,273,801 |
| Physical walk measured temporary heap peak | 898 → 898 B |

Every physical run keeps identical counted host directory enumeration starts, symlink-metadata probes, directory opens and identity rechecks: [9, 4,127, 9, 8]. The hot-loop replay performs none. Requested allocator traffic is cumulative, not retained RAM or process RSS: prepared input records are excluded from measured peak. The actual Windows enumeration buffer and SQLite/FIDX store allocations are not represented by the tiny host transient peak. Timings are measured cloud host CPU/wall time; no NTFS or Windows end-to-end speed claim. See result.json and the independent repeat.

### Independent repeat (21 alternating pairs)

The final patch's three embedded native tests also passed in the portable extraction. A second full run recorded in repeat-result.json retained the same allocation reductions and probe counts; wall/CPU changes repeated:

| Workload | CPU p50/p95 before → after | Wall p50/p95 before → after |
| --- | ---: | ---: |
| 1M replay | 710.409/854.375 → 332.692/388.453 ms | 710.457/854.382 → 332.747/402.167 ms |
| Physical tree | 7.733/8.880 → 6.313/7.330 ms | 7.732/8.879 → 6.312/7.329 ms |

The final actual Windows-target locked tests type check succeeded (14.98s); no Windows execution is claimed.

## Qualification

    python3 qualify.py /path/to/ReflexCore /new/empty-fixture-path
    cd /new/empty-fixture-path
    cargo test --release --offline
    cargo run --release --offline -- ./out 15
    cargo run --release --offline -- ./repeat 21

The driver extracts the pinned guards, key/identity encoding, exact native and fallback observation expressions, and unchanged scan walker for both versions. The host compatibility seam supplies actual regular-file identity (device/inode), metadata and directory enumeration rather than claiming Windows access-mode equivalence. The native observation expression and guards consume those real captured fields; invalid UTF-8 and symlink skip scenarios run through the host reader. Raw Windows record parsing/handles are unmodified and are not emulated.

1,113,492 differential name/fold/exclusion cases include every valid Unicode scalar, case and DOS suffix variants; 4,243 native materialized row comparisons check exact typed fields (including zero IDs, unavailable sizes and unsafe attributes); 256 independent tests cover every byte's lowercase hex spelling, and a generated fallback metadata comparison passes. The source-derived recursive walk compared admitted row digests and exact totals, including the hostile physical fixture. Four pre-stop/after-17-entry controls passed. Two actual directory replacements (rename old child and create new one at the same path after metadata capture) are rejected by the unchanged directory identity check before descent; no replacement file enters a result. Three native tests embedded in the final patch cover reserved-name, Unicode fold/exclusion, and identity hex invariants; all three passed. Final actual Windows-target test compile passed.

Integrator: apply both source files as one patch, run actual Windows File Intelligence/NTFS fixture and native FIDX scan/reconcile tests with real owned filenames and cancellation, and separately measure full scan, native working set and index publication. Preserve Windows share/access, permission, scope and generation contracts. No actual user files, protected content or game data were used.
