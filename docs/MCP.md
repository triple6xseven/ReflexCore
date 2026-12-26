# Local MCP server

For a clean installation, use **MCP settings → Connect Codex…** in Studio builds that include the [connection assistant](CODEX-INTEGRATION.md#connect-from-studio). This registers the packaged server. The optional Git checkout supplies development history. The launcher stays in the installation so Studio and Codex use the same queue.

## Control one window

On current source, use the [0.7.0 plugin](../plugins/reflexcore/skills/shared-window/SKILL.md) with the matching Studio and the `-DeveloperTools` MCP launcher. Start a fresh connection after updating both. The published 0.4.2 ZIP and existing sessions can lack the new tools.

1. Enable **MCP**. Logging and activity sharing are optional. Choose one mode below.
2. **Project Oracle** · Select an application's visible main window, click **Share buttons…**, review up to eight named controls and click **Share for 15 min**. Only share buttons that are safe to press repeatedly. The connected client can read those labels. Keep either Studio or the chosen window active. Duplicate captions, hidden controls, unavailable UI Automation providers and custom canvas buttons can be absent.
3. **Strategy Games** · With a signed private profile, select the emulator, exercise and engine. Choose **Allow Codex tests · 15 min**. Try “Reload the idle game and stop at Home.” The optional **Include battles** switch must be selected before granting access for a fight. A random match can spend in-game gold. This permission is independent of **Allow Bridge once**.
4. **Disconnect Codex**, Esc, leaving the page, minimizing Studio or turning off MCP ends the grant. An invocation already delivered to another application cannot be undone. No access is restored on restart.

The two tools use a dedicated current-user pipe to the running Studio process. The first local developer client that requests the button list gets exclusive access. Other processes receive `busy` without any labels or ticket. Chats using the same stdio process share its identity. If the connection drops, disconnect and grant access again after checking the last result. Keep Studio or the selected window active during input. Commands carry no coordinates, arbitrary keys, scripts, screenshots, paths or window titles.

| Request | Result |
|---|---|
| `get_shared_controls {}` | A short button list and a fresh ticket, or the active request. |
| `press_shared_button {"button":"reload_game","ticket":"<ticket>"}` | One action with a local wait of up to 15 seconds by default. A verified home screen distinguishes an actual reload from an already connected game. |
| `get_shared_controls {"ticket":"<same ticket>","wait_seconds":"20"}` | Read the same request after a delay or lost reply. Waiting takes place in the local client. |
| `press_shared_button {"button":"stop","ticket":"<running ticket>"}` | Request cancellation of that operation. Use Studio to revoke the session. |

Each ticket accepts one button. A repeat can read its receipt while it is the most recent request. A different button conflicts. Use `next` only for a new command. A missing receipt leaves the outcome unknown. Check the target before deciding whether a new action is appropriate. A desktop `invoked` result distinguishes a changed button from an unknown effect. Verify the actual task separately. Unconfirmed battles carry no final score.

The [stdio fixture](../tasks/Test-PracticeBridge.ps1) measures UTF-8 bytes of compact packets. Tool schemas, MCP wrappers, images, model usage and account limits are separate costs. [Test-ControlButtons](../tasks/Test-ControlButtons.ps1) is an interactive Windows PowerShell `-MTA` check with a disposable window.

## Check a displayed Oracle frame

The development plugin can confirm that a selected preview has a fresh frame. It returns dimensions, frame identifiers and age. It cannot see the contents or verify a button's effect.

1. In Codex, request `get_connection_evidence {}` on the intended ReflexCore developer connection. Confirm `developer_tools=true` and `mcp_source_state=matching_loaded_source`. Copy the 32-character `connection_instance`.
2. In **Project Oracle**, select a window and choose **Start observation**. Once the preview is live, choose **Share frame info…**, paste that connection ID and select **Allow once**. Leaving this page, losing the preview, Esc or turning off MCP ends the offer.
3. Copy the selected ticket to the same Codex connection. Request `get_window_observation {"ticket":"<ticket>"}` once within 30 seconds. Only the operator can grant another read. A new connection has a different identity.

`fresh_displayed` means the frame passed the checks within a conservative 650 ms budget at the local read. `unavailable` gives no information about the screen. Do not retry an uncertain read or use it to authorize input. No pixels, OCR, paths, window name, connection ID or ticket are returned in this packet. See [permission lifecycle](ORACLE-OBSERVATION-GRANT.md) and [OW1 framing](ORACLE-OBSERVATION-PROTOCOL.md).

## Studio connection test (development source)

The 0.5.0 source milestone introduced an opt-in [connection test skill](../plugins/reflexcore/skills/studio-control/SKILL.md). It requires a matching Studio build and a fresh `reflexcore` developer MCP process (`-DeveloperTools`). This is not a feature claim for the published 0.4.2 ZIP, an older Studio, a cached plugin or an already open Codex session.

1. Open **Studio → MCP settings**, turn **MCP On** and find **Studio connection test**. A local operator selects **Allow one connection test**; the grant is valid for one test, for at most 90 seconds.
2. In the intended connected Codex client, call `get_control_state {}` once. Use only a `ready` packet with a `probe` button and its ticket. Merely discovering the tools or seeing `ready` does not run the test.
3. For the requested test, send `press_control {"ticket":"<ticket>","button":"probe"}` once. This can only acknowledge the connection in an in-memory Studio indicator (**Connection test acknowledged.**). It does not manipulate an application, a game, an emulator or the desktop. It is not a way to replace another computer-control tool.
4. Check the result using `get_control_state {"ticket":"<same ticket>"}`. `done` confirms the local indicator effect, `stopped` means no probe was performed, and `unconfirmed` or an unavailable receipt leaves the result unknown. If a reply is lost, read that same ticket only; never press again to recover a missing result. Do not request a fresh ticket, poll, wait or re-arm automatically.

For cancellation before invocation, send `press_control {"ticket":"<same ticket>","button":"stop"}` or choose **Stop** in Studio. Stop cannot undo an already acknowledged test. Closing the settings dialog (including Esc), minimizing, hiding or closing Studio, or switching MCP off revokes the grant. No permission persists on restart. A busy, stale, expired, invalid or unavailable state is not permission to act.

Only the local operator can grant access. The first local developer MCP connection to submit the exact ticket owns its receipt; this does not authenticate a particular Codex chat. The two probe methods accept the opaque ticket and the fixed `probe`/`stop` buttons; they do not accept coordinates, keys, window names, scripts, arbitrary text, paths or visual input. A consumed grant has a bounded receipt; later discovery cannot create another command. The only effect of the connection test is the Studio-owned observation itself.

## Read current Studio activity

In Windows Preview 6, enable **MCP** and turn on **Logs → Enable logging** and **Share activity with MCP**. The sharing preference is local and defaults to off. A developer client can call `get_studio_activity` with no arguments. Reconnect older clients to discover the tool. A source-only [studio-activity skill](../plugins/reflexcore/skills/studio-activity/SKILL.md) routes explicit questions such as "Report current Studio activity through ReflexCore" to one bounded read through the existing connection. It is not part of the published 0.4.2 plugin ZIP. The operator must enable sharing locally; if the tool or sharing is unavailable, report that blocker instead of opening or controlling Studio through another method. Do not poll, start tasks or automatically change settings.

The tool returns a fresh time-stamped packet from the verified running Studio process. It contains at most 32 recent event codes since opt-in, the last accepted Delta counts and the last observed Media Hunter queue counts and Batch totals. Batch distinguishes preview from conversion. A passed preview means ready, while a passed conversion means verified. Observation times can be older than the packet. A missing observation means unknown. A closed Studio, disabled sharing or an unverifiable connection returns unavailable. Turning sharing off clears this session's shared observations.

This local read does not start Studio, subscribe to events, run a comparison or start a download. File paths, URLs, names, browser contents, pairing codes and free-form log messages are excluded. Review individual changes in Studio.

The [Windows preview](WINDOWS-DOWNLOADS.md) includes the local MCP server. The [Codex plugin and worktree recovery](CODEX-INTEGRATION.md) are available separately.

The ReflexCore MCP server uses stdio. It reuses the local skill catalog, SQLite movement statistics, and the existing tray queue. The queue supervisor and Rust worker still own execution and verification.

## Start

1. In the Studio sidebar, open **MCP settings** to view connected projects and their full paths. Choose **Add project** to connect an existing folder, **Change folder** to update the selected project, or **Disconnect** to remove its MCP mapping.
2. Switch **MCP On**. A new installation starts off.
3. Register the server once using an absolute launcher path. Open a new client session after changing its configuration.

```powershell
codex mcp add reflexcore -- powershell.exe -NoProfile -ExecutionPolicy Bypass -File "C:\path\to\ReflexCore\tools\ReflexCore-Mcp.ps1"
```

Queue actions use the runtime installation shared with Studio. A separate development launcher can provide read-only recovery against an approved worktree. Composition submission requires the qualified Studio, runtime and worker combination. The tray must be running to process the queue. Turning MCP off blocks subsequent tool calls, including on an existing connection. Use Studio to stop a pending or running task after switching it off.

Before relying on a newer developer MCP contract, request explicit preflight and check `binding.mcp_source_state` (also in the full preflight), plus fresh `tools/list` on the exact connection. The [connected MCP source check](CODEX-INTEGRATION.md#identify-the-connected-mcp-source) distinguishes startup C# source identity from the current disk cache, loaded Codex skills and running Studio/runtime. Missing source-state fields on an older server are unknown, and an omitted detailed preflight leaves hashes and cache evidence unknown. For stale or unknown source state, ask the operator to reconnect manually, then discover the actual tools and reconcile pending receipts. Do not automatically deploy, change access settings, start another server or resend an old request.

## Connection evidence (development source)

For a new source workflow or an explicit operator-directed reconnect, use fresh `tools/list` on the intended `reflexcore` connection. If the catalogue advertises it, call `get_connection_evidence {}` once. It is a read-only connection check for an already MCP-enabled connection, not a Studio test, queue submission, approval, subscription or permission to start any application. This is source guidance, not a claim about an installed plugin or published package.

The structured result contains a `packet` with `schema=reflexcore.connection.evidence.v1` and six other fields:

- `connection_instance` is an opaque ephemeral identity, stable only while that MCP server instance lives. A reconnect may produce a different value. It is not a Studio grant, a chat identity or evidence of durable submission-ledger continuity.
- `runtime_composition` uses the existing `same_installation` or `incompatible_queue` (split launcher/runtime) classification. Only the former permits considering composition together with its other existing qualifications; neither is proof of runtime delivery.
- `mcp_source_state` is `matching_loaded_source`, `stale_or_unavailable` or `unknown`. It compares launcher C# source files with the recorded loaded source, not the current loaded Codex skills or an installed/running Studio or worker.
- `runtime_revision_state=declared` means `runtime_revision` is the configured runtime root's `SOURCE-REVISION.txt` declaration: exactly 40 lowercase ASCII hexadecimal characters with an optional LF or CRLF terminator. Missing, invalid, unavailable or linked stamps yield `runtime_revision_state=unknown` and `runtime_revision=unknown`. This is a declared stamp, not an independently verified deployment or runtime executable.
- `developer_tools` is a boolean indicating the launcher mode, not consent or an approval. Studio connection tests and shared activity still require their developer tools and separate local permissions.

For a new source workflow, stop if discovery is old or missing, the evidence is unavailable, the source is stale or unknown, or the intended runtime cannot independently be verified. Report the blocker and allow the operator to reconnect manually. An instance change, declaration or successful source comparison never renews a grant, establishes a durable reservation history or authorizes a submission replay. Reconcile exact known receipts only with the verified same runtime or by local review in Studio. Do not poll this check, automatically reconnect, grant or replay, or substitute arbitrary desktop, game or other actions.

## Use

Ask Codex to check a local project's release folder through ReflexCore. The [release-check skill](../plugins/reflexcore/skills/release-check/SKILL.md) calls `list_projects`, selects an exact saved preset whose `preset_readiness` is `available`, and submits it once through `submit_saved_handoff`. The current task ID is shown in Studio as a queue-row tooltip. Selecting the pending row shows its folder and checklist name. Approve the specific check in Studio. The server exposes no approval tool.

If a legacy submission reply is lost before a task ID is received, or its reservation-store continuity is unknown, the outcome is unknown. Ask the operator to review the task and exact inputs in Studio and establish the matching ID if possible. Neither timestamp proximity nor matching a project name proves identity. Without established identity and evidence, do not guess a task or submit again. For a known task ID, read its own `get_task_result` receipt rather than creating another task. An identity-bound submission follows the [uncertain typed submission recovery](#recover-an-uncertain-typed-submission) protocol below.

Saved presets are private installation settings. In `data/settings/mcp-handoff-presets.json`, map each project name to a preset name and a project-relative folder. For example, `{"zxclaglab":{"release":"artifacts/portable"}}`. Put the typed checklist at `data/private/mcp-checklists/zxclaglab.release.json`. The queue binds the requested checklist digest at submission. Reports use new names under `data/private/mcp-reports`. Existing projects are used in place.

`list_projects` keeps its project-level `available` boolean (root exists) and configured `presets` names. Current source also returns a `preset_readiness` object keyed by those exact names: `available` means the folder, checklist metadata and report-parent structure passed the scoped checks; `missing` or `invalid` means an input is absent or not eligible; `unavailable` means the metadata could not be established or the global 64-preset inspection bound was reached. Checks are read-only and do not read checklist contents, create output folders, reserve submission IDs or expose paths. Readiness is advisory and may change before submission; it is not approval, checklist verification or write authorization. On an older server without the field, readiness is unknown: ask the operator to verify the exact saved preset locally rather than probe by submitting.

Explicit checks still use `submit_handoff_check` with `folder`, `checklist`, and `report` relative to the selected project. `get_task_result` returns the next operator step, a workflow version, the typed receipt and a separate folder verdict. Verified checks may report missing items. Filenames and hashes stay in the local report. Cancellation requests and completed cancellation are separate outcomes.

On current source, exact task lookup examines only the named task in the configured runtime's pending, running and retained history states. Studio's 100-row-per-state projection and history retention continue to apply to the view and storage respectively. MCP refuses an ambiguous, foreign or malformed task without exposing its contents. When the per-task decision lock is busy, the tool returns a retryable error with `_meta["reflexcore/queue_decision"] = "busy"`. Retry the same tool and task ID after a short delay; do not resubmit the job. Busy does not confirm task existence, cancellation or an effect. If a live claim is moving between states, a later read can reconcile it. Cancellation checks workflow scope under the task decision lock. Eligible handoff and composition work may be cancelled, and supported editor receipts remain read-only. A retained terminal row cannot accept another cancellation.

### Exact queue lifecycle evidence

On current source, `get_task_result {"task_id":"<exact ID>"}` and `cancel_task {"task_id":"<exact ID>"}` accept only the task ID, with no additional fields. A Stop marker observed while a handoff or composition is still pending, whether awaiting REVIEW or already queued, is shown as `stopping` in the Studio queue and exact MCP result, with `next_action=wait_for_status`. Do not ask the operator to approve a stopping request. An accepted stop is not terminal cancellation: report `cancelled` only when the queue records that terminal state. Cancellation does not undo a published or verified effect.

A successful exact handoff or composition `get_task_result` can include the optional top-level read-only `lifecycle` object. A malformed, ambiguous or missing task still returns an error, not a positive unknown result:

- `workflow_kind`: `handoff` or `composition`.
- `approval_state`: `awaiting_operator` or `recorded` for validated pending work, `not_pending` for stopping or other recognized nonpending states, or `unknown`. This is an observation, not permission to approve.
- `cancellation_state`: `requested` while stopping, `confirmed` only for a recorded cancelled terminal, `not_observed` for other recognized states, or `unknown`. Not observed is not evidence that a cancellation was never requested.
- `receipt_state`: `absent` for no accepted receipt, `not_verified` for an accepted receipt whose verification is not verified, or `verified` for accepted retained verification. Verified does not mean the whole task completed successfully. A cancelled task can retain verified effect counts.

Existing editor and practice results do not carry this object. If an older connection omits `lifecycle`, these details are unknown; use the existing exact task state and receipt and reconcile uncertainty manually with the operator in Studio. The lifecycle observation does not add a permission, retry, polling or any external control action.

`list_skills` exposes the executable workflow separately from the experimental movement catalog. It distinguishes missing memory from an empty replay history and groups retained handoff receipts by verified, cancelled, interrupted and other unverified outcomes. The optional `data/settings/mcp-memory-root.txt` selects another local ReflexCore installation for read-only SQLite access. Values and paths stay local. The bridge does not add a trainer or share observations between incompatible workflows.

## Recover an uncertain typed submission

On current source, `submit_saved_handoff`, `submit_handoff_check` and, when available for the same installation, `submit_composition` advertise the optional string `submission_id` in their tool schemas. Before the first identity-bound call, confirm this field through fresh `tools/list` on the exact current connection and runtime. For each distinct authorized logical action, generate one unique nonzero GUID in the 32-character lowercase hexadecimal form (no hyphens), and record it with the exact method and typed argument values in private task context. Preserve that record across restarts. Older installed servers or cached schemas that lack this field do not offer this guarantee. Older servers may ignore unknown arguments and enqueue a duplicate. Never send a bound ID to an old or mismatched server or resend a lost request to it.

A reservation binds the ID to that exact method and arguments, independent of JSON field order. An identical submission can return the reserved original task ID and its current `state` and `next_action`; the same ID with different method or argument values is rejected. This is a submission-identity contract, not approval, completion, effect verification or a general permission. Read a known task ID with `get_task_result`; continue to honor local review, cancellation and scoped submission conditions.

For an explicit reconciliation of a lost response, prefer the source-only read-only `get_submission_status` when fresh `tools/list` advertises it on the verified intended runtime. Send one flat object with the original `method` (`submit_saved_handoff`, `submit_handoff_check` or `submit_composition`), its exact `submission_id` and every originally supplied typed argument, including optional fields only if originally present. For example, `{"method":"submit_saved_handoff","submission_id":"<original ID>","project":"<original project>","preset":"<original preset>"}`. Keep that original request and the intended runtime/ledger provenance privately; do not send a raw fingerprint, resolved paths or extra fields. A changed method or argument fingerprint returns an error without a task ID. Split-runtime composition remains incompatible and is denied before lookup.

The lookup reads an existing reservation only. Its direct structured result exposes the original `submission_id`, `reservation_state`, nullable `task_id`, `state` and `next_action`, not a raw fingerprint, original arguments, private paths or an effect receipt:

- `claimed`: a matching claim reserves the original ID. Only a matching accepted exact task row supplies a current queue state and next action; the claim alone does not establish publication.
- `staged`: a matching staging record can identify the reserved task ID, not a published job. Its task state is unknown.
- `not_observed` or `unavailable`: no trustworthy reservation observation, with no task ID. A missing ledger or record is not proof the request never arrived or that retry is safe.

A staged, missing or unavailable reservation, or a claim without an accepted matching exact task row, returns `state=unknown` and `next_action=check_in_studio`. Review manually with the operator; never guess an ID or infer a terminal result. Read the exact known task ID with `get_task_result` for its receipt, not another submission. This read-only lookup cannot create a reservation, enqueue, approve, cancel, replay, regrant or renew a task, and cannot prove reservation-store continuity. Do not poll, automatically generate another ID or resend from a missing result. An older or incompatible server with no advertised lookup requires manual reconciliation. The original, explicitly operator-directed identical submission protocol below remains separate; the lookup is not permission to use it.

After a missing submission reply, do not automatically replay. Only if the operator directs reconciliation of that same pending request, fresh `tools/list` again advertises the field on the same runtime, and the request and reservation-store continuity are established, use the same method, exact arguments and ID to recover the original identity. If the runtime or installation root changed, separately verify the same reservation history before considering recovery; without it the result stays unknown and no retry is safe. If the first request did not reach the server, this same submission may register the original pending request; it does not approve or perform the requested effect. A missing or ambiguous reserved task row returns its reserved ID, `state=unknown` and `next_action=check_in_studio`. Stop and coordinate an explicit review of the task and inputs in Studio; no result is inferred. Do not issue a new ID, a changed request or an automatic retry to resolve missing evidence.

The private runtime reservation store retains immutable request fingerprints and task IDs, not report or output contents. Its bound is 4,096 reserved or staged entries. No automatic expiry, pruning or reuse occurs when queue/history rows disappear. Existing valid IDs remain recoverable at capacity; new IDs fail closed. An unfinished staging record blocks that ID instead of triggering another submission. Do not delete, edit, recreate or move the store in order to retry. If capacity or an inconsistency blocks identity recovery, leave the outcome unknown and coordinate recovery with the operator.

## One private practice

This development feature requires an enrolled Game X profile, a current developer MCP client and **Studio → Runtime → Strategy Games**. Preview 6 does not include it. Turn on MCP. Activity sharing and logging are optional.

1. Select the authorized window and exercise. **Auto-detect** recognizes a supported field or finds a supported practice. Choose **Allow Bridge once** and release the controls.
2. Send `submit_practice` with the exact two arguments displayed in Studio. The shape is `{"request_id":"<one-time ID from Studio>","exercise":"auto"}`. Studio can also issue `"1"` or `"2"` for a selected exercise. One permission lasts 90 seconds. It binds one attempt with native planning and a seven-minute limit.
3. If you used **Copy request**, switched windows or moved the mouse, wait for `pending_approval`, return to Studio and choose **Start request**. Otherwise the foreground Studio can accept directly. Keep the page visible. The client can exit after acceptance.
4. Later, call `get_task_result` with the returned `task_id` (`practice-` followed by the request ID). To stop, use `cancel_task` with that ID or **Stop** in Studio. Leaving the page or minimizing Studio stops control. An accepted cancellation request may still be settling.

An identical retry returns the existing state. A changed exercise conflicts. If the reply was lost, check the same ID before considering any new action. Reopen Strategy Games to reconnect. An expired or forgotten ID cannot start work. A damaged or incomplete settlement cannot prove a result. Only a verified final includes stars and damage. An in-battle reading remains provisional. Unmeasured assistance stays unknown.

The client has no permission to set a window handle, supply an endpoint, run a script, send keys, provide coordinates or approve its own request. Practice uses a separate typed message on Studio's local, current-user pipe transport. The activity reader remains passive. No persistent service is installed.

## Local Codex plugin

The source checkout includes the ReflexCore plugin catalog with release-check, offline-lab-evidence, reflex-continue, reflex-continue-prompt, reflex-resume, reflex-validate, tip-top, studio-control, studio-activity, studio-composition, shared-window and [reflex-desktop](REFLEX-DESKTOP.md). Use studio-control for the inert connection test introduced in source 0.5.0. Version 0.5.1 added studio-composition for approved background fixtures. Version 0.5.2 added the read-only `get_connection_evidence` preflight. It creates no grants or registrations. Only shared-window in 0.6.0 handles the buttons you explicitly grant in Studio. Source 0.6.1 retains that existing supervised feature and adds exact typed handoff/composition lifecycle evidence, corrected pending Stop presentation and the read-only `get_submission_status` lookup. The typed queue changes add no control permission or grant and do not replay, approve or execute a submission. These additions and the revised release-check guidance leave the published 0.4.2 ZIP, its installed cache or an already open client session unchanged. The Windows app package does not install this Codex plugin. The plugin contributes skills and uses the existing `reflexcore` connection, so Studio and Codex share the same queue and project settings. Qualify the new source combination before updating a working 0.4.2 installation.

~~~powershell
codex plugin marketplace add (Get-Location).Path
codex plugin add reflexcore@reflexcore-local
~~~

Open a new Codex session after installation so the new tools and workflows can be discovered. For a qualified upgrade, use the correct local marketplace source; updating the plugin alone does not update the MCP launcher or the running Studio. Compare versions and discovery in the new session, not the old session's cached catalogue. See [developer integration and rollback](CODEX-INTEGRATION.md#studio-connection-test-source-qualification).

## Offline lab evidence

Run the owned GoldSrc match harness with `-PublishMcpSummary` to make its redacted result queryable through `list_lab_runs`. It returns up to 20 recent summaries. The same run ID identifies the private harness results. The controller supplies contacts, requests, discharges and hits. A fresh server log independently confirms closed rounds, plants and winners. Cancellation, truncation and infrastructure failures leave the round verdict unknown. The reader validates the schema and file identity and projects only allowed fields. It exposes no screenshots, positions, paths, raw logs or game actions.

## Test

```powershell
cargo build --release --locked
powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\tasks\Test-Handoff.ps1 -Mcp
```

The fixture covers stdio initialization, tool discovery, the off switch, scope rejection, saved presets and bounded read-only readiness, approval, edited-checklist rejection, independent report readback, typed receipts, cancellation before execution and rejection of foreign lab summaries. Its inert panel checks the 101st task, contended access, conflicting names, a pending-to-running move and cancellation against the retained on-disk receipt without pumping the tray.

If the MCP launcher lives outside the runtime folder, add `-CompareMcpReaders $launcherRoot` to the test command. Set `$launcherRoot` to the full local directory containing the launcher’s `tools` folder. This option compares the MCP entry script and all four C# sources it compiles against the checkout under test. A mismatch stops the test before any fixture runs. The test only reads the specified folder.

After a launcher update, connect a new MCP process and verify the project list and exact task lookup. A running process may have loaded the previous reader. File equality does not prove which version is in memory. The comparison does not cover developer permissions, project mappings or account state.

For the owned combat fixture, use list_combat_runs for discovery, get_combat_run for a diagnosis by run ID, and compare_combat_runs for compatible pairs. The returned evidence separates command delivery, primary attack, discharge, and damage. See [the fixture and reproduction commands](CS16-BENCHMARK.md#offline-combat-fixture).

The `compositions` array in `list_skills` describes the two native plans, typed ports, permissions and dependencies. It is informational, not an execution grant. On current source, the accompanying `runtime_composition` field identifies the queue boundary: `same_installation` means the resolved launcher and runtime root are the same installation; `incompatible_queue` means a separate runtime. A split connection omits `submit_composition` from tool discovery and refuses a direct submission, even when the native registry lists composition plans. An older client can have a cached catalogue, so reconnect after the bridge update.

## Phase C approved composition checkpoint

Use `submit_composition` only when explicitly discovered through the compatible `reflexcore` connection and the current `runtime_composition` is `same_installation`. Older clients without the capability field must not infer that a native plan permits MCP submission; verify the matching runtime before proceeding. The same-installation value is one precondition, not provenance or permission: the Studio, native/worker builds, registered editor, scoped project and local approval gates still apply. Use only a supported editor and output paths relative to a configured project. Do not switch to a different launcher or control method to work around an incompatible queue. Studio approval is required before launch. Read `get_task_result` for the returned task ID or request `cancel_task`; the client cannot approve its own request.

For an explicitly requested owned scratch workflow, the source-only [studio-composition skill](../plugins/reflexcore/skills/studio-composition/SKILL.md) routes Codex through the existing background-only `winforms-background` fixture. It does not create arbitrary documents: the registered editor creates `ReflexCore verified 010` and the typed graph appends one or two literal suffixes to fresh project-relative `.txt` outputs. Discover the exact compatible catalogue, record a supported `submission_id`, submit once, and let the operator review and approve in Studio. A visible plan in a split runtime, missing capability, uncertain request or mismatched receipt is a blocker, not permission to use another editor or control path. No new runtime tools or authorizations are added by the skill.

Developer checkpoints and the optional build provenance check are documented in [Codex integration](CODEX-INTEGRATION.md).

In a Git development checkout, build with tools/Measure-DevBuild.ps1 -Action Build before calling list_skills. The optional -DeveloperTools launcher switch adds get_validation_evidence to the same server; the Studio enable switch applies to both.

The launcher accepts -RuntimeRoot for an existing runtime installation. Runtime tools resolve settings, projects and queue there. Developer tools resolve checkpoints and provenance in the launcher worktree. The runtime registry keeps its installed catalog behavior.

## Integration development requests

Plugin 0.3.5 uses the existing get_development_context schema. Provide the active cwd, branch and component. Use preflight=yes at a development boundary, memory_topic for exact historical recall, or memory_query for scoped discovery. An example is component=universal and memory_query=artifact.verify_saved_text. The response includes the source revision and validity. Runtime list_skills describes the installed runtime; a different developer checkout can have additional qualified skills. See [the integration map](INTEGRATION.md).

The developer-only recovery tool supports context protocol v3. See [context recovery and detail pages](CODEX-INTEGRATION.md#context-protocol-v3).

### Committed catalogue browsing (development source)

When the record ID is not yet known, use the existing developer-only `get_development_context` with `recovery_mode=lookup`, required `component`, approved `cwd`, intended named `branch` and exactly one of `memory_catalogue_prefix` or `memory_catalogue_key`. The prefix is a case-sensitive ASCII topic prefix (literal starts-with match), or `-` for all topics in that component. The alternative key is an exact registered alias, not a topic prefix or semantic search. Never supply both selectors. Omit `session` or use `session=auto`. Do not combine catalogue browsing with `task_id`, `detail_cursor`, `memory_query`, `memory_topic`, `memory_history`, `since_commit`, `preflight`, `known_revision`, `historical_head` or any `memory_evidence_*` argument.

Example first page for a committed topic prefix; replace the sample cwd with the actual approved worktree root:

```json
{
  "component": "bridge",
  "cwd": "C:\\work\\ReflexCore",
  "branch": "main",
  "recovery_mode": "lookup",
  "memory_catalogue_prefix": "observer-pin"
}
```

To discover by a registered alias instead, replace `"memory_catalogue_prefix": "observer-pin"` in that request with `"memory_catalogue_key": "Provenance"`. Keys contain 1–128 ASCII characters from letters, digits, `.`, `_`, `/`, `-` and space; a key cannot consist only of spaces, and it is not trimmed. Matching is exact ASCII case-insensitive equality against committed schema-2 route `keys`. Every record in every matching route in the component is included, without ranking. There is no substring, topic, record-ID, path or lexical fallback; a key resembling a path is still only a registered alias. The `-` wildcard belongs to prefix browsing, not alias lookup. At source `eaca0ad`, this `bridge` alias matches `build-provenance` (`provenance-collation-01`) and `observer-pin` (`observer-pin-01`, `observer-pin-02`). These are all three candidate IDs, not an automatic choice or verified evidence.

The bounded `packet` carries the observer's `schema: 1`, worktree/scope/branch/HEAD identity, `catalogue` and the wrapper's existing `binding`. The `catalogue` contains `catalogue_blob`, the echoed selector (`prefix` for prefix browsing, `key` replacing it for alias discovery), up to eight records sorted ordinally by topic, then record ID, and `next_after`. A missing committed catalogue returns an empty first page with a null `catalogue_blob` and cursor. A schema-1 catalogue has no route keys, so alias discovery on it returns an empty result with a null cursor, not a prefix or search fallback. Each record contains exactly `record_id`, `topic`, `kind`, `statement_sha256` and `rationale_sha256`. The native reader validates the committed schema-1 catalogue or schema-2 directory and relevant shards. This is metadata only: no literal field text, evidence status, live-runtime or effect verification, semantic ranking, cache writes or authority to act. A record's `kind` is not its evidence status.

`next_after` is the last returned record ID only when the page contains eight records and more remain. If it is non-null, request the next page using the same scope, selector and its value, cwd and branch, with both `memory_catalogue_after` equal to that returned last record ID and `memory_catalogue_head` equal to the returned `head`. Omit both on the first page. `next_after: null` marks completion, even if the last page contains eight records. A changed HEAD, invalid/nonmatching cursor or continuation after the final record is refused; restart discovery rather than mixing pages from different snapshots.

Select the exact record and field from the result, then make a **separate** [literal evidence lookup](#exact-literal-evidence-lookup-development-source) carrying that field's SHA-256. Revalidate the checkout HEAD separately and compare the evidence packet's scope, branch and HEAD against the discovery page. A matching field hash alone does not establish unchanged HEAD, current evidence or permission.

Use a matching qualified developer launcher/observer advertising these arguments. No new tool or permissions are added. See [the native entry point and rollback](CODEX-INTEGRATION.md#browse-committed-catalogue-metadata). Ordinary `memory_query` and the existing exact evidence lookup remain available unchanged when the catalogue arguments are omitted. Prefix browsing remains unchanged when `memory_catalogue_key` is omitted. This describes development source, not a deployed or CI-qualified version.

### Exact literal evidence lookup (development source)

On the existing developer `get_development_context` method, use `recovery_mode=lookup`, exact `memory_evidence_id`, and `memory_evidence_field` (`statement` or `rationale`); optionally supply `memory_evidence_sha256` (64 lowercase hexadecimal characters). Keep the approved `cwd`, intended named `branch` and `component` binding. Do not combine this lookup with `task_id`, `detail_cursor`, `memory_query`, `memory_topic`, `memory_history`, `since_commit`, `preflight`, `known_revision`, `historical_head` or any `memory_catalogue_*` argument. Omit `session` or use `session=auto`. It is not combined recovery or a preflight.

Example using a public main record; replace the sample cwd with the actual approved worktree root:

```json
{
  "component": "bridge",
  "session": "auto",
  "cwd": "C:\\work\\ReflexCore",
  "branch": "main",
  "recovery_mode": "lookup",
  "memory_evidence_id": "observer-pin-01",
  "memory_evidence_field": "statement",
  "memory_evidence_sha256": "1ebf2bca151e21a7cd41a968b8e37a7e47cf7350fe9dd17a93ff8ee95e633066"
}
```

The bounded `packet` carries the observer's `schema: 1`, worktree/scope/branch/HEAD identity, `evidence` and the wrapper's existing `binding`. A present evidence object returns one complete literal UTF-8 field, `offset: 0`, byte `length`, `sha256`, exact record ID/field and scoped snapshot, source/record commit, catalogue/record blob identities and existing evidence status. `evidence: null` means the exact record is absent. A mismatching expected field hash refuses the request without returning field text. No topic/key/search fallback, SQLite/cache writes, model, task mutation or execution occurs. The decoded text and hash attest only to the selected committed field; they do not prove a claim, provide model confidence, verify an effect or grant permission. Preserve stale, uncertain, historical, superseded and invalidated statuses as non-current evidence.

See [the native entry point and rollback](CODEX-INTEGRATION.md#read-one-literal-knowledge-field). Use only a matching qualified developer launcher/observer advertising these arguments; ordinary `memory_query` is unchanged. This source interface does not claim installation or completed CI.
