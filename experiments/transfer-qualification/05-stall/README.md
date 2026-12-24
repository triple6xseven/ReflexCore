# Disposable pre-decision plateau qualification

Source-only baseline: ReflexCore main `a6b7a21299d284b6c792c184986a91e92e695938`.
Semantics reviewed against Transfer P0 commit `fbf0894e501446ef4a9635080a7ce56482caf190`.
No repository edits, private profile/history, screenshot, real game input, new training, or outcome labels.

## Bug witness and boundary

`games/strategy/lab/controller.ps1.in:3454-3467` computes a repeated
meter from the last two sampled readings; `:4737-4759` disarms the
pointer before entering its optional status stream, and emits pulse ordinal
+ Boolean with no capture/session/decision chronology.
`ui/VillageContract.cs:653-662` checks this as display telemetry, not
an action receipt. It cannot prove a continuous pre-decision plateau or
recommend an action for training.

`probe_pulse.ps1` extracts those **actual pinned** two functions using
read-only git access. It changes only the pointer-disarm statement into a
no-op and provides synthetic pure clock/HUD/reader/status callbacks.
Unauthorized branches of the harness throw. Three generated schedules:

| Schedule t <= 8000 ms | Same wire output | Qualification |
| --- | --- | --- |
| 20 readings every 400 ms, all same | monitor, meter 5, pulse 1 1, pulse 2 1, pulse 3 0 | known saturated lower bound (observed duration 7600 ms) |
| same, unreadable readings at 4400..6000 ms | identical | UnknownReading |
| only t=400,800,4000,8000 ms, all same | identical | Gap |

The final unknown at virtual 227001 ms merely terminates the extracted
monitor; it is **not** included in the pre-decision sample panel.
The generated fixture schedule is a separate truth source; it is not
reconstructed from pulses. The optional cross-check feeds its TSV to
`stall_probe.rs` and asserts identical transcript but unequal admissibility.

## Proposed acquisition primitive, not a deployed protocol

`qualify` accepts typed samples from an independently trusted capture
owner up to a frozen pre-dispatch cutoff. Reject foreign identity
(run/session/generation/goal), stale, duplicate, reordered, future,
gapped, interrupted, unreadable, regressing and out-of-bounds readings.
A confirmed gain anchors the **observed** elapsed duration, not a
continuous physical statement between frames. A flat initial prefix
without a timer origin is unknown unless its observed lower bound is
enough to reach the declared saturation reference. Known recent gain
can produce actual zero. Time after the latest capture is never counted.
A full goal must be read/settled separately; it is not inferred as
terminal success here.

The demo policy 650 ms maximum capture age, 1300 ms maximum sample gap
and 4000 ms reference is fixed fixture data. 650/1300 are motivated
by current Oracle reader guards, not certified private Game X timing
or an authorized conversion of P0's synthetic ticks. Actual scales and
unit compatibility must be calibrated and versioned separately.
Opaque IDs are only equality checks in this sketch, not authenticated
ownership. The real owner/capture gate must supply their provenance.
This code cannot issue input, accept outcomes, or train a model.

## Reproduce

From the directory containing these files, with the pinned public
commit available in a local repository and PowerShell installed:

```sh
pwsh -NoLogo -NoProfile -File ./probe_pulse.ps1 /path/to/ReflexCore ./generated_truth.tsv
rustc --edition 2021 --test ./stall_probe.rs -o ./stall_probe
PULSE_PROBE_TSV=./generated_truth.tsv ./stall_probe --nocapture
```

Without PowerShell, the pure Rust tests can be run standalone, but the
actual producer-vs-consumer cross-check is optional and prints a skip.
The recorded run used that cross-check, not the skip path.
