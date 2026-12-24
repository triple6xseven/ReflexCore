# Owner handoff: bounded SDK dependency-digest memo within one bundle

BASE: `b604223f92fa3badcb3fac6b9eb2aa2946b49032`. Path: **`src/skill_registry/sdk.rs`** only.

- Original source SHA-256: `2c4fee15f6d137c906314d49bc5d7630b5219e64e27ae77b7d4ed086f769d5aa`
- Final candidate source SHA-256: `db43f7fc91d7036603daaf1da83cca3061c7c87068012db0d28ee3029a9edcea`
- Final patch SHA-256: `896e3a691a7c3835739d37b0733996ea7375f943a8571c8d418ac0d201b29e96`

## Finding and proposed correction

The existing SDK `parse` validates every package against the trusted owned-saved-text binding, then resolves the bounded dependency graph. Its memo of already resolved contracts correctly avoids resolving dependencies again, but the existing-contract branch still calls `existing.digest()` for every inbound dependency reference or subsequent top-level visitation. That reconstructs the complete canonical `serde_json::Value`, reserializes it and hashes it even when the immutable contract has not changed. A maximal eight-node/22-edge DAG requires 30 such canonical digest computations although it only contains eight distinct resolved contracts.

Retain the already computed 64-byte canonical digest in a local fixed-size **stack memo**, with eight borrowed manifest-key slots (640 bytes on the measured x86_64 Rust host, `size_of::<[Option<(&str,[u8;64])>;8]>()`). Populate only after complete dependency resolution and successful canonical hashing. An absent/unsuitable memo entry falls back to the original `existing.digest()`. Preserve the exact existing resolved map, output type/shape, serialization/canonical hash function, DFS order, package version checks, missing/duplicate/cycle errors, resource limits and native-binding validation. No cache survives the parse call. No amendment to persisted SDK contracts, compatibility/implementation-key calculation, current-binding or approval/revocation state checks, effect selection, verifier, or Stop. It never uses old approval as authority for a new bundle. This is separate from previous implementation-key and admission query reductions.

## Source-derived exact regression

The portable harness extracts the exact Package, Resolved, check_identity, check_contract, resolve, parse, canonical fingerprint body, native saved-text binding data/selection, registry metadata, native contract serialization and profile contracts from BASE. The implementation hash uses the exact original *bytes* of the owned-saved-text effect source as data; no adapter or effect is invoked. The included sample manifest is the public repository example. Dependencies are pinned from the existing project lock (serde 1.0.229, serde_json 1.0.154, sha2 0.10.9).

Five normal test groups plus one separate instrumented count test passed:
- Actual example, all 1..8 package widths, disconnected/chain/dense graphs, reversed manifest order; exact complete resolved JSON and SHA per node.
- 512 generated bounded DAGs and deterministic input-order permutations; every dependency pin equals the independently recomputed SHA of the canonical target contract, complete output remains byte-identical.
- Changed input provenance with same package ID changes the appropriate transitive closure exactly; a subsequent new parse, including a cycle, cannot inherit old hashes.
- Missing and wrong dependency version (including a dependency already resolved earlier in the traversal), duplicate IDs/skills, unsorted/duplicate/excess dependency lists, self/multi-node cycle: exact original errors.
- Foreign operation/verifier/adapter, capability add/remove, unsupported ports/preconditions/restrictions/identity/schema, unknown fields, oversized/invalid/duplicate-field JSON: exact original errors using the real pure native contract validator, not a permission stub.
- Instrumented canonical digest calls: no edges 8→8; chain 8/7 edges 15→8; dense 8/22 edges 30→8. Counter instrumentation compiled **out** for measured timing.

Full candidate `cargo check --offline --locked --tests --target x86_64-pc-windows-gnu` forced rebuild and succeeded (20.92s incl. shared build-lock wait, existing unrelated dead-code warning only). This does not constitute a native Windows execution/admission test.

## Final measured resource effect

Cloud Linux Rust release; exact same manifest bytes and trusted native contract validation, 5 warmup and 40 measured AB/BA calls per arm/pattern, process CPU timing, nearest-rank p95. The timing includes parsed-map construction and teardown but not loading the manifest from storage. Allocation counters are measured in a separate call (Rust allocator requests incl. realloc, not process RSS or stack size).

| Pattern | CPU p50 before → after (us) | CPU p95 before → after (us) | allocation calls before → after | peak live Rust heap before → after (B) |
|---|---:|---:|---:|---:|
| Actual 2-package example | 40.6 → 35.0 | 53.8 → 60.5 | 679 → 567 | 37,024 → 37,024 |
| Single package, no edge | 15.9 → 16.0 | 18.1 → 19.3 | 274 → 274 | 22,341 → 22,341 |
| Eight disconnected (no edge) | 125.5 → 124.8 | 187.2 → 204.4 | 2,170 → 2,170 | 72,313 → 72,313 |
| Eight-node chain | 170.9 → 131.6 | 212.0 → 201.3 | 3,188 → 2,317 | 77,766 → 77,766 |
| Eight-node dense DAG, 22 edges | 304.8 → 147.7 | 402.0 → 206.0 | 5,658 → 2,562 | 88,007 → 88,007 |

Dense requested allocation bytes 711,784 → 292,352 (59% lower), ~2.06x median CPU speedup on this maximal connected case. No-edge allocations and requested bytes are exactly unchanged. Peak live Rust heap is the same in all five final configurations; the separate fixed stack object is 640 bytes. Smaller workloads show modest/neutral median changes and worse p95 in several cases; keep the measured tails visible. There is no universal performance improvement or Windows/device/runtime latency claim.

### Reject earlier alternatives

A single temporary map of `(Resolved,digest)` required rebuilding the final map; it reduced dense hash work but increased single-package requested allocation bytes 37,499→43,603 and dense peak 88,007→88,719 B. Next version kept the original map and a Vec memo only for referenced nodes; no-edge allocation counts/bytes/peak returned to baseline, but dense peak still grew 88,007→88,775 B. The final stack-byte memo removes both heap penalties. Only the final patch is proposed; earlier timing results are adverse design evidence, not release claims.

## Owner action

Review/rebase this one-file patch and re-run native Windows SDK validation/inspect and the existing SDK review/reuse/revocation acceptance. No production edit, commit, refs, release or live approval were performed.

Reproduce in the standalone harness (source extractor uses an isolated checkout of BASE plus original/patched SDK text; exact extracted files are included):

```sh
python harness/extract.py --base original-sdk.rs --candidate patched-sdk.rs --root /path/to/BASE-checkout --out harness/src
# Copy BASE examples/skill-sdk.json to harness/src/example.json if rebuilding the source fixture.
cd harness
cargo test --offline --locked --release -- --nocapture
cargo test --offline --locked --release --features digest-count exact_digest_calls_reduce_per_dag_edges -- --nocapture
cargo run --offline --locked --release > new-bench.json
```

Source/extraction/effect-byte pins are in `extract.txt`. `bench.json` contains raw timings and allocation counters. All fixtures are the public example or generated benign manifest data.
