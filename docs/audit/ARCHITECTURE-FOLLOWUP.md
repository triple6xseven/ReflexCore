# Architecture and logic follow-up

Use the [current triage](TECHNICAL-AUDIT.md#current-triage) to see outstanding work. The [register](FINDINGS.json) keeps the original failures and their evidence. Finding numbers below refer to that register.

## What a successful check means

| Boundary | Evidence and remaining limit | Findings |
|---|---|---|
| File work | [Queue review](../QUEUE.md#review-a-request) binds the approved task and payload. The worker publishes through a pinned file handle. Independent checks cover both file identity and report bytes. An approval alone proves neither publication nor a verified result. | 018, 020, 022, 023 |
| Runtime and queue | A live supervisor must match its installation and process lifetime. [Exact MCP lookup](../MCP.md#use) is independent of the history page. [Interrupted outputs](../QUEUE.md#review-an-interrupted-composition) have their own readback. Terminal history uses completion order. | 019, 021, 024, 025 |
| Observation and control | World State proposals remain diagnostic. The [practice gate](../STUDIO.md#shared-control-in-private-practice) checks an authorized, current player and window. Inert window tests prove refusal on identity changes. They do not prove live play. | 016, 033 |
| Shared compute | Focused can wait for a provider without holding the deterministic Flow lock. [Provider admission](../NEURAL-MANAGED-EXECUTION.md#interrupted-model-loads) is shared across installation roots in the same profile. An interrupted request with no trustworthy completion can still block admission. | 026, 027, 032 |
| Skill reuse | [Goal execution](../COGNITIVE-RUNTIME.md#what-the-goal-agent-runs) and route history share the prepared Flow within a run. Traversal budgets cover scheduled elements. An incomplete scan cannot establish a unique action target. | 028, 029, 031 |
| Evaluation | The verifier consumes ledger-bound results. The reviewed producer of those rows is a test fixture. A trusted dataset, candidate training and independent evaluation require separate evidence and authorization. | 030 |

### Why the launcher matters

The original Windows check created 101 inert requests. A 100-row view missed one request even though the store could address it. The [stdio regression](../../tasks/Test-Handoff.ps1) now looks up that ID directly and checks contention, cancellation and terminal status. It launches no worker for these requests.

A deployment check exposed a second way to see the same symptom. A separate developer launcher still loaded older queue and MCP readers. The same 101-request check failed with that launcher and passed with the canonical readers. After updating the readers, a fresh connection through the separate launcher passed too. Verify the reader files and a new process whenever the launcher and runtime live in different directories. A successful handshake alone does not establish exact lookup.

## What the original review found

The first review recorded 17 observations. A follow-up at `26164b105e67cdb84f730685e95a4d6ec75c6221` traced consent, ownership, dispatch, publication and readback across components and added 16 findings. The [coverage history](TECHNICAL-AUDIT.md#frozen-baseline-and-coverage) identifies the original inventory. The recommendations below preserve that review's scope.

## Original recommendations

1. Use one witnessed file identity through handoff publication and independent readback. Define the distinction between an approved request, a claimed execution, a published effect and a verified receipt. Qualify interrupted and unverified effects without replay. Reuse the composition and rename patterns.
2. Verify supervisor root and ownership before reporting readiness or sending a command. Keep exact-ID queries separate from view pagination. Test startup mismatch and late approval with small disposable inputs.
3. Before any Shared Control input, bind the observation and dispatch to the same owned window generation and eligible local session. Test distinct harmless windows. Keep the provider repair and the AMXX controller's independent ownership.
4. Align model mutation locks with the scope of the existing provider. Compare contested and uncontested paths on a bounded synthetic endpoint. Preserve unresolved-provider reservations until there is independent terminal evidence.
5. Bind experience to the exact executed manifest and enforce the real traversal budget before queueing work. Extend tests from parser acceptance to independent receipt, expiry and recovery checks.

The original follow-up was a source review with a Windows queue fixture. It did not cover all persisted data migrations, live games or real model performance. The table above summarizes subsequent checks.
