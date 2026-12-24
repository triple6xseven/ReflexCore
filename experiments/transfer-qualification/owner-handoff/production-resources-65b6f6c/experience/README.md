# Owner handoff: experience read-path allocations and redundant decoding

BASE: `65b6f6cc73829d8c43834f1a9244beb88e55a288`. Path: **`src/skill_registry/experience.rs`** only.

- Original source SHA-256: `a2e452950c031ab6d83e2c5e5481ab8660fba287ac28767ebc809d641f92091e`
- Candidate source SHA-256: `120015a2f8c180a92c25960c472a9c4ae34fbbbfde8b7fcb3a86d5fc2564f7fe`
- Final patch SHA-256: `f74ab8fd3a4566281fc96ca1a8135599c3c7feef8dabd236aabb554d216a49c3`

## Finding and change

The existing single-SQL snapshot of `inspect_rows` correctly streams retained rows, but duplicates an owned identity JSON string and deserializes a full identity for every row, even when 256 consecutive records have the exact same binding/environment/implementation. It also allocates execution/effect strings in every row. This is separate from the prior implementation-key hash memoization patch (different function) and SDK query reduction.

Borrow valid SQLite TEXT directly from the current row. On non-text or malformed UTF-8 call the same original `row.get::<String>` conversion, preserving the driver's original column/type/UTF-8 error. Keep one previous **exact serialized identity and its decoded Identity** inside this call only. Drop it before decoding a different identity and before final report construction. There is no global/cache-across-read behavior, no hash collision assumption, no altered capability comparison, no extra SQL, no persistence, and no effect or authorization change. Retention, recent evidence, all statuses, report schema, all scope comparisons, source/recipe/environment/verifier distinction, current error propagation, and the original read/write/Stop boundaries are unchanged.

In the existing exact schema the identity JSON is bounded at 4,096 bytes. Only one adjacent record is retained, no map of unbounded history. Different serialized texts are deserialized even when semantically equal. A new read sees current DB data. This is a read path only; the candidate does not change write/recovery, admission, or Windows execution.

## Portable exact-source qualification

The harness extracts the exact before/after query, identity and compatibility types, DDL, comparison, and report aggregation from the source. It executes those functions against actual bundled SQLite in-memory databases containing only synthetic document-preview experience. The compiled dependencies are the pinned main versions (rusqlite 0.43.0, libsqlite3-sys 0.40.0 / SQLite 3.54.1, serde 1.0.229, serde_json 1.0.154). No identity detection or Windows filesystem/Studio interaction is stubbed into the query; nonportable code is deliberately outside this portable harness.

Six groups pass:
- Repeated, alternating, grouped and all-distinct 256-row ledgers; every declared status; all 0/1/2/8 scope combinations, detailed and summary; exact values AND serialized JSON.
- Retention >256, exact newest-12 ordering, old malformed row ignored outside retention.
- Actual SQLite malformed JSON, unknown field, NULL, BLOB, invalid UTF-8 and malformed recent metadata; original error type and complete error text identical. No error suppressed by the cache.
- Equivalent identity with different raw serialization remains correctly compared; a malformed row between equal neighbors raises.
- Next real SQL read after database mutation sees changed identity and history; scope changes remain independent.
- Read-only logic does not modify the store.

The full candidate source also passes `cargo check --offline --locked --tests --target x86_64-pc-windows-gnu` in 12.38s. Only a pre-existing unrelated dead-code warning was emitted. This is not a native Windows execution claim.

## Measured result (final patch)

Rust release, real generated 256-row SQLite, five warmup / 40 alternating AB/BA per arm per condition, process CPU timing, nearest-rank p95. Allocator instrumentation is a separate measurement of Rust allocation calls (including realloc), requested bytes, and peak live Rust heap increment within the query (including the returned report but excluding pre-existing input/connection state and SQLite C allocations).

| Pattern / reporting | CPU p50 before → after | CPU p95 before → after | allocation calls before → after |
|---|---:|---:|---:|
| Same identity, 1 scope summary | 203.5 → 53.6 us | 256.6 → 58.9 us | 3,902 → 75 |
| Groups of 16 adjacent identities, 1 scope summary | 194.5 → 64.9 us | 251.1 → 82.5 us | 3,806 → 264 |
| Same identity, 8 scopes detailed | 474.8 → 311.6 us | 542.0 → 370.3 us | 14,461 → 10,634 |
| Alternating identities, 1 scope summary | 180.6 → 178.2 us | 199.0 → 238.3 us | 3,518 → 3,006 |
| All distinct identities, 1 scope summary | 196.9 → 195.6 us | 247.6 → 252.4 us | 3,899 → 3,387 |

Same-identity one-scope summary requested allocation bytes 251,560 → 6,528. **Peak live Rust heap is identical in all 16 tested configurations** (e.g. 5,585 B → 5,585 B for one scope summary, 503,279 B → 503,279 B for repeated eight-scope detailed), after explicitly dropping the cache before final report construction. The all-distinct/alternating median is effectively neutral; some tails regress under cloud timing variation, visible in the raw results. No claim about application-wide, Windows UI, local hardware FPS, or real user history distribution.

The first candidate kept the last identity alive into report creation; a preliminary benchmark exposed +943 B of peak in every condition. The final patch drops it at the end of row traversal (and drops the old cache before replacing it on a miss), eliminating that measured extra peak. Only the final patch, final timings, and final exact-source tests are proposed. This does not claim that every possible allocator/platform has exactly zero added peak.

## Owner action

Review/rebase the one-file patch against current main and any integrated implementation-key patch; these touch nonoverlapping functions. Re-run normal Windows qualification for the experience inspection. No production edit, merge or release was performed.

To reproduce portable checks from this owner-handoff directory, extract the exact base source from the repository at BASE, apply the patch to an isolated copy, and run:

```sh
python harness/extract.py --base original-experience.rs --candidate patched-experience.rs --out harness/src
cd harness
cargo test --offline --locked --release
cargo run --offline --locked --release > new-bench.json
```

The included extracted modules are identical to this extraction. Original and candidate extracted SHA pins are in `extract.txt`. `bench.json` includes all raw CPU/wall timing samples, allocation measurements and input-pattern counts; its evidence contains no real user records.
