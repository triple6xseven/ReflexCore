# Terminal freshness owner qualification

Owner proposal only, not merged, installed, or applied to production. Supersedes the two-path v2 apply candidate in sibling `handoff-v2-7279fb3`, not the separate terminal-witness or resource patches. Base `19b58d11fc9af0db6e2caa791a28786d5d174c85`; 14 exact dependency blobs reconfirmed against current main (10 commits, nine unrelated changed paths since 7279fb3). Combined patch replayed on the two exact source snapshots; after blobs verified. Run `python3 preflight.py /path/to/disposable/checkout` before applying. Preflight intentionally refuses a moved base; not a full checkout build.

## Reproduced defect and correction

A duplicate finding can become invalid in the interval before the next inspection; the same inode, filename, length and restored last-write timestamp do not imply the same content. Example: two one-byte files initially equal; rewrite the second in place to another byte and restore its timestamp. Old v2 inventory check still matches; terminal report is stale. The proposal keeps the final inspection's handles until after the final output, reopens and compares an earlier required duplicate finding only when it was not last, checks exact group membership (not just count) and refuses a changed result. No handles held across model inference. Legacy approved single-step v1 is unchanged. Read-data handles use the existing Windows scope sharing rules; metadata-only handles are not blanket content locks, new entries can appear after final enumeration, and final cancellation sampling is not atomic. No claim of atomic snapshot.

Seven actual source-extracted POSIX controls in `controls/results.txt`: changed pair, newly appeared pair, changed membership with identical group count, unchanged pair, duplicate-last, metadata-only, cancel. The first three refuse where the old report is stale. No extra content read for duplicate-last, metadata-only, or observed cancel. This is a physical-file seam, not Windows semantics or a complete model run.

## Matched performance

The archived previous model-free candidate and terminal candidate each have 384 measured physical runs plus 16 warmup runs. Both use a 16-file fixture (14 equal-length 256 KiB files) and a unique-size control. New candidate with cheap action first and duplicate-last reads 3,670,016 B/126 reads vs 7,340,032 B/252 reads for duplicate-first with required recheck. With independent direct byte verification online, median paired elapsed difference is -501.32 us (empty first), -836.11 us (largest first). Zero data bytes for distinct-size control in both orders. Warming and workload-specific ordering matter: do not claim a universal speedup, native Windows timing, or train on this result. Existing raw data and harnesses in benchmark/ and previous-benchmark/.

## Transfer boundary

Independent projections: three equal-length filenames can yield identical count-only trace but different membership; same trace and findings can cost 2 B or 2 MiB. Both reproduced by physical-file fixtures. These projections are not actual Rust reports, no counterfactual, no candidate model fitting or activation. The existing display-only trace is not a trusted training row. Future same-attempt typed witness must be consumed by the actual dispatch, capture eligible decisions and independent outcomes/costs, never accept caller-supplied result as verified. Singleton decisions have no comparative labels.

## Owner action

Run exact preflight then native Windows compilation/NTFS fixture and real model mixed conjunction in disposable checkout. Test changed content with preserved metadata, wrong group membership, both orders, owner pipe closure/global Stop after serialization using the source-pinned operator-only late-stop-probe (generate positive/negative control binaries separately). Prior v2 cross-target checks do not qualify this new source. No native Windows test or full Studio build here. Keep merge/integration with Codex; do not activate any learned policy from these results.
