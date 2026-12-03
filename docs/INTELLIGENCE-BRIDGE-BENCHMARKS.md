# Intelligence Bridge benchmarks

**Functional qualification is available. Controlled productivity measurements are in progress.** The current evidence shows that Tip-Top can recover and continue a verified task across fresh Codex sessions. It establishes no measured productivity, token, or quality advantage over ordinary Codex.

## What has been measured

| Evidence | Observed result | Boundary |
|---|---|---|
| Tip-Top 0.4.2, release source `a3093ce8fbced5f1921ca9c4e33feb51a4fa2a5c` | Two fresh Codex App Server sessions recovered one disposable task through plain-text `tip-top`. Each performed its distinct authorized file write and verified a saved continuation. The existing receipt also records prompt-only selection and same-thread status recovery after compaction. | Functional, single fixture. No independent no-Bridge arm. Provider tokens, total operator wall time and comparative result quality are unknown. |
| Earlier structured observer fixture | Five native reads in 720–770 ms, median 732 ms, returning 1,540 UTF-8 bytes. One separate cold legacy-compatible MCP read took 2,687 ms and returned 1,546 bytes. | Historical local process-to-packet tests documented in [Codex integration](CODEX-INTEGRATION.md#cross-session-task-recovery). Different transports and samples. No inference and no productivity inference. |

Preserve functional qualification, recovery reliability, development productivity, result quality, and context/token efficiency as separate result categories. Recheck workflow compatibility when the client, plugin, task schema or worktree bindings change. See the [Tip-Top usage and qualification guide](TIP-TOP.md) and [runtime benchmark history](BENCHMARKS.md).

## Prospective controlled comparison

1. Freeze a common source revision and a small panel of disposable engineering tasks. Include a straightforward fix, an interrupted operation that must be reconciled, and a cross-session continuation. Seal the external-effect verifier, failure definitions, resource limits and scoring rubric before assigning runs.
2. Use isolated worktrees from the same commit, with independently reproduced files and operations. Give both arms the same initial operator instructions and evidence access. Both arms can inspect operation receipts. The Bridge arm may use a structured version of the same starting facts through its actual installed workflow. Keep answers, future expected outcomes and grading evidence outside both worktrees.
3. Use ordinary Codex for A and the same Codex configuration with Intelligence Bridge and Tip-Top for B. Match client version, model, reasoning effort, permissions, other tools, hardware, setup and stopping rules. Balance A/B order across task variants. Use fresh sessions and record actual interruptions. Measure installation or enrollment overhead separately and state whether it is included in totals.
4. Score outcomes with the same independent verifier and, where possible, blind the scorer to the arm. Keep failed, interrupted and refused trials in the denominator. Report per-task outcomes and paired distributions with sample sizes. Treat a small pilot as an instrument check. Stop at the agreed authorization limit.

| Category | Capture for each trial |
|---|---|
| Time and operator effort | Total wall time to the independent terminal check, time from resume request to recovery of frozen required facts, operator waiting time, message count, pasted characters and interventions. |
| Actual tool and context use | Tool requests, repeat file/range reads, repeated completed operations, recovery packet bytes, actual provider-reported input and output tokens including continuation turns. Use unknown if authoritative usage is unavailable. |
| Accuracy and quality | Frozen requirements recovered or lost, false completion claims, introduced regressions, and independently verified task success. Keep transport failure, refused authorization and completion separate. |
| Provenance | Exact source revision, client/plugin versions, model configuration, task type, verifier identity, run order, resource ceiling, terminal state and measurement limitations. |

Use the existing continuation manifests, task checkpoints and independent operation receipts for opaque artifact identities. Capture only bounded event counts and timings. Keep raw prompts, personal paths and transcripts private. Record both arms under the same schema and publish only sanitized structural measurements. This protocol was prepared without starting a paid comparative campaign.
