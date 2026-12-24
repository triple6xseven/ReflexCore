# Feature v2 — independent synthetic transfer experiment

Disposable research artifact only. P0 project code is unchanged and no live
software/game, user data, deployment, model admission or policy persistence is
involved. The study answers whether clipping two observed budget descriptors
creates avoidable pre-action aliases and whether the replacement representation
improves policy utility on **new fixed synthetic panels**. It is not evidence
of real-world or cross-game transfer.

## Reproducibility

- BASE P0 snapshot: `fbf0894e501446ef4a9635080a7ce56482caf190`.
- `PREDECLARED-STUDY.md` records the fixed experiment before any generated
  observation/outcome, fit or holdout evaluation; SHA-256
  `96283bbdbf879502cf6d8eb488cb50a3cbb9c5d5356ec692266ee7486b1a12a3`.
- `P0-SHA256SUMS`: exact original seven Rust sources. `study_fixture.rs`
  is a separately derived copy that only changes seed/ID namespace, schema
  tagging, and the two descriptor calculations; original dynamics and
  evidence-missingness schedule stay identical. The original P0 tests are
  retained in the original modules.
- `STUDY-SOURCE-SHA256SUMS` fixes the experimental wrapper sources before
  evaluation. No source/seed/metric/tuning change after results.
- Source/target dynamics and original distribution families are retained.
  Three predeclared independent **seed families** each contain 256/128/32/128
  cases. This is not three entirely new physical environments or generator
  mechanisms.

With Rust stable and pinned dependencies in the Cargo cache:

```sh
sha256sum -c PREDECLARED-SHA256 P0-SHA256SUMS STUDY-SOURCE-SHA256SUMS
cargo test --release --locked --offline
cargo run --release --locked --offline > report.json
cargo run --release --locked --offline > report-repeat.json
cmp report.json report-repeat.json
cargo run --release --locked --offline -- --p0 > p0-report.json
```

Offline cargo requires the normal cached crates (or run with authorized Cargo
dependency retrieval). Report SHA-256
`00c21eb8ba3f209d6c0783222e3842034f8f77ad08da6636bef48b342f2fdfa7`;
original P0 report SHA-256
`722ee36c2d08e8d547aa34909feeed0b2631f5352dcee3b614a74ed3eefb1eb0`
matched previous qualification byte-for-byte. 28 release tests pass (25
unchanged P0 and three experiment tests, including representation/version
refusals and repeatable accounting). On this host repeated study reports
are identical. Float behavior across different systems is not claimed.

## Integrity and compatibility

1,632 new unique paired case IDs. The 4,924 legal synthetic alternative
receipts were compared after all fits and matched exactly between schemas
(actual outcome/status, not predicted score). Pre-action fields other than
the two descriptors agree. Logged training choices and labels are matched:
229 source + 28 target verified samples per family per schema, 64 epochs for
each fit. No counterfactual labels enter training. Scratch and transfer use
the same logged target episodes; transfer has extra source exposure. The
identical old heuristic uses v1 inputs in both schema reports; it makes
exactly identical choices and obtains identical true outcomes.

The proposed normalized ratio is `estimate/(estimate+budget)`, in known equal
units; 53/48 = 0.5247525 and 70/48 = 0.59322035 instead of both 1.0.
The fixture-scale monotonicity and unknown/zero-budget refusal are tested.
This is not a guarantee of injectivity for f32 over arbitrary ranges.
The study-only Policy wrapper rejects wrong-schema training and inference
without changing weights. There is no serialization/persistence loader and no
claim that the project runtime currently enforces this boundary.

## Representation results (all three seeded families combined)

The table counts observations that contain at least one pair of legal
candidates with bit-identical features. Conflicts require different verified
outcomes. Forced tie-loss counts a case only when the highest-utility action
is unreachable under the P0 exact-score/lower-ID tie rule (not actual policy
error count or proof of learnability).

| Panel | Duplicate-feature cases v1→v2 | Conflicting verified cases v1→v2 | Forced best-choice tie-loss v1→v2 |
|---|---:|---:|---:|
| SourceTrain | 7→7 | 4→4 | 0→0 |
| SourceTest | 3→1 | 3→1 | 1→0 |
| TargetAdapt | 2→1 | 1→0 | 1→0 |
| TargetTest | 9→4 | 5→1 | 1→1 |

Effort features saturated at 1 for 1,132/4,924 legal candidate receipts in v1
and zero in v2; resource 1,100→0. This supports elimination of one specific
clip-induced alias mechanism, **not all observational aliasing**. The surviving
TargetTest forced tie-loss is unchanged at 0.05729167 utility. Full conflict
case IDs/metrics and exact accounting are in `report.json`.

## Policy results

TargetTest mean metrics over 342 verified cases (384 total; 21 unknown,
21 interrupted for each arm). Equal-family arithmetic means; same 114
verified cases per family, all counts summed. Utility = progress -
(time + resource)/4 - stopped.

| Encoding | Arm | Utility | Progress | Time | Resource | Stopped rate |
|---|---|---:|---:|---:|---:|---:|
| Both | Heuristic | -0.174476 | 0.796193 | 0.788194 | 0.790387 | 0.576023 |
| v1 | Untrained | -0.457232 | 0.697845 | 0.838633 | 0.799220 | 0.745614 |
| v1 | Source frozen | -0.189152 | 0.783162 | 0.807018 | 0.754751 | 0.581871 |
| v1 | Target scratch | -0.293434 | 0.746405 | 0.832785 | 0.741776 | 0.646199 |
| v1 | Target transfer | -0.212389 | 0.776174 | 0.824196 | 0.732395 | 0.599415 |
| v2 | Untrained | -0.465435 | 0.683871 | 0.864401 | 0.773757 | 0.739766 |
| v2 | Source frozen | -0.145388 | 0.803853 | 0.824013 | 0.739035 | 0.558480 |
| v2 | Target scratch | -0.327819 | 0.732929 | 0.830775 | 0.757249 | 0.663743 |
| v2 | Target transfer | -0.188533 | 0.784572 | 0.831506 | 0.733431 | 0.581871 |

Paired comparisons (342 both verified, 42 unavailable each):

| Comparison | Mean utility difference | Wins/Losses/Ties |
|---|---:|---:|
| v2 adapted vs v1 adapted, target | +0.023856 | 27/19/296 |
| v2 adapted vs own scratch, target | +0.139286 | 87/18/237 |
| v2 adapted vs unchanged heuristic, target | -0.014057 | 73/88/181 |
| v2 adapted vs own frozen, target | -0.043145 | 11/38/293 |
| v2 adapted vs own frozen, source retention | -0.011809 | 12/28/302 |
| v2 adapted vs v1 adapted, source | -0.006794 | 9/13/320 |
| v1 adapted vs own scratch, target | +0.081045 | 65/23/254 |
| v1 adapted vs own frozen, target | -0.023237 | 24/27/291 |

**Important unfavorable outcome:** both schema's target adaptation regressed
compared with their frozen source policies on these new panels. v2 adaptation
lost to v2 frozen in two of three predeclared families. The descriptor fix
reduces aliases but does not solve selection uncertainty, few-sample
adaptation, forgetting, or all unobserved distinctions. v2 frozen has higher
aggregate utility than the common heuristic here, but this is descriptive
synthetic evidence, not an activation gate.

Keep v1 and v2 artifacts distinct. For the next independently predeclared
experiment, compare a clearly budgeted replay/retention candidate against
the frozen source and unchanged target adaptation baseline. Do not repair
the result by picking the favorable seed or fitting these holdouts. Production
compatibility and actual per-decision independently witnessed source/target
evidence still require integration and separate qualification.
