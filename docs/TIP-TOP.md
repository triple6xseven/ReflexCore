# Intelligence Bridge and Tip-Top

**New PC** · In Studio builds with **MCP settings → Connect Codex…**, select **Set up a development workspace**. [Connect the included plugin and open the project](CODEX-INTEGRATION.md#connect-from-studio). This downloads the public code at the matching revision. Private checkpoints stay on the original PC.

### Older developer download

**[Download Intelligence Bridge 0.4.2 for Codex](https://github.com/triple6xseven/ReflexCore/releases/download/reflexcore-plugin-v0.4.2/Reflex-Intelligence-Bridge-0.4.2.zip)** · [SHA-256](https://github.com/triple6xseven/ReflexCore/releases/download/reflexcore-plugin-v0.4.2/SHA256SUMS.txt) · [All add-ons](WINDOWS-DOWNLOADS.md#add-ons)

**For developers.** Extract the ZIP, then [install the plugin](#install-and-start) from its local marketplace. You need a Windows development checkout and its observer to resume a task. [Release notes](https://github.com/triple6xseven/ReflexCore/releases/tag/reflexcore-plugin-v0.4.2)

Tip-Top is the recommended entry point for ReflexCore development in Codex. It recovers one active or blocked structured task in the current enrolled worktree, reads its verified continuation, and prepares the next continuation after the authorized pass.

[Benchmark status and protocol](INTELLIGENCE-BRIDGE-BENCHMARKS.md) documents the functional evidence and the planned controlled productivity comparison.

## Continuing work across Codex sessions

After more than two weeks of hands-on use, the ReflexCore operator reports faster first useful responses, less context spent reconstructing earlier decisions and better continuity with the original goal. The operator also reports successful resumptions after switching Codex accounts on the same development PC. This is one person's experience. No account identifiers were collected for this report.

The durable reference is the verified local task and its evidence. For example, after a pull request merges, a continuation can identify the exact revision and the next outstanding check. That gives the next session a concrete place to start. Account changes do not transfer chat history, credentials, permissions or checkpoints to another computer.

To check continuity in a fresh session, open the same enrolled worktree and run `tip-top status`. Compare the recovered task, revision, unresolved work and next step with the last verified handoff. If they match, use `tip-top` to continue or `tip-top +` to add new instructions. If the checkpoint is stale or points to a different task, reconcile it first.

See the [field report and measured recovery costs](INTELLIGENCE-BRIDGE-BENCHMARKS.md#field-report) for what the timing and size measurements cover.

## Install and start

If you connected through Studio, skip the manual installation steps below. Open the development folder in a fresh Codex chat and start a task. Tip-Top can resume after the first checkpoint exists.

1. Use a Windows ReflexCore development checkout with Git, Windows PowerShell 5.1, and the scoped native observer. Build or refresh the observer with `tools/Invoke-DevObserver.ps1 -Action Install` from the reviewed checkout. Use [the enrollment instructions](CODEX-INTEGRATION.md#active-worktree-preflight) for linked worktrees and the existing MCP integration.
2. Register the checkout's repository-local marketplace in a [Codex client with plugin support](https://developers.openai.com/plugins/build/plugins). The manifest is `.agents/plugins/marketplace.json`. Find and install **ReflexCore** from that marketplace. A fresh Codex session loads the installed plugin and the project's instructions.
3. Open an enrolled worktree and describe the initial engineering task. Use its structured checkpoint and save a verified continuation. In a fresh session in the same worktree, type `tip-top`.

| Operator message | Behavior |
| --- | --- |
| `tip-top` | Continue one authorized engineering pass. |
| `tip-top +` followed by instructions | Continue with the new instructions applied to the current plan. |
| `tip-top status` | Inspect progress, receipts, and blockers without executing work. |
| `tip-top prompt` | Retrieve or prepare the next prompt without executing it. |

Use the client's explicit skill picker when available. `reflex-continue-prompt` remains the canonical workflow. The alias uses the same Snapshot, Save, and Check implementation. Its Discover action opens one exact manifest in the current Git worktree metadata, restores its validation arguments, and returns verified bytes only after checking the current checkpoint, Git identities, evidence and prompt digest. Ambiguous tasks need an exact selection. An older manifest needs one fresh handoff before it can be recovered automatically. Reconcile pending receipts before dispatch.

## When a checkpoint is ready

In the current source, `Save`, `Check` and `Discover` apply the same readiness rules. Save can retain a diagnostic draft. Only verified discovery returns the prompt. A verified checkpoint still needs an authorized task.

| Result | Next step |
|---|---|
| `evidence_unavailable` | Locate the required record or file and verify its identity. |
| `pending_reconciliation` | Check the interrupted action's actual effect before updating its receipt. |
| `inactive_task` | Keep the record for reference. Do not restart completed work. |
| `stale`, `invalid_manifest`, `legacy_manifest` | Recover current evidence and generate a fresh handoff. |

Check uses the caller's exact component, PRs, evidence paths and offline flag. Discovery restores omitted arguments from the validated manifest. An explicitly supplied PR list, evidence list or offline flag must match; otherwise discovery returns stale before collecting remote or file evidence. A helper upgrade changes its fingerprint. Reconcile existing work before saving again. An older enrolled helper keeps its original behavior until updated.

## Fast resume after a verified save

For a matching worktree, use the saved prompt as the first working context of
the next authorized pass. Treat the latest operator message as steering.
Inspect only source and receipts needed for the next operation. If the
checkpoint is stale, blocked or unresolved, recover the exact missing
evidence before acting. An ordinary request can start from its latest
message and affected entry point, using a checkpoint when it actually
continues the same enrolled task.

When a checkpoint names CI, both full and compact discovery retain its exact run, attempt, outcome and evidence source. A remote observation is accepted only for the matching repository, commit, run and attempt. Offline discovery can read an existing exact local receipt, but does not refresh it; an absent or conflicting observation remains unknown. A verified prompt is a fresh handoff, not proof that CI passed. Reconcile unresolved CI before acting on it.

A compatible source-built Observer returns the exact task detail and its
bounded evidence in one snapshot-checked call. An older enrolled Observer
continues using the existing detail pages. The helper still checks private
evidence hashes, Git and remote identity, the installation and prompt bytes.
Use `DevContinuation.ps1 -Action Discover -Compact` for the working prompt
and its identity. An unresolved discovery retains its normal diagnostic
fields. This measures a smaller tool response and fewer local calls.
Provider tokens, code-writing speed and end-to-end productivity need a
separate matched client comparison.

## Platform and privacy

The skills are instructions. The Windows observer, PowerShell tools, repository enrollment, Git identities and existing ReflexCore MCP connection provide the engineering integration. The desktop application is optional for checkpoint-only use. Application release checks and Studio verification still require the appropriate application components. The ReflexCore MCP guard enrolls linked worktrees of its own repository. An unrelated repository is outside that integration, even if the native checkpoint tool can use its own isolated Git metadata. This is a ReflexCore developer package.

Checkpoints and continuation files live in private Git metadata. Keep prompt and receipt data out of commits, downloads and logs. A saved prompt does not authorize an experiment, retry, merge or deployment. Current operator authority, resource limits and unsatisfied permission gates still apply.

To update, switch the reviewed launcher to the documented release, refresh the observer when needed, and update the ReflexCore plugin from the same marketplace. Start a fresh session. To remove the plugin, uninstall it in the client. Remove the single ReflexCore MCP entry only if retiring the integration. Preserve private Git metadata and installation backups when you want to resume or roll back later.
## Deployment continuations

Carry the single canonical Windows installation and protected-main delivery policy through every checkpoint. Record the PR, exact head and merged-main CI, installed revisions and current public release separately. Promptly back up, deploy and verify each qualified runtime or user-facing change. Record both desktop launcher identities, live Studio and runtime, tray ownership, MCP connection, compatible game integration and the verified private rollback. Restore and verify the previous installation when delivery fails. Keep pending installation or cleanup effects open until readback. Documentation-only changes need no local deployment.

Public package builds and releases require an explicit operator request. See [Windows deployment](WINDOWS-DOWNLOADS.md#single-active-installation-on-windows).
