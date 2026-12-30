# Supervised desktop queue

From the Agent page, submit a Rust UI Automation demo, a new-file Notepad task or the same task with local vision. Keep the target editor in the foreground. Studio adds the manifest in-process. The tray launches a hidden PowerShell worker. Studio shows **Verified** only for an accepted receipt from the built-in Goal or Notepad producer. A custom script returning zero appears as **Finished without verification**.

## Ownership and recovery

Click the tray icon or select **Open Studio** for Overview. **Open Shelf** goes directly to Shelf. Both activate the matching Studio if it is already running. A double-click has a single handler. Repeated requests for the same page are coalesced during startup for up to two seconds. A concurrent launcher waits up to two seconds for the matching endpoint while the first Studio starts. This wait never applies to Stop or Exit. These commands carry no file paths, task keys or approvals.

The optional fields in the local `reflexcore.bridge.v1` status record distinguish the task result from tray health. Studio checks the live tray generation against `owner`. A missing queue count is `null`. The tray publishes a complete file on a status change, backs off after repeated write failures and retries with the current task result. Busy readers and rendering problems cannot cancel a worker. The last interrupted check and last publication delay are separate observations. **Logs → Tray** can surface them after recovery, subject to the logging preference. Only the latest interruption of each kind is retained in this report. A process that exits before a successful write can leave a gap.

Studio and the tray remain single-instance per Windows session. A mutex is an exclusion check. Studio looks up a live endpoint for its configured runtime before showing the supervisor as ready or accepting approval. Without a matching tray it can still show the local queue and retained evidence. Closing or focusing an existing Studio requires a matching Studio endpoint. At the six-second close timeout the tray withdraws an unconsumed Exit from that same generation.

The `reflexcore.supervisor.v1` endpoint record lives under the runtime's private bridge directory. It contains a PID, process start time and random generation. An allowlisted command addresses a session-local event bound to that generation, role, runtime path, volume serial and 128-bit directory ID. A copied record, dead process, stale generation or replacement root cannot route a command to the next owner. The root must support a Windows file ID. A disposed generation leaves no reusable signal. This is coordination among local ReflexCore components under the user's account. Queue manifests, approvals and receipts keep their separate trust boundaries. [Windows file identity](https://learn.microsoft.com/en-us/windows/win32/api/winbase/ns-winbase-file_id_info) · [Session-local Windows events](https://learn.microsoft.com/windows/win32/termserv/kernel-object-namespaces)

Use the matched Studio and tray from one version. A runtime without the endpoint protocol shows the supervisor as unavailable. Stop and exit are requested through `tools/ReflexCore-Control.ps1` or the supported UI. Unscoped legacy `control.txt`, `ui-lifecycle.txt` and `ui-request.txt` files carry no commands on the new endpoints. A rollback restores the old Studio/tray pair and keeps private task history; review any interrupted work before issuing a new command.

Pending and running manifests live in the project's private data/bridge directory. Each two-line manifest records RUN or REVIEW and one local tasks/ script basename. The existing Submit-ReflexJob.ps1 CLI remains compatible. Submission and claim use same-directory or same-volume renames. A Windows session mutex serializes queued workers, including a surviving worker from a previous tray process. Direct CLI programs and other applications do their own coordination.

A short-lived decision lock belongs to one task. If Studio cannot acquire it,
it reports **busy**, not a changed request. Nothing was approved or cancelled;
retry explicitly on the same row. The tray retains a Stop from its hotkey or
supervisor for the exact active claim and retries on a later tick, even when
the worker exits before the receipt is published. Only a recorded cancellation
starts the cleanup deadline. An already stopped pending task cannot accept a
new approval. A later worker does not inherit the stop.

### Review a request

In development builds, use **Queue & History → Approve selected**. Check the folder, checklist, checksum and report destination before confirming a handoff. A changed request needs a new review. Cancel an obsolete job and submit it again if the details cannot be verified.

**Run next eligible job** in the tray can start an older eligible RUN job. It never approves a REVIEW job. A folder check submitted directly by the operator carries its own confirmation. An MCP submission always waits for review in Studio. For both folder checks and text compositions, the queue writes the complete approval to a private temporary file before publishing it. Restarting the tray drops pending approvals.

The tray checks the job ID, mode and exact reviewed folder request at claim time. The native worker checks the same bytes and checklist identity before it runs. The local receipt records a SHA-256 digest of the verified report. If the bytes change, or an older receipt has no digest, run a new check before relying on the report. MCP omits the digest value. This protects against stale proposals and mixed results within the local workflow. It assumes a trusted Windows user and installation.

An interrupted job may have produced a partial effect. Inspect its output before submitting another task.

Cancellation of a pending job moves it to terminal history. A guarded Notepad job checks its claim, scoped cancellation and foreground between stages and before input. During HTTP inference the client polls at 150 ms and cancels an outstanding request. Model cleanup and receipt recording can take longer. Queued Rust workers check the running claim and the cancellation marker for that exact task. An invalid scope, a missing claim or a marker whose absence cannot be confirmed stops further dispatch. The UIA demo checks before dispatch, during worker supervision and between steps. An in-flight action can have an unknown effect. The tray first waits for cooperative cancellation, then starts taskkill asynchronously for eligible owned worker trees. Notepad is cooperative throughout. If cleanup times out while the worker is still active, the tray reports the timeout and holds the execution lane.

The terminal manifest retains its original two header lines and can contain a third line with a bounded JSON receipt. The receipt uses schema `reflexcore.task.receipt.v1`, a task ID and run ID, a stage, outcome, verification state and reason code. A legacy two-line receipt remains readable. Recovery marks abandoned claims interrupted without replaying them. History retains up to 100 terminal manifests in order of terminal file write time, with a filename tie-breaker. The submission ID does not determine which result is removed. Historical entries use their existing write times. Studio reads each terminal manifest as one bounded record and caches its submission mode, task kind and receipt together. Its display cache follows the retained rows, invalidates a changed state, length or write time, and drops the entire record on deletion. Exact task decisions do not read this cache. Studio shows a running claim with a cancellation marker as **Stopping**. No model or separate scheduler service runs to poll this queue.

A prior tray can exit while its PowerShell worker remains alive. At restart
the new supervisor first attempts the same desktop lane as that worker.
While the lane is held, it retains abandoned running manifests and their
evidence, requests scoped Stop and holds new claims. It retries only the
abandoned claims once a second while idle, including when a terminal write
temporarily fails. New approvals are not cleared by retry. Once a surviving
worker leaves the lane, a recovered claim remains interrupted; it is not
replayed or promoted to verified completion.

If a task cannot start, the tray retries its terminal publication before
claiming a subsequent job. A recorded Stop before publication still wins over
the failed launch. A process that did start but failed startup setup is handled
by the normal Stop and worker-exit path, not archived while still running.

Recovery of an approved composition keeps the attempt interrupted. Before the
running manifest is rewritten, the queue saves a matching historical receipt in
the private `queue-history/recovery/<task-id>.json` record. It prefers the
supervisor's staged receipt and identifies a worker-only receipt separately.
The original claim, reviewed request digest and receipt must agree. Removing the
terminal history entry also removes its associated recovery record. An
unavailable or conflicting recovery record defers that claim, requests scoped
Stop and lets recovery continue for unrelated jobs.

### Review an interrupted composition

In **Queue & History**, select the interrupted **Compose text** task. The inspector shows the check time and one line per planned copy, in the order you approved. The task stays interrupted. Review the files before starting again.

| Result at recovery | What the tray observed |
|---|---|
| Original file and contents matched | The Windows file identity, creation time and bytes all matched the prepared copy. |
| Missing at the saved location | The parent folder was available and the name was absent. The tray cannot tell whether the name was ever published. |
| Identity did not match | The file at this name did not match the recorded identity. The tray skipped its contents. |
| Original file, changed contents | The original object remained and the byte check differed. |
| Could not verify | A lock, hard link, placeholder, unsupported location or incomplete proof prevented verification. |

Before the native worker publishes a copy, it verifies the staged bytes, records the open file's identity in the private `.spent` marker for this attempt and flushes the marker. Each `out1` line binds the reviewed request, attempt and copy number to two SHA-256 digests. The first includes the volume, Windows file ID and creation time. The second includes the first digest and the bytes. A dash means identity was unavailable. The marker contains no output paths or document text. Neither digest goes into the public task receipt or MCP response.

At restart the tray checks the original claim against the approved request. It pins the parent directories and checks file identity before reading at most 8 KiB plus one overflow byte. A complete line can support a check even if the worker never wrote its completion receipt. A truncated second line cannot identify the second file. An older, empty marker leaves historical receipts readable without asserting a file match.

The tray keeps the first recovery observation alongside any matching receipt. If saving the observation fails, the job stays out of the pending queue. If the worker still holds the marker, the tray requests a stop for that job and defers the check. No recovery step repeats the write. A prepared copy by itself proves neither publication nor completion. The check describes only what was present at the recorded time.

The [MCP exact-ID path](MCP.md#use) reads at most six candidate names in the configured runtime, with a 2 KiB bound per manifest. It uses the per-task decision lock for classification and any cancellation request. The Studio projection remains capped at 100 results per state. Searching for a complete task ID in Studio bypasses that projection with a single exact lookup; selection and commands must not use a stale list entry as current evidence. If a concurrent claim briefly appears under more than one candidate name, the exact read returns unavailable instead of choosing one. The terminal history and receipt schema are unchanged. Retained receipts are also checked against their manifest workflow and terminal state when read back. An inconsistent result cannot become verified merely because it was stored earlier; older two-line history remains unconfirmed. This checks the recorded evidence contract, not the current contents of an output file. A fresh, independently verified readback is a separate operation.

For typed MCP submissions, a client can persist a canonical unique submission ID and the exact operation arguments before sending. The runtime keeps a private reservation binding that ID to a generated queue task ID and an argument fingerprint before a new REVIEW manifest can be published. An exact repeated request finds the original reservation rather than enqueuing a second job. A different request with the same ID is rejected. Requests without the optional ID retain their independent legacy submission behavior. If publication was interrupted or history is no longer available, the task remains unknown; recovery does not repeat the operation. Neither the reservation nor a pending job establishes approval or a verified effect. The reservation ledger is bounded and does not automatically expire or prune keys, even when the corresponding queue history is removed. This protection applies only to the same runtime's retained data; a replacement installation or an older MCP server is not a recovery target.

## Windows acceptance

For the built-in WinForms saved-text and Notepad jobs, the tray assigns a new
run ID when it claims the job. A verified history entry requires the expected
task, run, editor and versioned disk-readback evidence, plus successful worker
exit. If cancellation is accepted before publication, the queue records the
cancellation even if the file has already been saved. Paths and document text
stay out of terminal receipts.

The foreground Notepad jobs ask Windows to pass activation permission to the
specific worker. The editor must still find one visible matching document and
observe it in the foreground before sending input. The background WinForms
job never requests foreground permission.

Run `tasks/Test-SupervisorIdentity.ps1` to check two disposable runtime roots, process lifetime, a copied record, generation restart, same-path root replacement and cross-process Stop without dispatching jobs. Run `tasks/Test-Queue.ps1` for the actual owned tray consumer, recovery, fresh approval, cross-process exclusion, failure, cancellation, Stop All and bounded history. With a release executable, `-UiaFixture` runs the single owned WinForms Goal and checks the verified receipt. `Measure-TaskStop.ps1` measures explicit Stop All and terminal latency with a synthetic worker, using `-SourceRoot` for an older checkout. Its legacy comparison uses that checkout's control file. With a release executable, -AllowInput also executes actual WinForms and Unicode Notepad fixtures. Add -VisualCancellation to cancel a real model request and check the resulting empty file. Cancelled visible fixtures remain in the local fixtures directory for inspection. The Studio -UiSmoke exercises the queue buttons against an isolated temporary store.

## Folder workflows

The existing tray queue supervises both handoff checks and approved extension renames. Extension renames cooperate with scoped cancellation between moves. Handoff summary counts and rename counts are available in terminal receipts. Report locations and workflow inputs remain in private sidecars. Select a completed handoff check in Studio to open its correlated report or preview the next step after a verified Ready result. See [Verify a Handoff Folder](HANDOFF-FOLDER.md).

Accepting Stop and publishing the terminal state use the same per-task decision lock. Stop accepted while a handoff or rename is still awaiting publication produces a cancelled task, even if its worker has exited successfully. If the matching receipt independently verified the effect, the cancelled receipt retains the verified counts and records `cancelled_effect_verified`. Cancellation does not roll back an already published report or rename. Unconfirmed effects remain unknown, and a cancelled handoff cannot authorize a follow-on rename.

Direct CLI composition requires explicit permissions. In Studio, review the exact composition plan before approval. A job name alone cannot authorize publication.

## Phase C approved composition checkpoint

The supervisor verifies the reviewed request digest and task ID before launching compose-text.ps1. The worker spends the run-specific claim once. An interrupted worker can leave published outputs. A missing terminal receipt leaves the count unknown; recovery must not repeat the operation.
