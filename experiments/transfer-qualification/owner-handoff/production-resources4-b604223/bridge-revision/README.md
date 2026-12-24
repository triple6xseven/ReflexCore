# Reduce repeated work in Bridge revision observation

Source base b604223f92fa3badcb3fac6b9eb2aa2946b49032. One-file candidate
`src/dev_context.rs` (inventory/physical read only). Baseline SHA-256
109fd30feb448d7f2b475ce5f6d56dde6126d20dc280c3e9a9900120cab10ac7;
candidate alone 4ae05242acd2294b619f5b16f83fe11d228fb08081eb0c3a08bdfef3ee8622f1;
patch 276d0ee51f82ff9bc4ffaf018ebff8d665b6176c9f0362adfec4ed63a254ad3b.

Before, each input reconstructed both instruction filenames at every shared
parent, then every observed file used a new read-to-end allocation. Now
deduplicate exact raw parent spellings in a local memo capped at 64;
still produce names for uncached parents. No file presence or metadata is
cached. Retain one scratch Vec inside a revision, dropping capacity above
64 KiB after each file; all file reads and bytes, digest order, size/total
limits, metadata checks, Git commands and repeat observation checks stay
the same. No state persists across revisions.

384 generated shared-parent input paths: inventory CPU median 504.5 to
93.7us, calls 10,433 to 577. Adversarial unique-parent inventory 494 to
458us, peak 136,311 to 138,495 bytes (bounded memo overhead). Owned
physical file fixture 384 paths, actual source-derived revision functions
with only generated Git witness, scope list and POSIX symlink shim
substituted: CPU p50 repeat 4.096 to 3.226ms, p95 5.562 to 3.894ms,
allocation calls 15,041 to 2,356, cumulative requested bytes 3,212,241
to 265,029; peak 128,540 to 127,324 bytes. Separate 2 MiB file case CPU
6.918 to 5.230ms and peak 4,239,509 to 3,584,149 bytes. Three runs;
adverse repeat large-file CPU median nearly tied; no universal speed.
No Git subprocess timing or actual Windows filesystem latency claim.

512 input inventories compare exact names incl odd spelling/memo overflow,
and the embedded native inventory test passes in the portable extraction.
Actual both-version generated file revision hashes and input maps match,
including fresh mutation, missing file, symlink rejection, exact 2MiB
boundary, oversize and aggregate 16MiB budget rejection, unsupported
directory. Identical metadata-probe counts for successful comparisons.
Full native Rust Windows GNU target typecheck including tests passed
12.98s, no native Windows runtime. The fixture never accesses a real
user worktree or user contents. Its Git witness is deterministic bytes
derived from all actual arguments (incl inventory sorting).

Reproduce by applying the single patch to exact base, run
`python bench/extract.py <baseline-dev_context.rs> <patched-dev_context.rs>`
then `cargo test --release --locked --manifest-path bench/Cargo.toml` and
`cargo run --release --locked --manifest-path bench/Cargo.toml -- <new-owned-fixture-folder>`.
The runner removes only its newly created generated fixture folder.
The other Bridge compaction hunk in this pass is independently qualified and
will be composed by the owner; do not apply a duplicate combined patch.
