# Real folder inspection control for same-attempt provenance

Base: 61cccc4e8b8c76f2d8f4987c31686fb47da11534. This is complementary evidence for #396, not production changes or a learned policy.

The source already implements a conditional folder inspection in `src/handoff/owned_agent/inspection.rs`:
`Find exact duplicates. If none are found, show the largest files.`

The test generator pins five exact Git blob IDs and extracts Goal, pending, select, admit, duplicates, inspect, singleton_groups, run, draft_inventory and bounded. It runs the actual extracted Rust on disposable POSIX files, with explicit replacement seams for native Windows ownership and the Ollama completion. The scripted completion returns the first admitted enum option (or a deliberate invalid option); it can mutate an owned temporary file between model selection and actual dispatch. A separate Python runner reopens the bytes independently and checks duplicate groups and largest-file result instead of treating planning output as evidence.

Six scenarios passed:
- Identical bytes: exact pair observed, no fallback, one legal tool.
- Same length but different bytes: verified empty, then largest file, one legal tool per step.
- Inventory mutation before first activation: previous generation is superseded, only fresh generation executes, verified empty then fallback.
- Second inventory mutation: error, no result published.
- Conjunction, inventory changes after one actual verified action: verified generation 1 stays in decision_trace, then superseded generation 1, generation 2 re-verifies from zero observations. The final results contain only generation 2. A training reader that treats each trace "verified" as a final-goal episode silently misattributes the earlier generation. This does not make the earlier actual observation false; it makes the join invalid.
- Invalid planned tool: error, no result published.

The conditional has exactly one legal option at each decision (1, 2, or 3 scripted model requests per successful control). Therefore no learned decision benefit can be inferred. There is a possible latency opportunity to bypass inference on singleton legal sets, but this needs separately qualified protocol/decision_count/decision_source semantics and native cancellation/ownership tests. Do not equate skipped model requests with a measured speedup here. The conjunction has two legal options at its initial decision, but an ordering-learning claim requires measured effect differences under equal resources and frozen independent outcomes.

Reproduce: create a scratch Cargo project using handoff-control-Cargo.toml, run qualify-handoff-control.py BASE_CHECKOUT SCRATCH/src/main.rs, cargo build --offline, then run-handoff-control.py SCRATCH/target/debug/handoff-provenance-control. Compare handoff-control-result.json (no file names, content, paths, or run identifiers). No live Windows model, no real profile, no learning activation, and no new permission or authority. Next step for the owner: mint execution-attempt identity before the inventory observation; attach generation and actual dispatched operation before execution, preserve completed/superseded and cancelled/error terminal states; qualify same-attempt independent verifier and avoid treating the existing read-only trace as a training receipt.

Fresh check: main advanced to 4c4759a50bac17a66f6dd79e4cfe92a64055e792 (13 commits); all five extracted input blobs remain byte-identical. This control is valid for those exact inputs, not a qualification of newly changed Studio/MCP paths or a license to apply earlier pinned patches.
