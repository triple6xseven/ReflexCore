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

## Observed result

**Negative sanity result.** The supervised target-token loss fell from 1.475870 to 0.399705 nats per target token. Exact constrained choices fell from 3/6 to 2/6. The English unsupported case still produced copy. The Russian copy case still produced inspect. The Russian comparison regressed from inspect to refuse. Both phases produced six well-formed choices with EOS. Across the two phases the model emitted 102 tokens including EOS. Lower teacher-forced loss did not establish semantic label learning. The base parameter versions stayed fixed, both adapter tensors changed and the content-verified checkpoint reopened.

The one bounded fit completed 24 updates and 24 microbatches on six distinct rows over four passes of that tiny subset. It processed 184 supervised target tokens and 3,768 full-sequence tokens. This run contains no substantive 240-row epoch and establishes no held-out accuracy. No alternative recipe had been frozen against an identified wiring defect. The negative sanity gate closed this study without promoting the adapter, starting substantive recipe A or B, or using the final cases. Native validation and final qualification were not run.

| Native measurement | Value |
| --- | ---: |
| Terminal attempt | 45 |
| Wall time from admission | 249.779 s |
| Process-tree CPU | 370.453 s |
| Peak job commit | 1,322,520,576 bytes |
| Minimum available physical RAM | 1,914,408,960 bytes |
| Minimum commit headroom | 9,523,703,808 bytes |
| Active descendants at exit | 0 |

The exact source was 4fbd0d91c2d885149378f7f10d0c4cdd19518973. The evaluated supervisor executable SHA-256 was 7e1c64357db704aae5e28864369e53058ca6d8f82301ae5386d7cd32324b98d7. The frozen recipe SHA-256 was 8138fee70db24530c84b32f3b6589a6740a28fb97ab80a87d54cc4d08cf60c7d. The disposable adapter checkpoint SHA-256 is 4ce27559c9317ff5e4bcd39e0c3993e43803d74e2339fd675a8acf56190beeba. The retained supervisor JSONL SHA-256 is 46c7337cda2c01de06e78261c48904aee01ec618de91fdf145cd81a158a8dec5. The model and private receipts are outside Git.

An independent read-only ledger snapshot found 44 ended v2 attempts and one ended v3 attempt. The v3 debit was 250 seconds, 12 generations, 24 updates, 24 microbatches and 12 separately counted standalone forwards. Cumulative debits were 558 seconds, 62 generations, 48 updates and 48 microbatches. There were no pending reservations and zero final generations. The old 24-generation export bucket remains spent. These charges include earlier conservative reservations and are not counts of observed historical training.

## Historical numerical audit

The retained exact-byte native output for the agreeing English comparison uses a 640-byte rendered prompt and chose inspect. The Russian comparison uses 667 bytes and chose refuse. Both used the same earlier trained effective native profile. The merged BF16 reference chose inspect for both, at 128 and 150 prompt tokens and with an observed EOS. The historical paired report established identical tokenizer IDs for the original inputs. The retained receipts contain no matched-history logits and do not contain a separately measured live-adapter arm. They cannot explain the first decision divergence. The 5/6 backend agreement and 1/6 candidate semantic result remain historical. No fresh diagnostic generations, logits or alternative precision benchmark were spent on this discrepancy.

A new study would first freeze a different adaptation hypothesis and independently checked negation-scope families, then choose its own bounded plan with remaining cumulative authority. This study is closed. No installed model, operator grant or sealed evaluation case was modified.
