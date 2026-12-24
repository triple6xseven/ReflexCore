# V2 retention: fixed source replay on three new synthetic families

Research-only disposable artifact. No production repository edits, actual
software/game inputs, external provider, policy persistence, admission,
deployment or activation.

## Inputs and provenance

- Exact P0 snapshot fbf0894e501446ef4a9635080a7ce56482caf190 (PR #321).
- `P0-SHA256SUMS`: seven original P0 sources, unchanged.
- `PRIOR-STUDY-SHA256SUMS`: exact Study 2 versioned encoding, fixture and
  wrapper sources; original entrypoint retained as `src/prior_main.rs`.
- `PREDECLARED-STUDY.md` frozen before any new fixture, fit or outcome;
  SHA-256 eac4b7d28a4c5d4e1427da0c9f8385beb90d5a5fdc1bd737b6e024ce7832f055.
- `RETENTION-SOURCE-SHA256SUMS` records study implementation before
  evaluation. The new `retention_fixture.rs` differs from the exact Study 2
  fixture only in 3 seed namespaces and the observation ID prefix.
  `retention.rs` reproduces the Study 2 `Policy` implementation verbatim
  (verified mechanically), using the newly seeded fixture, exact prior
  `Schema` and unchanged P0 `Model`. Added replay is restricted to v2
  SourceTrain and TargetAdapt; no serialized model loading. Study 2 source,
  tests and prior P0 remain unchanged.
- All new seed and ID namespaces disjoint between P0 (544 cases), Study 2
  (1,632) and retention (1,632) by construction and independent set check.
  This is **new synthetic seed families**, not new physical environments
  or different generator mechanisms.

## Reproduce

Rust stable with pinned dependency cache:

```sh
sha256sum -c PREDECLARED-SHA256 P0-SHA256SUMS PRIOR-STUDY-SHA256SUMS RETENTION-SOURCE-SHA256SUMS
cargo test --release --locked --offline
cargo run --release --locked --offline > report.json
cargo run --release --locked --offline > report-repeat.json
cmp report.json report-repeat.json
cargo run --release --locked --offline -- --p0 > p0-report.json
```

Offline cargo requires cached dependencies. 31/31 release-mode tests pass
(25 original P0, 3 original Study 2, 3 retention tests including schema/panel
refusal, replay exposure/receipt checks, target-fit epoch equivalence,
and paired deterministic repeats). Original P0 report SHA
722ee36c2d08e8d547aa34909feeed0b2631f5352dcee3b614a74ed3eefb1eb0
remains byte-identical to earlier qualification; retention report SHA
f4020a605ab5777c9690998e7487c1368fb0d1ed296304bee9c0b6b35c5e23c0
reproduced byte-identically on this host. Not a cross-platform bit guarantee.

## Matched exposure and compute

Each family: 229 verified source + 28 verified target samples, one cyclic
legal choice per training case; 64 source epochs. Frozen and adapted
models start from the same source weights. Target-only and replay receive
the same target receipts, sequence and 64 epochs = 1,792 sample
presentations / 128 minibatches. Replay adds one 16-record cyclic
SourceTrain minibatch after each target pass = 1,024 *additional* source
presentations / 64 additional minibatches per family. All 229 source
records revisited 4–5 times. Replay has more compute; same target exposure,
not compute matching. Original target-only fit and repeated one-epoch
target-only fit produce identical weights; that verification re-fit is
separate unscored work, not an arm. Source replay schedule IDs/hashes and
receipts are in report.json. No old holdout used for this study.

All fits finish before test outcomes. 4,852 legal alternative synthetic
receipts (including statuses) exactly match v1/v2 representations on the
new paired observation panels. Alternatives are diagnostic only and never
label fit data. Unknown or interrupted outcomes unavailable, not successes
or failures. The same deterministic v1-input heuristic is retained.

## Main result

TargetTest and SourceTest are each 384 cases, 342 verified, 21 unknown,
21 interrupted. Means are equal-family descriptive arithmetic means, not
population estimates. Utility = progress - (time + resource)/4 - stopped.

| Arm | Source mean utility | Target mean utility | Source stopped | Target stopped |
|---|---:|---:|---:|---:|
| Heuristic | 0.429364 | -0.165313 | 74 | 193 |
| Untrained | 0.143342 | -0.385978 | 125 | 236 |
| Source frozen | 0.514634 | -0.101000 | 58 | 177 |
| Target scratch | 0.463681 | -0.179390 | 66 | 197 |
| Target-only | 0.508857 | -0.140038 | 59 | 186 |
| Target replay | 0.508934 | -0.120957 | 59 | 181 |

| Comparison | Paired utility difference | Wins/Losses/Ties (342 verified) |
|---|---:|---:|
| Replay vs target-only, target | +0.019081 | 10/3/329 |
| Replay vs target-only, source | +0.000076 | 2/0/340 |
| Replay vs frozen, target | -0.019957 | 15/20/307 |
| Replay vs frozen, source | -0.005701 | 12/8/322 |
| Replay vs heuristic, target | +0.044356 | 81/65/196 |
| Replay vs scratch, target | +0.058432 | 55/30/257 |
| Target-only vs frozen, target | -0.039038 | 18/29/295 |
| Target-only retention vs frozen, source | -0.005777 | 11/9/322 |

The report includes all six arms, all 14 fixed comparisons, per-output
(progress/time/resource/stopped) means and exact receipt/weight hashes.

Per-family paired results:

| Family | Replay − target-only target | Replay − target-only source | Replay − frozen target | Replay − frozen source |
|---|---:|---:|---:|---:|
| 0 | +0.036689 | 0.000000 | -0.015354 | +0.013411 |
| 1 | +0.009812 | +0.000091 | +0.001929 | -0.019287 |
| 2 | +0.010740 | +0.000137 | -0.046445 | -0.011226 |

**Preregistered repair signal: true.** Replay is nonnegative against
target-only on both aggregate source and target, and improves the target
mean in each family. Source improvement versus target-only is practically
tiny: only three different selected actions among 342 verified, two utility
wins and 340 ties. This is not a robust recovery of lost source competence.

**Preregistered exploratory next-candidate criterion: false.** Replay is
still worse than frozen on aggregate target and source, and two of three
source families lose retention; only heuristic and scratch are surpassed.
Frozen remains the best aggregate target arm. No policy activation.

Do not pick favorable family 0 or use these holdouts to tune schedule.
A future study may predeclare a different adaptation/retention recipe and
a compute-matched comparator on another independently frozen collection;
the present result only supports this specific additional replay schedule's
partial mitigation under fixed synthetic dynamics. No real transfer or
generalization claim.
