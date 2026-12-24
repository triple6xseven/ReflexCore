# Study 24: decision-relevant challenge and same-session observation reuse

**Progress: measured reusable readback and genuinely discriminating choices. REVIEW_ONLY, no automatic model activation.**

Three weighted goals share a limited repair budget. A high-weight private dependency branch competes with two smaller goals that share prerequisites. The baseline weight rule is sometimes right and sometimes wrong. A nested/shared dependency topology is held out from fit. This cohort is constructed before seeing any physical execution outcome; not filtered by observed difficulty. Earlier ordinary tasks remain separate retention controls.

The new session implementation moves two safe, already-useful observations before decision selection and retains those bits within the same exclusively owned generated adapter session, rather than always reading them twice. Permission gate, independent raw before/after reads, every effect verification, budget and fault status remain. Only public graph, weight, budget, historical bits and the two selected current bits enter the trusted in-process decision function. This is not a cache validity claim for live shared/concurrent storage or arbitrary callbacks. Verify all branches, including a partially granted task, before dispatch.

## Matching sources and reproducibility

256 novel challenge cases (128 fit, 128 eval), 128 old study-23 eval cases as explicitly reused retention, 1,133 historical decision-input orbits from 1,008 older tasks and 392 new unique prior/mixed orbits, no cross-case overlap. Independent rational normalization and byte-identity checks, no outcome-based selection. 624 safe fit labels per view, 12,480 SGD updates per learned variant, warm and scratch same update schedule (not lifetime compute). Prior learned 121-parameter model reconstructed from pinned train data. Exact fixed-probability marginal comparator independently enumerates possible unobserved states with prior-change probability 1/4, uncalibrated assumption. No tuning on evaluation.

4,608 physical task runs per replay: 768 train (all six fixed orders), 1,536 diagnostic fixed-order eval in stale/reuse modes, 1,408 actual live decisions (11 arms x 128 fresh eval), 896 actual ordinary-retention decisions. 5,280 planning and 27,310 execution logical probes summed across arms, 3,072 historical bits, separate effect reads. Each result validated against independent physical readback, full expected execution receipts and exact probe/event/final-output digests. Both runs' 11 expanded result files match byte-for-byte; independent review recomputed all 4,608 receipt fields and 624 feature labels per view. Model/method/source/manifest pin observed before eval receipt/report files existed; live observations determine actions after freeze. Local sequencing witness, not a tamperproof external attestation.

## Result on held-out challenge
At least two of the six orders differ in measured utility on every one of the 104 complete cases (52 per domain). Weight rule optimal on 26/52 file and 33/52 SQLite; previous study 23 was saturated (50/52 and 53/54). The old frozen model generalizes better than the newly adapted model on this challenge, not necessarily other domains.

| Verified common mean utility | File | SQLite |
|---|---:|---:|
| Weight, no pre-read | -.030599 | -.008900 |
| Frozen old weights, no pre-read | .026788 | .000625 |
| Frozen old weights, reuse | .024633 | .008957 |
| Estimated-state order, reuse | .007678 | -.032020 |
| Fixed-prior marginalization, reuse | .028742 | -.006515 |
| Adapted warm, stale | .012945 | -.029656 |
| Adapted warm, reuse | .021441 | -.015960 |
| Equal adaptation budget scratch, reuse | .021050 | -.003646 |
| Adapted warm, deliberate reread | -.041059 | -.078460 |
| Actual six-order oracle | .046830 | .057276 |

Frozen reused weights beat weight on both (paired difference .05523, .01786), but marginal comparator wins file, frozen wins SQLite. New warm candidate beats its stale-input variant, yet fails strongest informed comparator on both and loses scratch on SQLite. Ordinary retention warm reuse vs previous frozen reuse mean falls .00347 file and .00370 SQLite; old tasks are not independent new evidence. No promotion or universal claim.

Same-order warm reuse vs reread saves exactly .0625 utility on all 104 fully verified evaluations; **233 logical read calls saved across all 128 selected cases**. Seven proactively read values were never consumed before interrupted execution; reuse is not always free compared with no pre-read. On a completed fixed order, total logical probes and outcomes of reuse vs stale are identical. These are adapter calls, not disk traffic, timing or general Windows guarantees.

Next: keep challenging and ordinary panels separate; investigate a small pairwise ranker with an explicit observed/unknown mask and cost-aware uncertainty. Compare to the same-info marginal rule, exact unchanged frozen weights and equal-compute scratch; use verified new training cases, not these heldout outcomes. Preserve the proven same-session cache discipline rather than paying for external snapshots twice.

## Reproduce

From this directory (standard Python), use a unique owned scratch directory. Do not publish learned weight artifacts.

```sh
export STUDIES="$(cd .. && pwd)" QUALIFICATION="$(cd .. && pwd)" PYTHONDONTWRITEBYTECODE=1
D=$(mktemp -d)
export TMPDIR="$D" SQLITE_TMPDIR="$D"
python ../22-selective-arbitration/reconstruction/reconstruct.py --studies "$STUDIES" --out "$D/weights.json"
python -m unittest -v test_study test_panel24 test_marginal_order test_evidence_codec
python -m unittest -v test_session24
(cd independent-review && python -m unittest -v test_independent_session)
python evidence_codec.py unpack compact "$D/expanded"
python independent-review/verify_study24.py "$D/expanded" --expected-freeze "$(cat independent-review/pre-report-pin.txt)"
python experiment.py --studies "$STUDIES" --weights "$D/weights.json" --out "$D/new-run"
python independent-review/verify_study24.py "$D/new-run" --expected-freeze "$(cat independent-review/pre-report-pin.txt)"
diff -qr "$D/expanded" "$D/new-run"
```

48 test groups: 5 root + 9 cohort + 11 executor + 10 deterministic comparator + 11 independent reviewer + 2 codec. Separate diagnostics: 12 physical fit examples, 768 physical executor controls on old tasks, 384 marginalizer physical controls and 144 independent cross-controls. Not added to new heldout counts. Compact receipt files are deterministic gzip/base64 **text** plus full digests, decoded losslessly; human-readable report and exact freeze are included. No model file, production change, installer or release.
