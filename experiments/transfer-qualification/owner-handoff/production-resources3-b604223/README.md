# Resource pass 3: Storage, private UIA reports and contract bookkeeping

Combined source base `b604223f92fa3badcb3fac6b9eb2aa2946b49032` (#337).
All seven independent candidates (nine source paths) applied to an isolated
copy, Windows GNU target `cargo check --offline --locked --tests` passed
12.46s; both patched browser files also passed Node syntax checks.
This is source evidence in the Dot A handoff branch, not main or an
installed runtime. Production owners still need native Windows/Chrome
acceptance, and may reconcile earlier handoffs before integration.

| Candidate | Representative before to after | Decision |
|---|---|---|
| [Storage date rankings](storage-date-rank/) | Full Storage response on 995,999 generated rows, file-backed SQLite: CPU 1187 to 570 ms, wall 1200 to 570 ms; logical page misses 136408 to 87776. | Recommend; same physical witness counts, fallback on invalid scoped parent. |
| [Typed private UIA Explorer snapshot](uia-snapshot/) | 20,000 simulated provider nodes capture+encode CPU 136.8 to 20.0 ms; incremental live heap 71.69 to 22.03 MB; byte-identical result for same captured data. | Recommend; actual COM and time-budget traversal not measured. |
| [Engineering catalogue](catalog/) | 128-route 22.6KB parser CPU 210 to 83 us; incremental heap 187790 to 52549 B. | Recommend, legacy/malformed overhead retained. |
| [SDK resolution](sdk/) | Dense 8 package/22 edge manifest: 30 to 8 digest serializations, CPU 305 to 148 us; allocated bytes 711784 to 292352, same heap peak. | Recommend, bounded stack memo only, no live approvals cached. |
| [Evaluation identity](evaluation-identity/) | 244 identities: requested alloc 578304 to 15616 B, CPU 230 to 207 us; full diagnostic evaluation CPU 395 to 367 us. | Recommend, large escaped generic input stress slower. |
| [Bounded DOM text](bounded-dom/) | Eight long headings: 4,194,304 UTF-16 getter units to zero; 800 prefix units requested. | REVIEW_ONLY, native Chromium blocked by environment. No physical RAM/CPU measurement. |
| [Observer inline title buffer](independent-review/observer/) | 64 short titles: 967 to 903 allocator calls, same peak and CPU within noise. | PARK, allocation churn only. |

All generated fixtures benign; no model weights, user content, actual
desktop captures or user logs are published. Adverse controls remain in
each report. Logical cache misses are not physical disk reads. Allocator
requested bytes are not peak or total RSS. CPU/latency numbers only cover
the specified test path, not whole-agent Windows speed, GPU or model
throughput. No permissions, independent effect witnesses, input consent,
or cancellation checks are removed. Independent challenge results are in
[independent-review](independent-review/).
