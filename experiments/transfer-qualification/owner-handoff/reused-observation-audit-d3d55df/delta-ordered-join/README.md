# Stream the sorted path union in File Delta comparisons

Owner candidate only: src/file_intelligence/delta.rs, main d3d55df1daa354382b0588237f1b29afb360080b. Patch SHA-256 d58caa595d38f306b728ba88843b693e7376ac0c43e38f508ecd8f225658db0f. No schema, metadata interpretation, source path or protocol changes.

Both checkpoint and current observation already own lexically ordered BTreeMaps. The old comparison rebuilt a third collection (a BTreeSet of every distinct path), then performed two path-key searches for each path. The candidate walks both iterators together, pairs metadata from their iterators directly, drains either tail and counts changed paths from the status counters. The path-joining stage now has constant auxiliary storage and linear key comparisons. The rest of the comparison still builds its identity tables, rankings, output and optional receipt matches: the full comparison is not allocation-free.

## Differential proof

The portable crate compiles the original and new Rust compare, identities, growth and effect-matching bodies directly from each source file. Supplied metadata and receipts are generated; small stand-ins supply fixed FileTime conversion, identity formatting and receipt fields. The harness compares complete serialized JSON bytes for all 1,024 before/after subset pairs of five distinct paths and four alias/unknown-identity/partial-coverage combinations; the subset cases additionally verify exact changed counts against independent symmetric differences. The actual candidate-native interleaved/tail test compiles and passes in this fixture.

Large fixtures hold at most 20,000 files per observation, not 40,000 per observation. Equal, 95%-shared and disjoint scenarios verify the full output, truncation at 200 rows where applicable, and attribution of a matching Batch receipt deliberately outside the visible page. No content/metadata was obtained from user files. Empty input shows the same 13 small allocations on both sides.

One optimized Linux run, 15 alternating pairs per fixture; median full compare time, counting allocator requests across compare only (including the return JSON; excludes constructing inputs and serializing/comparing returned values). Requested bytes are cumulative allocator requests, not peak memory or RSS. The same workloads on another machine need not have the same times. See paired.jsonl.

|20,000 per side|Changed paths|Requested allocations before → after|Requested bytes before → after|Median compare ms before → after|
|---|---:|---:|---:|---:|
|Identical|0|1,866 → 45|8,317,538 → 7,473,770|41.875 → 32.266|
|95% shared|2,000|3,596 → 1,681|8,515,620 → 7,661,116|36.534 → 28.301|
|Disjoint|40,000|5,345 → 1,704|8,714,255 → 7,666,519|50.929 → 39.856|

The metric describes in-memory local Rust comparison, not SQLite collection, end-to-end CLI/Studio, Windows NTFS or UI latency. The main-like code exercised here only compares already collected metadata. Independent native Windows qualification remains for the integrator.

## Reproduce

Start from an isolated checkout of the exact baseline; set SRC to its absolute path and H to this handoff. Set D to a fresh scratch directory.

```sh
cp "$SRC/src/file_intelligence/delta.rs" "$D/before.rs"
git -C "$SRC" apply --check "$H/delta-ordered-join.patch"
git -C "$SRC" apply "$H/delta-ordered-join.patch"
cd "$D"
cp "$H"/Cargo.toml "$H"/Cargo.lock .
python3 "$H/extract.py" before.rs "$SRC/src/file_intelligence/delta.rs"
cargo test --release --locked --offline
cargo run --release --locked --offline
```

Codex: run the existing Delta checkpoint/compare/compare_batch Windows tests and compare the normal CLI result before merging; keep the checkpoint's identity semantics, representation and detail limits unchanged.
