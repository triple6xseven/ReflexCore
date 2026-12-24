# Independent equivalence and performance audit

Scope: generated benign dependency planning inputs, research-only. No action
dispatch or production claim. Cases are selected by fixed seed without observing
the outcome or benchmarking before selection. Random DAGs have distinct earlier
parents; the suite includes no observations, exactly two observed nodes, narrower
scope, complete/no edges, asymmetric costs, ties, maximal integer weights and
large Python integers. The reference marginal comparator is brute-force sets
rather than the optimized implementation.

For runtime performance, both variants receive identical preconstructed inputs.
Exclude input-file parsing only if both variants do so; report exclusions.
Run one warmup, turn order alternates AB/BA over repeated rounds. Report CPU time
(process_time_ns) and wall time (perf_counter_ns) separately, with actual sample
count, median and range. p95 from a few whole-panel samples is not request p95
and cannot justify a Windows GUI latency gain. Capture exact outputs separately
from timing; equality must include full score vectors, choices and refusal
behavior. Native cross-platform libm may produce tiny differences, so any
bitwise statement is for the tested host and executable only.

## Reproduction

The Python evidence scripts take explicit paths to the committed studies and
optimized source directories. The Rust audit can be reproduced without any
saved model weights from the synthetic RNG alone. To also compare the 512-case
actual Study26 local-only panel, regenerate that panel and supply its digest.
Build rust_audit.rs as a temporary Cargo binary with dependencies:

- portable-model-abi, using the *exact same path* as the optimized scorer crate's
  dependency, to avoid duplicate package identity;
- prepared-portable-scorer, path to the study27 scorer crate;
- serde_json with float_roundtrip.

Use a release build, no shared production checkout writes. Run with
`cargo run --offline --release -- [LOCAL_PANEL PRIVATE_PANEL_SHA]`.
The no-argument mode does not load any historical model.

## Interpretation

All checks are local-harness equivalence on this host. The benchmark excludes
physical observations, file/SQL IO, model import, UI and action verification.
Rust timing includes five candidate channels and one base, and is not directly
comparable to a two-channel benchmark. The disabled gate may skip candidate
scores only when the caller uses its execution-only lazy API and the candidate
callback has no side effects; diagnostic paths still score. A large combined
speedup in an abstained run is not evidence that an active learned scorer is
15x faster. A batch-normalized upper quantile is not request latency p95.
The replay trainer has identical output weights and update schedule but pays
additional temporary memory for decoded numeric rows; a local CPU improvement
does not establish total RSS or low-memory Windows behavior.
