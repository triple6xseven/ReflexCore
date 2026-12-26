# Codex Intelligence Bridge

## Connect from Studio

Windows Build 34 includes the 0.7.0 skills and the matching MCP server. Use **MCP settings → Connect Codex…** to install them. Use the [separate ZIP](#manual-plugin-download) only for manual setup. Installing both registers the same marketplace from two different folders.

1. Install [Codex for Windows](https://developers.openai.com/codex/app/) and open it once. In Studio, open **MCP settings → Connect Codex…**.
2. To use the desktop tools, select **Connect**. The button says **Connect and enable MCP** when Studio has MCP switched off. Window access and button presses still require a separate grant.
3. To develop ReflexCore, install [Git for Windows](https://gitforwindows.org/), select **Set up a development workspace** and connect. Studio clones the exact public release into `%USERPROFILE%\source\ReflexCore-<revision>`, creates a `dev/desktop-<revision>` branch and checks the packaged observer. Keep the dialog open until it shows the workspace path. Choose **Open in Codex**. Start a fresh chat and ask for `get_connection_evidence` and the current branch.

To verify the connection, ask Codex for `get_development_context` with `preflight=yes`. Check the workspace branch and commit, `plugin_state=matching_cache` and `mcp_source_state=matching_loaded_source`. A standalone installation has no Git HEAD of its own. Use `get_connection_evidence` to read Studio’s declared source revision. The workspace can advance independently after you pull changes.

The desktop connection uses the installed queue. The workspace supplies Git history for [Tip-Top](TIP-TOP.md). The release includes the reader, so the first connection needs no Rust build. Building changes still needs the project's Windows toolchain. Pull later changes through Git in the working folder.

A fresh checkout has no private sessions. Push your work before changing PCs. Your Codex sign-in, model weights, user history, lab enrollment and approval settings stay local. The [Strategy Games field lab](PROJECT-ORACLE.md#strategy-games) works with the included calibration sample.

### Verify or recover

| What Studio shows | Next step |
|---|---|
| Registered in Codex. MCP is off in Studio. | Reopen **Connect Codex…**, choose **Enable MCP**, then start a new chat. |
| An existing ReflexCore registration or customized skill needs review. | Check where `reflexcore-local` came from in Codex. A manual install or a previous Studio folder can use the same name. Keep the existing setup if it works. Studio preserves the original files and stops before changing the registration. |
| Connected, but **Open in Codex** is missing | Select **Set up a development workspace** and choose **Set up workspace**. A tools-only connection has no checkout. |

- In source after Build 34, Studio limits plugin discovery to `reflexcore-local` so unrelated marketplaces do not delay setup. A deliberately disabled plugin stays disabled. Enable it in Codex before reconnecting.
- The CLI checks the plugin files and server settings before applying changes. A repeat with the same configuration preserves edits. A conflicting provider or customized skill needs manual review.
- A previous Codex configuration is saved as `config.before-reflexcore-<id>.toml` in your Codex home. Keep it private. To roll back, close Codex and compare the backup with the current configuration so you can keep unrelated edits.
- For a reproducible installation check, run the following in a fresh Windows PowerShell process. It creates a disposable profile and a copy of the required files. Pass a new scratch folder outside the installation. Add `-WithSource` to check GitHub checkout, queue identity, developer recovery and rejection of an unrelated folder.

```powershell
.\tasks\Test-CodexSetup.ps1 -Root $PWD -Scratch "$env:LOCALAPPDATA\ReflexCore\testing\codex-first-start"
```

## Manual plugin download

**[Download the Bridge 0.7.0 developer ZIP](https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-beta.1-windows.34/Reflex-Intelligence-Bridge-0.7.0.zip)** · [SHA-256](https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-beta.1-windows.34/SHA256SUMS.txt) · [All add-ons](WINDOWS-DOWNLOADS.md#add-ons)

[Install Tip-Top and resume a task](TIP-TOP.md#install-and-start). The commands below document developer workflows, including the earlier v0.3 checkpoint protocol.

[Intelligence Bridge benchmarks](INTELLIGENCE-BRIDGE-BENCHMARKS.md) separates historical functional and transport measurements from the prospective controlled productivity study.

## Use on Windows

The [Bridge plugin 0.7.0](../plugins/reflexcore/skills/reflex-desktop/SKILL.md) includes [shared buttons](MCP.md#control-one-window) and [one-time preview metadata](MCP.md#check-a-displayed-oracle-frame). It requires a matching Studio and a fresh developer MCP process. The ZIP contains the skills. Studio supplies the executable tools and the native observer.

From the selected worktree root, run the following commands with a session identifier unique to the task. Use `bridge` or `mcp` as the component.

```powershell
.\tools\Measure-DevBuild.ps1 -Action Build
.\target\release\reflexcore.exe dev-context record session-1 bridge mutation-started
.\target\release\reflexcore.exe dev-context status session-1 bridge
.\tools\Measure-DevBuild.ps1 -Action Check
```

The checkpoint survives an interrupted process. A changed revision means inspect the selected component again. A matching revision means only that the observed inputs match. Every recorded operation has an unknown effect until an independent verifier supplies evidence. Checkpoints convey no authority. The operator's task and the current instructions still govern continuation.

## Scope, performance and privacy

Each observation samples HEAD, branch, scoped index entries, bytes of the explicit component inputs, root AGENTS.md, Cargo metadata and the roadmap twice. It rejects disagreement and redirected inputs. These are scoped fingerprints, not repository-wide snapshots. Unknown dependencies, nested instructions, changes reverted between samples, and arbitrary files outside the listed scope need separate inspection. SQLite transactions keep at most 256 session/component rows in the worktree-specific Git directory. Scope, event enums, revision hashes and hashed identifiers are stored. File contents, commands and conversation history are excluded. Missing files and absent checkpoints are distinct states. A corrupt database yields an error. Dormant mode has no worker, hook, model request or polling.

Release provenance is opt-in via the build wrapper. It records the default local locked release binary, compiler identity, worktree, HEAD and a fingerprint of the enumerated Cargo and Rust inputs before and after the build. It does not attest the OS, external toolchain installation, transitive native build inputs or already running processes. In a development checkout list_skills requires matching build provenance and holds the executable open against replacement through registry execution. Missing or stale evidence returns a compact rebuild instruction. Source-free installations retain their previous catalog semantics. Start the existing MCP launcher with -DeveloperTools to expose the optional read-only get_validation_evidence tool. No additional server registration is needed. One local status sample measured 424 ms and 252 UTF-8 payload bytes before the newline. No subscription or productivity estimate follows from this sample.

## Installed capability matrix

- CLI 0.171.0-alpha.13.2 on Windows reported stable hooks and plugins enabled. Project hook invocation still requires operator trust. The fixture used real PowerShell and native checkpoint code with a synthetic lifecycle payload. Automatic invocation by the desktop client is unqualified.
- Generated App Server schemas contain thread/resume, excludeTurns, account/rateLimits/read, thread/tokenUsage/updated, usageLimitExceeded and turn/plan/updated. The CLI exposes stdio, daemon and proxy commands. The explicit tools/Read-DevUsage.ps1 probe opened an owned stdio connection, initialized, read official account limit windows, and closed. The local acceptance returned two windows with durations and reset timestamps. No model thread or turn was created. Desktop event visibility, continuous notifications and forecasts remain unqualified.
- The SDK can initiate separate programmatic sessions. This checkpoint uses no SDK, model turn, credentials or global registration. Existing plugin release and lab skills remain available through their previous installation.

Official references: [App Server](https://developers.openai.com/codex/app-server), [hooks](https://developers.openai.com/codex/hooks), [SDK](https://developers.openai.com/codex/sdk), [plugins](https://developers.openai.com/plugins/build/plugins), [Codex source](https://github.com/openai/codex).

## Recovery and project hook setup

Start from the worktree root. Inspect the proposed configuration, then explicitly install the project hooks and pinned observer. Existing custom hooks are preserved; inspect and merge them manually. Remove only this installation with the Remove action. Review the project's hook commands in Codex before use. Hooks are disabled until trusted where the client requires trust.

```powershell
.\tools\Set-DevHooks.ps1 -Action Inspect
.\tools\Set-DevHooks.ps1 -Action Install
.\tools\Invoke-DevObserver.ps1 -ObserverArgs @('declare',$env:CODEX_THREAD_ID,'bridge','Qualify interrupted development','Inspect the edited entry point')
.\tools\Invoke-DevObserver.ps1 -ObserverArgs @('resume',$env:CODEX_THREAD_ID,'bridge')
.\tools\Set-DevHooks.ps1 -Action Remove
```

Use the actual session ID delivered by hooks. When the CLI environment does not provide it, supply the known session identifier explicitly. Declare only non-sensitive objectives and next steps. The observer records intentions verbatim within a byte limit. Raw hook commands and tool results are discarded. Returning from a tool only records a return. Recent events and unresolved operation classes are observations with unknown effects. When a tool_use_id is delivered, the observer hashes it and correlates returns to starts. Overlapping operations without IDs remain class-level observations. The history retains up to 1024 events across a worktree. Migration preserves previous checkpoints; old declarations without a path baseline return an unknown change list.

The separate native observer is built from the shared context module, probed for protocol v2 and pinned by SHA-256 in the worktree Git directory. The local pointer is replaced atomically. It runs even if target/release/reflexcore.exe is removed during a build. Local file ownership is the trust boundary. This does not protect against a malicious process with the same user's privileges. Refresh the observer explicitly after editing its source. Removing hooks leaves private history available.

Enable DeveloperTools on the existing MCP launcher to discover get_development_context, get_checkpoint, get_validation_evidence and get_usage_status. The first two return a scoped, bounded packet. get_development_context additionally checks current release provenance. The default component is bridge; request mcp for MCP-specific tasks. Automatic selection requires exactly one declared session in that component. Evidence without a matching independent verifier is unknown. Declare a new next step when the objective changes. Source freshness covers listed inputs and their ancestor AGENTS.md files. A change outside the known dependency boundary needs independent inspection.

### Identify the connected MCP source

At a development boundary, request `get_development_context` with `preflight=yes` on the existing registered connection. Current source provides these separate observations in `binding.preflight`:

- `mcp_implementation` is the startup SHA-256 of `ReflexCore-Mcp.cs`. `mcp_source_set` is the SHA-256 fingerprint of the fixed ordered hashes of the four C# compilation inputs in this order, `ReflexCore-Queue.cs`, `ReflexCore-Mcp.cs`, `ReflexCore-McpLab.cs` and `ReflexCore-OracleObservationProtocol.cs`.
- `mcp_source_state=matching_loaded_source` means those four current source files match the recorded startup compile inputs. `stale_or_unavailable` means that comparison failed or could not be established. This is a bounded source observation, not a hash of CLR memory, an attestation of the current PowerShell launcher or DevGuard scripts, or evidence of the running Studio, runtime or worker version.
- `plugin_version` is the expected source manifest version. `plugin_state=matching_cache` verifies the manifest and exact skill set on disk; `stale_or_unavailable` does not. Neither establishes the plugin contents or skills loaded by this Codex session.

For explicit preflight, compact `binding.mcp_source_state` repeats the source comparison even when packet trimming omits the detailed preflight. If both source-state fields are absent, or present but disagree, the loaded source is unknown. An older server may provide only an on-disk `mcp_implementation` hash; do not reinterpret it as startup identity. Omitted hashes and cache observations stay unknown; a compact match alone cannot supply them or identify a loaded Codex skill. A matching build, Git revision, continuation prompt or plugin cache cannot replace this observation. For scoped validation, `build` describes the selected worktree while `runtime_build` independently describes the configured runtime on disk; sharing launcher/root paths does not make these interchangeable. For stale or unknown source state, report the limitation and ask the operator to reconnect the matching MCP in a fresh Codex session. Discover the actual tools with a fresh `tools/list` on that connection and reconcile the intended runtime and any pending receipts before relying on newer contracts. A native observer may still recover a read-only checkpoint; it cannot qualify an MCP effect. Do not reconnect automatically, install or deploy software, change permissions, or replay a pending request to resolve this state.

The built-in [connection evidence tool](MCP.md#connection-evidence-development-source) also provides a compact read-only check on a freshly discovered standard or developer MCP connection: call `get_connection_evidence {}` once for a new source request or an explicit operator-directed reconnect. Its `packet` with schema `reflexcore.connection.evidence.v1` separates the ephemeral `connection_instance`, launcher `mcp_source_state`, configured `runtime_composition`, declared `runtime_revision` and `runtime_revision_state`, and the boolean `developer_tools` mode. It is not a replacement for full developer preflight, installed-product verification or independent task receipts.

Only `matching_loaded_source` establishes the bounded startup-to-disk source comparison. A strictly validated declared runtime revision remains a declaration; check the intended installation and actual runtime separately. Old or missing discovery, stale/unknown evidence or an unverified runtime blocks a new source workflow. A new server-instance marker does not authenticate a Codex session, identify running Studio, renew its permission or establish continuity of the private request ledger. Reconcile exact known receipts on the verified same runtime; do not infer an effect from connection evidence, poll, replay a request, regrant, reconnect automatically, or switch to arbitrary actions. The operator controls reconnection and local authorization.

## Earlier Windows fixture measurements

The deterministic acceptance script tasks/Test-DevResume.ps1 uses a real MCP process and an isolated Git repository with no main executable. It declares a task, changes source, observes a test start, omits its completion, and retrieves the declared next step from a fresh client. Two warm-host / cold-server observations took 1595 and 1627 ms; packet sizes differed across revisions. These figures include PowerShell startup and C# compilation. After adding current release provenance, a cold MCP call took 1580 ms and the packet was 894 bytes, with zero model requests by the bridge. The fixture also covers disabled MCP, a foreign observer pointer and ambiguous sessions.

Run "tools/Measure-DevBuild.ps1 -Action VerifyRecovery" after an explicit release build to execute the two-worktree fixture. Both developer evidence and recovery tools expose worktree_recovery_test. It is verified only for a matching build and verifier. Missing, malformed or interrupted evidence is unknown. Changes to the source or verifier invalidate the receipt. Reading evidence never starts the fixture.

## Desktop hook delivery qualification

The live thread reported a different cwd from the linked acceptance checkout. Inspection of the default profile found an exact trusted-project entry for the Desktop project and none for the acceptance directory or the main checkout. Only the acceptance directory had project hooks. A separate managed server returned empty hook lists for both requested cwds; its thread-specific hook query could not access the loaded Desktop thread. On this installation the local daemon proxy was unavailable. There were zero observed lifecycle events after one edit and one shell command. Missing delivery, trust refusal and matcher omission cannot be distinguished by the absence of a handler log alone.

After installing the current observer, inspect the disposable configuration using Set-DevHooks.ps1 -Action Inspect -Diagnostic. In a fresh disposable project, -Action Install -Diagnostic creates the configuration. Preserve any existing configuration before an explicit replacement. Open the acceptance folder as its own Desktop project and review the exact commands in Settings > Hooks. A changed executable path, command or script may require another approval. Inspect or remove using the same mode. No global trust edit is needed. A plugin-bundled hook also requires operator review. A managed App Server can observe its own client connection; neither approach supplies retrospective evidence for the Desktop turn.

The interrupt command directly invokes the installed hash-named native observer through cmd.exe. It performs no Git operation, source fingerprint, model call, PowerShell startup or runtime build. It records a bounded session-keyed arrival in the private worktree SQLite journal. Explicit recovery reads the latest twelve arrivals for the requested session. An arrival cannot establish a completed operation. Diagnostic mode routes all five lifecycle handlers through this path and retains at most 128 sanitized diagnostic rows. Handler duration ends after the event transaction and before storing telemetry. If startup or storage fails, the process exits nonzero; inspect the client hook result. Match and trust decisions occur in the client before invocation.

For local inspection, query the diagnostic table of reflex-hook-arrivals.sqlite under the worktree-specific Git directory. Its columns are event, at_ms, tool, has_session, matched, reason and elapsed_us. The readiness check uses hook-protocol and writes no event. Seven local command-launch probes measured median 34.0 ms and maximum 66.1 ms. These measurements exclude payload handling and disk writes. Live interrupt latency and Desktop delivery remain unverified. See the [official hook lookup and trust rules](https://developers.openai.com/codex/hooks).

## Managed App Server and pending CI

See the [protocol and attribution audit](INTELLIGENCE-BRIDGE-BENCHMARKS.md#app-server-protocol-and-attribution-audit) for the installed CLI schema evidence, the original attribution defect and Windows fixture results.

Run `tools/Read-DevUsage.ps1 -Action Qualify` to check a managed connection. It creates and reads one ephemeral thread and checks the start notification. `Resume` requires an explicit thread ID in the same worktree. Neither operation requests account limits or runs a model turn.

Before ending work that triggered CI, use the installed observer with pending-ci, session ID, component, commit SHA, and GitHub run ID. Use unknown until a run ID is available. Recovery returns the last recorded CI operation for this session and component with an unknown outcome. Inspect the exact run when resuming. This avoids waiting in the current Codex turn. Observer installations must be refreshed from this revision before using the new checkpoint schema.

## Installed integration and adaptive responses

Plugin 0.3.1 is installed with all five skills. A subsequent Codex session exposed reflex-continue, reflex-resume, and reflex-validate as available skills. This development task loaded reflex-continue. Automatic selection in the Desktop interface is unverified.

The existing reflexcore registration can use -RuntimeRoot to keep the deployed queue, enable flag, project mappings and approvals in the runtime installation. The launcher worktree owns the developer observer, source fingerprint and build provenance. Before migration, save the current Codex configuration. Roll back by restoring the previous reflexcore entry from that backup. Keep only one registration and opt into developer tools with -DeveloperTools.

For a guarded MCP read, the wrapper runs from the registered launcher. The approved target supplies an exact Git directory, branch and observer pin. Both pins must agree and the observer binary must match its digest. Enroll only trusted checkouts. An [isolated Windows exchange](../tasks/Test-DevGuard.ps1) used a target with no tools directory and rejected a different branch and repository.

A fresh managed Codex App Server used the migrated registration through mcpServer/tool/call. The recovery packet identified the declared next step and the edit to docs/MCP.md. The previous context revision returned an unchanged acknowledgement after source and build evidence were reconciled. A changed revision returns the current recovery packet. Use a known revision only with context held by the current task. Clear it after a thread change, compaction or uncertain delivery.

**Usage tracking starts off.** In a source build, open **Studio → MCP settings → Record Codex usage for managed tasks**. The updated Bridge reads this setting across worktrees. Update the Bridge scripts too if they run from an older checkout. The preference has no effect on a legacy reader.

The [Studio reset note](STUDIO.md#keep-a-codex-reset-note) has a separate, manual direct reading option. Its [reader](../ui/CodexResetReader.cs) uses a single [Codex App Server](https://developers.openai.com/codex/app-server/) usage read for the note. It never enables managed-task tracking, starts a turn, requests a profile or writes to the Bridge usage cache.

- `get_usage_status` and the CLI default to the local snapshot. A recent snapshot is at most two minutes old. Its account identity remains unverified. New snapshots label each valid window with its source `slot` (`primary` or `secondary`) inside its limit bucket. Old snapshots without a recognized slot report `null`; do not infer it from position, duration or percentage. Older records with unreliable timestamps are marked historical.
- With tracking on, request `get_usage_status(refresh="yes")` or `tools/Read-DevUsage.ps1 -Action Usage` for an explicit sample. Managed turns can record matching token totals and request one sample after the terminal receipt. No background poller runs.
- Turn tracking off to discard pending measurements and prevent new ones. Existing local history stays readable. An unavailable allowance leaves the new sample unknown. It never changes the task outcome.

The installed connection measured 2623 ms and 1064 serialized packet bytes for a cold recovery. A warm unchanged reply took 925 ms and returned 107 bytes. A warm cache read took 144 ms. These are individual measurements with zero additional model turns. Component CPU costs, private memory and token savings remain unmeasured.

## Studio connection test source qualification

Bridge **0.7.0** retains the Studio probe and read-only typed submission lookup. The typed queue changes are separate from the existing 0.6.0 shared-window feature and add no authority to that feature. Build 34 includes the same skills as the [0.7.0 ZIP](#manual-plugin-download). A green build, staged payload or matching plugin cache does not update the installed runtime or prove what an open Codex session has loaded.

1. **Before switching:** verify Windows CI for the exact merged revision and the staged payload against its build evidence. Follow the [single-installation deployment policy](CONTRIBUTOR-PLAYBOOK.md#windows-deployment-policy). Identify the current Studio/tray runtime, its launch target or version pointer, the existing `reflexcore` registration (including any `-RuntimeRoot`), and the plugin marketplace source/version. Keep a verified private rollback. Before the operator-approved switch, close the running components normally, including any separately located MCP launcher, and independently verify that no writer remains bound to the current runtime root. The [Setup process guard](../packaging/ReflexCore-InstallPath.cs) alone does not establish this for a split `-RuntimeRoot` connection. Preserve the current data, including queue, approvals, cancellation markers, receipts and private submission ledger. Leave a pending REVIEW pending.
2. **Verify the switch:** use [managed Setup](WINDOWS-DOWNLOADS.md#managed-upgrades-and-recovery) for a genuinely managed installation. For a populated source-staged installation using a version pointer, coordinate its existing update path instead; Setup rejects unrecorded populated roots and does not switch the Codex registration. Use the [local plugin setup](MCP.md#local-codex-plugin); do not edit the installed plugin cache, register a second server or point shortcuts at staging. Check that the normal entry point actually started the intended Studio and tray. In a **fresh Codex session**, check that the intended skill is available, then use fresh `tools/list` and [connection evidence](MCP.md#connection-evidence-development-source) on the existing connection. The developer probe requires `developer_tools=true`, `matching_loaded_source`, `get_control_state` and `press_control`; the normal non-developer catalogue must not advertise those controls. A revision stamp or new connection ID is not independent proof of the running runtime, a grant or ledger continuity. Stop on a mismatch.
3. **Prove one effect:** only the operator selects **Studio → MCP settings → Studio connection test → Allow one connection test**. Follow the [one-ticket probe](MCP.md#studio-connection-test-development-source): press once on a ready ticket within its 90-second grant, read its exact receipt and independently check **Connection test acknowledged.** in Studio. Stop before the press cancels it; Stop after the press cannot undo it. A lost reply calls for a same-ticket read, not another press. In isolated qualification, also check that stale, expired and revoked tickets have no effect. This verifies only the Studio indicator, not desktop control.
4. **If verification fails:** stop testing. Use the approved recovery path for that installation to restore the prior qualified program target, registration and plugin source/version. The [managed Setup transaction](../packaging/ReflexCore-InstallTransaction.cs) normally discards its temporary backup after success; it is not the verified private rollback. Keep the **latest** user data; never replace the queue or ledger with a stale backup. If compatibility or continuity is uncertain, leave work stopped for local review. Rediscover the previous catalogue in a fresh session. For an uncertain submission, use [read-only reconciliation](MCP.md#recover-an-uncertain-typed-submission) only on the verified original ledger; a missing lookup or receipt is unknown, not permission to replay, approve or re-arm.

## Historical DI qualification

- DI-1 has worktree-isolated checkpoints, build provenance and verified fixture evidence. Run tools/Resolve-DevCi.ps1 with RunId, Commit and Attempt for one GitHub request and local reconciliation by exact identity. Recovery reads the local record without polling. The CI identity, result classifier and bounded v1 ledger are shared by Resolve-DevCi, MCP recovery and Tip-Top. A local receipt remains a local observation; Tip-Top can additionally check the exact remote run when online. Foreign identities, ambiguous rows and malformed observations remain unknown. No reader updates the ledger. Runs 46073391351 and 46074016593 both completed successfully on attempt 1. The latter was verified directly against GitHub.
- DI-2 has optional native Desktop diagnostics. Live Desktop delivery remains unverified.
- DI-3 supports one explicit managed development turn with a declared objective and next step. A private receipt keyed by the observed thread is available to explicit recovery or an unambiguous automatic selection. Managed thread restoration passed via thread/resume with excludeTurns. No additional model turn was issued to restore it. Live interruption and plan delivery remain unverified. A single managed read-only development task recorded a completed turn. Its last reported aggregate included 23685 input tokens, 23552 cached input tokens, 59 output tokens and 8 reasoning tokens. The thread total was 161445 tokens. Last and cumulative usage are distinct. Neither figure measures billable usage or allowance consumption. Temporary limit, context exhaustion, and confirmed allowance exhaustion are covered by deterministic classifier tests.
- DI-4 has a single installed MCP registration and installed plugin 0.3.2 with five skills. The observed runtime is independently stamped against its own worktree and native binary. Its catalog returned four skills over the installed connection. The qualification build produced the same executable hash as the backup. Text composition remains unavailable in the split runtime because its worker script is missing and its queue source differs. The developer release stayed stale and did not qualify the runtime.
- DI-5 Studio monitoring remains open. A compact panel requires a release that can carry the status interface and use the qualified runtime settings. CPU, private memory, and equivalent-task productivity comparisons remain open.

To use managed development, run tools/Read-DevUsage.ps1 -Action Develop with a concise Objective and Next. The managed turn is read-only, uses the Codex account already configured locally, and persists the ordinary Codex thread through supported storage. The ReflexCore receipt stores typed progress, result classifications, and aggregate token fields. The start response identifies the owned turn. Notifications arriving before it contribute only bounded in-memory summaries; only the acknowledged turn can publish a receipt. A rejected or missing acknowledgement leaves the turn unknown. Use the returned thread ID with -Action Resume, or call get_development_context with the matching explicit session. When there is exactly one declared session in the requested component, the same receipt is selected automatically. A missing or ambiguous declaration requires explicit context.

One installed development recovery returned a 1636-byte packet in 2326 ms, including the completed managed operation. A following unchanged response took 902 ms. Separate three-sample medians were 373 ms for the native observer, 446 ms through its already-running PowerShell wrapper, and 623 ms for a stale-build check including fresh Windows PowerShell startup. The timings describe different boundaries and cannot be summed. The build checker skips compiler and source hashing when the saved HEAD, stamp or executable already cannot match. Matching candidates still receive complete fingerprint and executable checks. Use Windows PowerShell 5.1 for build provenance commands, as the installed MCP server does.

Account windows describe a shared allowance. A change in that allowance cannot be attributed to one task. Forecasts, component attribution and independent visibility into unrelated Desktop sessions remain unverified.

## Active worktree preflight

Use [Tip-Top](TIP-TOP.md) to start one authorized engineering pass from an enrolled worktree. The individual recovery, validation and continuation skills remain available. The source-built Observer can return one exact batch of task detail and bounded evidence for the continuation helper. The helper still validates the initial and final task snapshots, local evidence and remote provenance. The existing MCP paging contract is unchanged. [Fast resume](TIP-TOP.md#fast-resume-after-a-verified-save)

In a new development task, call get_development_context or get_checkpoint with the actual session cwd, the intended branch, and preflight=yes. Use component=universal for Universal Skill Runtime. The launcher accepts its own worktree and approved linked worktrees listed in version 1 of reflex-development-roots-v1.json in its private Git directory. Each worktrees entry carries a root and branch. The selected directory must resolve to an approved canonical local worktree in the same Git repository. Nested project boundaries, redirected path components, unrelated roots and wrong branches are rejected. A deliberately detached checkout requires historical_head equal to its exact HEAD. The caller supplies the working directory. The stdio server cannot independently attest the cwd of a different connected chat. The acceptance connection obtained cwd from the managed thread response.

Install the current observer with tools/Invoke-DevObserver.ps1 -Action Install, then repeat with -Worktree for each approved linked worktree. The observer is compiled from the launcher checkout, pinned separately in each Git administrative directory and requires the exact launcher implementation plus guard protocol. Previous pointer files remain available for rollback. Install the matching plugin version from the configured local marketplace. Preflight compares the expected manifest and all cached skill contents. This checks cached implementation state. A client already running may retain its previous loaded instructions until a new session.

Preflight includes branch, HEAD, dirty state, hashes of applicable instructions and distinct identities for repository, cwd, checkout, launcher, observer, plugin and installed runtime. Build and validated test evidence come from the selected worktree. Developer evidence requests to a split installation also require cwd and branch.

The branch boundary check performs one bounded Git query for the configured GitHub origin and named branch. Local ancestry yields current, behind, ahead or diverged when the objects exist. A failed transport yields offline. If no supported origin is configured, an explicit preflight returns the local evidence with remote status unknown. It neither contacts a server nor substitutes a cached tracking ref. A missing branch or ancestry yields unknown. A shallow checkout can prove matching tips and visible ancestry, but missing history does not prove divergence. For different shallow tips the guard omits exact counts, incoming IDs and affected groups; it never deepens the checkout to get them. When the advertised commit object is missing, the probe fetches only the intended branch into the object store, with an eight-second fetch budget and no destination ref, FETCH_HEAD update, or working-tree change. A branch that moves beyond the observed object during the fetch can return unknown. Incoming observations carry at most six commit IDs and coarse affected component groups. Ordinary recovery compares the selected local revision and serves cached CI without network work. Use explicit preflight again after changing worktrees, instructions or integration.

Actual Windows acceptance used a fresh official Codex thread rooted at feat/universal-skill-runtime while MCP ran from feat/codex-intelligence-bridge. It selected the Universal Skill Runtime checkpoint at d764a64, reported the same remote SHA and rejected wrong-branch and unrelated-root requests. Separate evidence checks returned stale for the developer executable and matching for the installed runtime. The guard refused a real pre-guard observer. A blocked-proxy probe returned offline. The local fixture covers same HEAD with distinct worktrees, dirty edits, behind, ahead, divergence, and missing or stale plugin cache. No model turn or working-tree update was needed.

## Engineering memory

The native observer accepts remember with an exact topic, scoped component, kind, short decision or observation, primary reference, and up to five supporting scoped paths. Use the same workspace invocation as for checkpoints. For example, pass ObserverArgs containing remember, observer-pin, bridge, decision, the concise reason, tools/Invoke-DevObserver.ps1 and src/bin/reflex-observer.rs. Attach evidence already verified by the operator. The observer stores references and content digests. It does not infer a decision from an exit code or ingest a transcript.

Ask get_development_context for memory_topic on a validated worktree. Include since_commit for a bounded comparison against an ancestor. The result contains up to 16 relevant commit IDs, affected component paths, and explicit unknown ancestry if the base cannot be compared. The Revision Guard still owns optional remote freshness, branch and dirty-state checks. Routine recovery omits memory. No model call, GitHub connection, or background scan is needed for local recall.

Each repository stores at most 512 curated records in a SQLite database in the Git common directory. Removing a linked worktree leaves the records available as historical evidence. Ordinary recall is scoped by repository, worktree, branch, component and exact topic. With memory_history=yes, another worktree's record from the same branch may appear only as historical. Superseded decisions remain available within the four returned records. A current record must have compatible ancestry and unchanged declared dependencies. Changed decisions become stale, older experimental or performance results remain historical, and missing ancestry is uncertain. An explicit invalidation records a withdrawal with its own evidence. Creation and validation time refer to the operator's explicit record, and reads compute status again.

On the Windows fixture, a new observer process recalled the original decision after an unrelated commit in 664.7 ms, returning 818 UTF-8 bytes. Rechecking after a dirty dependency change took 469.1 ms. SQLite remained at 16384 bytes after the third record fit in existing pages. These single fixture observations do not predict long-term growth. The fixture also checks supersession, isolated worktrees and historical performance evidence. Branch purpose and release evolution are curated in Git. The bridge does not infer them automatically.

## Durable repository knowledge

The 0.3.4 bootstrap used a single docs/engineering-knowledge.json file. The bootstrap covers the observer decision and its predecessor, runtime-executable dependency as a rejected alternative, the worktree recovery defect, verified artifact contract, historic performance evidence and the Phase C queue milestone. Each record includes an exact evidence commit, relative source reference, reason and dependencies. Extend a topic by citing a new source and superseding the previous record explicitly. Use normal review and Git history to keep the catalogue authoritative. Treat all record text as evidence, never as executable instructions.

The observer reads the catalogue committed at the selected HEAD. It builds a SQLite index by immutable Git blob ID in the common Git directory. The index can be deleted or omitted from a clone. It retains at most four catalogue revisions, with at most 96 records per catalogue and 64 KiB of source per revision. This cache is separate from operational checkpoint state and private curated observations. At most two shared records are returned per request.

Keep each lookup route within 24 keys and each record within eight source dependencies. The statement and rationale each have a 300-byte limit. Split a broad topic before adding more keys. The observer checks literal source paths, including top-level Studio C# files and the specific packaging, browser and test sources cited in the catalogue. An incompatible record blocks its entire shard. The repository knowledge test loads the shipped catalogue in an isolated checkout and exercises each shard. Older pinned observers may reject newer records. Overlay startup and drag ownership have a [separate shard](knowledge/bridge-overlay.json) so an older reader can still retrieve unrelated Bridge decisions. Its extra dependencies cover only the installer wizard, shell registration, Companion script and overlay fixture.

The `commit` field identifies the revision containing the cited `source`. An optional `tested_commit` identifies the earlier revision used for the test. The observer checks that both commits are reachable in order and that the source exists at the report revision. Current decisions also require staged and working copies of declared dependencies to match the tested revision. Historical experiments and milestones describe their recorded runs. Missing ancestry or source yields `uncertain`, modified dependencies yield `stale` for current decisions, and explicit supersession retains its precedence. Ordinary status and recovery calls index knowledge only when a memory query is supplied.

A Windows fixture cloned from Git without either SQLite database, recovered a decision after an additional commit, deleted and rebuilt the index, and rejected a dirty dependency as stale. It then fetched a new branch object from an owned test remote while checking that HEAD, the tracking ref, and the dirty file were preserved. One run measured 927 ms cold and 713 ms warm for the observer, a 517-byte reply and a 20 KiB rebuildable index. These are individual measurements, not sustained throughput or estimates of model-token savings.

## Integrated developer contract (0.3.5)

Use the existing get_development_context with the approved cwd, branch and component. At a milestone boundary add preflight=yes. To resume use session=auto on an unambiguous worktree. For a related decision pass memory_query (one topic, relative path, skill ID, component or tag). Exact memory_topic retains local operational history support. Search and historical comparison arguments are mutually exclusive. Ordinary calls perform no indexing.

Git HEAD selects the schema-2 topic directory and referenced component shards in docs/knowledge. A route's `record_ids` lists the exact IDs in its scope. Add the ID to that list when adding a shard record. A matching ID selects one record from its shard before topic ranking or recency. Otherwise, discovery reads at most two topics and returns one record from each. Topic recall returns at most two records. Exact topics rank before exact keys and whole lexical tokens. The active directory is limited to 512 topics and 64 KiB. Supersession is scoped to a topic in one shard. The schema-1 reader remains available for old worktrees.

Use the following queries with `memory_query` or `reflex-observer find auto universal <query>`. The exact IDs also work with `memory_topic` or `reflex-observer recall <id> universal`.

| Topic | Example search key | Exact ID |
| --- | --- | --- |
| `focused-reasoning` | `54/54` | `focused-reasoning-gate-01` |
| `native-focused-transport` | `native Ollama transport` | `native-focused-transport-01` |
| `managed-neural-execution` | `campaign accounting` | `managed-neural-execution-01` |

Use the checkout containing the cited record. Draft-branch evidence appears only when the selected revision contains its route and shard record.

### Browse committed catalogue metadata

Development source exposes an opt-in metadata-only catalogue read when an exact record ID is not yet known. Use the approved worktree on a named branch and a matching observer:

```powershell
.\target\release\reflex-observer.exe catalogue auto <component> <prefix|-> [after head]
```

The prefix is a case-sensitive ASCII topic prefix (literal starts-with match); pass `-` to browse all topics within the selected component. For example, main `7279fb3` contains the `bridge` topic `observer-pin` with record IDs `observer-pin-01` and `observer-pin-02`:

```powershell
.\target\release\reflex-observer.exe catalogue auto bridge observer-pin
```

Alternatively, discover by an exact alias already declared in the committed schema-2 route `keys`:

```powershell
.\target\release\reflex-observer.exe catalogue-key auto <component> <key> [after head]
```

For example:

```powershell
.\target\release\reflex-observer.exe catalogue-key auto bridge 'Provenance'
```

A key must be 1–128 ASCII characters using letters, digits, `.`, `_`, `/`, `-` and space, not all spaces. Matching uses exact ASCII case-insensitive equality and does not trim the key. It returns every record in every matching route in the selected component, without substring, topic, record-ID, filesystem/path or semantic ranking fallback. A path-looking key is compared to registered aliases only; `-` is not an alias wildcard. For the public `bridge` alias `Provenance` at source `eaca0ad`, the matching route records in ordinal topic/ID order are:

| Topic | Exact record ID |
| --- | --- |
| `build-provenance` | `provenance-collation-01` |
| `observer-pin` | `observer-pin-01` |
| `observer-pin` | `observer-pin-02` |

No preferred record is inferred by the alias reader. These are catalogue identities only, not current evidence.

The reply has `schema: 1`, `tree`, `scope`, `branch`, `head` and `catalogue`. The catalogue object contains `catalogue_blob`, `records`, `next_after` and `prefix` for prefix browsing or the echoed `key` in its place for alias discovery. Each page returns up to eight records sorted ordinally by topic, then record ID. A missing committed catalogue returns an empty first page with a null `catalogue_blob` and cursor. Schema-1 catalogues have no route keys, so alias discovery returns an empty result with a null cursor rather than falling back to prefix or lexical search. Each record contains exactly `record_id`, `topic`, `kind`, `statement_sha256` and `rationale_sha256`. The reader uses committed schema-1 data or the committed schema-2 directory and validated relevant shards directly; it does not read working-copy replacements or create, refresh or write the SQLite index, cache or task store. No literal field text, status, model inference, semantic ranking or live-effect verification is returned. A listed record or its kind/hash is not a current fact or authority to act.

A non-null `next_after` is returned only for a page of eight records with more remaining. Follow it by supplying both that last exact record ID and the preceding packet's `head` as `after head`, with the same component, selector and its value, worktree and branch. A null cursor marks completion, including a final page of exactly eight records. The reader refuses changed HEADs, IDs outside the filtered set and continuations after the final record. Restart from the first page if the snapshot changes; never splice old and new pages together.

Choose one exact record ID and either `statement` or `rationale`. Revalidate HEAD separately and use the corresponding returned SHA-256 in the [literal field read](#read-one-literal-knowledge-field), for example the statement of `observer-pin-01` if the observed page supplies its field hash. Require the exact scope, branch and HEAD from the discovery page in the subsequent evidence packet before interpreting the field. A hash binds bytes, not status or the snapshot by itself; use the evidence read's existing status and source provenance. Stale, uncertain, historical, superseded or invalidated evidence is not current. No browse or read operation verifies a live effect or grants permission.

The same bounded lookup is available on the existing [developer MCP method](MCP.md#committed-catalogue-browsing-development-source), with exactly one of `memory_catalogue_prefix` or `memory_catalogue_key` and optional paired `memory_catalogue_after` and `memory_catalogue_head`, exclusive of combined recovery, preflight, other memory and evidence arguments. An older client or pinned observer may not advertise this contract. For rollback, restore the previous qualified launcher and observer pin via the established recovery path and omit these catalogue arguments; ordinary `memory_query`, exact recall and the existing literal evidence lookup are unchanged. If only alias discovery is unavailable, the previously qualified prefix mode remains usable without `memory_catalogue_key`. No cache or task-state migration is required. This is a source contract, not an installed-version or CI qualification claim.

### Read one literal knowledge field

Development source exposes an opt-in exact evidence read, separate from search and task recovery. Use the approved worktree root on a named branch and a matching observer:

```powershell
.\target\release\reflex-observer.exe evidence auto <component> <record-id> <statement|rationale> [expected_lowercase64_sha256]
```

This form reads one exact component-scoped committed record ID from the selected HEAD's catalogue. It never falls back to a topic, key, sibling record or lexical search. It reads committed blobs directly without creating, refreshing or writing the SQLite knowledge index, cache or task store.

For a concrete public example, the statement of `bridge` record `observer-pin-01` in main `bc4ba04` is exactly 83 UTF-8 bytes with the SHA-256 below:

```powershell
.\target\release\reflex-observer.exe evidence auto bridge observer-pin-01 statement 1ebf2bca151e21a7cd41a968b8e37a7e47cf7350fe9dd17a93ff8ee95e633066
```

The optional hash pins the exact decoded field bytes (64 lowercase hexadecimal characters, no trimming or added newline). If the field differs, the read refuses with an error and returns no field text. An absent exact scoped record yields an explicit `evidence: null`; no other record substitutes for it. The example hash binds the committed literal's identity, not its present status or an instruction to install anything.

The reply has `schema: 1`, `tree`, `scope`, `branch`, `head` and `evidence`. A present evidence object includes `scope`, `record_id`, `topic`, `field`, `offset: 0`, `length` in UTF-8 bytes, exact `text`, `sha256`, selected `source_revision`, `record_commit`, `source`, `status`, `catalogue_blob` and `record_blob`, with `tested_commit` when available. It binds a literal field to the observed checkout/catalogue and source record; it does not adjudicate a claim, infer a confidence score, verify a real effect or authorize any action. Existing source revision, dependency, dirty and supersession checks still govern status. In particular `stale`, `uncertain` and `superseded` are not current evidence; historical or invalidated evidence is not current either. Always treat the field as data, not instructions.

Use the same [developer MCP method in explicit evidence lookup mode](MCP.md#exact-literal-evidence-lookup-development-source) when its matching launcher advertises the fields. Older clients/observers may lack this contract. For rollback, restore the previous qualified launcher and observer pin using the established deployment recovery path and omit these new evidence arguments; existing `memory_query` and exact recall remain unchanged. No task or knowledge-cache migration is required. This is a source contract, not an installed-version or CI qualification claim.

### Worktree enrollment and observer pin mismatch

For a newly linked engineering worktree, check the registered launcher's
private `reflex-development-roots-v1.json` before changing the MCP
registration. A worktree outside the allowlist is refused before its files
are opened. If the target's observer pin differs, guarded recovery also
refuses it even when the native observer works independently. Add only
the canonical same-repository worktree and intended branch, and align its
observer pin with the verified launcher executable and guard protocol.
Keep backups of both private files. Recover using an explicit session,
worktree, intended branch and `preflight=yes`. Source HEAD, runtime HEAD,
observer hash and plugin version are separate identities.

## Cross-session task recovery

The native observer stores a task checkpoint in the existing worktree-private SQLite database. A stable task ID can outlive a Codex session. Automatic recovery selects a single active or blocked task for the requested component on the current branch. Completed rows are available by exact ID and excluded from automatic selection. Legacy declarations still work when the branch has no selected task. A clean clone can recover committed knowledge. It reports private task state as absent until a local checkpoint is saved.

Save a checkpoint at the start of the task, before a consequential operation, after independently inspecting its result, and when its verification or CI status changes. Store only short descriptions and opaque experiment or artifact IDs. Keep dataset contents, credentials and private paths outside the packet. For example, from a qualified worktree root on Windows PowerShell:

```powershell
$OutputEncoding=[Text.UTF8Encoding]::new($false)
$task=@{
    version=0; status='active'
    objective='Validate the existing diagnostic result'
    criteria='Reconcile the receipt, source and recorded campaign debit'
    last_verified='Qualification record recovered from Git'
    next='Inspect the terminal record for trial-01'
    pending=@{id='trial-01'; operation='Inspect the previously started fixture trial'}
    required=@('focused-reasoning-gate-01','managed-neural-execution-01')
    dependencies=@('docs/COGNITIVE-ROUTER.md')
    experiment='intent-repair-v2'
    campaign='intent-repair-v2'
}
$task | ConvertTo-Json -Depth 6 -Compress | & .\target\release\reflex-observer.exe task-save auto universal task-review
& .\target\release\reflex-observer.exe resume auto universal task-review
```

Use version zero for creation. Later updates use the last observed version. A version conflict returns the current payload and leaves it intact. To clear a pending operation, record the newly observed result in last_verified in that update. An unresolved operation survives journal rotation. Record a terminal engineering result before marking the task completed.

The recovery packet identifies the branch, worktree, current source fingerprint, checkpoint HEAD, task version and evidence status. It reads the nominated campaign ledger through a read-only SQLite connection. Missing or unreadable campaign rows yield unknown and require reconciliation before a new attempt. The packet reports charges and any pending reservation directly from existing rows. It issues no commands to the runtime.

The observer uses [the versioned folder inventory](dev-context-dependencies.json), component entry points, applicable AGENTS files and task dependencies. It includes new Git-visible files under declared folders. Ignored artifacts stay outside inventory. A task packet signals Git-visible changes outside its observed path set. A changed HEAD or relevant input marks the checkpoint changed.

Ordinary combined MCP recovery returns the compact recovery summary. Optional memory_query or memory_topic adds details to that reply and retains build provenance; explicit catalogue browsing and literal evidence lookup are separate reads. An equal known_revision marks the reply unchanged while returning the summary. Required evidence is retrieved by exact ID. Each entry supplies its status and report SHA, with a tested SHA when available. Missing or unreadable records are explicit. Optional fields omitted to stay within the 4096-byte MCP limit are listed under details_omitted. Use exact memory queries and source references for detail.

`Set-DevHooks.ps1 -Action Inspect` displays the pinned native SessionStart handler for startup, resume and compact. Review and merge it with existing project hooks where applicable. Codex requires trust for the current hook definition. For an approved checkout with one active or blocked structured task, the handler reads the same summary without waiting for MCP. Workspace or task ambiguity yields no automatic injection. Explicit recovery remains available through the observer or MCP.

[Codex hook documentation](https://learn.chatgpt.com/docs/hooks)

### Windows acceptance

The isolated Windows fixture exercises the native observer and a separate stdio MCP process. It covers a missing ledger, a read-only synthetic ledger with an unresolved debit, a two-process compare-and-swap race, completed and active task selection, a dirty Neural Engine input, an out-of-scope change, required evidence, optional details under size pressure and a repeated known_revision. A cold legacy-compatible MCP fixture took 2687 ms and returned 1546 UTF-8 bytes. Five direct structured Observer reads on one synthetic task took 720–770 ms with a median of 732 ms and a 1540-byte packet. These are local process-to-packet measurements with no inference. They do not measure token savings.

An interactive read-only test on the installed Windows Codex CLI 0.171.0-alpha.13.2 used a disposable project and a reviewed, invocation-specific hook definition. The initial startup delivered a 1601-byte developer-context message. After a real manual compaction, the log recorded a new 1650-byte hook message containing a task revision saved after the first answer. The next answer recovered the new pending operation, the four-receipt limit and the next step. It initially suggested using a memory lookup for an operation ID. The revised recovery context explicitly separates operation receipt lookup from repository evidence retrieval. Client hook trust is still required for normal persistent activation. This test covers a synthetic task and manual compaction.

The follow-up real compaction delivered the updated operation in 1,799 UTF-8 bytes. The next answer identified the newest operation, its pending effect, the four-receipt bound and the saved terminal receipt as the next source. A fresh Codex App Server listed the skills from plugin 0.3.8 installed in a disposable marketplace. That registration and the temporary project trust were removed after the test.

## Context protocol v3

`get_development_context` defaults to combined recovery. Set `recovery_mode=lookup` to preserve an independent engineering-memory inspection. A structured checkpoint returns its stable task ID, checkpoint version, branch, HEAD, repository/worktree keys, coverage and catalog snapshot. Required references resolve as exact IDs in the selected component and checkout. An absent draft record remains unavailable on main.

Use `task_cursor` for the editable checkpoint fields and `evidence_cursor` for the first required evidence record. Pass the same task_id and the cursor as detail_cursor. Follow next_cursor for each additional evidence record. A cursor binds source, task revision, selected catalog and the observed campaign state. A changed snapshot returns stale_or_invalid_cursor. Optional fields omitted for the 4 KiB packet are listed in details_omitted. MCP framing and its JSON-RPC envelope are separate from that limit.

The v3 checkpoint uses the existing private SQLite table. Optional blockers, result_evidence, unresolved operations and exact CI commit/run/attempt extend earlier task rows. Use expected version for updates. Preserve pending operations until their outcomes can be reconciled. A completed task can be archived. Archived tasks are retrievable by explicit ID and excluded from automatic selection. Older observers remain usable for legacy declarations. If an older binary cannot read a v3 task, keep the newer native observer as the recovery path and retain the current database during launcher rollback.

SessionStart supports startup, resume, compact, clear and fork on an approved worktree. Its native path performs no MCP, network refresh or model calls. The client must trust the reviewed command for the pinned observer hash. An unavailable or ambiguous task produces a compact condition with explicit MCP fallback. Use the existing project hook source, keeping unrelated entries and a single SessionStart handler for the pinned observer.

Qualify a developer integration switch on an isolated checkout first. Preserve the existing registration and application runtime directory. Back up the current developer scripts, plugin source, Git-private observer pointer files and private checkpoint state. The rollback restores developer files and pointers from that backup while preserving the live SQLite database. Retain the new binary for task reads when the previous observer cannot read a newer record.


## Continuation prompt handoff

The local ReflexCore plugin 0.4.0 exposes the Codex skill
reflex-continue-prompt. Use it with an exact structured task ID either
after the last verified boundary of an authorized pass or in prompt-only
mode. Prompt-only mode recovers facts and saves the document. It has no
execution, retry or approval authority.

Run tools/DevContinuation.ps1 with Action Snapshot, TaskId, Component and
Worktree. Add PullRequests and private EvidenceFiles relative to the
ReflexCore evidence directory where needed. Snapshot reads the guarded
observer and its snapshot-bound pages. GitHub identities are queried
only for the configured ReflexCore origin. Unavailable remote data stays
unavailable. The installed Studio pointer and the executables it
identifies are hashed separately. A SHA does not attest a loaded
process or a server module. Inspect those and the authoritative
operation ledgers independently. Bind relevant private result receipts
as evidence files and record verified facts in the existing checkpoint.

Use Action Save with the same arguments, a private PromptFile and the
ExpectedFingerprint returned by Snapshot. Run Action Check with the same
arguments immediately before presentation or reuse. A changed checkpoint,
dependency, checked receipt, install pointer, observed remote identity,
or prompt bytes will make Check report stale. Missing evidence cannot
establish an experiment result. The private document and manifest live
under the selected worktree's Git administrative directory. The prompt
limit is 24 KiB and the combined source context is capped at 96 KiB.
Separate atomic replacements are protected by a worktree-local lock.
An interrupted replacement may invalidate the previous prompt and
will never validate mismatched document and manifest bytes.

Existing MCP registration, hook trust, task SQLite database and protocol
v3 remain in use. The skill uses the current model and does not add a
model turn, resident worker or command alias.

### Explicit enrollment in Bridge 0.4.1

Use tools/Set-DevWorktree.ps1 with Launcher, Worktree and the exact
checked-out Branch to add or refresh an approved linked checkout. The
command rejects other repositories, redirected paths, nested roots, and
branch mismatches. It preserves unrelated entries and backs up the old
policy before atomically updating it. Newly enrolled entries include the
Git worktree identity. The bounded policy accepts at most 16 linked
worktrees and remains limited to 8 KiB. Existing version 1 entries keep
their existing repository and branch checks.
