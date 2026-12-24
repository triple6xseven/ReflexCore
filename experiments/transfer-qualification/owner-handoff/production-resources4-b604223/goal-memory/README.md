# Owner handoff: stream generic goal-memory keys into SHA-256

BASE: `b604223f92fa3badcb3fac6b9eb2aa2946b49032`. Path: **`src/agent_memory.rs`** only (generic Memory key generation and BLOB parameter representation, not lab-specific functions).

- Original source SHA-256: `c445704f51bf59c241b0a10324e88fb403797d6315efb1c3d73f61adc6d0cc24`
- Candidate source SHA-256: `d9c0d1a2cc1b09eb142d281b4a749566ef022e29e6f0119fdc86df7122c6e836`
- Final patch SHA-256: `a97903edf369d3281a61a217464b581c27d152706a3b5b6b6f665753386db552`

## Finding and change

The actual generic goal-memory open and per-skill reliability lookup materialize complete compact Serde JSON into a heap Vec before hashing. An admitted guarded goal can contain 2,048 skills and many substantial state predicates (the manifest reader allows up to 2 MiB). Each skill identity can repeat two large guard predicates during a history scan. This creates substantial avoidable Rust allocations during planner-adjacent memory lookup; no change to the planner itself is proposed.

Write the **exact same** compact JSON byte stream directly into the existing SHA-256 writer, with the original skill-domain prefix (including NUL) and no prefix for the legacy whole-goal key. The legacy goal-key Vec remains unchanged. The private 32-byte skill digest no longer needs a heap Vec; bind its slice as the same SQL BLOB. All keys, field order (including the existing map iteration order for the same object), default version, contextual fields and database bytes remain identical. No new dependency, cache, storage schema, file read, pin check, permission, reliability calculation, effect verifier, Stop boundary, or SQL read/write/recovery rule.

The serializer still returns the exact underlying Serde error; a partially written digest is discarded if serialization fails. The SHA writer performs no external I/O. A pilot compared direct streaming with 256/1,024/4,096-byte stack staging; the extra staging was slower and not proposed.

## Portable exact-source qualification

The harness extracts the exact Goal/Skill/Guard data types and validation from BASE and the exact generic Memory methods/query/update/retention SQL from before and after. The test only uses the public document verification example and generated benign document goals inside the real 2-MiB manifest input limit. Actual SQLite runs against owned in-memory databases (rusqlite 0.43 / bundled SQLite 3.54.1; serde 1.0.229, serde_json 1.0.154 and SHA2 0.10.9 pinned from the existing project lock). The portable fixture substitutes only the result of the native pinned-input boundary (a known digest, no verified fingerprint, or failed/missing pin). It does not open or execute real user Flows or claim native verifier qualification. The original Memory::apply and record SQL and all their guards remain source-exact.

Six groups pass:
- Actual example and valid guarded/unguarded goals including 2,048 skills, 256 long predicates (up to 4,096 UTF-8 bytes), Unicode/escapes. Exact legacy whole-goal digest against independently hashed compact serialized bytes; every exact domain-separated skill key and full-key batch.
- Default/explicit skill version, order, cost, flow path, window and state predicate changes; exactly the same identity fields affect hashes. Cost/flow changes remain outside skill identity and flow evidence is independently gated by the existing pin check.
- Actual SQLite legacy fallback/seeding, preferred-row precedence, positive/unknown/changed/missing synthetic pin outcomes, count decay and flow-change reset; exact stored BLOBs, penalties, readbacks and observed pin-call sequence.
- Malformed actual SQLite row BLOB/type/range errors (same error type/text and partial-cost behavior) and aborted write transaction with unchanged stored rows.
- 300 independent generated document skill records retain exactly 256 with byte-identical stored 32-byte BLOB keys and counters.
- Deliberate partial serializer write then custom serialization error yields the same error type/message and no digest result.

Forced full Windows-target compile including tests passed: `cargo check --offline --locked --tests --target x86_64-pc-windows-gnu`, 13.10s incl. shared lock wait. An initial shared-build pass reused an unrelated stale lib artifact; touching only isolated-source timestamps forced actual recompilation, which passed. No unrelated source fix or lab path change. No native Windows effect or UI execution claim.

## Measured resource effect

Cloud Linux Rust release; 5 warmup and 30 measured AB/BA CPU/wall samples per arm; repeated calls batched for small cases; nearest-rank p95. Separate Rust allocator instrumentation reports requested bytes (including realloc) and peak heap increment; excludes SQLite C allocation, preexisting input/DB memory and stack. For actual empty-routes apply, real SQLite history lookups run with zero pin calls and the immutable valid goal remains unchanged. The legacy goal-key operation isolates the exact hash expression, not DB open or manifest parsing.

The largest guarded fixture contains 2,048 skills and 1,435,161 compact serialized bytes. The 256-long-predicate fixture contains 1,100,010 compact bytes. Both were parsed and validated with the original limits.

| Measured operation | CPU p50 before → after (us) | CPU p95 before → after (us) | allocated Rust bytes before → after | peak live Rust bytes before → after |
|---|---:|---:|---:|---:|
| Actual example legacy goal-key | 0.32 → 0.28 | 0.44 → 0.42 | 416 → 32 | 256 → 32 |
| Unguarded 2,048 goal-key | 295.81 → 278.54 | 1,528.05 → 421.13 | 524,192 → 32 | 262,144 → 32 |
| Guarded 256 long-predicate goal-key | 1,534.43 → 931.25 | 2,607.77 → 1,910.37 | 4,194,208 → 32 | 2,097,152 → 32 |
| Guarded 2,048 goal-key | 1,951.98 → 1,470.05 | 2,216.67 → 1,767.01 | 4,194,208 → 32 | 2,097,152 → 32 |
| Guarded 2,048 all-skill-key batch | 3,153.92 → 2,578.91 | 4,396.65 → 3,305.92 | 4,804,867 → 0 | 1,290 → 0 |
| Guarded 2,048 actual empty-routes apply | 4,553.50 → 3,437.75 | 6,674.83 → 5,125.90 | 4,804,867 → 0 | 1,290 → 0 |
| Unguarded 2,048 actual empty-routes apply | 739.84 → 731.91 | 780.25 → 904.32 | 327,680 → 0 | 128 → 0 |

On the measured 2,048-skill guarded input, 10,240 Rust allocation/reallocation calls in per-skill hashing and actual empty-routes lookup vanish. The exact whole-goal key's measured temporary heap peak drops from 2 MiB to the retained 32-byte legacy key. Unguarded batches are roughly median-neutral and some p95s regress; all raw samples retained. These are isolated cloud resource results, not full product latency, native Windows RAM use, a faster planner or a claim that the SQLite engine allocates nothing.

## Owner action

Review/rebase the one-file patch and re-run native Windows generic goal memory/verified document acceptance. No production edit, commit, refs, release or lab/weapon function modification performed.

To reproduce from the standalone owner package:
```sh
python harness/extract.py --base original-agent-memory.rs --candidate patched-agent-memory.rs --root /path/to/BASE-checkout --out harness/src
# Copy BASE examples/goal_agent_demo.json to harness/src/example.json if rebuilding fixtures.
cd harness
cargo test --offline --locked --release -- --nocapture
cargo run --offline --locked --release > new-bench.json
```

Exact extracted modules are included. `extract.txt` records source pins; `bench.json` contains all raw timing and Rust allocation measurements. Only the public sample or synthetic benign document data was used.
