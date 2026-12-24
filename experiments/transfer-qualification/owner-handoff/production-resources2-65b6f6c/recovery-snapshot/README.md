# Recovery snapshot digest without a copied JSON tree

Source base: `65b6f6cc73829d8c43834f1a9244beb88e55a288`. Owner-only patch for
`src/dev_context.rs`. No runtime or public installation was modified. Apply from
the exact source base and integrate with the Bridge owner.

The existing resume path cloned the full JSON packet, removed the top-level
arrival diagnostic, then allocated a second string to compute its snapshot
SHA-256. The candidate serializes the same ordered map, omitting only that
top-level diagnostic, into a SHA-256 writer directly. The original packet is
never modified. No git, filesystem, SQLite, admission, cursor or cancellation
operations are removed or cached by this patch. Invalid internal non-object
packets fail closed. Existing cursor digest bytes are preserved; tests pin
this behavior across Unicode, escaped strings, nested fields with the same
name, arrays, nulls and numeric values. The actual dependency feature tree
contains only serde_json's default/std features (ordered BTreeMap); if a future
dependency enables preserve_order, the existing removal/reordering digest
contract must be independently requalified before changing features.

Paired release host test, 512 synthetic cases, arrival-only change must retain
cursor, task-version change must invalidate cursor, unmodified original. Two
production unit tests extracted and executed on Linux. Windows GNU target
`cargo check --offline --locked --tests` passed (typechecking only).
The recovery-shape benchmarks use generated fields and bounded-size
changed-input inventories; stress shapes are not claims about valid task
unresolved counts. The largest recovery-shape case (384 changed inputs,
22,788 encoded bytes) allocated 633 times versus one 64-byte returned digest,
incremental allocator peak 83,536B versus 64B, CPU median 56.97 versus
19.67 microseconds; repeated at 69.56 versus 19.88 microseconds. The smallest
recovery shape peak 27,856B versus 64B. Peak is incremental Rust heap above
the already-built packet, not process RSS. All source/DB observation time and
final packet formatting are excluded. Results are not end-to-end Bridge
speed or a physical Windows measurement.

Reproduce: apply the patch to an exact source checkout; `cargo test --locked
--release --manifest-path bench/Cargo.toml` and `cargo run --locked --release
--manifest-path bench/Cargo.toml` in this folder. The portable harness contains
the exact source helper and a same-source equivalent of the previous digest
block. The lockfile uses the same sha2 and serde_json versions as production.
`recovery-benchmark.csv` and `recovery-repeat.csv` preserve both paired runs;
stress old-first, recovery new-first. On Windows run the existing Bridge
recovery/detail cursor acceptance, including arrival events and stale
cursor cases before integration.
