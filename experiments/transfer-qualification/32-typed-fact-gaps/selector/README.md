# Ask for just the facts a verified goal still needs

This experiment implements a deterministic, model-free query selector on abstract typed dependency graphs. An answer must be supported by authoritative scoped facts, not confidence in a classifier. A leaf has a declared set of provenance records at a pinned generation; seeing one true record is not enough if another required source may deny it. Conflicting and unavailable evidence is distinct from known false. Query scopes may overlap, and cost includes repeated returned records.

The selector eliminates known-false paths and subsumed paths, asks for the most new relevant records per cost, and preserves a complete fallback coverage witness before buying a probe. Monotone lower and upper truth bounds certify an answer only when every unresolved truth assignment would give the same goal result. Exhausted budget with an unresolved answer is distinct from a certified refusal. No model or learned skill was activated.

## Frozen evaluation: 512 generated episodes, four identical per-episode quotas
At the quota of a complete static relevant scope cover, the candidate and static comparator both exactly match the exhaustive oracle on 512/512 (184 yes, 185 no, 143 evidence refusals), with no overspend. Candidate work is never higher than the static comparator on any case at this quota.

| Quota | Policy | Certified | Charged work | Queries | Records returned |
|---|---|---:|---:|---:|---:|
| Complete static cover | Static relevant cover | 512/512 | 7,564 | 1,386 | 4,699 |
| Complete static cover | Adaptive relevant | 512/512 | 5,018 | 957 | 3,083 |
| Full snapshot | Full snapshot | 512/512 | 13,671 | 512 | 11,623 |
| Full snapshot | Adaptive relevant | 512/512 | 5,002 | 969 | 3,043 |
| Half static cover | Static relevant cover | 60/512 | 1,583 | 257 | 1,069 |
| Half static cover | Point-only | 108/512 | 3,047 | 873 | 1,301 |
| Half static cover | Raw-scope greedy | 163/512 | 3,259 | 518 | 2,207 |
| Half static cover | Adaptive relevant | 190/512 | 3,095 | 647 | 1,799 |
| Quarter static cover | Raw-scope greedy | 60/512 | 1,308 | 341 | 626 |
| Quarter static cover | Adaptive relevant | 59/512 | 1,302 | 341 | 620 |

Work falls 33.66% at static-cover quota (355 cases improved, 157 tied), and 63.41% relative to full snapshot under snapshot quota, **only** for the specified setup/record charge. Adaptive does more reads than one full snapshot and may be slower if real latency is dominated by round trips or accounting differs; do not claim these percentages as CPU/RAM/speed or real user results. At quarter quota raw-scope greedy actually certifies one more. A new measurement requiring a guarantee can simply fall back to the remaining coverage witness rather than pretending a cheapest exact adaptive policy has been solved. No false decisive answers across 10,240 traced policy/quota combinations, verified by a second logic implementation with independent trace-based cost accounting.

## Counterexamples
- One fact with expected records A and B; A reports true, B false. First-positive/high-confidence decision wrongly claims true; the authoritative fact is Conflict, and standalone goal must refuse. If B is Unknown the fact is indeterminate, never known false.
- Three required true facts r0–r2 and two decoy records d0,d1. Point reads cost 3 each; both broad scopes (r0,d0,d1) and (r1,d0,d1) cost 5. Raw covered-scope-size-per-cost picks both under budget 10, paying twice for both decoys and never observing r2. It must refuse from budget. Relevance-aware reads certify true at cost 9. This is a fixed witness, not a population estimate.
- Recomputed greedy coverage of a smaller residual set is not guaranteed to cost less than the earlier witness; preserve the still-applicable suffix. One admitted query may never consume the reserved path to complete evidence. Coverage metadata is not authority.

## Reproduce
Python 3 standard library.
```
sha256sum -c registration.sha256
python3 -m unittest -v test_study
python3 study.py replay
python3 verify.py replay/cases.jsonl
python3 compact.py replay/cases.jsonl replay
cmp proof/report.json replay/report.json
sha256sum replay/cases.jsonl
```
Expected full generated traces SHA-256 `ad4ea03306bd7935522e2c6460deca0d53f18376c9d62d25420ec7e2078d16b2`, report `40b50730c3cd6175c1985294bd09f3b016af38513e260a03469ec12c5d2d9d50`; identical rerun confirmed. The full 1.4-MB trace corpus is regenerable; compact per-case outcomes and costs are in `proof/panel-00..03.jsonl` (128 cases per file). First group per line: [seed offset, full oracle result, quarter budget, half budget, static-cover budget, full-snapshot budget]. Following groups: one [result, logical work, queries, returned records, duplicate records] per policy in each budget in order quarter/half/plan/full × full/fixed/points/adaptive/raw_overlap. Result codes 1=Yes, 0=No, 2=EvidenceRefuse, 3=BudgetRefuse. Hashes in proof/panel.sha256. Eleven tests include 2,560 exhaustive partial-source evaluations with shared records and proofs of false/unknown/conflict semantics. `verify.py` is a post-freeze auditor, not training or tuning.

## Limits of this abstraction
The generated graphs are a designed test population. It assumes complete declared source scope/topology, stable generation, predictable logical-cost upper bounds, canonical record identity and consistent same-generation reports. Real authority, generation/freshness, removal/change, conflicting observations from another capture and permission cannot be inferred from this graph or from an old confidence estimate. Actual production adapter ownership remains separate. It neither supplies facts about Game X nor executes actions. The useful transferable behavior is an explicit proof and budget for deciding *what you still need to observe*, not a claimed game-trained intelligence. A real adapter first needs typed semantics, verified provenance, a measured/capped query budget and an equivalent exhaustive reference.

## Post-freeze generalization counterexample and fix
For the registered evaluator the published 512-case results above remain exact; do not generalize its reserve guarantee to arbitrary heterogeneous query costs. The initial reserve was calculated only after eliminating subsumed goal facts, and greedy cover of a smaller set can cost more than the existing feasible all-goal cover.

Four one-record facts, alternative clauses (0,1,2) and (0,1,2,3); all four true. Point costs 3,2,5,2; the group covering 1,2,3 costs 4, full costs 13 (heterogeneous setup costs). At cap 7 the known complete static plan is group then point0 (4+3). Removing subsumed alternative's fact3 before re-cover causes initial greedy plan 9; the registered selector incorrectly discards its feasible all-goal reserve, pays 2+3 and ends BudgetRefuse. It is still a safe refusal, not an incorrect decisive answer. One-line correction initial-witness.patch initializes the reserve with the complete original coverage witness. It then selects group+point0 and certifies TRUE at exactly 7. The correction is a separate post-freeze candidate, not an independently qualified production implementation. Run python3 prove_initial_witness.py to reproduce the failing-before/passes-after witness and compare every old/new policy/quota receipt on the previous frozen fixture panel. Same-panel replay does not constitute a new holdout. See proof/initial-witness.json.
