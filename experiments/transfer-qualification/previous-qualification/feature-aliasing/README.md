# P0 feature aliasing audit (disposable, standalone)

Snapshot: ReflexCore PR #321 exact head `fbf0894e501446ef4a9635080a7ce56482caf190`.
The original P0 implementation files are byte-for-byte Git objects; check
`P0-SHA256SUMS`. Added audit wrappers live in `src/main.rs`, `src/descriptor.rs`
and `src/transfer_lab/audit.rs`. No project/production change, activation,
persistence, alternative fitting, or holdout tuning. The audit enumerates
legal alternatives solely in the owned frozen synthetic environment to prove
representation ceilings; none of those hypothetical choices are used for
training or verification of actual software.

## Reproduce

Rust stable with the pinned locked crates cached locally is sufficient. Run from
the extracted directory:

```sh
sha256sum -c P0-SHA256SUMS
cargo test --release --locked --offline
cargo run --release --locked --offline > report.json
./verify-raw-witness.sh
# Optional original unmodified P0 experiment:
cargo run --release --locked --offline -- --p0 > p0-report.json
```

Offline cargo requires existing dependency cache (or use the standard Cargo
dependency retrieval in an authorized environment). The raw witness script
makes a temporary copy, appends one test to that copy's synthetic fixture,
runs only that test and removes the temporary checkout; the packaged P0 files
remain intact. All raw quantities in that proof are synthetic **pre-action**
estimates rather than extra labels for the learner.

## Measured result (fixed P0 panel)

| Panel | Cases | Verified | Legal candidates | Cases with identical legal feature vectors | Verified identical cases | Identical features but different verified outcomes | Unavoidable best-choice tie loss |
|---|---:|---:|---:|---:|---:|---:|---:|
| SourceTrain | 256 | 229 | 787 | 4 | 4 | 2 | 0 |
| SourceTest | 128 | 114 | 400 | 5 | 5 | 4 | 0 |
| TargetAdapt | 32 | 28 | 95 | 1 | 1 | 1 | 1 |
| TargetTest | 128 | 114 | 383 | 4 | 3 | 2 | 0 |

All legal candidates' feature saturation (not training sample counts):

| Panel | Effort at 1 | Resource at 1 | Both at 1 |
|---|---:|---:|---:|
| SourceTrain | 118 | 67 | 55 |
| SourceTest | 137 | 87 | 78 |
| TargetAdapt | 15 | 30 | 10 |
| TargetTest | 105 | 198 | 75 |

For TargetAdapt case 12884901891, IDs 0/1 have bit-equal features. Pre-action
estimated resource demands 70 and 53 are clipped to 1 under budget 48. Their
independently simulated utilities are -0.7711396813392639 and
-0.48743872344493866, respectively. ID4 is the only other legal action and has
utility -0.8060661554336548. P0's tie rule always selects lower ID among
identical model inputs, so its best conceivable selection has an unavoidable
regret floor of 0.28370095789432526 in this synthetic case. This is a capacity
diagnostic, not a population generalization or evidence of live execution.
The fixed target holdout has no forced best-choice regret from this exact
tie mechanism, even though it has two verified outcome conflicts.

## Versioned descriptor example (not production)

`reflexcore.transfer-budget-descriptor.audit-v2` proposes a bounded monotonic
encoding `demand/(demand+budget)`, in known identical units and observation
epoch, returning None for unknown demand or unknown/nonpositive budget.
It maps 70/48 to 0.59322035 and 53/48 to 0.52475250. The encoding is monotonic
mathematically; f32 rounding can alias very large magnitudes, so strict
distinguishability is tested only over the stated fixture range, not all u32.
The proposal has no training result, and is intentionally not called from
any P0 scoring or fit path. A future study must freeze its own versioned
features and whole-run/layout-family splits before training. Use measured
coverage and ambiguity, not just revised utility, to judge it.

## Evidence

- `report.json`: fixed audit results, including exact colliding case IDs.
- Qualification: 29 passing release-mode tests (25 P0 + four audit tests).
- Separate raw arithmetic negative/positive control passed; reproduce with the included script.
- `p0-report.json`: unchanged original experiment; matched the previously
  qualified P0 JSON object exactly on this host.
