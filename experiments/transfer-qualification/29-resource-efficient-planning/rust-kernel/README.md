# Exact in-place scorer and bounded-memory artifact decode

Research-only generated benign file/SQLite dependency tasks. No production
integration, policy/training change, activation, real user data or model
coefficients are published. Both candidates remain unpromoted.

## Scorer: exact but no speed gain over Study27

Study27 already prepares six order inputs once and shares the immutable base
MLP forward across N policy channels. This is the comparison baseline, not a
slower one-channel-per-call pipeline. The in-place candidate materializes each
rounded dot product's terms in one fixed array of length K, then consumes them
in precisely the original order while overwriting only the already-consumed
prefix with expansion partials. At step k, partial count n<=k, and the original
term p[k] is copied first. All writes are confined to indices <=k. The original
expansion arithmetic, half-tie, output and tanh operations are preserved.
No extra product buffer or heap. Conceptual expansion scratch 176 bytes in
Study27 becomes 104/64/176 for 13/8/22-term dots; this is array capacity,
not a measured total machine stack-frame reduction.

The actual Study26 local-only 512 case panel is paired against the unchanged
Study27 crate. Five channels are reconstructed solely from pinned fit rows:
prior, warm_current, warm_replay, reset_replay, scratch_replay, with all model
SHA digests matched to original training audit. The original two-channel panel
is also measured. A separate 256-case stress uses deterministic bounded extreme
weights/observations; no effect labels or external data.

All 168,960 feature scalars and 36,864 score scalars across the 3 actual/stress
bench configurations match before/after bitwise; choices identical; all
15,360 actual five-channel scores match Python bitwise. Both kernels allocate
zero heap on hot path. Four additional scorer test groups include 8,192
generated cases across 16 extreme model sets, 10,000 cancellation-sensitive
normalized dot cases, malformed parameters/graphs and exact ties.

| Config | first wall p50 µs old→new | repeat wall p50 µs old→new |
|---|---:|---:|
| actual 2 channels | 7.003→7.053 | 7.231→7.296 |
| actual 5 channels | 11.440→11.089 | 10.268→10.346 |
| stress 5 channels | 11.540→11.109 | 9.647→9.752 |

Thread CPU time also flat or worse (actual 5-channel means 19.108→19.208 us
and 18.623→18.980 us); the second run does not reproduce slight first-run
wall improvements. Measurements include score row construction and lexicographic
picks, 24 alternating/rotating rounds, four same-case repeats per wall sample,
eight alternating thread-CPU batches. Same host/library math in both arms.
**Keep Study27 as preferred scorer.** Candidate parity, not a speed improvement.

## Bounded-memory decode: explicit latency/peak trade-off

The baseline reads the entire pinned artifact into a heap Vec before JSON
decode and keeps raw bytes and typed cases alive during validation. An 8 MiB
input cap and 1024 case cap are enforced, but the latter follows deserialization.
The candidate uses a fixed 32 KiB streaming buffer, with bounded row sequences
(case count <=1024, graph parents <=7, observed bits <=2) during decoding.
It verifies the complete SHA before any decoded-case allocation, seeks the
same open file back, hashes the exact second-pass bytes, and never returns the
typed snapshot unless the two digests/length agree. A mutation between passes
is rejected even if the altered JSON has the same length and valid schema.
The same model bounds, case IDs, DAG/observation checks and reference shape/
finite/feature bounds are validated before return. No claim of authentication
or protection from arbitrary path races beyond preceding file-open checks;
the caller supplies a trusted digest. Final inference reference checks still
belong to scoring qualification. This does not claim a constant heap bound
for arbitrary malformed strings; file-byte, collection and serde nesting
bounds remain, actual valid layouts are measured.

| Payload | live requested heap peak before→after | p50 load ms before→after | p95 load ms before→after |
|---|---:|---:|---:|
| actual 512 case panel, 933,838 bytes | 1,852,764→827,260 | 4.327→11.087 | 7.025→20.166 |
| 8 MiB byte-cap whitespace stress, same 512 cases | 17,581,404→827,260 | 11.952→51.464 | 19.194→69.547 |

Typed retained heap is 794,396 bytes in both arms and both payloads. Heap peaks
are instrumented live requested-byte deltas at allocation/reallocation event
boundaries, not RSS, kernel page cache or transient allocator-internal copy
space. Timings are separate builds without heap instrumentation: 15 alternated
load+drop pairs, Linux local filesystem/cache. Candidate peak drops 55%
on actual panel, whereas p50 load becomes ~2.6x slower. Byte-cap stress
uses trailing valid whitespace to probe raw buffer growth, not a claim about a
larger number of tasks; its peak drops ~95%, with ~4.3x slower load.
All typed fields, coefficient bits, and measured case score bits match.
Five additional loader test groups check digest-before-decode, same-length
mutation, explicit bounds/schema/duplicates, trailing bytes/oversize and symlink
rejection. This is a potential explicit low-peak-heap route, **not a default
speed upgrade**. Hot scoring is unchanged after load.

## Reproduce

Use the original Study26 panel regeneration and then make_local_channels.py
with verified study25/26 fit runs, local immutable base and panel. Keep outputs
outside Git. To reproduce byte-cap stress, append ASCII spaces to the original
933,838-byte local panel until it is precisely 8,388,608 bytes; its SHA appears
in the aggregate reports.

    cargo test --release --locked
    cargo run --release --locked --bin inplace-portable-scorer -- LOCAL_PANEL SHA LOCAL_CHANNELS SHA
    cargo run --release --locked --bin inplace-portable-scorer --features count-alloc -- LOCAL_PANEL SHA LOCAL_CHANNELS SHA
    cargo run --release --locked --bin artifact -- LOCAL_PANEL SHA
    cargo run --release --locked --bin artifact --features count-alloc -- LOCAL_PANEL SHA

The two artifact commands accept either actual or padded stress panel. Reports
contain only aggregate metrics and synthetic artifact/model pins. No local
coefficient panels, compiled targets, raw receipts or logs included.
