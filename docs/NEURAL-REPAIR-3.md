# SmolLM2 intent repair follow-up

The intent-repair-v3 study retains the earlier PR #40 experiment, receipts, and 5/6 backend versus 1/6 candidate semantic results. Its frozen 120-case final set is identified by the existing SHA-256. Separation remains procedural. No code in the sanity worker opens the final set.

## Frozen first operation

Run exactly one disposable sanity fit from pinned SmolLM2-135M-Instruct revision 12fd25f77366fa6b3b4b768ec3050bf629380bac. CPU BF16 frozen base, FP32 rank-eight adaptation of the last MLP down projection, AdamW 0.001, seed 1731, two threads. Select the first plain training row in each of the six language/class cells in the old training-only corpus and cycle those rows four times. No model result influences row selection. The exact supervised targets retain the assistant prefix boundary and EOS. The worker selects only training cases for model work.

Inspect twelve constrained greedy generations and twelve standalone target-loss evaluations, one of each for every row before and after the fit. Use 256 context, sixteen generated tokens, the existing policy and strict JSON choice vocabulary with EOS. Check the base tensors stayed frozen, adapter weights changed and remain finite, and the atomic checkpoint independently reopens. A positive wiring check requires at least 5/6 correct after, improvement over the untrained model, and at least 10% lower answer-token-weighted target loss. This is memorization evidence. The disposable adapter never becomes the selected candidate.

The owned Windows process has a 300-second deadline. It can attempt at most 24 updates and 24 microbatches. The transaction conservatively debits the assigned generation, update, microbatch and forward allowances even if interrupted. Native job termination is required before releasing admission. CPU initial physical and commit headroom floors are 2048 MiB each, with existing runtime floors of 768 MiB available and 1024 MiB commit headroom. The disk minimum is 12 GiB after planned growth and lab retention remains capped at 16 GiB.

The existing campaign and this study are counted against 600 generations, 7200 seconds, 320 optimizer updates and 1280 microbatches. The first operation reserves room for 244 final generations and 2360 seconds before admission. Twelve of at most 24 standalone forward evaluations belong to this operation. Existing v2 allocation identities and debits remain intact. The optional old numerical comparison and substantive fits are outside the sanity worker. Its return code and budget charge cannot establish semantic success.

## Eligibility for subsequent operations

Use the full independent 60-row native validation and matched base before any final release. Freeze a candidate's training and revised negation-family corpus before training. Require 57/60 overall, 9/10 per supported language/action cell, zero wrong operations, unsupported acceptances or malformed outputs, and a gain of at least six. Preselect one validation row per language/class. Require correct 6/6 decision agreement for the live adapter, merged HF and native case arms under pinned inputs without unresolved artifact or decoder integrity faults. Small numerical discrepancies are diagnostic if they cause no decision mismatch in that frozen comparison. The old 6/6 gate is unchanged.

Final scoring requires the matched 120-case arms and all original gates. A wrong output is never replaced with a retry. The native contract scores frozen evidence and retains unavailable outcomes in denominators. An optional second recipe requires one justified experimental change and a separately frozen identity under the same cumulative spending ceiling.
