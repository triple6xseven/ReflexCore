# Bounded replay: preserving prior competence without overwriting the base

BASE: `d3d55df1daa354382b0588237f1b29afb360080b`. This is an independent generated-fixture research study, not a production change. Status **REVIEW_ONLY**.

Study25 showed that a 22-coefficient residual improved over a frozen 121-parameter scorer but not a strong fixed marginal rule. Study26 asks whether a small replay buffer avoids catastrophic forgetting while adapting to a new dependency topology. The 121 base parameters and previous 22 coefficients remain immutable. The new 22-coefficient candidates are local only.

## Matched experiment

- 384 new cases, 580 new input-view orbits disjoint from 1,923 historical; six panels of 64. 128 previously used Study25 eval cases for retention only. Fresh fit, separate calibration and final heldout. Not an independent evaluation of old performance.
- 4,352 actual generated file/SQLite executions per complete run (768 fit, 768 calibration, 768 fixed eval, 1,024 selected eval, 1,024 retention); 8,160 planning probes, 22,829 execution probes. 1,575 current verified pairs, 1,560 previous verified fit pairs.
- 512 replay pairs (256 each adapter; all 104 previously verified cases represented), 98,304 numeric bytes plus 3,072 key bytes, excluding Python overhead. Four policies get exactly 31,500 SGD updates each; replay arms 15,750 new + 15,750 old. Current-only uses all 31,500 on new. This is matched adaptation compute, not matched new-data exposure or lifetime pretraining.
- Pre-evaluation freeze independently witnessed: `995a308f0410db06f78f1b87dbdf069fea7aa9d041996b34bf145a733d4f8a45`. Gate thresholds both null.

## Verified common-panel utility (higher is better)

| Panel | n | Prior | Current only | Warm replay | Reset replay | Scratch replay | Fixed marginal |
|---|---:|---:|---:|---:|---:|---:|---:|
| fresh file | 52 | .233593 | .235285 | .234766 | .234766 | .234766 | .235163 |
| fresh SQLite | 54 | .211455 | .213554 | .211638 | .211638 | .211638 | .213063 |
| retention file | 52 | .253244 | .207773 | .252967 | .252967 | .254112 | .256554 |
| retention SQLite | 52 | .175470 | .114880 | .185611 | .185611 | .185611 | .184347 |

Replay recovers +.045194 file / +.070731 SQLite retention utility versus current-only (11 wins, 5 harms, 36 ties; 18 wins, 2 harms, 32 ties; 12 unresolved per adapter). Current-only forgets a substantial portion of the previous performance. Replay differs from previous residual by -.000277 / +.010141 on retention. On fresh tasks, replay is slightly worse than current-only and marginal, and ties scratch/reset. Thus no evidence that pretraining beats scratch, or that learning should replace deterministic decision policy. Gate defers all 128 fresh tasks to marginal; 106 paired outcomes, 22 unresolved, zero overrides. Retention gate row is a baseline-only diagnostic, not validation of a transfer gate. No general intelligence or desktop claim.

## Reproduce

From the evidence checkout (use a new scratch output directory outside repository; use local-only weights rebuilt via Study22 reconstruction):
```sh
STUDIES=/path/to/experiments/transfer-qualification
PYTHONPATH="$STUDIES/25-frozen-residual-ranker" STUDIES="$STUDIES" python -m unittest -v test_panel26 test_replay26 test_replay_gate
python experiment26.py --studies "$STUDIES" --weights /local/rebuilt.json --out /local/new-study26
python "$STUDIES/24-reused-observation-challenge/evidence_codec.py" unpack compact /local/decoded26
```
Compact data contain generated manifests, receipts, admitted pairs and digests, not model weights or user records. Independent audit scripts in `independent-review/` recompute prior from fit receipts, new training, decisions, receipts and gate; see its README. Windows target check covers the separate owner patches, not native execution of the experiment. No live Windows or game test, merge, installer, or runtime activation.

Two complete runner executions were byte-identical across all 14 JSON artifacts, and lossless pack/unpack matched. 34 module controls plus 17 independent controls passed. Warm and reset replay changed zero of 256 choices: retaining fit history mattered, inherited residual initialization did not show an incremental effect. Owner handoffs are separate textual patches, not an installed update.
