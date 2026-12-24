# Move owned Flow worker metrics into the execution report

Base: `65b6f6cc73829d8c43834f1a9244beb88e55a288`. Owner candidate, not integrated or installed. Target only `src/flow.rs`. Patch SHA-256 `b9ed2da4b1a266db69c377d77edb8d5df4c842702db96cf9f1f97fe40fcb64c8`. Original mixed line endings preserved.

## Why

Every Flow dispatch receives an owned, already-admitted worker response. The old loop deep-clones its metrics object, allocates new status and verification strings, discards the original response, and then clones the status strings again when building the retained step report. The candidate transfers only the existing reportable values, not the private remainder of the response. It produces the same field values and defaults for missing, null, wrong-type or nonobject responses. The complete existing report remains retained; no instrumentation or evidence is removed.

The patch does not change manifest validation, request arguments (including mutation flags, target HWND, PID/foreground ownership), dispatch, retries, Stop, pending-effect uncertainty, independent UIA readback, session closing or report persistence. `extract.py` proves that restoring only the shown ownership-transfer changes gives back the exact original source text. Normal existing source-bound admission compatibility rules still apply if a new binary changes its compatibility digest; do not bypass them.

## Qualification

Run `bash qualify.sh /path/to/ReflexCore` with the exact base commit and locked Rust dependencies available. The runner extracts exact original and candidate execution/report structures and pure Flow validation and action argument builders, PendingEffect, finish_report and execute_scoped_flow, plus the old three response-copy statements and the candidate move helper. Platform-only calls are substituted with a deterministic owned local in-memory fixture, independently checking input/output fields and tracking exact dispatch/target/authority arguments. The sink captures the original serialized report structure (time-related fields normalized for comparison). No real Windows GUI, UIA process or game is contacted. Report write failure, Stop and execution outcomes are simulated at existing boundaries; native permission/cancellation/readback tests remain necessary.

- 220 exact response-shape controls for missing, null, string, number, array, object and nonobject top-level values; byte-equivalent retained JSON and equal status/verification.
- 59 exact execution-loop controls: successful owned Input→assert→Apply→independent Output assertion, unowned uncertain mutation, failed verification, ambiguous and malformed responses, action error, cancelled/focus lost, precondition failure, report persistence failure, post-dispatch Stop, one retry of safe read-only action, no retry of mutating toggle, and trusted worker-session close on both success and Stop. Original/candidate produce identical normalized receipts, faults, exact dispatch identity and arguments, mode, action count, retry count, fixture state and independent readback count. Explicit assertions check known success, effect uncertainty, cancellation-unknown, failed verification, foreground requirement and session close.
- Real 22-field phase payload uses the current worker and parent metric key names. Benchmarks isolate retention of already-owned response values, including their disposal; input construction, native actions and final serialization are excluded. Both versions consume exactly the same payloads. Metrics include common retained status-vector allocations. Measured peak heap is additional over prebuilt owned response values and excludes allocator-internal temporary copies; not total process RSS.

### Repeated release measurements

65 alternating paired samples for 1, 32 and 256 responses; p50 and nearest-rank p95 elapsed and Linux process CPU clocks. Allocation counts, cumulative requested bytes and peak additional live heap matched exactly between the independent runs.

| Responses | Allocation calls before → after | Cumulative requested bytes before → after | Repeat elapsed p50 | Repeat elapsed p95 |
|---|---:|---:|---:|---:|
| 1 | 29 → 1 | 3,107 → 192 | 1.272 → 0.281 µs | 1.342 → 0.340 µs |
| 32 | 900 → 4 | 96,160 → 2,880 | 42.703 → 10.666 µs | 65.337 → 14.491 µs |
| 256 | 7,175 → 7 | 770,624 → 24,384 | 325.764 → 70.745 µs | 385.523 → 102.963 µs |

For 256 responses, repeat process CPU p50 was 326.067 → 70.986 µs and p95 386.606 → 103.765 µs. Fixed fixture extra-live heap peak relative to input ownership was 2,915 → 0 bytes for all workloads. The first run's 256 elapsed p50/p95 were 343.491/466.934 → 81.040/176.842 µs; both show lower cost of the same retained records. See both CSVs. This is purely local response/report handling, not a measured Windows desktop end-to-end speedup. The benchmark excludes the separate removal of the final per-step status/verification clones, which is covered by loop-semantic comparisons.

Integrator: review/apply the one-file patch, cross-check normal Windows target, then run ordinary Flow UIA fixture and guarded Goal/Stop acceptance tests. No production source changed during this qualification.
