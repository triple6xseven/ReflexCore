# Owner handoff: allocation-free canonical semantic phrase resolution

BASE: `65b6f6cc73829d8c43834f1a9244beb88e55a288`. Path: **`src/skill_registry/semantic.rs`** only.

- Original source SHA-256: `7feb842d617e06bc7fe63f1d64a8b7919b43692023b866ebff05c62c93345822`
- Candidate source SHA-256: `03028092033653245927fc3f17df65b867c234f8b6d88f6febb217e79ed1d080`
- Patch SHA-256: `a728b609732284c5b14a63b354a7e432dfa655a3d4e0f14bb450bde27946eef6`

## Finding and minimal scope

The real folder/selection preview and approved folder-check path calls `semantic::resolve` to propose a registered skill from a complete utterance. The original resolver collects word slices into a heap Vec, builds a joined String, then creates a second lowercased String, even for an already normalized lowercase ASCII brief. It also independently strips the same ordinary folder verb/location suffix for each of the three folder vocabularies.

The patch keeps the control-character and raw 768-byte guard first. Canonical lowercase ASCII (including trimmed outer spaces) is borrowed; uppercase ASCII uses one owned string; ASCII with repeated spaces uses one whitespace buffer, lowered in place. Unicode still uses exactly Rust's **full-string** lowercasing (preserving context-sensitive mappings such as Greek final sigma), with a whitespace buffer only when needed. There is no custom per-character Unicode mapping, fuzzy matcher or text token deletion.

Parse the shared folder noun once; the extra group verb is still duplicate-only. The shelf image frames and direct questions retain their exact prior matching rules. Every registry entry is still scanned and a multiple match still yields no selection. All skill identity/version/verifier/capability metadata and the discovery/capability contract remain exactly unchanged. No path or command is introduced. The downstream stale selection check, explicit folder/image selection, verification and Stop checks are untouched. This is only CPU/heap work in the pure phrase resolver, **not** an operation authorization or execution change.

## Source-derived exact regression

The portable harness extracts the exact resolver modules from before and after (drops only their built-in Windows-project tests) plus all twelve registry metadata entries and the exact saved-text ID from BASE. Only the four benign folder/Shelf semantic vocabularies are exercised, with no adapter or effect invocation. The original product test modules remain intact; a forced full Windows-target compile including tests passed.

- 11,572 generated registered phrase cases across both languages, every declared folder alias/verb/article/location suffix/punctuation combination and shelf frame/name combinations. Each exercised in canonical, uppercase, multiply-spaced ASCII and Unicode-whitespace variants (46,288 accepted-case comparisons). Appended-clause counterexample for each. Exact normalized text and full serialized skill metadata equality.
- All existing negative examples, plus explicit negations, quoted/foreign operands, paths, trailing clauses, stacked suffixes and punctuation, group-only restrictions, embedded format characters.
- Raw byte boundaries at 768 and 769, full Unicode control/whitespace codepoint loop, 50,000 deterministic arbitrary Unicode inputs, contextual lowercasing expansion/cases. The comparator tests normalized text itself, not just both rejecting an unknown request.
- All catalog semantic descriptions and selected serialized capability metadata exact.
- Separate synthetic duplicate benign registry entry under harness-only feature `duplicate`: both resolvers return no candidate for ambiguous matches and still resolve unrelated skills. Normal harness contains the original twelve-entry registry.

Five normal groups and one duplicate control pass. Full candidate `cargo check --offline --locked --tests --target x86_64-pc-windows-gnu` forced recompilation and passed in 10.96s (only an existing unrelated dead-code warning). This is a typecheck, not a physical Windows/Studio interaction.

## Measured result

Cloud Rust release, exact fixed parser and registry metadata, five warmed batches and 40 measured AB/BA batches per arm/category at 4,096 requests per batch. Inputs and outputs are black-boxed; both arms return the same match count. Process CPU and monotonic wall timings are recorded in nanoseconds per resolver call; p95 is nearest rank. Rust requested allocations and peak live heap are measured separately, not process RSS.

| Category | CPU p50 before → after (ns) | CPU p95 before → after (ns) | allocations/request before → after | peak live bytes before → after |
|---|---:|---:|---:|---:|
| Canonical lowercase ASCII | 306.9 → 209.4 | 572.8 → 396.6 | 3.625 → 0 | 192 → 0 |
| Uppercase ASCII | 277.4 → 197.2 | 329.8 → 223.9 | 3.625 → 1 | 192 → 32 |
| Repeated ASCII spacing | 312.1 → 249.5 | 509.3 → 348.0 | 3.625 → 1 | 192 → 47 |
| Canonical Russian | 565.0 → 503.5 | 1,074.3 → 936.1 | 3.375 → 1 | 234 → 53 |
| Uppercase Russian | 657.8 → 599.4 | 702.1 → 634.3 | 3.375 → 1 | 234 → 53 |
| Noncanonical Unicode spacing | 581.4 → 570.9 | 711.0 → 747.0 | 3.375 → 2 | 234 → 118 |
| Rejected negative phrases | 388.6 → 305.9 | 704.5 → 564.4 | 3.25 → 0.375 | 192 → 41 |
| Control/length/padded-boundary mixture | 922.2 → 812.6 | 1,124.6 → 991.9 | 1.20 → 0.20 | 136 → 36 |

The canonical ASCII resolver heap allocation disappears completely in the measured batch, median is ~1.47x faster (about 98 ns saved per call); all tested categories lower allocation volume and peak. Mixed Unicode spacing has a worse p95, which is retained in the evidence. These are tiny local parser operations: no claim about full folder inspection, application response time, Windows hardware speed or end-to-end automation latency.

## Owner action

Review/rebase the one-file patch and re-run native Windows preview/check regressions. Production code, Git refs and releases were not changed. The original implementation and source-extracted modules are pinned for review.

Reproduction from this owner-handoff package:

```sh
# Obtain the original and patched semantic.rs plus BASE skill_registry.rs
# and saved_text.rs from an isolated checkout of BASE.
python harness/extract.py --base original-semantic.rs --candidate patched-semantic.rs \
  --registry skill_registry.rs --saved saved_text.rs --out harness/src
cd harness
cargo test --offline --locked --release -- --nocapture
cargo test --offline --locked --release --features duplicate
cargo run --offline --locked --release > new-bench.json
```

The included exact extracted modules permit immediate portable reproduction. Source/extraction digests are recorded in `extract.txt`. `bench.json` contains raw timing samples and allocator counters. No real user requests, files, effect logs or weights were read or published.
