---
name: reflex-continue-prompt
description: Continue an active ReflexCore task and produce a freshness-bound next development prompt after final verification, or generate a prompt from an exact existing structured task checkpoint without executing more work.
---

# Continue with a verified next prompt

Use the operator's current task and exact structured task ID. Do not select among ambiguous checkpoints. Use the existing reflex-continue and reflex-validate workflows for authorized work. For a prompt-only request, recover and inspect the existing checkpoint without implementing, retrying, approving or deploying anything.

For bare continuation or a request to recover the saved plan, run `tools/DevContinuation.ps1 -Action Discover -Worktree <actual-cwd>`. Pass TaskId and Component if already established by the current operator request. Discover checks the worktree's structured task, saved arguments, manifest identity and actual prompt bytes. Use verified contents as the current plan within existing authority. For stale, missing or legacy plans reconcile the structured checkpoint and reconstruct what remains. For pending or unresolved effects inspect actual receipts and accounting before any action. Apply current operator instructions ahead of recovered text. Prompt-only mode never implements or executes a recovered plan.

Keep disk and live identities separate in the next prompt. Developer `binding.mcp_source_state=matching_loaded_source` (also in the full preflight) covers only three startup C# source inputs; the plugin cache, installed executable hashes and prompt Check do not attest the running Studio, runtime or loaded Codex skill. Absent source state remains unknown on older servers; omitted detailed hashes and cache evidence stay unknown even on a compact match. Record stale or unknown source as a blocker for MCP-dependent actions, with manual operator reconnection and fresh `tools/list` as the next qualification step. The native observer fallback can recover read-only task facts without qualifying a live MCP. Prompt-only mode never reconnects, installs, deploys, changes permissions or replays work.

Keep short engineering conclusions in the existing task checkpoints. Record the intended and observed results, supporting evidence, uncertainties, decision, next action, pending operations and remaining authorization. Avoid private logs, conversation transcripts and user content.

After implementation, tests, integration and deployment attempts have reached their final observable boundary:

1. Recover the exact structured checkpoint with Intelligence Bridge. Use the existing native observer fallback if MCP recovery fails. Save any newly verified facts in that checkpoint before generating.
2. Run the checked-in tools/DevContinuation.ps1 with Action Snapshot, exact TaskId, Component and Worktree. Pass relevant PullRequests and allowlisted private EvidenceFiles relative to the ReflexCore evidence directory. Independently inspect actual operation receipts, installed components and cumulative charges. Treat missing evidence, unverifiable CI and unknown ledger rows as unresolved.
3. Use your current model to write one standalone next prompt in a private staging file. Include source and installed identities, recorded evidence, relevant code paths, observable outcomes, remaining bottleneck, next objective, measurable acceptance and qualified integration boundaries. Preserve claims as historical when current applicability is not verified. Specify the requested communication language.
4. Save using Action Save, the same arguments, ExpectedFingerprint from step 2 and PromptFile. If the context has changed, recover it before generating again. Run Action Check with the same arguments before presenting or reusing the resulting private NEXT-DEVELOPMENT-PROMPT.md.
5. Present the complete checked prompt and the precise limitations of the verified sources. Never enlarge experiment allocations or treat numeric ledger capacity as authorization. Execute the resulting task only when explicitly authorized by the operator.

Use the built-in Codex skill mechanism. This workflow does not start a second model session, execute a generated prompt, register a tool or change an MCP protocol.
