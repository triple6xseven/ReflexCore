# File Delta: retire superseded record and verify exact saved document

Owner handoff against 65b6f6cc73829d8c43834f1a9244beb88e55a288. Proposed production file: src/file_intelligence/delta.rs. Final save-only patch SHA-256 2452a6f31c0aec41a34e14ba54e71024eabc992590d7c75849f85bc4d30f9493. Current shipping SQLite Delta, independent of the earlier ordered-path merge. No index/schema, record representation, metadata interpretation, Batch receipt binding, source permissions, API or controller changes.

## Proof and scope

Replacement previously retained the fully parsed old checkpoint, a new typed observation, and another parsed tree from independently reloading the saved document. The old observation is no longer needed after the selected baseline ID and root binding are checked. The new record is typed and validated before serialization. Re-reading the persisted blob and independently recomputing SHA-256, then comparing every byte with the requested encoded record, verifies the same document without retaining a duplicate parsed tree. Existing load/compare/status still perform digest, parse and all typed validation. The same record checks (version, ID, name, generation, root, scope and observation validity) are performed on the new record before writing. The saved row schema and serialized bytes remain unchanged.

This is also stronger readback: the former save only checked the reloaded record ID. In an isolated counterexample a fixture-only SQLite trigger substitutes a different but valid checkpoint document with the same ID and a freshly matching digest. Baseline accepts and displays the substituted name; candidate refuses differing bytes and rolls back the original checkpoint. The fixture registers a deterministic innocuous SHA helper only for this coherent-miswrite experiment; it is not a claim that the real application registers that function or that an outside actor can access a private DB.

On forget, the validated old observation is released prior to the deletion/check. All operations retain their original transaction, independent lookup of the selected scope/generation, saved identity checks, SQL progress-handler/deadline and final deadline-before-commit. No physical source files are opened: Delta remains strictly a comparison of indexed metadata observations, not proof of a file's contents. No cancellation/Stop semantics have been added or relaxed.

## Measured host performance, final exact patch

20,000 generated indexed metadata rows in two owned file-backed WAL databases, 3,484,477-byte real checkpoint recorded in both. The measured source-derived Request::execute includes actual typed validation, SQL transaction, exact readback, JSON processing, comparison and commit. One warm-up, 15 alternating-order pairs. Bundled SQLite 3.54.1. Requested Rust allocator live-byte high-water and cumulative allocation requests are not process RSS or native-allocator internal duplication; SQLite memory high-water is reported separately. Thread CPU and wall latency are host-only. Database opening, generation, pre-request selection of the baseline ID and UI/IPC are excluded.

| Workload | Before → after |
| --- | ---: |
| Replace, heap peak | 17,244,180 → 10,345,646 B (-40%) |
| Replace, cumulative Rust allocator bytes | 32,783,380 → 27,236,758 B |
| Replace, allocation/reallocation events | 547,287 → 503,945 |
| Replace, thread CPU p50/p95 | 84.141/172.730 → 76.593/86.065 ms |
| Replace, wall p50/p95 | 84.141/172.739 → 77.172/86.092 ms |
| Compare control, cumulative Rust allocator bytes | 34,350,332 → 34,350,332 B |
| Compare control, heap peak | 16,364,497 → 16,364,497 B |
| Compare control, allocation/reallocation events | 391,295 → 391,295 |
| Compare control, wall p50/p95 | 84.909/114.445 → 92.938/253.900 ms |

SQLite peak allocator delta and logical page-cache access counts match each corresponding workload. The save workload has equal p95 cache misses (1,192), and compare had zero misses on both. This reduces unnecessary Rust heap work, not the amount of storage verification or physical IO; no disk-speed or actual Windows UI claim. Host p95 is variable; do not infer a guaranteed universal tail reduction. Compare is a negative control and has identical deterministic counters, but this run had slower candidate timing. The patch deliberately leaves its serialization and comparison algorithm unchanged.

An earlier combined experiment also counted compare JSON bytes with a no-buffer writer. Although this removed 8,388,480 cumulative allocator-request bytes, compare peak stayed unchanged and p95 was unstable (133.587→230.311 ms on the second paired run); independent review also observed slower comparison CPU. That optimization is intentionally not in the final recommended patch. Its earlier results were not merged into the final result.json.

## Qualification

From a clean disposable checkout of the pinned baseline:

    python3 qualify.py /path/to/ReflexCore /new/empty-fixture-path
    cd /new/empty-fixture-path
    cargo test --release --offline
    cargo run --release --offline -- ./out 15

The driver extracts the pinned full Delta implementation (excluding Windows index-opening/CLI glue), actual SQL/schema, scope-row decoder and SQL progress/rollback wrapper. The normal host path uses the production record ID generator, local filename guards, metadata filters and physical-ID text/time conversion. A small fixture stub disables the unavailable actual Shelf receipt store; existing effect and alias tests still exercise the actual matching implementation on generated receipts, no actual capability is opened. Both before/after execute the real SQLite statements, and persisted normalized typed documents and their independent SHA-256 checks match except generated ID/time.

Nine extracted native unit test instances pass, including the candidate's exact same-ID/different-document readback refusal and existing source alias, partial coverage, transactional checkpoint and Batch effect matching checks. Normal create, status, replace, newer-generation compare and forget parity pass. Seven negative controls per branch (wrong baseline, generation, root, expired deadline, SQL cancellation, corrupt digest/status and corrupt digest/save) retain old checkpoint and autocommit. The metadata-size limit also rejects real overlimit compare and save in both branches, even with raw path budget below 4 MiB. The coherent same-ID substitution shows actual old acceptance versus new transaction rollback. Windows x64 GNU locked tests target type-check of actual patched source succeeded (13.38s); physical Windows/Studio and production receipt-store end-to-end testing remain for integration.

Integrator: apply the one-file patch and rerun existing Windows Delta save/replace/status, compare, compare_batch, forget, rollback and wire/identity acceptance. Compare actual process working set/CPU and warm/cold disk behavior separately. Do not silently drop independent database readback or replace the exact byte bound with a raw metadata length estimate.
