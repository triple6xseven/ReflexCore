# Second resource pass: existing runtime, no additional engine

Qualification source `65b6f6cc73829d8c43834f1a9244beb88e55a288`; the
next main `b604223f92fa3badcb3fac6b9eb2aa2946b49032` was fetched before
integration qualification. All touched source/dependency paths are byte-identical.
The combined source patches (including the conditional candidate) passed Windows
GNU target `cargo check --offline --locked --tests` on that newer revision.
This is a handoff for the relevant production owners, not a production merge or
a deployment. All measurements are generated, owned cloud fixtures.

| Patch | Representative measured change | Decision |
|---|---|---|
| [UIA selectors](uia-selectors/) | 1,024 ASCII name/kind candidates: CPU 302 to 21 us, alloc 8192 to 0 | Recommend for review; Unicode single-node adverse eager-prep cost disclosed |
| [File scan materialization](file-scanner/) | 1M replay rows CPU 710 to 333 ms, cumulative allocator requests 177.56 to 87.69 MB. Owned host tree 4,098 files 7.73 to 6.31 ms CPU | Recommend; native Windows filesystem acceptance remains |
| [Semantic routing](semantic/) | canonical English CPU 307 to 209 ns, allocation calls 3.625 to 0 per input; Russian 565 to 504 ns and 3.375 to 1 allocation | Recommend; mixed Unicode tail can regress |
| [CLIP projection](clip-projection/) | parse 123 to 52 us, extra heap 3,145,848 to 1,572,864 B | Recommend projection-only; complete package peak unchanged |
| [Recovery cursor digest](recovery-snapshot/) | 384 changed paths CPU 57 to 20 us, 633 to 1 allocations, incremental heap 83,536 to 64 B | Recommend; serde_json default map feature boundary |
| [WebP verification](webp/) | streaming compressed inputs: metadata-heavy image peak 8.39 MB to roughly 9.5 KB | Conditional only; ordinary latency and dense chunk adverse controls retained |
| [Campaign statement reuse](independent-review/) | 256 confirmations 1.242 to 2.132 ms, no authorizer count benefit | Rejected; do not apply |

No candidate cache removes an authority, independent effect witness, identity or
cancellation check. Resource numbers describe the specified component, not
overall PC RAM, whole agent speed, tokens/s, or battery/FPS. The owner should
integrate only recommended candidates independently, recheck current main and
run the existing native Windows acceptance entry points before promotion.
The report and source pin list are frozen; evidence has no private logs,
generated user files, or model weights. Prior owner patches remain independent
and must be reconciled by owners if they overlap source files.
