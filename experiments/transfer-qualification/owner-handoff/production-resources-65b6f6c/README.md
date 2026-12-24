# Production resource paths: six independent owner candidates

Base and latest observed main 65b6f6cc73829d8c43834f1a9244beb88e55a288 (#334). These are textual owner handoffs, not changes installed in production. Six separate source files, exact patches jointly apply to clean base and cargo check --offline --locked --tests --target x86_64-pc-windows-gnu passed (22.11s warm). No native Windows UI, full inference benchmark, setup or merge. Integrator owns applying independently and combining any previous handoffs.

| Candidate | Measured local before → after | Qualification |
|---|---|---|
| Flow worker report | 7,175→7 allocator calls (256 already-owned responses), CPU p50 326→71µs | 220 response and 59 execution-loop controls; identical normalized reports/effect/Stop, modeled fixtures |
| Delta checkpoint replacement | 17.24→10.35MB peak requested heap, CPU p50 84.14→76.59ms (20k records) | 9 source tests, actual SQLite WAL, same-ID coherent substitution now rolled back instead of accepted |
| Skill experience inspection | 3,902→75 allocation calls / 256 repeated entries, CPU p50 203.5→53.6µs | 6 exact-source suites, errors and read-only state; same peak across all 16 configs |
| Ollama metadata/request JSON | 1,933→569 allocations (40-model catalog), p50 126.8→65.6µs repeat | 10 source/loopback tests, 4,096 generated diff cases; same POST, cancellation, model identity |
| CLIP pixel preprocessing | 4K RGB CPU p50 5.80→2.95ms repeat, 96×64 RGBA 233→38.5µs | 286 generated paired cases, 43,051,008 exact f32 bits; independent 256 cases, heap unchanged |
| Repeated Unicode keyword matching | 8,746→19 allocations, p50 1.39→0.84ms repeat | 20,480 synthetic pairs and 10 physical generated files; conditional review-only optimization |

Important negative controls:
- Delta comparison counting without allocation reduced traffic but not peak and caused a contradictory latency regression; **not in final patch**. Keep compare unchanged. Record readback strengthens proof via exact persisted bytes and digest rather than ID only.
- CLIP near-native source crop sizes 113..224 keep old implementation after initial 224 tail regression. Extra fixed stack for larger images ~3.5KiB; no heap or Windows ML claim.
- Unicode memo may increase CPU for ASCII punctuation and late control characters, with unique-word workload one extra bounded allocation. **Do not automatically promote**; run native representative mixed corpora. ASCII algorithm unchanged. Repeated word acceleration is real, not universal lower RSS.
- No claims about total process RSS, FPS, tokens/sec or whole product latency. The owner patches preserve existing authorization, actual observations and independent result checks. Independent-review is separate evidence, including the rejected Delta compare experiment.

Historical Shelf follow-on 2a53fe1 independently checked: one conservative envelope-bound correction, no production change. Shapes just above 30,624 pixels may shrink even if previously under actual wire limit; the bounded budget is intentional. Native Shelf regression test remains an integrator task.
