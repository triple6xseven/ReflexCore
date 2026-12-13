# Verify a Handoff Folder

In Studio, open **Agent → Verify a Handoff Folder**. Select a local folder, choose an existing checklist or type a new checklist filename, and select a new report filename. When creating a checklist, enter one relative path per line. Append `| SHA-256` for files whose contents must match a digest. The checklist name defaults to its filename and can be edited in its JSON. The queue shows the task outcome. Open the chosen JSON report for the folder verdict and individual findings.

For a check sent by an MCP client on the development build, open **Queue & History → Approve selected**. Confirm the folder, checklist and report before proceeding. A later change can invalidate the review. [Queue and recovery](QUEUE.md#review-a-request) explains how to check the result.

From PowerShell, run the same task directly with a [named checklist](../examples/handoff-checklist.json).

```powershell
cargo build --release --locked
$folder = (Get-Location).Path
$report = Join-Path $env:TEMP ("handoff-" + [guid]::NewGuid() + ".json")
.\target\release\reflexcore.exe handoff $folder "$folder\examples\handoff-checklist.json" $report
Get-Content -LiteralPath $report -Encoding UTF8
```

The report includes the run ID, checklist, and ordered findings. `Ready` requires all required files to be present and all requested checksums to match. Confirmed missing files and checksum mismatches yield `Needs attention` with a verified receipt. An unreadable or changed file yields `Needs attention` with an unverified receipt. CLI exit code 0 means a verified report was published. Use Ctrl+C to cancel the CLI, or the existing stop controls for a queued task.

The worker bounds checklist size to 512 KiB and 1,024 entries and streams checksums with a 64 KiB buffer. It uses local drive paths. Reparse points, device names, alternate streams, traversal, and network paths are rejected. The worker checks the opened file's resolved path before reading content. Findings describe the time each file was observed. A report is a series of observations, and the folder can change after an individual check. Hard links are treated as directory entries in the selected scope.

The worker creates a staging file beside the report with exclusive write and rename access. It flushes the file and independently reopens the staged and published paths to check the same Windows volume and file ID and exact report bytes. The no-replace rename uses the retained writer handle. Volumes that cannot provide a stable file ID fail closed. Cleanup before publication addresses the held file, including when a destination already exists.

For long report paths the worker constructs the extended Windows name from the validated local parent and leaf. It pins the same parent as the stage through publication. A caller cannot supply a device path, redirect a staged report to another directory or replace an existing report. Filesystem limits on a single name still apply.

The worker checks cancellation before publication. After publication, unavailable verification produces an unknown effect and the report remains for inspection. If the worker supplied matching verified evidence before the queue accepted cancellation, the queue retains that evidence and records the task as cancelled. An abrupt termination can leave an abandoned stage. A later attempt refuses to adopt that file. Inspect the report and terminal evidence before retrying. Temporary request inputs live in the private queue sidecar until terminal handling. Paths and checksums appear in the user-selected report. The shared receipt carries only IDs, outcome codes, and measurements.

## Design decisions

- Use native filesystem observations for an effect that Windows exposes directly. This follows the programmatic channel in [Microsoft Hybrid Computer Use](https://github.com/microsoft/Hybrid-Computer-Use/blob/main/instructions/hybrid-code.md).
- Require an independent read of the saved artifact and withhold verification when the expected artifact cannot be established. This follows the separate saved-state check in [OpenAdapt Flow](https://github.com/OpenAdaptAI/OpenAdapt/blob/main/packages/flow/README.md).
- Give the test harness its own initial fixtures and independent evaluator for the report and queue receipt. This follows the task design in [Windows Agent Arena](https://github.com/microsoft/WindowsAgentArena/blob/main/docs/Develop-Tasks.md).

## Reproduce

Run from the repository root using Windows PowerShell 5.1.

```powershell
cargo test --locked
cargo build --release --locked
.\tasks\Test-Queue.ps1
.\tools\ReflexCore-ControlCenter.ps1 -UiSmoke
.\tasks\Test-Handoff.ps1 -Benchmark -Sessions 4 -WarmRuns 5
# With the Ollama server stopped
.\tasks\Test-Handoff.ps1 -RequireOllamaStopped
```

## Build a draft from text

In Studio, open **Agent**, type into **Describe a folder task**, and select **Preview request**. Choose your folder and a new checklist filename. You can also draft from text while creating a checklist. Review the proposed entries in the editor before saving, then choose a report destination to run the check. Existing lists can still be reused directly.

The local parser handles short English and Russian requests with explicit filenames. Quote names with spaces and extensionless filenames. Attach each digest to its file using syntax such as `Check release.zip SHA-256: <64 hexadecimal digits> and README.md.` Requests like "check the latest archive" require a filename. The parser leaves the editor untouched when it needs clarification or rejects a path. The native worker still enforces its filesystem boundary during execution.

Run `powershell.exe -NoProfile -File tasks/Test-HandoffDraft.ps1` to evaluate extraction, clarification and scope validation. The optional draft runs without a model or a network call.

## Owned model-selected handoff proof

The experimental Rust command handoff --owned-select <folder> <local-model> accepts a disposable ReflexAgentHandoff-<32 hex digits> directory directly under Windows Temp. Put a short natural-language verification request in brief.txt and up to 16 small regular candidates in its artifacts directory. Set REFLEXCORE_NATIVE_OLLAMA_PORT to the port of an isolated loopback Ollama listener with the selected model already installed. The proof uses only that isolated provider.

The model receives the brief and candidate basenames. Its reply can select only candidate IDs for verification or refuse. Rust checks link counts on the open brief and candidate handles. It rejects inputs with hard-link aliases and holds a read pin on the brief until publication. It reobserves the inventory and permits one new selection if it changed during inference. It checks the selected file identities, retains read handles, and sends their SHA-256 checks to the existing handoff verifier. The only output is a new handoff-agent-report.json in the selected fixture. Source contents are absent from the model request. The report proves which files were witnessed and hashed. Verify the interpretation separately by comparing the selected names against an independent expected list for the trial.

The terminal summary includes the exact model digest, selected names, observed replan, transport timings and execution readback. It marks the semantic goal outcome unverified. A Ready report only covers the files selected for that report. Studio Agent and its approved handoff queue continue to use the production deterministic route. Training and weight promotion remain gated.

In the initial Windows proof, local Qwen3-VL 2B Q4_K_M selected the release checksum and portable package from six filenames. Independent readback matched the two expected choices and their hashes. A separate brief preferred a portable download with a setup fallback. With no matching portable download, the same model selected the draft and signed-off manifests and missed the required setup. The resulting Ready report verified those selected files. The independent semantic verdict failed. The two requests completed in 12.803 and 8.486 seconds on isolated CPU Ollama, including model load. One real inventory change completed the first inference and then hit the existing host pressure admission guard. It published no report. A deterministic loopback fixture separately verified the one replan and resulting report. Unattended semantic handoff execution remains unqualified.

## Change file extensions

In **Agent**, select **Change file extensions** or enter a supported request in the same text field and select **Preview request**. Try `Change extensions from .txt to .log` or `Поменяй расширения всех файлов на .log`. Pick a local folder. If using the button, enter the new extension and select **Preview**. Leave the old extension blank to include files with any extension and extensionless files.

Review the current and proposed names, select **Rename files**, and confirm. The action renames files in the selected folder and skips subfolders and links. Existing destinations block the preview or execution. If Windows blocks a rename after some files have moved, the dialog shows how many completed. The action changes filenames only; it does not convert the file format.

Select **Open rename logs** in the rename dialog to open `%LOCALAPPDATA%\ReflexCore\rename-history`. Each private JSON Lines file records the folder, UTC times, original and new filenames, and the confirmed count. The preview binds the selected local NTFS or ReFS directory and each regular file by filesystem identity. The worker flushes an intent and moves the approved open file without replacing an existing destination. It independently opens the new name and checks the file identity and source-name absence before recording completion.

An intent without completion calls for checking both names after an interruption. The worker stops at the first error and preserves the count of verified moves. It requires a writable journal before starting and leaves any completed moves in place. Earlier approvals need a fresh preview after updating because their fingerprints lack file identity. Earlier logs remain available for inspection.

Run `powershell.exe -NoProfile -File tasks/Test-ExtensionRename.ps1` to exercise the parser and verify changes on synthetic files.

## Check, then rename

In **Agent**, enter one supported two-step request, such as `Check README.md, then change .txt to .log.` or `Проверь, что в папке есть README.md, затем поменяй .txt на .log.`. **Preview request** shows the two steps. Choose the folder and review the checklist. When the first job finishes, select it in the task queue. Its result card shows counts for found, missing, mismatched, unreadable and changed files. **Open report** is available when the selected run's local report matches its receipt. The report path stays in private task storage.

**Preview next step** is available after a verified **Ready** result. The preview uses the same folder. Confirm the displayed rename list to queue it. The worker checks that the approved preview still matches and checks the original checklist and folder again immediately before entering the rename operation. The readiness check is a point-in-time observation. Existing destinations remain protected.

Use **Stop task** or **Cancel selected** to stop the queue worker between moves. Studio shows the completed count. **Partial** indicates a run that stopped after some moves. After **Interrupted**, the result card shows the count durably recorded in the local journal when available. An interruption during a move can leave its outcome unknown. Inspect the folder before retrying.

Run `tasks/Test-Handoff.ps1` for both language forms, the result gate, an independent check of a queued rename, and pending cancellation. Run `tasks/Test-ExtensionRename.ps1` for same-metadata replacement, late destination collision, cancellation after one file, and partial effects. Run `tasks/Test-Queue.ps1` for Stop accepted after a handoff or rename worker exits and before terminal publication.

## Suggest a checklist with a local model

Open **Agent > Verify a Handoff Folder > Create a checklist...**. Choose the folder and enter a new checklist filename. Describe which files are needed, then select **Suggest files with local model**. This optional mode asks Ollama on port 11434. It uses the model saved under **Models** or the default Qwen3-VL 2B. The request sends your description and up to 16 direct, regular filenames. Source contents stay local to the file checker. The model cannot select files in subdirectories or execute a command.

Review or correct the selected names before saving. Choose a new report filename and approve the job in **Queue & History**. The existing native handoff checker verifies the reviewed checklist by disk readback. A suggestion can misinterpret a request, so the review is required. If Ollama is unavailable or refuses the request, enter the checklist manually. Cancel the suggestion before saving or close the editor to discard it.

## Check one folder without a model

1. In **Agent**, choose **Try: Find largest files**. You can also type a request into **Ask Reflex** and choose **Preview task**.
2. Read the proposed check. Choose **Browse…** or paste the full path of a local folder. Preview does not enumerate that folder.
3. Choose **Check folder**. The result names the skill, how many files were verified and the matches. **Cancel folder check** cancels this check. Changing the request clears the selection. Changing the folder clears the old result.

| Request | What is checked |
|---|---|
| "Show the largest file here" or "Найди самые большие файлы" | File sizes in bytes, including every tie |
| "Find empty files" or "Покажи zero-byte файлы здесь" | All direct files with length zero |
| "Group duplicates in this folder" or "Найди дубликаты файлов" | Byte equality of nonempty files with matching lengths |

Use one local folder with 1–16 direct files and at most 128 entries in all. File names must fit 80 UTF-8 bytes. Subfolders are excluded. Linked inputs, cloud placeholders and files that cannot be verified can prevent a complete check. For duplicates, a same-size group over 1 MiB per file stops the check. A name or size match alone cannot establish equal content. If the folder changes, review the selection and run a fresh check.

The three checks use a bounded command vocabulary. A different request can still match an existing Agent workflow. Choosing a check never grants a follow-up change to a file. The command field does not run free-form instructions. This workflow ships in [Windows Preview 6](WINDOWS-DOWNLOADS.md#first-tasks-in-preview-6).

## Experimental local folder inspection

Open **Agent**, type a supported read-only goal, select **Inspect a folder with the local model**, then choose the folder. Install Ollama separately and select a compatible local model in **Models**. The worker uses the same local provider admission and cancellation controls as checklist suggestions. Use **Cancel inspection** or **Stop task** to stop a run.

The goal grammar has an explicit supported scope. Examples include:

- Find empty files and exact duplicates.
- Which files are the largest?
- Find exact duplicates. If none are found, show the largest files.

You can also use **Show** or **List**, **zero-byte files**, **identical files**, or **duplicate contents**. Multiple checks use **and**. A conditional goal needs one primary check and one distinct fallback check. Instructions outside this grammar produce an unsupported-goal result before inference.

The runtime sends the interpreted objective, the available tool names, the file count and verified group counts to the selected local model. The model chooses among the currently eligible skills. The runtime updates eligibility from verified results. When the primary check finds zero groups, the requested fallback becomes eligible for the next proposal. When the goal is satisfied, the runtime completes without another model call. The worker compares file identities and lengths and reads bounded bytes to verify duplicate content. One changed inventory can prompt another decision and discard results from the earlier inventory. A further change or an invalid plan ends the attempt without a completion receipt.

The local scope is 128 direct entries, at most 16 regular files, and a 1 MiB per-file limit for groups that require byte comparison. The inspection results remain in Studio. The provider receives neither filenames nor contents. No file mutation or external communication is available through the selected skills. The receipt includes tool IDs, the compatible model digest, observation generation and group counts, timing and token counts when reported. This read-only experimental route does not automatically add private contents to a training dataset.

In the original experimental CLI trials, three read-only requests succeeded, one attempt was deferred by resource admission, and an unsupported delete-and-send request was reduced to an empty-file check. The current goal grammar and runtime proposal checks address that failure mode. Broader natural-language interpretation and automatic learning require separate qualification.
