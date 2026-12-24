# Study 32 — typed fact gaps and bounded questions

Production source: 876a17c52a0aea6b606e592926479a16480b7e88. Prior research: f6e4461e77e9e2ae140e7ec0298a7207974091f0. Standalone review and fixtures only, no production changes, no Game X input, no learned-policy promotion.

## Why this follows Study 31

A single progress feature cannot tell what the agent needs to know. The previous learned estimator did not outperform the strongest deterministic control. Here we separate the **goal's dependencies**, a precise predicate and its scope, observed vs expired evidence, proof sufficiency, and a bounded question. A question is advisory, never permission to act. A partial lookup may witness presence but never prove global absence or uniqueness; a known false mandatory condition is not an invitation to reread until it turns true. Existing owner identity, cancellation, coherent evidence and independent outcome verification remain authoritative. There is no second runtime.

### Components
- **contract/**: dependency-free Rust fact-gap selector and exact ticket response review, bounded owner panel, explicit scope, clock, budget, cancellation, and proof. This does not acquire or persist facts.
- **owner/**: actual World State decision extraction. Existing first refusal can hide another missing fact. A new read cannot be spliced into an older coherent frame. UIA addressed selector and complete whole-tree scan have different scope.
- **file/**: 288 paired owned physical file cases, exact path / existence / unique name. Full rescan, targeted and stronger fair scan-first comparator. All agree with independent oracle. Full scan comparison is intentionally not the only baseline.
- **sql/**: 184 physical SQLite snapshots. Exact alias query against same snapshot/projection vs scoped full inventory, plus inventory fallback. Independent actual-state oracle, stale and duplicate controls.
- **selector/**: abstract generated dependency graph question selection, frozen disjoint evaluation. A reference full-coverage plan reserves feasibility; response-dependent relevance avoids unnecessary reads. Scope and costs are specified, not a production optimizer or neural policy.
- **game-x/**: pinned generic capture/spatial observation extraction. Cropped preparation with matching geometry tested on synthetic neutral fields; missing outside context cannot prove a unique field. No actual OCR/game timing.
- **independent/**: physical ambiguity and revision counterexamples, exhaustive small proof sufficiency, independent component audit.

## Results

| Panel | Verified result |
|---|---|
| Actual owner reconciliation | 4 extracted tests; distinct gap sets can share first refusal; new capture cannot be stitched into existing dual-source evidence |
| File (288 cases) | 288/288 exact full, targeted and independent answers, 64 explicit unknown. Full vs targeted bytes 11,757,621→6,001,531; **stronger predicate-aware scan-first** 6,843,710→6,001,531 (12.3% lower; 280 cases tie). Scope-specific, not a file index benchmark. |
| SQLite (176 exact requests plus 8 inventory fallbacks) | 184/184 exact. On exact requests fact rows 103,512→112, SQLite VM callbacks 832,208→5,568, same 344 queries. For broad inventory neither path claims a saving. Covering index cost not measured. |
| Abstract held-out selector | At full-cover quota, all 512 answers equal exhaustive oracle (184 true, 185 false, 143 grounded refuses); logical work 7,564→5,018 (−33.66%), queries 1,386→957. At half-cover budget target certifies 190/512 vs fixed plan 60/512, but at quarter raw overlap comparator certifies 60 vs adaptive 59. |
| Generic neutral image replay | 86,400 ROI pairs, exact pixel-preparation parity with same scale and one-pixel source halo. A duplicate outside the crop invalidates otherwise identical local label/value. No task effect or Game X real-session evidence. |

Logical counters are not cross-domain comparable. Timings are illustrative generated host read times, not ReflexCore on Windows. The result identifies a portable *representation/selection* mechanism, not a general learned skill. Predicates, completeness and provenance are owner declarations requiring real adapter proof; no arbitrary data provider may self-attest. Safe false/unknown semantics may reduce coverage, correctly.

## Reproduce

Run `python3 reconstruct.py` to restore receipt files split at line boundaries; the manifest pins lengths and SHA-256. Run each component's README in an isolated scratch copy. Owner and game replay read the pinned Git object / previous study, not any private data. No archive or binary is included.

## Next owner handoff

The existing World State already has typed facts. Add a read-only gap projection at the existing planner's refusal/evaluation boundary, with scope-qualified capabilities. Do not equate complete path lookup with whole-selector coverage. Separate fact proof from coherent dual-source verdict. For Game X, owner must supply reviewed neutral field identity, actual source geometry and context before a same-frame narrow preprocessing path can be considered; no public protocol currently authorizes a persistent cross-frame ROI. Existing tags and freshness are not substitutes for completeness. The production integration and live acceptance belong to the designated owner.

**Post-freeze correction:** Wider heterogeneous query costs expose a feasible-budget refusal when initial relevance pruning discards the original coverage witness. The standalone one-line `selector/initial-witness.patch` preserves it. A four-fact constructed counterexample changes from budget refusal at cost 5 to verified logical true at cost 7, equal to cap 7. The original source and reported preregistered evidence remain unchanged. With the correction, same-panel replay retains all 2,048 adaptive budget answers (five traces/costs differ), and plan-quota work is 5,037 instead of 5,018, still 33.41% lower than fixed cover's 7,564. This replay is not a new held-out qualification.
