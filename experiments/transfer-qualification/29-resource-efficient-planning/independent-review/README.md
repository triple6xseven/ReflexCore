# Independent Study29 resource and equivalence audit

Fresh 384-case panel from `marginal_cases.py --out PANEL` uses input-only RNG,
large u32 weight extremes and set-based Python brute oracle. No real data,
trained weights, action dispatch or holdout outcome fitting. Build
`marginal_audit.rs` as temporary release Rust binary with the qualified
`bounded-marginal` path dependency, serde with derive, and serde_json.
Pass PANEL; compare all exact numerators, denominators, and first-max choices,
including imputed-only, ties, negative utilities, all cap extremes, and
malformed bitmasked input.

`worker_audit.py --studies STUDIES --source WORKER_SOURCE --binary RUST_BINARY
--panel PANEL` exercises both actual worker processes with 768 valid frames,
11 deliberately malformed raw frames interleaved with valid frames, duplicate
parent/observation serialization rejection and both truncated/EOF controls.
Independent timing encloses one preconstructed request write/flush and exact
response read (post-response validation outside window for both arms).
Cold first exchange includes subprocess launch; child CPU time includes startup,
warmup, and clean exit. RSS/HWM/VmSize are observed Linux /proc child-process
metrics during idle after the test. This is a fixed-fixture planner worker
comparison, not the memory footprint of ReflexCore, its installer or Windows.
An embedded caller that already has Python runtime may not realize the entire
standalone worker startup/RSS difference. No batch quantile is sold as
individual physical operation tail latency. Benchmarked input includes many
imputed-only and tied tasks; root's actual heldout distribution has separate
bench results.

`trainer_audit.py --studies STUDIES --candidate COMPACT_REPLAY_PY` loads only
admitted fit inputs, independently checks the exact four model digests against
Study26 and the initial optimizer, and runs nine sparse/subnormal/signed-zero
controls. Timing uses seven matched alternating AB/BA CPU rounds on the same
banks, parity checks outside measurement. Tracemalloc only captures Python
traced allocations during the kernel, not numeric bank loading/total process
RSS. Isolated subprocesses sample RSS before and during the fit with the common
fixture preparation out-of-window; VmHWM is process lifetime. The exact
lower Python allocation peak is demonstrated, but total process memory
reduction is not: common setup dominates. Kernel CPU ranges overlap, so the
candidate is a memory-allocation optimization rather than established speed
improvement.

`scorer_audit.rs` compares initial checked implementation, Study27 prepared
and Study29 in-place exact arithmetic. Build a temporary Cargo binary with
paths to portable-model-abi, prepared-portable-scorer and
inplace-portable-scorer (use identical lexical shared dependency paths to
avoid duplicate Cargo package identity), serde_json with float_roundtrip.
Release mode. It needs no model artifacts for RNG-only controls. Optional
local panel and digest compare actual Study26 Python reference bits without
publishing model parameters. Candidate arithmetic is exact on this tested
host; platform libm and compiler/backend must be requalified. Similar CPU
medians with overlapping ranges do not prove a speed gain. No generic Windows
or product claim, and zero/unchanged allocation calls alone do not quantify
peak memory. Only the text sources and non-parameter reports are included.

Root's separate integrated physical-native benchmark binds both variants to
the final Study28 adapters, actual current-session observations, and a frozen
abstention-only gate. 640 matched physical pairs preserve receipts and event
pins. File whole-session p50 1.359→1.354 ms, SQLite 5.680→5.679 ms: effectively
no gain. The Python orchestrator remains present, so the native worker adds
~1.05 MiB of process RSS rather than removing standalone Python-worker RSS.
The orchestrator CPU field excludes native worker CPU by design and cannot be
read as total CPU. This is a useful candidate implementation, not evidence to
deploy a second process for this specific session workload; direct IPC is
bounded by fixed frame bytes but an unresponsive child still needs a real
deadline/fail-closed lifecycle before production use.
