# Independent checks: what the value estimate is (and is not)

The unit is the effect of replacing *one existing approved plan* with the
specific bounded inventory-and-update policy in its adapter. Evaluating a
read plus state-dependent application against continuing does not identify
the causal effect of an arbitrary read, retry, or new skill. Here both arms
start in matched fixture states. This is feasible because the researcher
owns the states and can recreate them. A second read from a live progressing
application observes a later point, not the counterfactual at the first one.

`witness.py` reconstructs two neutral physical filesystem worlds × four
arms. Both worlds have the same cheap observable history and same two
allowed choices. The stale cached alias resolves in exactly one world.
Continuing / reading but discarding / blindly switching / reading then
selecting the returned name verify respectively 1/2, 1/2, 1/2 and 2/2.
Only the reading arms perform the extra enumeration. All four action
policies have the same permission to copy, so executing a new action is
not conflated with receiving new permission. This tiny construction makes
no claim about prevalence, or about the performance of any fitted model.

`audit.py` independently reconstructs all eight features where fields exist
in the receipts, witness denominators, separate per-arm costs (full SQL
ledger, counted totals only for file), membership, same-state evidence and
admission. It also recomputes policy contrasts from frozen decisions by
joining opaque IDs, not assuming nested, identical or ordered choices.
Missing complete-pair outcomes are kept at their sharp interval for
completion in [0,1] and recorded branch costs; identical decisions cancel.

**Predeclared diagnostic only:** the file fixture can permit read-only
inventory after the latest cheap progress observation is unknown. The SQL
fixture already denies it. Count the resulting mask discrepancy for every
partition, and, for each frozen policy, suppress such file requests and
recompute the paired utility interval versus the unsuppressed policy.
Do not refit, retune or promote based on this projection. This is one
deliberate production-facing guard, *not* full live eligibility: explicit
budget, trusted clock, fresh same-owner predecision evidence and durable
input authority remain separate.

Logical costs share a denominator but not a physical unit. Do not compare
file I/O weight versus row/query weights across adapters, or advertise wall
clock or hardware savings. Holdout seeds use independently generated test
instances but shared simulator rules. No Game X capture, real paired
outcomes or live controller permission is supplied by these observations.

## Run

```sh
python witness.py
python -m unittest -q test_audit.py
python recheck.py COMMON_FILE_ROWS FILE_WITNESSES SQL_CASES SQL_RECEIPTS POLICY_PROOF_DIRECTORY --before-common-gate ORIGINAL_FILE_ROWS
```

All file arguments are original, line-oriented JSONL fixture artifacts; the
policy directory contains original JSON pins, weights, decisions and
report. If delivery split one JSONL into chunks, first concatenate only
its pieces in their published order. No runtime, heavy packages or network
are required. The optional original file rows distinguish the superseded
eligibility ledger from the final common gate. The final gate retains all
320 file episodes and charges measured continue-arm costs, including failed
probes, when the latest cheap observation is missing. It removes 14, 9 and
21 predecision eligibility flags (train, calibration and evaluation).

The independent fit computes a rectangular sufficient-statistics update
(Gram + cross-products), rather than invoking the original row-gradient
learner. It reconstructs 416 parameter entries including point/conservative
duplicates, 3,328 held-out binary recommendations incl baselines, both
calibration winners from 254 rules, ten primary known/missing identification
intervals and twenty bootstrap endpoints. Primary fits and decisions match;
maximum coefficient difference is under 7e-17 in this Python runtime.
Identical training source reproduces this simulator, not evidence of live
game transfer. The fixed-sample interval against the calibrated rule is
negative on both panels; only SQL's illustrative percentile interval
excludes zero. All quoted bootstrap endpoints include missingness bounds.
