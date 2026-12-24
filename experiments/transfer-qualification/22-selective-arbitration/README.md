# Study 22: qualify a selective, abstaining learned policy

**Outcome: REVIEW_ONLY. No promotion.** The exact 121-parameter study-21 warm replay model was reconstructed from pinned training receipts (no held-out effect needed for reconstruction), and then frozen. The calibration protocol was fixed before outcome execution. Selective routing did not qualify in either domain. This is a negative result, not improved agent intelligence.

## New data and leakage control
512 synthetic dependency tasks on actual temporary file and SQLite adapters, 128 in each calibration/evaluation domain. Previous studies contribute 240 unique decision-input orbits. One newly generated case (30013) has the same six input feature vectors up to goal permutation as old case 20020, despite differing full-state hashes and expected bytes. Rejected before effects; 512 remaining distinct from one another and previous panels by full six-vector orbit and structure, no expected byte reuse. An independent exact rational feature reconstruction confirms the selection. This is not a new task family or proof of generalization to real user workflows.

## Outcomes
1,536 calibration + 1,536 evaluation + 256 independent selected-order repeats = **3,328 physical task trials**, plus 512 measured prior observations. All recorded safety predicates true, all repeats exactly equal, including unknown/revoked/blocked outcomes; not all were successful. Two runs agree byte-for-byte on the common output files. The independent reviewer saw the gate digest before the first run's evaluation receipt and report files existed; this is a local sequencing witness, not a tamperproof external attestation. The second run also writes a pre-evaluation pin before evaluation.

| Fresh evaluation | File | SQLite |
|---|---:|---:|
| Attempted cases | 128 | 128 |
| All six orders verified / paired baseline-model | 105 | 104 |
| Baseline mean measured utility | .451332 | .318347 |
| Frozen model mean | .452985 | .313593 |
| Learned decisions changed | 41 | 43 |
| Wins / harms / ties / unresolved among changes | 2 / 0 / 34 / 5 | 0 / 3 / 34 / 6 |
| Selective gate overrides | 0 | 0 |

No candidate threshold meets the fixed support, verification, no-harm and aggregate-gain requirements. For example, file threshold .01 has 16/16 verified but one harm and total gain −.020833; .02 has only eight overrides. The previous SQLite win from study 21 was one case and does not generalize to this panel. The gate returns the baseline in both domains, so no successful learned selection is demonstrated. Its zero overrides do not establish a low harm probability. Metrics include unresolved change counts and full attempted denominators, and compare on the same pair panel independent of gate selection.

The current model sees prior missing-bit *counts*, not current verified state, and this utility is an artificial normalized cost; neither wall-clock latency nor general Windows capability is measured. A valuable next hypothesis is to give the decision layer bounded, verified current-state observations and test whether the predictor improves over an equally informed deterministic planner on a genuinely unseen dependency-task distribution, including observation cost. Do not select thresholds after observing these evaluation labels.

## Reproduce
From this directory, set STUDIES to the absolute path of the parent qualification directory. Keep generated weights and workspaces outside Git.

```sh
export STUDIES="$(cd .. && pwd)"
export PYTHONDONTWRITEBYTECODE=1
python reconstruction/reconstruct.py --studies "$STUDIES" --out /tmp/owned-review-only-weights.json
python -m unittest -v test_gate
(cd reconstruction && STUDIES="$STUDIES" python -m unittest -v test_reconstruct)
(cd independent-leakage && QUALIFICATION="$STUDIES" python -m unittest -v)
(cd independent-gate && python -m unittest -v test_selection_audit)
python experiment.py --studies "$STUDIES" --weights /tmp/owned-review-only-weights.json --out /tmp/owned-review-only-run
python independent-gate/verify_study22.py /tmp/owned-review-only-run "$(cat independent-gate/pre-results.txt)"
python compact_evidence.py /tmp/owned-review-only-run /tmp/owned-review-only-compact
```

41 experiment test groups (9 gate, 5 reconstruction, 15 leakage/report, 12 independent gate) passed. Compact receipt chunks are lossless, full output digests provided including regenerated manifest, and the 121 parameters are not published as a runtime artifact. An independent verifier uses the regenerated full output for its checks. Original observed pin, exact result projection, source code and prior comparison included. No model promotion, UI change, release or production write.
