# Avoid the duplicate full-tree catalogue parse

Source base: `b604223f92fa3badcb3fac6b9eb2aa2946b49032`.
Production source `src/repository_knowledge.rs` only. Baseline SHA-256
`fc3f50add9f81a9394200b944fa709464db29821bac787904935c60049ba9168`;
candidate `7b4ae23141bc68be424f70cd01bde3458804670125dff9fd5523a542f1e714be`.
Patch `b08960583332a99d5de518af5b642c2b2aa0b2a93c42e4377e0c41b76e2d3c80`.

The knowledge lookup used to parse the full committed directory as
serde_json::Value only to inspect a schema discriminator, then parse again
into a strict typed directory. The regular schema-2 path now accepts the
single strict typed parse. The original generic parse still occurs when
needed to retain schema-1 routing, duplicate-field behavior, malformed
input error order and unsupported-schema behavior. The type result is
reused instead of parsing again on diagnostics. No Git reference checks,
blob size checks, database queries, scope validation, route ranking,
record verification or status checks are removed. A typed parse that
succeeds with schema 2 can only contain bounded-depth strings/arrays and
the schema integer, not unknown JSON values; serde denies unknown and
duplicate struct fields. A generic parse is retained for all other cases.

Paired release host benchmark on synthetic benign directory structures:
128 routes (22.6KB) CPU p50 209.8 to 82.7us, p95 298.9 to 103.4us;
allocation calls 3,343 to 1,286, incremental live heap peak
187,790 to 52,549 bytes. 288 routes (51.4KB) CPU 485.2 to 185.4us,
peak 456,884 to 145,672 bytes. Repeated raw results included. Legacy
dispatch pays a small failed typed attempt (264 to 268 allocator calls;
17.4 to 17.8us repeat), malformed path peak is slightly lower and median
approximately unchanged. An adversarial unsupported schema with a large valid route array can transiently allocate typed data before falling back; the existing 65,536-byte blob cap remains. No claim about end-to-end retrieval dominated
by Git and SQLite, or Windows performance.

Portable harness: 512 generated directories, 18 explicit boundary forms,
6,399 byte-mutation cases, 711 truncations, six nesting-depth controls and
513-route rejection compare exact success shapes and exact error strings.
An independent reviewer additionally matched 5,978 accepted projections/error strings, including duplicate/escaped discriminator keys, tuple forms, arbitrary malformed UTF-8, surrogate and depth boundaries. Two native unit tests extracted and run on Linux. Windows GNU target
typecheck including tests passed 12.68s. Run the existing native Bridge
knowledge lookup tests before promotion.

Reproduce with `cargo test --release --locked --manifest-path bench/Cargo.toml`
and `cargo run --release --locked --manifest-path bench/Cargo.toml`.
The harness uses the exact candidate helper and structs (only public visibility
and Debug/PartialEq derives added for comparison). No real user files,
knowledge records or model weights used.
