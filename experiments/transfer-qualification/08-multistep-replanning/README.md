# Adaptive replanning over a multi-step, owned-file fixture

**Scope: disposable Rust architecture demonstration, no trained transfer.**
The real file operations are on generated fixture files under an exclusively
created fresh temporary directory. No user paths, private Game X data, game
input, Windows automation, weight training, external providers, or repository
writes are involved.

## Shared source and boundaries

- `replanning.rs` is the exact byte-for-byte pure retention primitive from
  ReflexCore commit `fbf0894e501446ef4a9635080a7ce56482caf190`, path
  `src/replanning.rs`, SHA-256
  `0a41f4c6f9b9301b78565c36717b8baad63548dcd97f8f08da5107b9cb8e081b`.
  It chooses a currently eligible incumbent/challenger when the **caller**
  provides the improvement predicate. It confers no authority.
- `stall_probe_base.rs` is the earlier standalone pre-decision observation
  gate qualified against public commit
  `a6b7a21299d284b6c792c184986a91e92e695938`, unchanged.
  `main.rs` and `main_refresh.rs` append only the fixture module declaration
  and main wrapper to this exact prefix.
- `file_fixture.rs` supplies file-domain legality, immutable observation
  receipts, freshness, pre-dispatch source and destination readback, fixed
  priority, an injected Stop check, an independent exact-byte verifier,
  and bounded multi-step action/settlement. Priorities are deterministic
  integers compared by the same strict-greater-utility/lower-ID tie rule
  as P0. They are **not** predictions from its model.
- `probe_pulse.ps1` and `generated_truth.tsv` reproduce the earlier
  negative control: the actual two pinned controller functions, with all
  readers/clock/status synthetic and pointer disarm replaced by a no-op,
  emit identical pulse sequences for a continuous, gapped and sparse
  schedule. The stall gate admits only the continuous observed sample
  schedule. It does not interpret pulse as a per-decision feature.

## Frozen panel and evaluator

Each arm receives identical generated input bytes, two lanes which each offer
three known files, three absent goal outputs, and one unrelated sentinel.
Every accepted action writes a bounded file (exclusive create, sync, actual
bytes); the independent verifier re-reads all three output paths and compares
against the immutable expected bytes, never trusting the action return or
selection score. The source change fault mutates only a generated file after
candidate freeze. A blocked sink writes a real staged-request file but does
not commit to a goal output; those are independently observed no-progress
steps. A withheld witness is not re-used for a retry or label. The evaluator's
final truth distinguishes actual completed bytes from effects visible to
the policy. Each arm uses at most nine actions and twelve decisions.

The nine cases and their expected control-flow endpoints were fixed before
execution. The first compilation required a Rust borrowing correction
limited to logging, before any experimental run. No case, score, action,
fault or expected endpoint was changed to obtain a positive result.

The original static arm pins lane 0 and stops on a rejected decision or
verified stall. The replanning arm may discard a rejected packet,
re-acquire a fresh observation, or choose a newly eligible alternative after
the previous lane has two confirmed no-progress actions and the declared
100% observed stall fraction. Neither may re-dispatch an uncertain effect.

| Fixed case | Original static | Stronger static + refresh | Replanning |
|---|---:|---:|---:|
| Unchanged inputs | 3/3 complete | 3/3 complete | 3/3 complete |
| Primary sink stalls | 1/3 stalled | 1/3 stalled | 3/3 complete |
| Primary candidate changed after observation | 1/3 rejected | 1/3 no candidate in pinned lane | 3/3 complete |
| Snapshot expired before action | 1/3 rejected | 3/3 complete | 3/3 complete |
| Stop before second action | 1/3 stopped | 1/3 stopped | 1/3 stopped |
| Second action receipt withheld | 2/3 actual, 1 admitted gain, Unknown | same | same |
| Output corruption | 1/3 exact, 1 wrong, refused | same | same |
| Both sinks stall | 1/3 stalled | 1/3 stalled | 1/3 stalled |
| Both input alternatives change | 1/3 rejected | 1/3 no candidate | 1/3 no candidate |
| **Complete exact-byte goal** | **1/9** | **2/9** | **4/9** |

The stronger static+refresh arm is a separate **post-hoc robustness
control**, not another frozen experiment. `file_fixture_refresh.rs` adds
one pinned-lane variant which can refresh a rejected snapshot, but cannot
switch lanes. The original source/report remain unchanged. Expiry is
therefore not evidence unique to replanning. Only two designed cases
(primary-stall and changed-source) distinguish the replanning arm from
the stronger baseline. These are engineering fault witnesses, not a
population success rate or evidence of improved intelligence.

For the known stall, the selected lane sequence is 0,0,0,1,1. The first
action writes the first output; the next two stage actual bytes without
committing; the independent readback remains one correct output; the
unchanged observation window reaches the declared virtual stall budget.
The same shared retention primitive chooses another reviewed candidate
and two exact output byte checks complete the job. No old action is
replayed on an unknown receipt. When both sinks stall, the extra
alternative costs two further attempts without more progress (5 vs 3);
the owner stops. A benefit is not guaranteed.

## Verified execution

- Initial matched panel: 14/14 portable tests including the nine previous
  evidence tests with the PS-generated truth cross-check enabled, two
  original exact retention tests, and three multi-step file tests.
- Robustness comparison: 15/15 including the extra pinned-refresh check.
- Two optimized executions of each report byte-identical:
  - original SHA-256
    `303b9c339e2a2bfb6ec9d5c351d4d8fba2422960c4440ec48b693df600ce40f8`
  - robustness SHA-256
    `89faefdeae4accc6b7f81786b0b364bad39245d0e4994906ecd858c2914c4b42`.
- Rust 1.100.1, Linux host, PowerShell 7.4.13.
  Timing is deterministic **virtual** fixture time (400 ms capture steps,
  650 ms age limit, 1300 ms max sample gap, 800 ms observed plateau reference),
  not wall latency or Game X scale calibration.

## Reproduce

With this directory's source files in a clean scratch folder:

```sh
# Optional: independently regenerate the synthetic producer witness
# from the pinned public commit in a local ReflexCore repository.
pwsh -NoLogo -NoProfile -File probe_pulse.ps1 /path/to/ReflexCore generated_truth.tsv

# Run the exact original fixed test panel and robustness arm separately.
rustc --edition 2021 --test main.rs -o qualify
PULSE_PROBE_TSV=./generated_truth.tsv ./qualify --nocapture
rustc --edition 2021 -O main.rs -o demo
./demo

rustc --edition 2021 --test main_refresh.rs -o qualify-refresh
PULSE_PROBE_TSV=./generated_truth.tsv ./qualify-refresh --nocapture
rustc --edition 2021 -O main_refresh.rs -o demo-refresh
./demo-refresh
```

All test input bytes and source fixtures are generated, not recordings.
The evaluator writes nothing outside fresh fixture roots created in the
temporary directory, and preserves each unrelated sentinel. A real adapter
must use the existing authority and qualified capture/receipt contract;
this generated same-process fixture does not establish OS sandboxing,
resistance to arbitrary concurrent filesystem mutation, crash recovery,
mid-write cancellation, calibrated feature units, trained policy transfer,
actual game intelligence, or product release status.
