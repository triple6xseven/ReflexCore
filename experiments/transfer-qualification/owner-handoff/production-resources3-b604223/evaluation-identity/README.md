# Incremental evaluation identity hashing

Owner handoff against b604223f92fa3badcb3fac6b9eb2aa2946b49032.
Selected patch changes only src/neural_runtime/evaluation.rs.
Patch SHA-256: 0b6f506bb54a1f2b5942ee1aa40fe53f436c0aabf417b96a8923da13bdcfbce7.
Before SHA-256: 83306433f4d240410499beaf3fc4e116b532054f69b2381e3fb9f9ede4745f58.
Final SHA-256: f02aeed1f77fb25c801d91d8b027097a1f473121b4b0ca1aac47816997531871.

## Change and scope

The existing classifier diagnostic computes SHA-256 identity of compact serde
JSON for manifest, profiles, cases and individual evaluation/transfer
receipts. The JSON Vec is allocated only to feed SHA-256 and then discarded.
A full frozen final evaluation has up to 240 receipt identities in its
existing terminal-witness checks.

The selected minimal change writes the same compact serde JSON directly into
Sha256's existing std::io::Write implementation and formats the same digest
as lowercase hex. SHA-256 update chunking does not change the digest. The
serializer must complete successfully before any digest is returned; a custom
serializer that errors after emitting a substantial prefix rejects as before.
No JSON canonicalization, field order, receipt/manifest/profile contract,
verification check, terminal witness call ordering, query, gate, authorization,
prediction or model/weight changes. No change to production input byte caps.
This is the benign classifier evaluation's identity bookkeeping, not model
inference or training.

A custom stack-buffered writer variant was tried but rejected for CPU
regression. Its exact source is after.rs (unselected); final.rs is the only
selected production snapshot and identity.patch.txt the only patch.

## Paired release qualification

Exact pure evaluation/identity functions extracted from both snapshots, plus
the existing synthetic validation/final fixtures. The live campaign ledger IO
entrypoints are excluded; the actual evaluation receives a trusted closure
that computes the same receipt digest and compares against precomputed
synthetic witness digests. The same receipt fields, invalid/duplicate/missing/
foreign witnesses and report JSON match across all variants. No actual
private ledger, provider, model or weights used.

60 release samples per arm, four repeats/sample, cyclic balanced interleaving
of old, direct and buffered. Linux x86_64 thread CPU and wall, heap counters
separate. Heap counters track requested allocation/reallocation event sizes
and live requested bytes relative to start, not RSS, kernel memory, or
transient allocator-internal realloc space.

| Measured workload | CPU p50 us before→direct first | repeat | alloc/realloc calls before→direct | summed requested bytes |
|---|---:|---:|---:|---:|
| 244 identities (240 generated receipts + four manifest/cases/profiles) | 230.058→207.009 | 217.409→197.798 | 1229→244 | 578,304→15,616 |
| complete final evaluation + per-receipt witness digest, no SQL | 394.596→367.320 | 342.509→321.582 | 1421→436 | 628,506→65,818 |
| escaped 249,643-byte JSON stress (unvalidated arbitrary value) | 262.767→477.572 | 259.227→461.719 | 13→1 | 524,224→64 |

The normal generated identities improve median ~9–10%, peak live requested
heap 32,768→64 bytes. Full evaluation bookkeeping improves median ~6–7%; its
peak remains 40,536 bytes (other maps/results dominate) although summed
requested bytes decrease ~89.5%. Full evaluation CPU p95 522.05→471.70 us,
repeat 364.56→343.38 us. Direct writer is not faster for every possible
serialization: deliberate large heavily escaped string stress is ~1.8x
slower despite peak 262,144→64 bytes. Bounded actual typed receipts and
manifest fields are the positive measured case; no broad JSON hashing or
total user task latency claim. Buffered variant is slower and not selected.
Raw aggregate first/repeat CPU/p95/heap reports included.

## Verification

32 portable test executions across original tests and candidate comparisons:
nine original tests on each of old/direct/buffered, three independent
differential/error groups, two exact source regression tests. All digests
match across both stages and four adverse receipt variants; report JSON
matches exactly; escaped Unicode, compact JSON and 64/1024-byte boundaries,
large strings and partial serialization failure checked. Patch applies to
pinned main archive; copied source after patch byte-equal to final.rs.
Full native source Windows GNU target cargo check --offline --locked --tests
passed 13.39s. Host tests and Windows typecheck, not native execution.

Reproduce from handoff directory:

    python extract.py
    cd harness
    cargo test --release --locked
    cargo run --release --locked
    cargo run --release --locked --features count-alloc

Exact snapshots and original synthetic test source are included to audit the
extraction. No raw runtime evidence, actual model, weights or private data
present. Integrator owns applying to current main and native qualification.
