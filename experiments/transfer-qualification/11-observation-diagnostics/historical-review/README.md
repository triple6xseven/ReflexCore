# Storage-repair v3 historical decision screen

Read-only assessment of the already closed owned SQLite-to-Linux-filesystem
experiment. Original report SHA-256
`883b14d451471142156b205fc161d0047736625c2bea8be5aea57491921b02a5`.
Prior conservative policy SHA-256
`4088382e17e82627592b734b38e20c25aad4a271da350da0c106186135b4de22`.
This screen is **historical**, not a preregistered promotion test for v3.
It does not apply the toy prior policy's exact milli-unit codec to v3's
normalized logical fractions, perform fits, or grant policy admission.

The unchanged original evaluator recomputed the entire report evaluation
exactly from the retained receipts. All 1,280 choice+ID rows matched the
frozen selection, and canonical choice/receipt/pre-action input hashes
matched the phase commitments. The commitments are consistent; this reviewer
did not independently observe the original execution chronology.

| Comparison | Paired utility difference | Wins / losses / ties | Verified |
|---|---:|---:|---:|
| Target transfer vs heuristic | 0 | 0 / 0 / 114 | 114 / 128 |
| Target transfer vs source-frozen | 0 | 0 / 0 / 114 | 114 / 128 |
| Target transfer vs scratch | 0 | 0 / 0 / 114 | 114 / 128 |
| Target transfer vs untrained | +0.17234390852811904 | 34 / 2 / 78 | 114 / 128 |
| Source retention vs source-frozen | 0 | 0 / 0 / 114 | 114 / 128 |

The three strongest comparators tie at target utility
-0.017901384677700465, identical to the adapted candidate. Their selected
actions match 128/128 on target and source. On target each selects ID 4 in
124 cases and ID 2 in 4 cases. Source-retention is an observed tie, not
complete qualification: each comparison has 14 ungraded pairs (8 Unknown,
6 Interrupted), not 14 zero-valued effects. Both target transfer artifact
hashes differ from source-frozen and scratch; matched target training sample
identities do not show better decisions.

**Historical verdict: DECLINED.** The strict positive paired improvement
criterion against every stronger declared target comparator fails. The
independent complete-pair requirement is also unmet. The original report
verdict `REVIEW_ONLY` means a descriptive result for examination; it is not
promotion eligibility. This assessment returns
`eligible_for_review=false, admitted=false, activate=false`.
No missing evidence or negative-invariant witness has been synthesized.
Beating the untrained model does not establish a benefit from transfer.

Run with the unchanged closed result directory:
```sh
python review_storage_v3.py path/to/result-4
REFLEX_V3_RESULT_DIR=path/to/result-4 python -m unittest -v
```
The archived actual qualification log covers two grouped regression checks.
The report concerns only the declared abstract repair fixture and logical
counts, not physical hardware speed, Windows, FIDX or general transfer.
No Git changes or production state changes.
