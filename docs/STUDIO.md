# ReflexCore Studio

## Recheck saved Batch results

In **Agent → Reflex Batch**, select **Keep verified results on Shelf for 24 hours** before converting. Leave it unchecked for a one-time conversion. The first saved result of a new opted-in run replaces the previous list. A run that stops early can leave a shorter list of verified results.

Use **Check saved results** to verify up to 16 PNGs again, including after reopening Studio. Each check validates the original output location, directory and file identities, timestamps, size and digest. An expired, missing, moved, replaced, linked or altered file can appear as unavailable. Shelf does not search for it elsewhere.

**Forget references** clears the local list and keeps the images. Access expires 24 hours after each output is verified. Expiry does not erase the reference file. Studio keeps a single bounded list of opaque references with a private run key. No image bytes are stored in that list. Sharing activity with MCP exposes only Shelf event codes.

A local caller can opt in to a reference for a verified conversion and pass the reference and run key privately to `shelf inspect` over standard input. Protect both values as private data. Windows user protection and a matching run key guard this handoff. Code already running as that user can access that user's settings. This first Shelf integration covers verified Batch PNGs only. Shared collections, a floating Shelf and general Agent inventories remain future work.

## Convert WebP images

In **Agent → Reflex Batch**, choose or drop up to 16 static WebP files. Select an existing local output folder and a PNG compression setting. **Preview conversion** checks the inputs and proposed names without creating PNGs. Review the list, then choose **Convert to PNG**. Higher compression changes the encoding cost and size while preserving the decoded pixels.

Each verified row means the PNG pixels matched the decoded image and the published file passed identity, length and digest checks. An interrupted or unconfirmed row needs inspection. **Stop batch** stops further work. Completed files stay in place. A collision stops conversion without replacing the existing file. Resolve the cause and preview the remaining files again.

Use ordinary local inputs up to 8 MiB, 8 megapixels and 8,192 pixels per side. Animation, ICC profiles, EXIF, XMP, links and cloud placeholders are unsupported. The original files stay in place. Use **Logs → Batch** for progress events. This development feature is absent from Preview 5.

Find the latest comparison under **File Intelligence → What changed?**. The [Delta guide](FILE-INTELLIGENCE.md#what-changed) explains the checkpoint and coverage limits. In **Logs**, select **Delta**, **Chrome** or **Media Hunter** to follow operations. Optional [local MCP activity sharing](MCP.md#read-current-studio-activity) lets a developer request recent event codes and counts while Studio is open. The tools work locally with sharing off.

This guide describes the current development Studio. Start with [Getting Started](WINDOWS-DOWNLOADS.md) for the published Windows package. See the [screenshot gallery](SCREENSHOTS.md) for capture revisions.

**CS 1.6 & Control** runs the owned loopback lobby in the Play section. Choose **Start local teammate**, open the client, join T or CT and press **H** in the game. Stop and restart stay in the same workspace. Learning shows the server's acknowledged mode and policy. New fits remain inactive pending independent comparison. Vision offers selected-window capture and an optional detached stream. Offline Practice and Shared Control are available from the advanced section. See the [owned lobby qualification](CS16-PLAYABLE-TEAMMATE.md) for tested behavior and limits.

The primary launcher opens a WPF window at **Overview**. **Agent** and **Queue & History** are native WPF workspaces. The remaining runtime panels and workflow configuration dialogs reuse the existing authorized WinForms handlers in the same process. Appearance and Companion & Widgets retain their native WPF workspaces. The .NET Framework 4.8 host uses the .NET SDK's C# compiler and keeps the original single-instance routing.

- **Overview** shows the local queue state, the current task when present, recent activity and the latest terminal evidence. **Ask Reflex** previews supported folder checks and extension changes before submission.
- **Agent** exposes the supported workflow presets and a background execution preference. Foreground Notepad actions require access to the active editor and are disabled in background mode.
- **Queue & History** filters the local queue and shows the selected task's outcome, verification, and available actions. A verified folder report can still record missing files. Approvals, cancellation, report readback and continuation use the existing queue contract.
- **Find action** or **Ctrl+K** opens the command palette. **Stop task** stays in the workspace header.
- **Appearance** includes Emerald Current and Graphite Pulse in addition to the 45 imported themes. The **Visual Effects** master switch, Performance preset and OS reduced-motion preference stop continuous ambient rendering. The shared decorative clock also stops while Studio is inactive, hidden or minimized. The desktop Companion has independent settings.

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

The **Companion & Widgets** page includes Character, Editor, Movement, Classic, and Advanced sections. Edits save automatically and apply to the running overlay. In Editor, choose parts from the wardrobe and use Apply to save them as a Custom character. The themed title bar and theme animations stay saved across Studio sessions. Drag Classic from its background or text when it is unlocked. See [runtime setup and model requirements](REFLEXCOMPANION.md).

Open the ReflexCore tray icon and choose **Widget → Show Classic**, **Show ReflexCompanion 3D**, or **Show Both**. Classic shows the hardware and Ollama metrics. With both visible, the 3D bubble reports work and the queue. **Ctrl+Alt+H** shows or hides Classic. Use **Widget → 3D mouse interaction** to restore the avatar’s drag and context menu after enabling click-through.

The **Companion & Widgets > Advanced > Windows activity notifications** toggle controls the Windows PowerShell 5.1 notifications from ReflexCore. It defaults to off. Opening the 3D companion keeps the current Classic widget visibility.

**Appearance → Smooth scrolling** controls both the theme gallery and the scrollable hosted pages. The hosted pages reuse the same damped spring as the zxcLagLab gallery. Lists, model pickers and numeric editors keep their native wheel behavior.

Select a local VRM or GLB in **Companion & Widgets**, or use **Edition** to choose between the installed Original and Midnight VRMs.

The **Agent** page submits workflow requests to the tray. Open **Queue & History**, select the entry, then use **Approve selected** or **Cancel selected** when available. The WPF smoke checks those commands using an isolated queue. See [queue and recovery](QUEUE.md).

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

Use the arrow above **MCP settings** to go back. The arrow stays visible when the page list scrolls. Studio brings the active page into view after navigation or resizing. Decorative elements must never take layout priority over functional controls. The sidebar animation uses space left by the page list. Mouse buttons 4 and 5 move backward and forward. Middle-click the arrow or the workspace background to switch between the last two pages. Right-click the arrow to choose a visited page. Studio keeps up to 64 visits in the current window. Opening another page after going back starts a new forward history.


## Logs

Open **Logs** under **Engineering** to inspect Studio startup, owned CS 1.6 lobby transitions and ReflexVision capture. Filter by **ReflexVision** to see capture start, the first fresh preview frame, detached preview opening and terminal reasons. Preview events use a generated session ID and elapsed time. Window titles, process details and frame data stay out of the log. **Enable logging** is on by default and persists across Studio restarts. Disabling it stops recording new optional events. Execution receipts, safety data and recovery records follow their existing retention rules.

The last 512 entries are kept in memory per Studio session. Each entry has a UTC timestamp with milliseconds, severity, component, event name and message. Lobby events can also include the temporary session ID and elapsed time since launch. Safe event descriptions are defined by the producer contract. The viewer does not ingest raw server logs, dialog bodies, account information, user paths or child process output. Older entries are evicted and counted. No data leaves the machine automatically.

Filter by component, severity or text. **Pause display** keeps the displayed snapshot stationary while collection remains enabled. **Clear view** hides earlier entries from the display. **Copy selected** copies the selected messages. **Copy all** and **Save log** use all current retained messages, regardless of filter or view state. Saving opens the standard Windows dialog and writes UTF-8 text.

The initial producers are Studio startup and owned CS 1.6 lobby lifecycle. Other components require individually qualified producers before their events appear here.
