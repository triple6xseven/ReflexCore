# V2 replay control: equal compute and equal target exposure comparisons

Standalone frozen synthetic research, no production changes, live software,
game or customer data, deployment, persistence, real transfer or activation.
Tests one new control of the previous retention result; no replay sweep,
seed picking or prior holdout tuning.

## Reproducibility

- Exact P0 snapshot fbf0894e501446ef4a9635080a7ce56482caf190 (PR #321).
- `P0-SHA256SUMS`, `PRIOR-STUDY-SHA256SUMS`, and
  `PRIOR-RETENTION-SHA256SUMS`: unchanged original source files from these
  three studies. Original entrypoints kept as `src/prior_main.rs` and
  `src/retention_main.rs`. `compute_control.rs` retains mechanically
  verified identical previous Policy wrapper and source replay function,
  exact v2 schema and exact P0 CPU model. Derived `control_fixture.rs`
  only changes seed/ID namespace vs retention fixture.
- `PREDECLARED-STUDY.md` froze this exact recipe before any new fixture, fit
  or outcome; SHA-256 cedba1bfc18446ceb781a8da683434d81dfba6ecb358da46755922bf18b51639.
  `CONTROL-SOURCE-SHA256SUMS` fixes experiment implementation before
  evaluation. Initial test compile failed because &Value was compared to
  Value; repaired by borrowing expression in a test-only assertion,
  documented in `COMPILE-REPAIR.txt`. No new outcomes ran before the
  repair and no recipe/metric/fixture/model changed.
- `NAMESPACE-CHECK.txt` verifies disjoint RNG seeds and case IDs across
  all four experiments, by direct set arithmetic. New independent
  synthetic seed families, not new physical environment mechanisms.

Rust stable, pinned cached dependencies:

```sh
sha256sum -c PREDECLARED-SHA256 P0-SHA256SUMS PRIOR-STUDY-SHA256SUMS PRIOR-RETENTION-SHA256SUMS CONTROL-SOURCE-SHA256SUMS
cargo test --release --locked --offline
cargo run --release --locked --offline > report.json
cargo run --release --locked --offline > report-repeat.json
cmp report.json report-repeat.json
cargo run --release --locked --offline -- --p0 > p0-report.json
```

Offline cargo requires the pinned dependencies cached or normal authorized
retrieval. 34/34 release tests pass (31 prior + three this control,
including wrong schema/panel, matched exact update schedule, and deterministic
paired accounting). Repeated new report byte-identical with SHA-256
cc81b3e46f39041a3cec27e0ed1777e34f147dab2c75769c881a78b481b55cb9.
Original P0 report still byte-identical with
722ee36c2d08e8d547aa34909feeed0b2631f5352dcee3b614a74ed3eefb1eb0.
Specific host reproducibility, not a cross-platform bit guarantee.

## Exact compute and provenance

1,632 new paired synthetic cases, 4,891 legal alternative receipts exact
outcome/status parity across the two representations. Those alternatives
are audited *after* all fits and never used as labels. One logged legal
choice/verified outcome per training case; 229 source and 28 target
verified samples per family. Unknown and interruption remain ungraded.

Both source replay and target-repeat use exactly the same source-frozen
checkpoint, 64 target passes, learning rate, model, batch shapes and
additional minibatch placement. The source/target extra sequences follow
fixed cyclic schedules. All original target samples/IDs and update
ordering retained. One-epoch structure equals original 64-epoch base fit.

| Arm | Source pretraining presentations | Adaptation target presentations | Adaptation extra source presentations | Adaptation total presentations | Adaptation minibatches |
|---|---:|---:|---:|---:|---:|
| Target scratch | 0 | 1792 | 0 | 1792 | 128 |
| Source frozen | 14656 | 0 | 0 | 0 | 0 |
| Target-only base | 14656 | 1792 | 0 | 1792 | 128 |
| Source replay | 14656 | 1792 | 1024 | 2816 | 192 |
| Extra target repeat | 14656 | 2816 | 0 | 2816 | 192 |

For source replay, 229 source records each replay 4–5 times. For target
repeat, 28 target records each repeat 36–37 extra times. Repeats are not
new samples. Equal total presented examples and update/batch shapes for
replay vs target-repeat, no equal wall-clock claim. Target exposure equal
for replay vs base only. Precise schedules, sample counts, receipt hashes,
and source/target weight hashes are in report.json.

## Outcomes

SourceTest and TargetTest each contain 342 verified cases (384 total,
21 unknown and 21 interrupted). Means are equal-family descriptive arithmetic
means, not population estimates. Utility = progress - (time + resource)/4
- stopped.

| Arm | Source utility | Target utility | Source stopped | Target stopped |
|---|---:|---:|---:|---:|
| Heuristic | 0.387774 | -0.220094 | 84 | 210 |
| Untrained | 0.101392 | -0.405942 | 133 | 244 |
| Source frozen | 0.416382 | -0.185630 | 79 | 202 |
| Target scratch | 0.286305 | -0.257167 | 104 | 218 |
| Target-only base | 0.410849 | -0.175189 | 80 | 201 |
| Source replay | 0.423293 | -0.187740 | 77 | 204 |
| Extra target repeat | 0.409552 | -0.169400 | 80 | 200 |

| Paired comparison | Mean utility difference | Wins/Losses/Ties (342 verified, 42 unavailable) |
|---|---:|---:|
| Replay vs equal-compute target repeat, target | -0.018340 | 5/11/326 |
| Replay vs equal-compute target repeat, source | +0.013741 | 10/1/331 |
| Replay vs same-target base, target | -0.012552 | 5/7/330 |
| Replay vs same-target base, source | +0.012444 | 6/2/334 |
| Target repeat vs base, target | +0.005789 | 6/2/334 |
| Target repeat vs base, source | -0.001297 | 1/6/335 |
| Replay vs frozen, target | -0.002110 | 28/14/300 |
| Replay vs frozen, source | +0.006911 | 10/14/318 |
| Target repeat vs frozen, target | +0.016230 | 33/13/296 |
| Target repeat vs frozen, source | -0.006830 | 9/20/313 |
| Replay vs heuristic, target | +0.032353 | 61/39/242 |
| Target repeat vs heuristic, target | +0.050694 | 60/31/251 |

Per-family primary comparisons:

| Family | Replay − target repeat target | Replay − target repeat source |
|---|---:|---:|
| 0 | -0.000651 | +0.039787 |
| 1 | -0.036095 | +0.000457 |
| 2 | -0.018275 | +0.000979 |

All seven arms, all 22 fixed comparisons, all per-family output means and
witness counts, decision agreement and alias accounting are in report.json.

**Preregistered directional equal-compute target advantage: FALSE.**
The fixed source-replay recipe loses to the equally expensive extra
target repeat on target utility in all three families. It also loses the
same-target base comparison on target in all three. Source retention shows
the reverse: replay vs equal-compute target repeat is positive in all three
families; replay vs frozen source is positive in aggregate. Thus this
new synthetic control does not confirm the prior target improvement; it
observes a source-retention/target tradeoff under the fixed budget. These
are descriptive outcomes of a specific recipe on seeded synthetic
environments, **not** evidence that replay is universally worse, or that
repeated target examples are intrinsically superior.

Preserve the frozen and base models as comparators. Do not select the
best family, retry seeds, tune replay ratio on these holdouts, or declare
automatic adaptation/admission. For real product research, missing
independent per-decision source/target evidence and lifecycle compatibility
remain separate gaps.
