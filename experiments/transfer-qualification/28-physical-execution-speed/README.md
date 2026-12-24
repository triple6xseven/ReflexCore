# Study 28 — actual owned storage sessions, not just scoring

Base 86a7f616e5687d5d364f6625624a842770183b58. REVIEW_ONLY. No production deployment or learned model activation. Generated benign file and SQLite targets only.

The Study27 15x result covered a disabled-gate decision path, not physical task latency. This study times fresh generated physical workspaces from creation through actual probes, repair, independent raw effect readback and cleanup, preserving all status, effect, event and post-state receipts. The exact previously observed Study26 128 evaluation cases are repeated as a performance panel, **not novel model evaluation**. Prior measurement and model reconstruction are outside timing.

## Final benchmark

5 rounds, 128 cases × 4 arms = 2,560 timed physical sessions (320 per adapter per arm, plus warmup). Every receipt and audit matches the corresponding previously independently verified Study26 gated execution. Ref pin `5e08305f59c9146ca9b6d320211ab3e95b7f5b521c4aeb74a78ad53ecd9d1bfa`. Final exact source SHA pins in final-profile.json, checked before and after the run. Alternating order across each case.

| Adapter | Original p50 / p95 | Study27 compute only | Compute + adapter | Compute + adapter + narrow verifier |
|---|---:|---:|---:|---:|
| file | 2.745 / 4.383 ms | 1.811 / 3.218 ms | 1.644 / 3.209 ms | 1.687 / 3.131 ms |
| SQLite | 8.570 / 18.027 ms | 7.463 / 16.214 ms | 6.799 / 16.992 ms | 6.612 / 15.566 ms |

These are single-host wall medians and empirical p95 with real OS file operations and SQLite transactions, not Windows end-to-end or real external applications. Per-phase probe quantiles exclude zero-probe blocked sessions; all are included in whole-session distribution. No new objective labels or improved model quality claimed. Historical compute-only, combined-a/b and final-sqlite-only reports are exploratory arms with separate source pins (including rejected alternatives); final-profile is authoritative.

SQLite phase breakdown: probe p50 1.264→0.514 ms, decision 1.339→0.109 ms, repairs 3.311→3.175 ms. Transaction commit and setup now dominate; do not remove independent checks or change durability to chase the remaining cost. File probe .350→.271 ms, decision .983→.084 ms. The gate skips the disabled learned scorer only.

## Candidate boundaries

- File: precomputed static layout names and fewer byte-buffer copies; original root/leaf identity and full actual read check retained. 1200 matched pairs per benchmark; adapter-only probe p50 17.666→13.540 µs and whole 733→664 µs. Repeat confirms p50/p95 gains; mean has cloud variance. Names-only ablation indicates most gain comes from immutable metadata. Rejected openat2 hypothesis saved syscalls but did not speed full median; not selected.
- SQLite: idle read-only connection reused only within a freshly owned, exclusive single-session fixture; fresh transaction and schema/stage/payload reads every time. No retained transaction, payload or cross-session cache; independent verifier uses separate fresh connection. Path identity checks and failed reader retirement retained. Not qualified for hostile concurrent path changes or generic production use. 2445→240 adapter reader opens, all transactions and verification reads unchanged; 1792 exact physical pairs in adapter-specific benchmark. Rejected fused SQL was slower.
- Narrow witness: one SQL statement for exactly eight owned rows, two-point planning and file reads original; same fresh snapshot and independent raw bytes. 5148→1116 SELECT on 846 witness snapshots, no claim of full-session speedup; wider probe batching rejected due mixed latency.
- Independent skeptical review: 576 exact physical receipt+audit pairs on final frozen sources, 85 safety controls. File OS API counts exactly equal, SQLite SELECT 16146→12114, connections 3960→1314 and writes unchanged.

## Reproduction

Decode Study25/26 compact data and build the local-only Study26 scorer panel with Study27 make_local_panel.py. Never add that panel to Git. In an isolated scratch directory:

```sh
python integrated_profile.py --studies /repo/experiments/transfer-qualification \
 --run /local/decoded26 --panel /local/scorer26.json \
 --file file-adapter/prepared_file_adapter.py \
 --sqlite sqlite-adapter/sqlite_candidate.py --integrity witness/full8/witness_fast.py \
 --out /local/profile.json --rounds 5
```

Set TMPDIR and SQLITE_TMPDIR to newly owned scratch. Source, tests and benchmark scripts for each variant are included. Witness timing reports are losslessly encoded via Study24 evidence_codec.py; unpack each compact directory to recover benchmark.json. The two architectural owner handoffs are separate textual patches, not an installed update.
