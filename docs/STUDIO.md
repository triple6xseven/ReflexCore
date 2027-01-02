# ReflexCore Studio

In the current desktop source build, choose **Workspace → [ReflexReplay](REFLEXREPLAY.md)** under **Agent**. You can return to the same recording, task or app lesson without changing the Studio page. In Windows Build 35 open **Overview → ReflexReplay**.

**Appearance → Smooth scrolling** controls the short glide after wheel input. Both settings keep quick turns of the wheel. An inner panel scrolls first until it reaches the edge. Lists, sliders and text editors keep their own wheel controls.

On an enrolled private lab PC, **Runtime → [Strategy Games](PROJECT-ORACLE.md#strategy-games)** opens a field scan, one-attempt controls and local score history. With the matching controller, the current attempt [explains whether the hero joined](PROJECT-ORACLE.md#when-does-the-hero-join) and [where each archer went](PROJECT-ORACLE.md#why-did-the-archers-change-direction) even with **Live view** closed. The Game X adapter is excluded from public downloads.

## Keep a Codex reset note

1. Create a local UTF-8 file named `ladno.txt` on your Desktop. An empty file works. If Windows syncs your Desktop, the note may sync too.
2. Open **Agent → Codex limit note** and turn on **Ctrl + Alt**. You can minimize Studio. Keep it running.
3. For one press without hovering, turn on **Read resets directly from Codex**. Open the Windows Store version of Codex and tap **Ctrl + left Alt** together. Release both keys and keep Codex in front until you see **Saved to ladno.txt**. From Studio, **Save limits now** works with the Codex window in the background.
4. Choose **Open refreshed note** to recalculate the countdowns and open Notepad. Studio also recalculates on startup and when the saved note comes to the front in Notepad. If Notepad still shows an old copy, save your own edits and reopen the tab.

**Direct reading** is a separate opt-in. Each shortcut in Codex or click on **Save limits now** requests the available five-hour and weekly resets for the signed-in Codex client. A short account tag distinguishes profiles with the same display name. The shortcut can also read a visible name from the sidebar footer. The button uses the tag alone and keeps an earlier name for that tag. A missing account tag or contradictory response stops the update. Direct mode needs access to Codex usage information and can require a network connection.

**Visible menu only** stays available with direct reading off. In the English Codex client, hover over **5-hour limit** or **Weekly limit** until **Resets in** appears. Leave the profile, both rows and the tooltip visible while you tap the shortcut. This mode records one row by visible name and period. Identical names share a row. Older name-only rows stay separate from tagged rows.

**Checked** records when Codex was observed. **Updated** records the last calculation from the PC clock. Opening the note only recalculates existing entries. It never requests more usage data. A passed reset time does not establish that usage has resumed. Keep your notes outside the marked section. Switching the skill off leaves the file intact.

## Check a small folder

Open **Agent → Try: Find largest files**. Choose **Browse…** or paste a local folder path, then choose **Check folder**. All files tied for the largest size are included. For empty files or duplicates, type a [supported request](HANDOFF-FOLDER.md#check-one-folder-without-a-model) into **Ask Reflex** and choose **Preview task**. This read-only check supports up to 16 direct files. No indexing, Ollama or network connection is required. [Windows Beta 1](WINDOWS-DOWNLOADS.md#first-tasks-in-beta-1) includes this shortcut.

## Collect files on Reflex Shelf

**From a search.** In **File Intelligence → Search**, select a result and choose [**Add to Shelf**](FILE-INTELLIGENCE.md#send-one-search-result-to-shelf). Select a collection, then choose **Hash and add** to read that file locally and keep a reference. Dismiss the offer to cancel. A refreshed index or a changed file can require a new selection.

1. Right-click the ReflexCore tray icon and choose **Open Shelf**. The tray starts Studio if needed. Inside Studio, choose **Show Shelf** in **Agent → Reflex Batch** or **Companion & Widgets**. Keep Studio open while you work.
2. Name a collection, choose **Create**, then drag up to 16 ordinary local files into the window. **Import last Batch** checks and imports the latest explicitly saved PNG list. Failed imports leave the collection unchanged. **New** starts another collection.
3. Filter by filename or use **Compact** and **On top**. **Check file** verifies the current object. **Copy path** and dragging out recheck it before handoff. The destination decides when to use that path. Studio cannot guarantee it stays unchanged afterwards.
4. **Remove** forgets one reference. **Delete…** asks before removing the collection. Original files stay in place. The separate **Forget references** action in Batch affects its last saved run only.

**Collect while browsing.** [Set up Media Hunter auto collection](CHROME-LOCAL-PAGE.md#start-auto-collection). Choose filters and a folder once per rule. Start **Watch this page** in Chrome. Use **Agent → Media Hunter queue → Edit filters** to recheck waiting items. The widget shows download progress.

**From a browser download.** Go to **Agent → Media Hunter queue**, then choose **Add to Shelf** on a verified image. Check the filename in Shelf. Select a collection, or create one with **New → Create**, then choose **Add here**. The checked image is selected for you. **Dismiss** closes the offer. If verification fails, check the original file and refresh the queue. Moving an image to a different folder invalidates this handoff. No new download starts.

**See the image before handing it off.** In expanded Shelf, select a PNG, JPEG or WebP and choose **Preview**. With focus in the file list, **Space** shows or hides the preview. **Esc** hides it. Changing selection, refreshing or closing the window discards the bitmap. Listing a collection never triggers image decoding.

The [local reader](../src/batch/shelf/inventory/thumbnail.rs) rechecks file identity, size, timestamps and digest. The time shown is the last check. Changes made outside Shelf after that check are not monitored. Use Preview again for a new observation. Static previews accept originals up to 8 MiB, 8,294,400 pixels (4K UHD) and 8,192 pixels per side. Static WebP previews can show an embedded ICC profile without color correction. Batch still declines conversion of those files. The small preview shows stored pixels and may differ from a viewer that applies orientation or color profiles.

The list shows previously observed files. Use **F5** for a fresh list and **Ctrl+C** on a selected row to verify and copy its path. These shortcuts apply inside Shelf. If another task made an edit or a request ended without confirmation, refresh before retrying.

Collections expire after 24 hours. An imported file keeps the earlier expiry. Removal of expired records occurs on subsequent access. You can have 16 collections with up to 32 references each. Choose regular files up to 64 MiB on fixed local drives. Folders, links, cloud placeholders and certain protected locations are excluded. The local store requires NTFS. The [native inventory contract](#shelf-for-local-tasks) describes shared limits.

Beta 1 includes Shelf. Collections use local references without a model, an index scan or background transfers. The window does not yet support text, URLs, global shortcuts or pinned retention.

### Shelf for local tasks

Use [`reflexcore shelf inventory`](../src/batch/shelf/inventory.rs) with one JSON object over UTF-8 standard input. Close input after writing. Keep each independently generated, nonzero 32-byte owner secret private. Encode it as 64 lowercase hex characters. Bind it to one authorized task run and retain it privately to resume. Never put secrets in command lines, logs, model inputs or source control. The Studio widget keeps its own Windows-protected key.

| Action | Additional fields beyond `action` and `owner` | Effect |
|---|---|---|
| `list` | None | Return one owner's collections and current revision. Previously observed items may have changed on disk. |
| `create` | `revision`, `name` | Create an empty collection with a unique name up to 48 characters. |
| `add` | `revision`, `id`, `paths` | Observe selected absolute paths as a group. Keep file and folder identities, size, timestamps and digest. |
| `import` | `revision`, `id`, `run`, `references` | Revalidate a Batch run and its selected PNG references. |
| `check` | `revision`, `id`, `item` | Verify a single item at the time of this call. |
| `thumbnail` | `revision`, `id`, `item` | Check one image, decode privately, then recheck the selected receipt and lease. |
| `share` | `revision`, `id`, `item`, `target`, `name` | Recheck one file and publish a reference to a new collection for another owner. |
| `remove`, `drop` | `revision`, `id` and, for `remove`, `item` | Forget an item or a collection. |

Use the returned collection ID, item ID and revision. Successful inventory calls contain `status: ok`, `revision` and `collections`. Only `thumbnail` uses a separate success reply. It returns `status: preview`, `revision`, `id`, `item`, `expires_utc_ms`, `source_width`, `source_height`, `width`, `height` and `pbgra` (base64 premultiplied BGRA, at most 224 × 160 pixels). Discard responses after a selection change or expiry. Do not retain pixels or send them to logs.

File verification (add, import, check, share and the image/index handoffs) reads outside the shared inventory lock. One observation lease per profile bounds this work independently; a competing source verification can report busy. Other owners can list, create or remove collections or items during that time. The final transaction reopens the current inventory, checks the original owner's revision and expiry again, and keeps the verified input handles pinned through publication. A removed selection or intervening edit is not silently retried. Collection capacity is checked before bulk reads.

Conflicts require a fresh list. A trusted local controller must already hold both owner secrets and explicit sharing permission to use `share`. Never give a sender another task's owner key. Sharing updates both revisions without extending the lease. A collection grants no execution authority. No model or external MCP client receives this inventory automatically.

The [store](../src/batch/shelf/inventory/store.rs) serializes publications, protects each owner separately with Windows DPAPI and binds the encrypted record to its file and directory. It admits up to 64 owner records including retained revisions, 1,024 references overall and 4 MiB per encrypted generation. The request and response limits are 256 KiB and 1 MiB. A slot can expire after 24 hours without edits. Always generate a new secret for a new task. This assumes trusted software under the same Windows account.

A reader accepts a single validated generation or the newer of two adjacent validated generations. Incomplete stages are never listed. Corrupt committed state blocks updates. Preserve unrecognized files for inspection. Three occupied unverified staging slots can block writes. There is no power-loss guarantee. Rolling back Studio leaves the new inventory separate from the existing Batch list.

## Recheck saved Batch results

In **Agent → Reflex Batch**, select **Keep verified results on Shelf for 24 hours** before converting. Leave it unchecked for a one-time conversion. The first saved result of a new opted-in run replaces the previous list. A run that stops early can leave a shorter list of verified results.

Use **Check saved results** to verify up to 16 PNGs again, including after reopening Studio. Each check validates the original output location, directory and file identities, timestamps, size and digest. An expired, missing, moved, replaced, linked or altered file can appear as unavailable. Shelf does not search for it elsewhere.

**Forget references** clears the local list and keeps the images. Access expires 24 hours after each output is verified. Expiry does not erase the reference file. Studio keeps a single bounded list of opaque references with a private run key. No image bytes are stored in that list. Sharing activity with MCP exposes only Shelf event codes.

A local caller can opt in to a reference for a verified conversion and pass the reference and run key privately to `shelf inspect` over standard input. Protect both values as private data. Windows user protection and a matching run key guard this handoff. A process interrupted before replacement can leave an ignored temporary list. After restart, check the last committed list. Studio refuses to overwrite or forget a malformed list.

## Convert WebP images

**Preview a Shelf image in Agent** (Beta 1)

1. In **Agent**, choose **Try: Preview WebP → PNG**. Open **Shelf**, select a single WebP and choose **Add to Batch**.
2. Leave that one **From Shelf** row in **Reflex Batch**. Choose an existing output folder. Adjust the proposed naming and compression there.
3. Use **Try: Preview WebP → PNG** again, or enter `Prepare a PNG from the selected WebP` in **Ask Reflex** and choose **Preview task**. Review the full destination, dimensions and source size. Changing the request clears its preview.
4. The preview brings the destination and **Convert to PNG** into view together. Choose **Convert to PNG** only if you want that file. Studio rechecks the input and destination. If the file exists, choose another name or folder and preview again.
5. To return the result to your collection, turn on **Keep verified results on Shelf for 24 hours** before converting. Then use **Check saved results**. In **Show Shelf**, choose the collection and **Import last Batch**. Check the PNG with **Check file** or **Preview image**.

The request uses the item you added from Shelf. Pasting a path or selecting a row in another window cannot substitute for that step. For multiple images or files from a picker, use **Preview conversion** directly in Batch.

**Choose how to name the copies.** Keep **Original name** for the usual result, choose **01-name** for a numbered list or **Name and size** for pixel dimensions. Move a row up or down to change its number. Choose **Custom** to combine plain text with `{name}`, `{n}`, `{width}` and `{height}`. For example, the second item under `page-{n}-{width}x{height}` at 800 by 600 pixels becomes `page-02-800x600.png`. Leave off the extension. Only the new copies receive these names.

Review the filenames in **Preview conversion**. Matching proposed names block the whole list. Add `{n}` to distinguish them. Changing the template or reordering the list requires another preview. During publication, a late collision still stops the batch and leaves completed files in place.

Already collected a WebP? Select it in **Shelf** and choose **Add to Batch**. Studio checks the file, opens **Agent → Reflex Batch** and marks the row **From Shelf**. No output is created until you review the preview and choose **Convert to PNG**. To add another collected image, reopen Shelf and repeat.

If you edit the inventory, remove a reference, replace the file or let it expire, Batch can refuse a previous selection. Remove the affected row from Batch, refresh Shelf and add the current item again. The owner revision covers all collections for that owner. Editing a different collection under the same owner also invalidates the selection.

In **Agent → Reflex Batch**, choose or drop up to 16 static WebP files. Select an existing local output folder and a PNG compression setting. **Preview conversion** checks the inputs and proposed names without creating PNGs. Review the list, then choose **Convert to PNG**. Higher compression changes the encoding cost and size while preserving the decoded pixels.

Each verified row means the PNG pixels matched the decoded image and the published file passed identity, length and digest checks. An interrupted or unconfirmed row needs inspection. **Stop batch** stops further work. Completed files stay in place. A collision stops conversion without replacing the existing file. Resolve the cause and preview the remaining files again.

On NTFS, Windows removes the converter's temporary name when its handle closes, even after forced process exit. The [publisher](../src/batch/output.rs) adds the final name only after the PNG passes its checks. Both names briefly identify the same bytes. An interruption after publication can leave a complete file without a receipt. Inspect it before retrying. Other filesystems retain the previous rename path and may keep a partial file after forced exit. There is no folder sweep or power-loss guarantee.

Use ordinary local inputs up to 8 MiB, 8,294,400 pixels (4K UHD) and 8,192 pixels per side. Animation, ICC profiles, EXIF, XMP, links and cloud placeholders are unsupported. The original files stay in place. Use **Logs → Batch** for progress events.

For `batch webp-png`, omit `naming` for the original contract or use an object such as `"naming":{"pattern":"{n}-{name}","position":2}`. Use a 1-based position from 1 to 16. The [native renderer](../src/batch/naming.rs) accepts up to 128 UTF-16 code units in a template and one Windows filename up to 255 units including the extension. No path components, scripts or environment expansion. A source containing braces is literal. Repeat the identical template and position on conversion. The approval binds them even when another combination would give the same filename. The single-file command cannot predict collisions with other proposed requests. Studio checks the entire list before enabling conversion.

The local `batch webp-png` input accepts either the existing explicit path or a Shelf object in `source`. Supply `owner`, `revision`, collection `id` and `item` from the exact selected inventory. Use a single UTF-8 JSON line on stdin and keep input open until the reply. Never include owner keys in command lines or logs. For conversion, repeat the same source, destination and compression with the preview's `expected` value. The proof binds the selected receipt and cannot be reused as approval for a path. The worker checks the pinned source and digest, then rechecks the owner revision and lease under the inventory lock at publication. The lock is released during image processing. See the [owned Windows acceptance](../tasks/Test-ShelfInventory.py).

Find the latest comparison under **File Intelligence → What changed?**. The [Delta guide](FILE-INTELLIGENCE.md#what-changed) explains the checkpoint and coverage limits. In **Logs**, select **Delta**, **Chrome** or **Media Hunter** to follow operations. Optional [local MCP activity sharing](MCP.md#read-current-studio-activity) lets a developer request recent event codes and counts while Studio is open. The tools work locally with sharing off.

To check the effect of a conversion, save a checkpoint of the output folder first. Keep verified Batch results on Shelf, refresh the folder and choose [**Match Batch outputs**](FILE-INTELLIGENCE.md#match-batch-outputs). Studio separates matching additions from other changes. Automatic comparisons leave saved results alone.

Start with [Getting Started](WINDOWS-DOWNLOADS.md) for Beta 1. See the [screenshot gallery](SCREENSHOTS.md) for capture revisions and the [capability catalogue](FEATURES.md) for development-only features.

**CS 1.6 & Control** runs the owned loopback lobby in the Play section. Choose **Start local teammate**, open the client, join T or CT and press **H** in the game. Stop and restart stay in the same workspace. Learning shows the server's acknowledged mode and policy. New fits remain inactive pending independent comparison. Vision offers selected-window capture and an optional detached stream. Offline Practice and Shared Control are available from the advanced section. See the [owned lobby qualification](CS16-PLAYABLE-TEAMMATE.md) for tested behavior and limits.

### Shared Control in private practice

Only use this experimental tool with everyone’s consent. In **CS 1.6 & Control**, join the private Studio server, choose a team and use **Connect Reflex to CS 1.6**. Keep F9 in **Manual**. Open **Diagnostics & Replays → Advanced fixtures and Shared Control → Open Shared Control tools**. Opening it does not start playback. Return to the same player window before the action starts. Press **F12** or **Ctrl+Alt+P** to stop.

If the player, life, client window or server changes, close the tool and open it again from Studio. A missing, stale or disconnected selection blocks input. LAN sessions, spectators and a standalone script launch do not grant control. Ordinary play is independent. A Windows fixture exercised the checks with two hidden windows and no real input. The final Windows foreground check and operating system dispatch are separate operations.

The primary launcher opens a WPF window at **Overview**. **Agent** and **Queue & History** are native WPF workspaces. The remaining runtime panels and workflow configuration dialogs reuse the existing authorized WinForms handlers in the same process. Appearance and Companion & Widgets retain their native WPF workspaces. The .NET Framework 4.8 host uses the .NET SDK's C# compiler and keeps the original single-instance routing.

- **Overview** shows the local queue state, the current task when present, recent activity and the latest terminal evidence. **Ask Reflex** previews supported folder checks and extension changes before submission.
- On Beta 1, **Local queue** opens all tasks. **Approval & readback** selects a pending approval or the latest completed entry, leaving the decision to you. **Paste** inserts a task description. **Enter** previews it, **Shift+Enter** adds a line, and **Ctrl+Z** restores a draft after trying an example.
- [Connect Chrome](CHROME-LOCAL-PAGE.md#check-a-chrome-window-from-studio) appears on **Overview** and at the top of **Agent** in Beta 1. Paste the private code in the Chrome extension. With a saved pairing, use **Media Hunter → Review Chrome image** in the same place. **Refresh summary** asks Chrome for a current observation. Preview 6 keeps the connection under **Agent → Chrome window summary**.
- **Agent** exposes the supported workflow presets and a background execution preference. Foreground Notepad actions require access to the active editor and are disabled in background mode.
- **Queue & History** filters the local queue and shows the selected task's outcome, verification, and available actions. A verified folder report can still record missing files. Approvals, cancellation, report readback and continuation use the existing queue contract.
- **Find action** or **Ctrl+K** opens the command palette. **Stop task** stays in the workspace header.
- **Appearance** starts with Nord, Ultra, Sun, Advanced glow and Cursor glow on a fresh profile. Studio keeps previously saved choices. Emerald Current and Graphite Pulse remain available alongside the 45 imported themes. The **Visual Effects** master switch, Performance preset and OS reduced-motion preference stop continuous ambient rendering. On main, **Ultra** draws the title ribbon with the [embedded Silk shader](../ui/Shaders/Silk.hlsl) on compatible hardware. Balanced and software rendering use the existing vector curves. The shared decorative clock stops while Studio is inactive, hidden or minimized. The desktop Companion has independent settings.

**Skill Flow** reads the installed runtime catalogue, provides skill and category search, and displays the four-step and six-step text compositions with typed input and output ports. **Configure composition** uses the existing request preview and approval flow. **Replay statistics** opens the existing ability to inspect saved observations in another ReflexCore installation.

The [Command Center](STUDIO-COMMAND-CENTER.md) groups the workspace rail, task composer, verification stages, runtime status and recent activity. Agent supports inline handoff staging with approval in Queue & History. Skill Flow draws the dependencies of the existing compositions on a zoomable canvas.

See [Studio design and qualification](STUDIO-LIVING.md) for the earlier rollout and baseline observations.

| Source component in zxcLagLab | ReflexCore integration |
|---|---|
| Themes, StudioMaterials, ThemeStyles | Original 45 themes, WPF control templates, theme colors and material buttons |
| StudioShell | Adapted navigation rail, original navigation template, compact layout, page history, visible stop command |
| AppearanceStudio | Original theme tile and vector preview, category filters, material density, artwork selection and typography |
| Controls, Motion, Fx, HackerRain | WPF switches, slider, responsive card layout, spring scrolling, click feedback and opt-in animated background |
| WindowChromeUi | Adapted themed caption with accessible minimize, maximize and close controls |
| Generated artwork | Six project-owned, metadata-stripped PNG resources used for wallpapers and material textures |
| Existing ReflexCore operator controls | Models, Diagnostics, Shared Control, Citadel and OpenAI pages use WindowsFormsHost. Native Agent uses the existing workflow handlers. |

Selecting a theme updates both WPF resources and the hosted page colors. Only an allowlisted theme name is written to the existing per-user theme setting. Other appearance adjustments currently last for the session. Artwork decodes at bounded widths. Opening the agent page does not construct the theme gallery. The WPF host retains the original action handlers and authorization checks. The network test engine, capture drivers and packet-editing pages belong to the other product.

## Usability

Design every user-facing workflow so Steve Jobs would be satisfied with its usability.

Start from the user's goal. Put routine actions first, then progressively disclose configuration. Consolidate overlapping actions and reduce clicks, scrolling and decisions. Optional background work should leave routine controls available. Every loading state needs a bounded conclusion, and each user-facing error needs an actionable recovery. Preserve keyboard access, accessible state, readable typography and responsive layout. Verify the actual interaction at ordinary resolutions and display scaling, including failure and cancellation.

In **CS 1.6 & Control**, expand **Integration & Setup** at the bottom of the page and select **Check integration** to audit the installed files. **Automatically check integration** defaults to off and stays saved. When enabled, Studio can audit once per session on the visible CS page if there is no usable previous result for the current selection and build. Opening the page again does not repeat an audit. Select **Check integration** to audit on demand. A saved result shows its previous check time. Server startup performs its own integrity and compatibility checks.

### Verification

Studio's one-shot folder, field-review, Shelf, and Media Hunter requests share an owned-child pipe supervisor. The request deadline includes feeding stdin, reading bounded output, and waiting for exit. Excess output is drained but never accepted as a partial receipt. On cancellation a foreground image save or conversion can still return its terminal receipt after EOF; Studio does not submit it twice. The persistent subject-ranking session and background download queue retain their separate owners.

The portable process fixture runs with `dotnet run --project tasks/OwnedRequestPipe -c Release`. It drives the Studio adapters against a disposable local child and checks blocked input, oversized diagnostics, progress lines, and cancellation receipts without starting a model or accessing a desktop. It is not a GUI qualification.

The **Companion & Widgets** page includes Character, Editor, Movement, Classic, and Advanced sections. Edits save automatically and apply to the running overlay. In Editor, choose parts from the wardrobe and use Apply to save them as a Custom character. The themed title bar and theme animations stay saved across Studio sessions. Drag Classic from its background or text when it is unlocked. See [runtime setup and model requirements](REFLEXCOMPANION.md).

Studio can display defaults when a shared preference file cannot be read. Changing one setting does not replace an unreadable, malformed or oversized preference file with those defaults. Back up the affected file and restore a valid JSON object before retrying the change.

Open the ReflexCore tray icon and choose **Widget → Show Classic**, **Show ReflexCompanion 3D**, or **Show Both**. Classic shows the hardware and Ollama metrics. With both visible, the 3D bubble reports work and the queue. **Ctrl+Alt+H** shows or hides Classic. Use **Widget → 3D mouse interaction** to restore the avatar’s drag and context menu after enabling click-through.

The **Companion & Widgets > Advanced > Windows activity notifications** toggle controls the Windows PowerShell 5.1 notifications from ReflexCore. It defaults to off. Opening the 3D companion keeps the current Classic widget visibility.

**Appearance → Smooth scrolling** controls both the theme gallery and the scrollable hosted pages. The hosted pages reuse the same damped spring as the zxcLagLab gallery. Lists, model pickers and numeric editors keep their native wheel behavior.

Select a local VRM or GLB in **Companion & Widgets**, or use **Edition** to choose between the installed Original and Midnight VRMs.

The **Agent** page submits workflow requests to the tray. Open **Queue & History**, select the entry, then use **Approve selected** or **Cancel selected** when available. For a folder check, confirm the listed paths and checklist digest. If they differ, cancel the job and submit a fresh check. Studio checks the report bytes before offering the next step. The WPF smoke checks the queue commands in an isolated workspace. See [queue and recovery](QUEUE.md).

After a restart, select an interrupted **Compose text** task in **Queue & History**. For supported jobs, [the inspector](QUEUE.md#review-an-interrupted-composition) shows when the tray checked each copy and what it found. Review the destination before starting again. Recovery never repeats the job.

Build with `dotnet build ui/ReflexCore.Studio.csproj -c Release`. The launcher builds the assembly when it is missing. After editing UI sources run the build again. The Windows UI smoke shows the real window, navigates the hosted and native workspaces, opens Appearance, switches all 47 themes in memory, filters the gallery, checks compact navigation and both caption modes, and checks history. It does not write the operator's theme preference.

~~~powershell
powershell.exe -NoProfile -STA -File .\tools\ReflexCore-ControlCenter.ps1 -UiSmoke
~~~

In one stationary Agent-page measurement, about eight seconds per build, the previous shell consumed 203 ms of process CPU and peaked at 106.6 MiB working set. WPF Studio consumed 125 ms and peaked at 160.3 MiB. The measurement includes the PowerShell host. The memory increase was 53.7 MiB. Tests covered the current Windows desktop and two window widths. Additional per-monitor DPI configurations and screen readers have not been qualified.

For an installed smoke check of another workspace, start a new Studio process
with `REFLEXCORE_FILE_INTELLIGENCE_DISABLED=1` in the launching process environment.
That Studio session omits File Intelligence, indexed Agent actions and startup
monitoring. The Chrome heading task is available in this mode. The override is
for a fresh Studio process and does not change any saved settings.

See [emergency stop and the application allowlist](EMERGENCY-STOP.md).

### Skill library

Open **Agent > Skill library** to view built-in experimental skills, their inputs and verifiers, and the movement observations stored in the local SQLite database. Counts refer to bounded replay samples, not completed user tasks. **Choose installation** reads another local ReflexCore installation with an existing database. The library opens the database read-only through the same engine command as the CLI, `reflexcore.exe learning registry`.

On **Agent**, use **Ask Reflex** for a file check or extension change in English or Russian. An example button fills the editable request. **Preview task** opens the folder and review flow. Demo actions are grouped above the queue.

## Typography Studio

Open **Appearance → Typography Studio** to browse the curated collection and change type roles live. See [the collection, coverage and attribution](STUDIO-TYPOGRAPHY.md).

## Navigation history

Use the arrow above **MCP settings** to go back. The arrow stays visible when the page list scrolls. Studio brings the active page into view after navigation or resizing. Decorative elements must never take layout priority over functional controls. The sidebar animation uses space left by the page list. Mouse buttons 4 and 5 move backward and forward. Middle-click anywhere in the active Studio window, including buttons, menus and hosted panels, to switch between the last two pages. A new window uses up to 1440 × 928 logical pixels within your work area. On shorter displays, scroll the page list with the wheel or use the keyboard. The scrollbar stays hidden. Right-click the arrow to choose a visited page. Studio keeps up to 64 visits in the current window. Opening another page after going back starts a new forward history.


## Logs

Select **Tray** in the component filter to check for delayed status updates, queue or display interruptions and recovery. A delayed status can arrive after a task finishes. Check **Queue & History** for its receipt before trying the task again. Studio can only observe a delay in status publication once the tray can write again.

Open **Logs** under **Engineering** to inspect Studio startup, owned CS 1.6 lobby transitions and ReflexVision capture. Filter by **ReflexVision** to see capture start, the first fresh preview frame, detached preview opening and terminal reasons. Preview events use a generated session ID and elapsed time. Window titles, process details and frame data stay out of the log. **Enable logging** is on by default and persists across Studio restarts. Disabling it stops recording new optional events. Execution receipts, safety data and recovery records follow their existing retention rules.

The last 512 entries are kept in memory per Studio session. Each entry has a UTC timestamp with milliseconds, severity, component, event name and message. Lobby events can also include the temporary session ID and elapsed time since launch. Safe event descriptions are defined by the producer contract. The viewer does not ingest raw server logs, dialog bodies, account information, user paths or child process output. Older entries are evicted and counted. No data leaves the machine automatically.

Filter by component, severity or text. **Pause display** keeps the displayed snapshot stationary while collection remains enabled. **Clear view** hides earlier entries from the display. **Copy selected** copies the selected messages. **Copy all** and **Save log** use all current retained messages, regardless of filter or view state. Saving opens the standard Windows dialog and writes UTF-8 text.

The initial producers are Studio startup and owned CS 1.6 lobby lifecycle. Other components require individually qualified producers before their events appear here.
