# Local MCP server

## Control one window

On current source, use the [0.6.0 plugin](../plugins/reflexcore/skills/shared-window/SKILL.md) with the matching Studio and the `-DeveloperTools` MCP launcher. Start a fresh connection after updating both. The published 0.4.2 ZIP and existing sessions can lack the new tools.

1. Enable **MCP**. Logging and activity sharing are optional. Choose one mode below.
2. **Project Oracle** · Select an application's visible main window, click **Share buttons…**, review up to eight named controls and click **Share for 15 min**. Only share buttons that are safe to press repeatedly. The connected client can read those labels. Keep either Studio or the chosen window active. Duplicate captions, hidden controls, unavailable UI Automation providers and custom canvas buttons can be absent.
3. **Strategy Games** · With a signed private profile, select the emulator, exercise and engine. Choose **Allow Codex tests · 15 min**. Try “Reload the idle game and stop at Home.” The optional **Include battles** switch must be selected before granting access for a fight. A random match can spend in-game gold. This permission is independent of **Allow Bridge once**.
4. **Disconnect Codex**, Esc, leaving the page, minimizing Studio or turning off MCP ends the grant. An invocation already delivered to another application cannot be undone. No access is restored on restart.

The two tools use a dedicated current-user pipe to the verified running Studio process. One stdio client owns a session after the first accepted command. Other processes receive `busy`. Clients multiplexed through the same stdio process share its identity. The operator chooses the window locally. Commands carry no coordinates, arbitrary keys, scripts, screenshots, paths or window titles.

| Request | Result |
|---|---|
| `get_shared_controls {}` | A short button list and a fresh ticket, or the active request. |
| `press_shared_button {"button":"reload_game","ticket":"<ticket>"}` | One action with a local wait of up to 15 seconds by default. A verified home screen distinguishes an actual reload from an already connected game. |
| `get_shared_controls {"ticket":"<same ticket>","wait_seconds":"20"}` | Read the same request after a delay or lost reply. Waiting takes place in the local client. |
| `press_shared_button {"button":"stop","ticket":"<running ticket>"}` | Request cancellation of that operation. Use Studio to revoke the session. |

Each ticket accepts one button. A repeat can read its receipt while it is the most recent request. A different button conflicts. Use `next` only for a new command. A missing receipt leaves the outcome unknown. Check the target before deciding whether a new action is appropriate. A desktop `invoked` result distinguishes a changed button from an unknown effect. Verify the actual task separately. Unconfirmed battles carry no final score.

The [stdio fixture](../tasks/Test-PracticeBridge.ps1) measures UTF-8 bytes of compact packets. Tool schemas, MCP wrappers, images, model usage and account limits are separate costs. [Test-ControlButtons](../tasks/Test-ControlButtons.ps1) is an interactive Windows PowerShell `-MTA` check with a disposable window.

## Read current Studio activity

In Windows Preview 6, enable **MCP** and turn on **Logs → Enable logging** and **Share activity with MCP**. The sharing preference is local and defaults to off. A developer client can call `get_studio_activity` with no arguments. Reconnect older clients to discover the new tool.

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

## Use

Ask Codex to check a local project's release folder. The client calls `list_projects`, selects a saved preset, and submits it through `submit_saved_handoff`. The current task ID is shown in Studio as a queue-row tooltip. Selecting the pending row shows its folder and checklist name. Approve the specific check in Studio. The server exposes no approval tool.

Saved presets are private installation settings. In `data/settings/mcp-handoff-presets.json`, map each project name to a preset name and a project-relative folder. For example, `{"zxclaglab":{"release":"artifacts/portable"}}`. Put the typed checklist at `data/private/mcp-checklists/zxclaglab.release.json`. The queue binds the requested checklist digest at submission. Reports use new names under `data/private/mcp-reports`. Existing projects are used in place.

Explicit checks still use `submit_handoff_check` with `folder`, `checklist`, and `report` relative to the selected project. `get_task_result` returns the next operator step, a workflow version, the typed receipt and a separate folder verdict. Verified checks may report missing items. Filenames and hashes stay in the local report. Cancellation requests and completed cancellation are separate outcomes.

On current source, exact task lookup examines only the named task in the configured runtime's pending, running and retained history states. Studio's 100-row-per-state projection and history retention continue to apply to the view and storage respectively. MCP refuses an ambiguous, foreign, malformed or contended task. If a live claim is moving between states, a later read can reconcile it. Cancellation checks workflow scope under the task decision lock. Eligible handoff and composition work may be cancelled, and supported editor receipts remain read-only. A retained terminal row cannot accept another cancellation.

`list_skills` exposes the executable workflow separately from the experimental movement catalog. It distinguishes missing memory from an empty replay history and groups retained handoff receipts by verified, cancelled, interrupted and other unverified outcomes. The optional `data/settings/mcp-memory-root.txt` selects another local ReflexCore installation for read-only SQLite access. Values and paths stay local. The bridge does not add a trainer or share observations between incompatible workflows.

## One private practice

This development feature requires an enrolled Game X profile, a current developer MCP client and **Studio → Runtime → Strategy Games**. Preview 6 does not include it. Turn on MCP. Activity sharing and logging are optional.

1. Select the authorized window and exercise. **Auto-detect** recognizes a supported field or finds a supported practice. Choose **Allow Bridge once** and release the controls.
2. Send `submit_practice` with the exact two arguments displayed in Studio. The shape is `{"request_id":"<one-time ID from Studio>","exercise":"auto"}`. Studio can also issue `"1"` or `"2"` for a selected exercise. One permission lasts 90 seconds. It binds one attempt with native planning and a seven-minute limit.
3. If you used **Copy request**, switched windows or moved the mouse, wait for `pending_approval`, return to Studio and choose **Start request**. Otherwise the foreground Studio can accept directly. Keep the page visible. The client can exit after acceptance.
4. Later, call `get_task_result` with the returned `task_id` (`practice-` followed by the request ID). To stop, use `cancel_task` with that ID or **Stop** in Studio. Leaving the page or minimizing Studio stops control. An accepted cancellation request may still be settling.

An identical retry returns the existing state. A changed exercise conflicts. If the reply was lost, check the same ID before considering any new action. Reopen Strategy Games to reconnect. An expired or forgotten ID cannot start work. A damaged or incomplete settlement cannot prove a result. Only a verified final includes stars and damage. An in-battle reading remains provisional. Unmeasured assistance stays unknown.

The client has no permission to set a window handle, supply an endpoint, run a script, send keys, provide coordinates or approve its own request. Practice uses a separate typed message on Studio's local, current-user pipe transport. The activity reader remains passive. No persistent service is installed.

## Local Codex plugin

The source checkout includes the ReflexCore plugin catalog. It carries shared-window, tip-top, release-check, offline-lab-evidence, reflex-continue, reflex-continue-prompt, reflex-resume and reflex-validate. The Windows app package does not install this Codex plugin. The plugin uses the existing `reflexcore` connection, so Studio and Codex share the same queue and project settings.

~~~powershell
codex plugin marketplace add (Get-Location).Path
codex plugin add reflexcore@reflexcore-local
~~~

Open a new Codex session after installation so the new tools and workflows can be discovered.

## Offline lab evidence

Run the owned GoldSrc match harness with `-PublishMcpSummary` to make its redacted result queryable through `list_lab_runs`. It returns up to 20 recent summaries. The same run ID identifies the private harness results. The controller supplies contacts, requests, discharges and hits. A fresh server log independently confirms closed rounds, plants and winners. Cancellation, truncation and infrastructure failures leave the round verdict unknown. The reader validates the schema and file identity and projects only allowed fields. It exposes no screenshots, positions, paths, raw logs or game actions.

## Test

```powershell
cargo build --release --locked
powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\tasks\Test-Handoff.ps1 -Mcp
```

The fixture covers stdio initialization, tool discovery, the off switch, scope rejection, saved presets, approval, edited-checklist rejection, independent report readback, typed receipts, cancellation before execution and rejection of foreign lab summaries. Its inert panel checks the 101st task, contended access, conflicting names, a pending-to-running move and cancellation against the retained on-disk receipt without pumping the tray.

If the MCP launcher lives outside the runtime folder, add `-CompareMcpReaders $launcherRoot` to the test command. Set `$launcherRoot` to the full local directory containing the launcher’s `tools` folder. This option compares the MCP entry script and all three C# sources it compiles against the checkout under test. A mismatch stops the test before any fixture runs. The test only reads the specified folder.

After a launcher update, connect a new MCP process and verify the project list and exact task lookup. A running process may have loaded the previous reader. File equality does not prove which version is in memory. The comparison does not cover developer permissions, project mappings or account state.

For the owned combat fixture, use list_combat_runs for discovery, get_combat_run for a diagnosis by run ID, and compare_combat_runs for compatible pairs. The returned evidence separates command delivery, primary attack, discharge, and damage. See [the fixture and reproduction commands](CS16-BENCHMARK.md#offline-combat-fixture).

The compositions array in list_skills describes the two CLI plans, typed ports, permissions and dependencies. Submission is direct_cli. This discovery result contains no artifact references or execution grant.

## Phase C approved composition checkpoint

Use submit_composition for a supported editor and output paths relative to a configured project. Studio approval is required before launch. Poll get_task_result with the returned task ID or call cancel_task. The client cannot approve its own request.

Developer checkpoints and the optional build provenance check are documented in [Codex integration](CODEX-INTEGRATION.md).

In a Git development checkout, build with tools/Measure-DevBuild.ps1 -Action Build before calling list_skills. The optional -DeveloperTools launcher switch adds get_validation_evidence to the same server; the Studio enable switch applies to both.

The launcher accepts -RuntimeRoot for an existing runtime installation. Runtime tools resolve settings, projects and queue there. Developer tools resolve checkpoints and provenance in the launcher worktree. The runtime registry keeps its installed catalog behavior.

## Integration development requests

Plugin 0.3.5 uses the existing get_development_context schema. Provide the active cwd, branch and component. Use preflight=yes at a development boundary, memory_topic for exact historical recall, or memory_query for scoped discovery. An example is component=universal and memory_query=artifact.verify_saved_text. The response includes the source revision and validity. Runtime list_skills describes the installed runtime; a different developer checkout can have additional qualified skills. See [the integration map](INTEGRATION.md).

The developer-only recovery tool supports context protocol v3. See [context recovery and detail pages](CODEX-INTEGRATION.md#context-protocol-v3).
