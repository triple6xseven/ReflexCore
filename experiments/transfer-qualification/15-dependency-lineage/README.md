# 15 — Dependency closure, physical identity, and scoped continuation

A file task's terminal bytes alone are not proof that its prerequisites still hold. This experiment builds a real owned-file dependency graph (three topologies) and compares old terminal receipt reuse, immediate predecessor checking, full recursive lineage checking, and constrained recomputation. All sources/artifacts are generated. No game, actual user files, Windows input, learned weights, or production authority.

## Fixed panel

96 workspaces: 24 fixed graph/drift scenarios × 4 strategies, cap four charged writes per run for six output nodes. All initial receipts and artifact bytes were physically produced. Drift includes same-byte replacement, which changes physical identity even if output bytes still agree. Current owner grant is mandatory and old proof is not authority.

| Policy | Verified | Rejected claim | Incomplete | Unknown | Revoked | Actual write units |
|---|---:|---:|---:|---:|---:|---:|
| Cached terminal | 6 | 18 | 0 | 0 | 0 | 0 |
| Direct predecessors | 6 | 18 | 0 | 0 | 0 | 0 |
| Full closure | 14 | 0 | 4 | 3 | 3 | 54 |
| Rewrite all | 0 | 0 | 18 | 3 | 3 | 78 |

Every diagnostic verified the actual source/protected/unselected states, no unauthorized or duplicate writes, no cap overrun. Unknown and revoked were never qualified and never replayed. Full closure reused the intact branch: all eight normal drift cases on the two branched graphs completed with four writes; the four equivalent long-chain drift cases were incomplete, not false successes. The three unknown faults and three revocations triggered only on actual writes; cache and direct never attempted those writes, so their stale claims were rejected, not assigned artificial fault labels.

The primary panel intentionally places drift beyond the goal's immediate parents. This is a mechanistic counterexample, not a representative success-rate estimate. Separate frozen direct control: nine placement variants per arm (immediate parent bytes, same-byte parent replace, goal bytes). Direct and closure both 9/9, 15 writes each; cached 0/9, rewrite-all 0/9 with cap. Thus checking the immediate predecessor is sufficient in some cases, but cannot generally prove transitive provenance.

## Reproduction

```sh
python -m unittest -q test_lineage
python lineage.py --out run-a.json
python lineage.py --out run-b.json
cmp run-a.json run-b.json
cmp run-a.json result.json
python direct_control.py --out near-a.json
cmp near-a.json direct-result.json
```

The preregistration is frozen. Independent skeptical review identified unexpected I/O fail-open and unbound current-epoch receipts; repair and retained prequalification source are documented. The first repair preserved the initial panel exactly. The second independent effect-proof repair preserves every outcome/row field except deliberately increased parent-revalidation reads. Final paired repeats are byte-identical; no outcome-based strategy selection. 28 test groups passed. The result is a candidate reusable dependency verification mechanism, not a production permission grant, durable restart protocol, model training, warranty of speed, or proof of transfer from Game X. Prior receipts can be reused only under a new explicit scope and transitive proof.
