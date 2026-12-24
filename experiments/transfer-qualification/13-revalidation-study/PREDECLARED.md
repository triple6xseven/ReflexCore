# Deterministic stale-manifest revalidation — preregistration before execution

Research only, generated owned SQLite and POSIX filesystem byte fixtures.
No product FIDX, Windows automation, Game X, user data, model training,
weight activation, or use of any earlier holdout outcome. Copy exact qualified
SQLiteAdapter, FileAdapter and effect_verifier from the preceding study.
This is a new fixed diagnostic panel rather than a statistical generalization test.

## Fixed panel
192 cases: family 0–2 x domain SQLite/File x ordinal 0–31. Case IDs
`storage-revalidate-v1/f{family}/{domain}/{ordinal:02}`, seeds
`0xA57A_2026_1224_0000 + family*0x100000 + domain_tag*0x10000 + ordinal`
(domain tags SQLite=0, File=1). Disjoint from the previous namespace.
Python stdlib Random uses each case's own seed. SQLite 6–13 records, File
8–16; each expected/generated-other record is SHA-512(case-ID/type/index).
Manifest and actual state contain at least one incomplete record each;
prior mask also contains at least one complete record.
- Family 0: contiguous prior-incomplete interval, length uniformly 1..n//2;
  change 1 or 2 distinct indices, bounded sparse drift.
- Family 1: dispersed prior mask (draw independent bool per index, fix
  degenerate masks as specified in generator), invert exactly n//2 distinct
  indices, widespread churn.
- Family 2: contiguous prior-incomplete interval at independently sampled
  position and length 1..n-1, invert the entire prior mask, adversarial stale
  order. This predeclared stress family prevents cherry-picking only mild drift.
If actual mask is all complete, reset one seeded random index to incomplete.
If initial prior mask all complete, set index 0 incomplete; if all incomplete,
set last index complete. Generator is frozen and serialized before acquisition.
Ordinal mod 17 = 4: withholding after first actual policy operation (Unknown).
Ordinal mod 17 = 11: interruption before first policy operation (Interrupted).
The evaluator independently reads actual final state for diagnostics; these
cases never receive verified metrics. No case suppression; no outcome tuning.

## Budget and independent verification
All arms total <=16 logical call ticks and <=48 record write units. Count each
adapter API read, including separate independent pre/post read_source and
read_current (four fixed overhead ticks). Each probe and selected-record
post-repair probe costs one tick; each direct repair costs one tick and one
logical record-write unit. This is intentionally a stricter new budget than
the previous study, which measured policy operations alone. API calls are
logical units, not counts of filesystem opens, SQL statements, physical I/O,
or actual time. Internal operations performed by the same adapter API call
are not individually counted. Initialization writes are common fixture setup
and not policy operations; pre/post evaluation reads never reach any policy.
Reserve two end-verification ticks throughout. Manifest-direct requires two
remaining operational ticks for write + fresh exact probe. Scan policies
require three remaining ticks before issuing a pre-probe, ensuring enough
budget for repair + post-probe if incomplete. No retry on missing/readback
false/thrown operation; a known no-change direct rewrite stays a no-op, not
a repaired record. Each index can be repaired at most once.
Verify final changed bytes and actual attempted repair footprint independently
with exact prior effect_verifier; malformed/changed source, unexpected outputs
or unavailable evidence => Unknown, no metrics. Independent before/after reads
count, but are not given to the planner.

## Four deterministic arms
- manifest_only: ascending prior-incomplete IDs, blindly direct-repair once
  and exact post-probe. Never inspect a prior-complete ID.
- static_scan: ascending all IDs, fresh probe each; repair once if incomplete.
- static_prior_scan: prior-incomplete ascending then prior-complete ascending;
  same fresh probes, repairs and post-probes; order is fixed regardless of
  fresh observations. Stronger static baseline than refreshless manifest.
- revalidate_replan: starts with same prior-first order. First distinct fresh
  probe disagrees with prior status => invalidate prior ordering and select all
  unvisited IDs in ascending order for remainder. Repair the just-probed
  incomplete ID before advancing. Do not expose hidden truth, future
  faults or prior held-out scores. No repeat probe except exact post-write
  verification. This is deterministic ordering adaptation, not learning;
  no claim that the dynamic heuristic is always better than static.

## Endpoints
Report exact before/after unchanged/known repaired counts, attempted selected
IDs, per-arm charged reads/writes/ticks, no-op writes, stale observations,
replan triggers, verified complete/partial/zero progress, unknown/interrupted
and known false postreadback. Paired P0 utility
progress - (time + resource)/4 - stopped, with equal status coverage,
component means and pair win/loss/tie, plus distinct repair sequences.
Report both static baselines and each family/domain, whether or not dynamic
revalidation improves. No claims of learning or physical device speed.

## Pre-execution amendment: stronger authorized rewrite comparator
No adapter had been instantiated and no new case outcome had been computed
when the following additional comparators were specified. The frozen manifest
is unchanged (SHA-256
`0a1dee6ba7ff6eb3319e7272946573f7133c12f25b3130d6627bc65fc749065a`).
The original preregistration/hash is preserved. Add two controls:
- rewrite_all_postcheck: ascending all IDs, direct-write each once and
  immediate exact readback, like manifest_only without filtering prior.
- rewrite_all_finalcheck: ascending all IDs, direct-write each once without
  per-record post-probe; reserve independent full final readback. A returned
  call is not a verified effect. An exception or withheld operation response
  stops the sweep immediately with Unknown; no index repeats. This is a
  stronger batch baseline with different intermediate verification cadence.
  It can spend more logical ticks on writes than per-item verification arms.
  It is expressly limited to the caller's generated, fully authorized fixture
  and immutable requested bytes; not permission or recommendation to rewrite
  user files blindly. Compare all arms even if rewrite-all wins.
