# Study 27 — preserve semantics, avoid needless computation

Base `948b54412b53c85e5e79190c6c8f917cc3157e3b`. This is a research-only speed pass across the generated benign file/SQLite decision pipeline, plus two separate owner patches. No learned candidate activation, no production branch modifications, no Windows end-to-end speed claim.

## Results

| Isolated path | Before p50 | After p50 | Before p95 | After p95 |
|---|---:|---:|---:|---:|
| Exact marginal, 512 actual input views | 303.381 µs | 48.963 µs | 1116.229 µs | 120.058 µs |
| Rust six-order scoring, 512 actual Study26 cases (repeat) | 7.337 µs | 5.710 µs | 10.338 µs | 7.777 µs |
| Gate only, 128 actual final eval cases | 57.963 µs | 1.017 µs | 84.121 µs | 1.828 µs |
| Decision-only combined abstained path (128 final eval cases) | 764.325 µs | 50.828 µs | 1277.514 µs | 86.228 µs |
| Full fit incl admission, 31,500 updates per arm | 574.740 ms | 264.880 ms | 636.140 ms | 318.760 ms |

- Marginal: grouped exact enumeration, 233,472 → 69,090 per-order evaluations; 33,792 scores across 5,632 views bit-identical, including ties. See MARGINAL.md.
- Rust: immutable model admission once and one precomputed case closure/count representation; 2,880 → 0 allocation calls on 512 cases; across both actual panels 84,480 features and 11,520 scores match bit-for-bit on this host. See rust-scorer/.
- Gate: external pinned artifact checked once, immutable snapshot; prepared setup median 198 µs CPU; break-even 4 calls. Exact decision parity and fresh mixed enabled/disabled tests. The lazy execution-only API does not score a candidate when its threshold is disabled, but still verifies allocation, adapter, model identity and baseline order. Diagnostic mode must score; caller retains independent observation and baseline validation.
- Combined: all 128 fresh eval choices identical; 768 unnecessary candidate scores → 0 because both thresholds are disabled. This is roughly 15x CPU speed in this specific abstained planning path, **not an active-model or whole-agent speedup**. All observations already supplied; no scoring is skipped under an enabled threshold. Gate/combined p95 is over repeated normalized batch samples, not individual request tail latency.
- Training: exact same four weight digests and update schedule, 126,000 unpacks → 2,087; kernel p50 557.18 → 220.50 ms, full fit 574.74 → 264.88 ms. Tradeoff: temporary traced Python allocation peak increases from 194,532 to 2,244,748 bytes; the compact persisted replay buffer stays unchanged. No new training labels, new score policy, or altered model quality claimed.
- Independent scripts run fresh parity and refusal tests and separate CPU timings. All have a narrower scope than native task performance.

## Reproduction

Use an isolated scratch directory and exact prior studies. Decode Study25/26 compact data via Study24 evidence_codec.py, rebuild the base via Study22 reconstruction. The actual Rust/combined input panel is created locally by make_local_panel.py and contains model parameters. **Never add it to Git.** Its SHA is 73a9f2de1d1cedc7fa7e0472f5ff28951b89a68e0f92f0c13ae0f200c00181cc.

```sh
export STUDIES=/path/to/experiments/transfer-qualification
export PYTHONPATH="$STUDIES/26-bounded-continual-replay"
export STUDY26_RUN=/local/decoded26
python -m unittest -v test_prepared_gate test_lazy_gate
python bench_prepared_gate.py --run "$STUDY26_RUN" --out /local/gate.json
python make_local_panel.py --studies "$STUDIES" --run "$STUDY26_RUN" --old-run /local/decoded25 --weights /local/rebuilt.json --out /local/scorer26.json
python bench_decision.py --studies "$STUDIES" --run "$STUDY26_RUN" --panel /local/scorer26.json --out /local/decision.json
```

See the marginal, trainer, Rust and independent review documentation for their own commands. All benchmark reports are bounded aggregates and source, not local model files. Two handoff patches remain for the designated integrator.
