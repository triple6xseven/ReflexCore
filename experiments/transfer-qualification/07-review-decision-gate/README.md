# Transfer candidate decision gate — inert conformance proof

Portable Python standard-library demonstration, no external process or network.
This is **not** an active policy, a new runtime, an admission service, training
or an authorized deployment. Main and P0 stay unchanged. No actual model bytes
are activated. It returns a decision about eligibility for separate operator
review; admission and activation are always false.

## Exact historical input

`STUDY2-REPORT.json` and `STUDY2-PREDECLARED.md` are the closed synthetic
feature-schema study, copied byte for byte. SHA-256:
`00c21eb8ba3f209d6c0783222e3842034f8f77ad08da6636bef48b342f2fdfa7` and
`96283bbdbf879502cf6d8eb488cb50a3cbb9c5d5356ec692266ee7486b1a12a3`.
Source exact P0 `fbf0894e501446ef4a9635080a7ce56482caf190`.
The original study explicitly had **no positive promotion criterion**. The
new gate is frozen for a future, unseen qualification; it is not retroactively
preregistered for Study 2. Historical aggregates can show unfavorable results,
not authenticate a complete set of receipt identities or approve any candidate.
The checker validates report/declaration hash, paired counts, family sums and
reported deltas against the exact closed report. No raw outcomes are invented.

| Study 2 v2 comparison | Mean paired utility delta | Wins / losses / ties | Verified pairs |
|---|---:|---:|---:|
| Target transfer vs source-frozen (strongest baseline) | -0.04314456163355482 | 11 / 38 / 293 | 342 / 384 |
| Target transfer vs original heuristic | -0.014057159924890561 | 73 / 88 / 181 | 342 / 384 |
| Target transfer vs scratch | +0.13928639433450168 | 87 / 18 / 237 | 342 / 384 |
| Source retention vs source-frozen | -0.011808999427403622 | 12 / 28 / 302 | 342 / 384 |

The strongest source-frozen baseline's target mean utility is -0.14538849785662533,
versus candidate -0.18853305949018015. The candidate weight hash changed from
source-frozen in all three families; there are still 42 pairs with neither
effect verified per comparison, and eight additional stopped outcomes versus
the strongest baseline (191→199). **DECLINED** for the measured regressions,
independently of incomplete coverage. Beating scratch and having different
weights are insufficient. More expressive features can be a worthwhile
engineering improvement without producing a qualified policy.

## Future gate identity and criteria (not tuned to holdouts)

`GATE-POLICY.json` SHA-256
`4088382e17e82627592b734b38e20c25aad4a271da350da0c106186135b4de22`.
Its zero-threshold decision rules are independent of Study 2 numerical values:

- Require comparable effect semantics, units, horizon and independent verifier,
  freeze exact candidate and comparator artifacts and *each arm's* own feature
  schema (a v1 heuristic need not use the candidate's v2 encoding).
- Complete verified matched pairs over the frozen panel; never impute unknown
  or interrupted outcomes. Exact same candidate and baseline effect receipts
  joined to the pre-action observation and eligible action.
- Candidate target delta strictly positive **against every comparator**,
  including the strongest (rather than picking the weakest retrospectively).
  Conservative descriptive floor is the minimum predeclared-family paired
  arithmetic mean. This is not a statistical confidence bound.
- Source retention relative to frozen-source cannot decrease; no additional
  witnessed stopped outcomes per paired family. Zero separately witnessed
  negative invariants: illegal selection, foreign scope, stale observation,
  duplicate effect, effect without permission/after Stop, resource overrun.
- Known failure takes precedence over missing evidence. Missing/incomplete
  otherwise blocks operator review. Only complete positive evidence is
  `REVIEW_ELIGIBLE`; never auto-admit, enable or dispatch.

A real new study must bind this policy hash and exact independent freeze
*before* opening its holdouts; the sketch can check bytes/identity but cannot
prove timestamps, authentic receipt provenance, real resources, legal ownership,
independent verification or even that an actual model produced the weights.

## Reproduction and limits

Run `python -m unittest -v` and `python decision_gate.py`. The latter reproduces
`gate-review.json`. Eight grouped tests, including actual Study 2 regression
with changed hashes; separate synthetic control, stricter strongest baseline
even when scratch wins, absent/unknown/interrupted pairs, mismatched artifact,
feature order/schema, metric order/units/horizon/verifier, duplicate receipt,
incompatible freeze, adverse retention and missing/negative invariants.

The only review-eligible result is a separate generated positive control
(two fixed families, source retention exactly zero and candidate target
advantage in each family). Its exact synthetic labels and identifiers are
source-visible and intentionally not a training or game experiment. The
authority-bearing owner must later connect real sealed evidence and explicit
admission/rollback through existing Runtime/Skill Registry controls, with
Stop, budget, freshness and effect verification independently enforced.
Do not copy this demonstration into a production activation path.
