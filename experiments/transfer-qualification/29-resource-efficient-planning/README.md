# Study 29 — resource-efficient exact planning

Base 86a7f616e5687d5d364f6625624a842770183b58. REVIEW_ONLY. No production edit, deployment, learned-policy activation, or new training outcome. All planning inputs are generated, owned benign file/SQLite dependency fixtures. The 512 actual study views are historical performance inputs, not new model qualification.

## Exact native fallback

The quarter-flip marginal estimator is ported to dependency-free bounded Rust. It computes the same six integer numerators, common denominator and first-order tie; no new model, calibration or approximated arithmetic. Explicitly refuse input outside positive u32 weights / cap1..8 / eight-node earlier-edge DAG / 0 or 2 scoped observed bits. Python supports unbounded weights; do not silently truncate them into the Rust contract. Denominator upper bound <2^58. 5,632 matched views, 33,792 exact scores, all choices identical, nine unit tests including 4096 independent direct-mask cases. No heap allocations in the scoring call. Median isolated actual-view Rust .500 µs vs optimized Python 54.501 µs (not inclusive of UI/IO/framing).

Native-worker prototype uses one persistent process, exactly 40-byte requests and 72-byte responses (little-endian, pinned version+request ID, explicit malformed frame refusal, no effects). Test-only bridge; a production integration requires full lifecycle, timeout/Stop, independent observation permission and verification. The worker does not make any file edits or dispatch any action. Source protocol refuses duplicate parent/observed IDs before bitmask conversion; malformed/truncated frames cannot return partial choices.

Measured identical IPC request/response workloads, 512 actual + 256 stress + 9 malformed initial parity, five paired rounds of 2,048 sequential requests per arm:

| Resident worker | Hot p50 / p95 | First response p50 | Child CPU incl startup | Linux VmRSS/HWM median |
|---|---:|---:|---:|---:|
| qualified fast Python | 87.74 / 165.29 µs | 17.36 ms | 195.36 ms | 7,884 KiB |
| exact Rust | 17.18 / 23.30 µs | 1.46 ms | 17.63 ms | 1,076 KiB |

Process RSS includes runtime and mapped pages, not heap only; not whole ReflexCore. Parent and pipe measured identically. 6 serializer controls, 3 Rust frame tests. Independent fresh worker audit includes 768 valid frames +11 interleaved invalid, 4 malformed serializers and 6 truncated/EOF controls; independent CPU and RSS results reproduced the direction.

## Physical session integration is a negative performance control

640 pairs (1,280 physical runs) with Study28 file/SQLite candidate adapters and independent raw witness, exact prior receipt/audit matches; disabled learned gate only. Python in-process marginal vs persistent Rust worker:
- File decision p50 71.86→61.84 µs; whole 1.359→1.354 ms.
- SQLite decision 86.41→82.57 µs; whole 5.680→5.679 ms.

No meaningful whole-session median gain, worker process adds ~1,080 KiB alongside Python. The separate-process replacement benchmark saves RAM **only when replacing the Python planning process**. Prefer integrating the pure Rust library into the existing native runtime rather than creating a second process beside Python. Here the Python orchestrator remains; its CPU field excludes native worker CPU. No native Windows operation or real desktop latency qualification.

## Low-memory replay, same learned weights

Compact sparse index metadata + bounded per-step decoded rows: 48,001 bytes actual retained payload, 105,984-byte metadata cap. Original bank unchanged. All four adapted model hashes and schedule identical; fit only, no heldout fitting.

- Kernel traced temporary peak: original 194,532 bytes, Study27 decoded cache 2,244,748, compact 245,125 (89% less than cache).
- Full fit traced peak original 1,631,692 bytes, Study27 2,785,095, compact 1,631,692.
- Full fit CPU p50/p95 original 651/876 ms, Study27 303/394, compact 328/430. Compact is ~2x faster than original but ~8% slower than the higher-memory cache. Choose compact when temporary memory matters; no claim of strict dominance. Independent measured process HWM similar (~35 MiB); reduced traced Python allocations does not establish lower whole-process RSS.
- Six controls plus independent sparse/subnormal/negative-zero controls. See trainer/README.md.

## Reproduce

From study directory, with Study26 compact artifacts decoded into a new owned scratch path:

```sh
export STUDIES=/repo/experiments/transfer-qualification
export PYTHONPATH="$STUDIES/27-speed-qualification"
python -m unittest -v test_protocol
(cd native-worker && cargo test --release --offline --locked && cargo build --release --offline --locked)
python bench_worker.py --run /local/decoded26 --native /path/to/bounded-planner-worker --out /local/worker.json --rounds 5
python physical_native.py --studies "$STUDIES" --run /local/decoded26 --native /path/to/bounded-planner-worker --out /local/physical.json --rounds 5
```

Set TMPDIR and SQLITE_TMPDIR to new owned scratch. The worker benchmark uses generated manifests and observed bits, **no model weights**. Rust marginal scorer and worker Windows x64 GNU target check passed, not native execution. Trainer and independent review have separate reproduction instructions. The owner patches are textual and require designated integrator qualification.

Second native-worker benchmark from the final source checkout again matched every frame: hot p50 83.94→18.97 µs, p95 155.71→23.21 µs; resident HWM 7,884→1,076 KiB exactly repeated. This confirms standalone-worker replacement rather than wholesale agent acceleration.

## Additional measured resource tradeoffs

The exact in-place Rust scorer was independently bit-verified but had no reliable speed advantage over Study27; do not promote. Optional two-pass digest-checked streaming artifact loader preserves typed fields and exact scores, reduces peak-live requested heap for 934KB local panel from 1,852,764 to 827,260 bytes (55% lower), but latency increases from 4.33 to 11.09 ms; 8MiB whitespace stress is separate and slower too. This is a memory-only tradeoff, not default speed improvement. See rust-kernel/README.md. No raw model data committed.
