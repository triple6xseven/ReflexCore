# Architecture and logic follow-up

**Historical source review.** For current priorities, resolved items and separate compatibility checks, see [current triage](TECHNICAL-AUDIT.md#current-triage).

Source baseline: `26164b105e67cdb84f730685e95a4d6ec75c6221`. The first audit counted 17 findings inside its reviewed scope. This pass followed concrete cross-component calls from input through approval, execution, evidence, and recovery. It adds 16 source-backed findings to the [defect register](FINDINGS.json). One queue projection result was also checked in a Windows fixture. The [coverage history](TECHNICAL-AUDIT.md) identifies the source revision of each inventory.

## What the original review found

| Workflow | Trace and failure mode | Findings |
|---|---|---|
| Approved file work | Studio or MCP submits a private request, the tray claims it, the worker verifies an effect, and the queue publishes a terminal receipt. Composition binds its approval to review bytes. Ordinary handoff has a different consent boundary, closes its verified staging handle before publication by path, and the UI later matches report detail using aggregate counts. The rename repair in PR #66 protects a different worker. | RC-AUD-018, 020, 022, 023 |
| Queue state across restarts and installations | The tray is unique per Windows session but reads one installation root. Studio uses mutex existence as readiness for its own root. MCP locates exact IDs through a bounded UI projection. A durable running receipt can be replaced during interruption recovery, and a late-completing old task can be pruned according to submission order. These issues have separate corrections even though they share a lifecycle boundary. | RC-AUD-019, 021, 024, 025 |
| Observation, reasoning and action | Current World State proposals preserve runtime-owned witness identity, generation, sequence and expiry. They are diagnostic. Legacy Shared Control is an actual separate UI entry point. Its input gate checks the active executable name without binding an observed window generation or an owned session. The repair in this pass hardens both legacy provider routes. It establishes no new dispatch authority. | RC-AUD-016, 033 |
| Shared compute | Focused no longer waits for a provider under the deterministic Flow lock. A [Windows ownership check](../NEURAL-MANAGED-EXECUTION.md#interrupted-model-loads) covered Stop across two installations using one profile. The legacy text test shares provider admission. Unconfirmed completions still block the shared slot. | RC-AUD-026, 027, 032 |
| Result attribution and resource limits | Goal separately fingerprints, executes, and reopens a Flow. Only a pinned snapshot carried through execution can tie those observations together. UIA bounds popped nodes but can enumerate a wide sibling group before enforcing that budget. Guarded and ordinary manifest loaders have different bounds. | RC-AUD-028, 029, 031 |
| Neural evaluation | The current verifier consumes ledger-bound results. The only inspected producer of those exact receipt rows in main is the test fixture. Current evaluation tests establish validation, with trusted dataset generation and fitted-candidate execution still separate milestones. | RC-AUD-030 |

For RC-AUD-021, the disposable Windows fixture created 101 inert pending manifests. The projection returned 100 rows and omitted the newest ID, even though a direct store cancellation accepted that exact ID. No worker ran. The connection to MCP is a source trace; the fixture did not run through MCP itself.

The subsequent RC-AUD-021 repair exercises this boundary through the actual MCP stdio launcher. Its inert panel keeps the Studio projection cap while reading the 101st task, verifying exact cancellation and consuming its retained terminal receipt. Contention, malformed records and ambiguous entries yield unavailable without a cancellation marker. The [queue and MCP contracts](../MCP.md#use) record the limits.

RC-AUD-020 originally identified a gap between the reviewed Handoff request and the claimed worker input. The [current approval path](../QUEUE.md#review-a-request) binds the reviewed task and exact payload. See the [qualified queue changes](TECHNICAL-AUDIT.md#resolved-in-the-current-scope) for 020, 022 and 023.

## Original recommendations

1. Use one witnessed file identity through handoff publication and independent readback. Define the distinction between an approved request, a claimed execution, a published effect and a verified receipt. Qualify interrupted and unverified effects without replay. Reuse the composition and rename patterns.
2. Verify supervisor root and ownership before reporting readiness or sending a command. Keep exact-ID queries separate from view pagination. Test startup mismatch and late approval with small disposable inputs.
3. Before any Shared Control input, bind the observation and dispatch to the same owned window generation and eligible local session. Test distinct harmless windows. Keep the provider repair and the AMXX controller's independent ownership.
4. Align model mutation locks with the scope of the existing provider. Compare contested and uncontested paths on a bounded synthetic endpoint. Preserve unresolved-provider reservations until there is independent terminal evidence.
5. Bind experience to the exact executed manifest and enforce the real traversal budget before queueing work. Extend tests from parser acceptance to independent receipt, expiry and recovery checks.

This pass inspected the baseline code paths in `src/handoff.rs`, `src/local_files.rs`, `src/agent.rs`, `src/flow.rs`, `src/uia_actions.rs`, `src/skill_registry`, `src/world/tracking/reconcile/planning`, `src/neural_runtime`, the Studio/tray/queue and MCP launcher code, and the legacy provider/lab paths listed in the register. Dynamic reproduction of the other new findings, a full stored-data migration audit, and file-by-file review of remaining source remain open. No game, model or external-input scenario was run for these findings.
