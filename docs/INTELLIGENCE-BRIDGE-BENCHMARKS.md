# Intelligence Bridge benchmarks

See the [engineering evidence overview](EVIDENCE-OVERVIEW.md) for selected results and reproduction links.

## Field report

On 12 December 2026, the ReflexCore operator reported more than two weeks of Tip-Top use in ongoing development. Compared with asking Codex to reread the previous discussion, the operator noticed faster useful responses, less repeated context, apparent token savings and closer adherence to the original task. The workflow also continued to recover the intended task across different Codex accounts on the same PC. This account-switching observation comes from one operator using an existing local setup. Cross-device recovery and the behavior of other setups remain untested.

The [source-built recovery fixture](#source-built-fast-resume) measures two specific costs. Batching reduced the median local read time across three pairs from 7.54 to 4.51 seconds. Compact discovery saved 1,036 UTF-8 bytes per response in a separate check with identical prompt text and fingerprint. The published 0.4.2 functional check used two fresh sessions. Neither test timed a model response or counted billed tokens. A controlled comparison of end-to-end speed, cost and task quality remains open.

## What has been measured

| Evidence | Observed result | Boundary |
|---|---|---|
| Tip-Top 0.4.2, release source `a3093ce8fbced5f1921ca9c4e33feb51a4fa2a5c` | Two fresh Codex App Server sessions recovered one disposable task through plain-text `tip-top`. Each performed its distinct authorized file write and verified a saved continuation. The existing receipt also records prompt-only selection and same-thread status recovery after compaction. | Functional, single fixture. No independent no-Bridge arm. Provider tokens, total operator wall time and comparative result quality are unknown. |
| Earlier structured observer fixture | Five native reads in 720–770 ms, median 732 ms, returning 1,540 UTF-8 bytes. One separate cold legacy-compatible MCP read took 2,687 ms and returned 1,546 bytes. | Historical local process-to-packet tests documented in [Codex integration](CODEX-INTEGRATION.md#cross-session-task-recovery). Different transports and samples. No inference and no productivity inference. |

Preserve functional qualification, recovery reliability, development productivity, result quality, and context/token efficiency as separate result categories. Recheck workflow compatibility when the client, plugin, task schema or worktree bindings change. See the [Tip-Top usage and qualification guide](TIP-TOP.md) and [runtime benchmark history](BENCHMARKS.md).

## Source-built fast resume

A Windows fixture used the same pinned Observer and the same task with two
evidence records in both arms. Reading the summary, details and final summary
required five native launches with paging and three with batching. The paired
samples were 7,621.03/4,505.79 ms, 7,424.15/4,413.05 ms and
7,540.46/4,544.69 ms. The batch and individual pages returned identical task
detail and evidence. A superseded cursor was refused. These measurements
exclude GitHub requests, client startup, inference and engineering execution.

On a separate verified state of the same fixture, compact Discover reduced
the JSON output from 1,573 to 537 UTF-8 bytes with identical prompt text and
fingerprint. Pending or invalid states preserved their diagnostics without
returning a prompt. The source change does not change the published 0.4.2
package. These are local response size and process timing results. They do
not measure model tokens or code-writing productivity.

## Reproduce the functional recovery scenario

Use an enrolled disposable ReflexCore checkout and Bridge 0.4.2. Create one scoped task with two distinct, authorized writes to fixture files. After the first write, check the exact file bytes, record the terminal outcome and save a verified continuation for the second write. Start a fresh Codex App Server session in the same checkout and use plain-text Tip-Top. Independently read the resulting files and check that the second write happened once, the first remained intact, and the saved continuation identifies the same task and revision. Record refusals and missing outcomes. This exercises the functional recovery contract. The original fixture data is private. [Install and start](TIP-TOP.md#install-and-start) · [Recovery and evidence contract](CODEX-INTEGRATION.md#cross-session-task-recovery)

## Observed recovery after a reported usage limit

On 2026-12-03, the operator reported a usage-limit interruption during the RC-AUD-019 integration. After the operator sent plain-text `tip-top`, explicit recovery through the native observer fallback returned the pending PR operation from checkpoint `architecture-stabilization-v1` v11. The resumed work verified and reused the completed Windows checks on head `eea9408fbd8e91c4a44e35b9e07e5cdec37d2716`, merged PR #72, and verified the Windows run on merged commit `5ef7b84d181e6e75500cec9b6d041dc888a49c68`. Continuation `Check` and `Discover` verified the continuation saved from checkpoint v13. The checkpoint cleared the pending operation and identified RC-AUD-021 as the next repair. [PR #72](https://github.com/triple6xseven/ReflexCore/pull/72), [PR head CI](https://github.com/triple6xseven/ReflexCore/actions/runs/47184060941), [push head CI](https://github.com/triple6xseven/ReflexCore/actions/runs/47184054042), [merged main CI](https://github.com/triple6xseven/ReflexCore/actions/runs/47186275309)

This manually recorded case covers one operator-initiated recovery without a comparison arm. The interruption cause is operator-reported. The checkpoint readback and GitHub results establish recovery and delivery order. Account attribution, quota bucket, token counts, interruption duration and Codex process continuity are unknown. Live usage tracking and comparative performance remain unqualified.

## App Server protocol and attribution audit

The Windows Codex CLI `0.173.0-alpha.4.1` generated local JSON schemas with `codex app-server generate-json-schema`. The table records the schema and source review against ReflexCore `ff0af3ee346ed9a3147719f046581f6dfb1bf3f0`. No signed-in account requests or model turns were performed for this review. `tasks/Test-ManagedEvents.ps1` passed its synthetic event correlation, exhaustion classification and counter tests. This establishes schema availability and synthetic behavior. Live authorization, event delivery, coverage and overhead remain unmeasured for this client version.

| Input | Measurement boundary |
|---|---|
| `thread/tokenUsage/updated` | Each event names a thread and turn. `last` describes the latest reported model response usage and `total` is cumulative for the thread. Capture authoritative turn totals only with a trusted baseline and terminal reading for an owned thread and a known counter lifetime. On missing or regressing counters, mark the turn total unknown. |
| `account/rateLimits/read` and `account/rateLimits/updated` | Account snapshots report usage percentages and window metadata. A notification can carry one bucket. The full read is the source for a snapshot of the returned buckets. Compare percentage points only when account continuity, bucket, window slot, duration and reset timestamp are established. Concurrent activity can contribute to the change. |
| `account/usage/read` | With no thread ID this returns account-wide activity, including optional summary and daily totals. The installed schema also accepts a thread ID for estimated usage by model and reasoning-effort group when billing data is available. The response provides no exact turn usage or turn billing. |
| Turn, item and model lifecycle | The schema includes turn start and completion, item start and completion, and model rerouting. Match thread and turn identities before projecting allowlisted enums, timings and counts. Keep requested model and observed routing separate. |
| Bridge structural events | The native observer and continuation receipts can establish recovery, verification and checkpoint boundaries. Those records alone provide no token measurement. |

Cached input is included in input tokens. Reasoning output is included in output tokens. Keep reported totals intact and count a cumulative snapshot once. Upstream App Server can replay the last persisted token snapshot to an attaching client. Treat that replay as historical. An independently started stdio server has no qualified visibility into unrelated Desktop sessions. The schema also supports per-connection suppression through `initialize.params.capabilities.optOutNotificationMethods`. Suppression at connection start still requires local checks before processing and writing measurements. [App Server documentation](https://learn.chatgpt.com/docs/app-server), [thread usage projection](https://github.com/openai/codex/blob/dfb47a5a3652e2ecfdd818178c4d9ddeec7caefa/codex-rs/app-server-protocol/src/protocol/v2/thread.rs#L2076-L2127), [account usage contract](https://github.com/openai/codex/blob/dfb47a5a3652e2ecfdd818178c4d9ddeec7caefa/codex-rs/app-server-protocol/src/protocol/v2/account.rs#L446-L466), [replay implementation](https://github.com/openai/codex/blob/dfb47a5a3652e2ecfdd818178c4d9ddeec7caefa/codex-rs/app-server/src/request_processors/token_usage_replay.rs#L24-L54)

The audited implementation reads account limits before dispatching `Resume` or `Develop`. A timeout or unsupported optional read can therefore prevent either operation. The post-turn read is conditional on a rate-limit notification. If none arrives, the record assigns a completion-time timestamp to the earlier snapshot. The current reader also stores matching token snapshots in the managed receipt, and MCP explicit refresh has no persistent usage tracking gate. Cached MCP reads take the local read path. [Usage read and refresh](https://github.com/triple6xseven/ReflexCore/blob/ff0af3ee346ed9a3147719f046581f6dfb1bf3f0/tools/Read-DevUsage.ps1#L93-L162), [managed event handler](https://github.com/triple6xseven/ReflexCore/blob/ff0af3ee346ed9a3147719f046581f6dfb1bf3f0/tools/ReflexCore-ManagedEvents.ps1#L15-L26), [MCP usage dispatch](https://github.com/triple6xseven/ReflexCore/blob/ff0af3ee346ed9a3147719f046581f6dfb1bf3f0/tools/ReflexCore-Mcp.ps1#L21-L26)

## Prospective tracking acceptance

1. Establish a single persisted opt-in shared by Studio, CLI and MCP. Missing, invalid and unreadable settings resolve to OFF. With tracking OFF, count zero optional process launches, wire requests, subscriptions, scheduled collection and new measurement records. Confirm cached history remains readable and Tip-Top recovery, cancellation and essential completion receipts still work.
2. With tracking ON, use a synthetic server to return typed snapshots before and after a matched owned turn. Persist their actual receive times. Exercise a turn with no quota notifications and one with a failed post-turn read. The first still attempts a bounded read. The second keeps the terminal receipt and leaves the post-turn snapshot unknown.
3. Disable tracking during a pending read, also with a collector in a second worktree. Verify cancellation of the optional read, rejection of late responses before persistence, and normal completion of essential work. Re-enable and verify an observation from the previous collection epoch still cannot commit. Check restart persistence and duplicate-collector rejection.
4. Replay duplicate, delayed, foreign and regressing events. Check source-scoped records, unknown values, reset behavior and sanitized exports. Measure optional process launches, network requests, CPU time, memory and disk activity in both enabled and disabled runs. Use no model generation for instrumentation qualification.

The tracking gate and the tests above are pending.

### Observational reporting

Collect only while tracking is enabled. Include the cost of retrieval, verification and checkpoint preparation in a pass's wall time. Report phase-level token use only when the measurement spans support that attribution. Preserve failed and interrupted work in the coverage count.

For an interrupted pass, record the reported interruption, recovered checkpoint, reconciliation of the pending operation and verified continuation as distinct structural transitions. Bind them to opaque pass and operation IDs, and distinguish operator-reported causes from independently observed outcomes. Keep unknown metrics unknown even when the operation has a verified terminal result.

> Observational measurements describe real development sessions but are not controlled comparisons. Task complexity, model configuration, caching, concurrent usage, and quota accounting may differ. These results do not independently establish a causal productivity or token-efficiency advantage.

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
