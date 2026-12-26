# ReflexVision

ReflexVision provides a live preview for windowed Counter-Strike 1.6. The separately supervised Plant Drill controls a player in an isolated GoldSrc server.

[Project Oracle](PROJECT-ORACLE.md) and the game preview use the same [Studio capture owner](../ui/VisionPreview.cs). Each start binds one selected window, process creation time, helper and dispatcher subscription. Only fresh pixels from that session reach its observer. Oracle checks the measured client dimensions before OCR. The game viewer can mirror its own bitmap to a detached window. The pickers, detectors and permissions remain independent.

The [shared Rust library](../src/lib.rs) supplies the capture header to the Windows helper and World State. Oracle and the [standalone reader](../games/strategy/reader.rs) use the same spatial observer. Cargo runs the observer cases once under `--lib` and the separate framing check under `--test strategy_observer`. The standalone reader retains its FS01/FR01 protocol. It has no capture or input authority.

## Codex limit note

[Studio](STUDIO.md#keep-a-codex-reset-note) offers two sources. The original, local menu reader samples the visible lower-left corner of the foreground Codex desktop client at native screen resolution. At a 1280-pixel preview width, small timer digits could disappear. The shortcut prepares narrow profile, alert and usage strips for the existing [local label reader](../ui/WindowTextReader.cs). It checks the owning process, foreground, geometry, occlusion and final pixels before accepting the observation. This path requires no model or cloud service.

The [strip filters](../ui/CodexUsage.cs) write both views into one private BGRA buffer. The one-shot reader takes ownership of that buffer. Live previews still copy borrowed pixels. The foreground check compares only the selected source strips, with the same grayscale tolerance and no intermediate images.

In a local Windows Release comparison, all 32 generated buffers and 256 visibility decisions matched. Two process pairs in A/B and B/A order used four warmups and 23 measured calls per process. Per-thread allocations for preparing the two views fell from 2,144,072 to 1,072,024 bytes. Checking the same regions fell from 1,072,048 bytes to zero measured bytes. Preparation p50/p95 moved from 3.24/5.12 to 0.54/4.48 ms. These measurements exclude capture, OCR and note publication. The first debug reader request exceeded 650 ms. Both subsequent debug reads and both Release reads of generated blank frames completed within the deadline. None of these tests used an account or established recognition accuracy.

The optional [direct reader](../ui/CodexResetReader.cs) binds the bundled client to the Windows Codex package family. A shortcut samples only the 204 × 44 DIP footer for an optional display name. The Studio button needs one Codex desktop client and reads no pixels. One private stdio exchange requests `account/rateLimits/read` with a 12-second cancellation deadline. Only a source-bound Codex bucket with known window lengths and future reset times can update the note. The reader distinguishes accounts using a shortened digest of the returned account identifier. It sends no profile request. If the client omits the identifier, direct reading stops.

Each available window is keyed by account tag and duration. Both rows are prepared in memory and published in a single replacement. Opening Notepad recalculates existing countdowns locally. Turning direct reading off restores the original menu workflow. The following optical checks apply to that workflow.

Each label request has the original 650 ms image lifetime. If a frame expires, the shortcut can take one new sample within the existing four-second request. It discards both earlier passes and checks the owner, focus, window area and the visible strips again. Any change beyond the pixel tolerance aborts that attempt. Profile or timer disagreements do not trigger recovery. Only a final stable result reaches the writer.

[Timer matching](../ui/CodexUsage.cs) associates the tooltip with one of two visible rows. Account names must agree across readings. A displayed short-window clock can corroborate a relative timer to within one minute. A missing AM/PM marker alone cannot establish a deadline. An absolute time without a matching account and period is insufficient. No token, account switch, mailbox access, chat export or persistent screenshot is involved. [The note writer](../ui/CodexNote.cs) verifies the document again before replacement and checks the published bytes. Its scope is one existing local UTF-8 file of up to 64 KiB with up to 64 rows. No external client receives these observations.

## Optional Oracle text recognition

**Read text** starts one local [Rust reader](../src/world/visual/labels.rs) when a fresh frame is available. Studio lends no window handles to OCR. The worker consumes pixels through a private pipe, uses the installed Windows recognition language and returns tentative readings in capture coordinates. **Light on dark** selects a high-contrast filter for bright lettering. The enlarged single-channel image is limited to four million pixels. Once a result is available, the preview checks that each region still has the same pixels. Title, image and reading data are excluded from operational logs.

The request is `ROW1`, a 32-byte ASCII session ID in hexadecimal, a single 0 or 1 for the light-text filter and one live RVF1 packet. The response is a little-endian 32-bit byte count followed by up to 32 KiB of UTF-8 JSON (`reflexcore.world.labels.v1`). The reply must match the session, generation, sequence, capture clock, dimensions and filter. At most 48 labels carry half-open rectangles and up to 96 UTF-8 bytes each. A partial response can omit text. A stale response carries no words. The 650 ms deadline applies to the captured frame even when its pixels match a later frame.

The reader projects all four corners using the [Windows OCR text angle](https://learn.microsoft.com/en-us/uwp/api/windows.media.ocr.ocrresult.textangle?view=winrt-28000). Boxes round outwards only after rotation about the image center and scaling back to capture pixels. Out-of-bounds projections are rejected. The matching Studio build requires the additive `spatial` object on observed readings and checks its length, identities, frame references and bounds. Deploy or roll back the reader and Studio together.

**World State** shows an ephemeral [label layout](../src/world/visual/spatial.rs). The worker retains one previous reading for comparison. Equal spelling, at least 75% intersection over union and a unique match in both directions are required. The first sequence and one-based ordinal identify a local run of matches within this source, generation and reader. Numbers and neighbors are hints. They cannot establish account state, object identity or action authority.

A new reader, geometry change, partial reading, expired observation or gap over 650 ms interrupts continuity. So can a nearby English interruption phrase or a change of at least 36 luma levels in 48 of 192 sampled areas. Four points per area limit work and can miss local changes. These signals can only inhibit a match. Studio checks the pixels for both sides of any displayed relationship. Unmatched text is never supplied from history. Stop retires this state.

The optional `spatial.fields` array refers to labels in this result using one-based `words` and `value` ordinals. The `unit` is number, percent or quantity. The [native grouping pass](../src/world/visual/spatial.rs) requires the same adjacency and identities in both readings. It withholds the list for duplicate names, shared words or more than six eligible fields. Each name has one to three short English words. Counter-only mode never supplies a proposal. An unavailable group leaves the ordinary OCR display intact.

[Studio review](../ui/OracleFieldReview.cs) holds the goal, reader instance, capture, generation, dimensions, field order, identities and observed spellings in memory. It sends a separate typed [proposal](COGNITIVE-ROUTER.md#reviewed-visual-fields) only on request. The [view](../ui/OracleFocus.cs) revokes a proposal when its evidence changes. No external window receives an overlay or input.

**Small counters** switches the same per-view reader to `world read-counters`. It accepts ROW1 only with the bright flag set and returns `reflexcore.world.counters.v1` with scale 1 in source coordinates. Studio rejects a reply from the other mode. Changing modes disposes the worker, clears boxes and starts a fresh comparison. Prompt recognition is off in this view.

The [detector](../src/world/visual/counters.rs) groups bright neutral runs over darker pixels and builds one bounded Gray8 image of candidate regions. It stops on dense images and limits the page to 48 regions and 1.5 million pixels. Numeric eligibility is checked after OCR so discarding an ambiguous cell cannot rearrange adjacent cells. Each reported box must have a single well-contained reading. A detached stem, partial provider response or split word can suppress a reading. The worker accepts x, X or × with one to five digits, or an integer percentage through 100. Bare numbers are omitted. No screen location, title or prior value seeds the search. These are tentative measurements. A [misread digit](BENCHMARKS.md#small-counters) can still satisfy the grammar.

[Studio](../ui/WindowTextReader.cs) permits one OCR request in flight. Ordinary readings start at least 500 ms apart. During field review, inference or a live highlight, Studio can submit a newer frame once the previous capture is 350 ms old and at least 250 ms have passed since submission. This leaves time for frame delivery and recognition within the same 650 ms evidence limit. It does not keep a stale reading alive. There is no timer that resubmits a still frame.

A completed reading wakes the same coalesced dispatcher as capture. A wake carries no image and cannot advance the frame sequence. If no repaint followed submission, the exact submitted copy is still eligible while the display is current. If a newer frame is displayed, the reader borrows that frame and compares each original word region before painting. Stop detaches delivery. A late completion cannot publish pixels into another session.

A 4.5 second deadline retires an unresponsive reader independently of the capture worker. Turning recognition off, changing the filter or stopping observation disposes the owned reader. OCR can miss, misplace or misread words. It grants no permissions and provides no evidence that a control is enabled. See [measurements and limitations](BENCHMARKS.md#game-x-private-laboratory-test).

## Selected-window capture

From the project directory, run the launcher below to choose a source explicitly. The selected-window backend previews the explicitly chosen GoldSrc window. It does not publish to the control relay. The foreground compatibility backend still requires an owned lobby or verified local listen server. A synthetic source is available without a game.

```powershell
powershell.exe -STA -NoProfile -File tools/ReflexCore-ReflexVision.ps1 -Capture Window -PreviewFps 15 -DetectionFps 0
```

Keep the selected game window rendered and non-minimized. Detection can run at a separate rate or stay off while preview continues. Add `-StreamView` to open a clean view. Source loss requires a fresh selection. The inline Studio preview uses selected-window capture. Select **Detach preview** to open an independent stream window that shares the same capture session and detector. Its context menu offers Clean stream view, Always on Top, person detection and Stop Capture. Closing Studio stops its stream. Minimizing Studio leaves a detached stream running.

**Start Dev test** reports preview availability separately from player control. Studio checks the detached surface against the selected camera, current capture generation and fresh frame during its existing status update. An open window or an earlier frame is insufficient to report a live presentation. When the evidence is unavailable or conflicts, Studio reports the preview state while retaining independently confirmed player-control status. The readback runs without starting or restarting capture, activating F9 or making model requests. If capture ends after opening the stream, restart Dev test to start another capture.

Windows Graphics Capture requires Windows 10 version 1903 or later and Direct3D support. A locked release build produces the native companion at `target/release/reflex-vision-capture.exe`. The process creation time and HWND owner must match the selected source. The helper delivers a verified client rectangle, source generation, sequence and monotonic capture time. Preview 6 uses two reusable pixel buffers. The current source also allows the producer to advance while a reader holds a buffer. The optional person detector runs separately in a supervised job and drops results more than 350 ms from capture or from another source generation. Generic detections carry no team or verified player identity. Purple person boxes are labeled **Visual person**. The status distinguishes detection off, initialization or failure, stale results and a recent result with no candidates. A stock opaque console suppresses detections.

### Frame validity and detector recovery

**Main, after Preview 6.** A still picture in the standalone viewer can remain visible while the same non-minimized window and the capture helper are responsive. A heartbeat confirms only that the helper is responding. Studio requires a capture within 700 ms for its detached presentation check. The person overlay has a separate 350 ms limit. No frame or detection grants control of the source.

If Studio is busy when the first picture arrives, the preview can display that unseen sequence once after an idle heartbeat. The capture time and each consumer's freshness limit stay in force. A reset discards the old pixels. A disconnect between complete packets indicates a lost source. A partial header or image is a protocol error.

- The RVF1 header and BGRA pixel layout are unchanged. The capture helper keeps the original [compositor time](https://learn.microsoft.com/en-us/uwp/api/windows.graphics.capture.direct3d11captureframe.systemrelativetime) in 100 ns units. On one Windows host a frame arrived up to 10.52 ms before its timestamp. The producer can wait once for a lead of up to 1/60 s after releasing the mapped surface. It checks the clock, window and crop again and drops a frame if the time is still in the future. A receiver rejects future or non-increasing capture times, nonpositive generations, reversed generations, repeated sequence numbers and geometry changes inside one generation. The separate JSON relay checks UTC milliseconds and refuses future and expired observations.
- A session lends one buffer synchronously and never rewrites it while borrowed. The reader can alternate the other two slots. A third buffer is allocated only on overlap. Callers must copy what they need before the callback returns. The WPF dispatcher queues at most one update per active subscription. A 100 ms timer checks for Stop, stale overlays and helper loss during silence. Queued work from a retired subscription cannot paint a replacement.
- A new geometry generation, helper loss, protocol fault or Stop drops the capture slot references. After two seconds without a usable image the next idle heartbeat drops the slots too; metadata can still identify a healthy static display, but cannot supply old pixels. A callback already borrowing a frame keeps its private reference until it returns. Unchanged heartbeats still refresh liveness and notify packet listeners without scheduling redundant WPF redraws. OCR readiness, new images, state transitions and the UI expiry timer remain independent. This bounds session-owned pixel storage; it is not a process working-set guarantee.
- One optional detector request can be pending. Startup and response share a five-second deadline per request. A timeout retires the owned Windows job. A single restart requires confirmed worker exit and a newer fresh frame. After another timeout, turn detection off and on to retry. Malformed results fault the detector. An empty successful detection and an unavailable detector are separate states.

The eight-packet idle-storage fixture sends two 160 × 96 pictures, four heartbeats, a new full-size picture, and a 32 × 16 resize. Compared with the prior reader, retained slot bytes after the idle deadline went from 122,880 to 0; after the resize, from 63,488 to 2,048. All eight packet notifications remain; five are relevant to presentation. The fixture keeps a synchronous pixel loan open across idle retirement and verifies it remains unmodified. These figures concern fixture allocations and notifications, not a physical GPU, OCR latency or Windows RSS.

Run `tasks/Test-ReflexVisionLifecycle.ps1` in Windows PowerShell for the generated packet and UI dispatch checks. Add `-IncludeDetector` on a configured PC for a held test worker. This verifies recovery without loading model weights. See the [Windows measurements](BENCHMARKS.md#reflexvision-frame-delivery).

### Perception findings

The [Studio event handler](../ui/VisionPreview.Events.cs) checks Stop and terminal status even when a window stops repainting. A resize or graphics reset can recover within the session. If the stream closes during recovery, select a visible source again. Three seconds without a packet marks the helper unresponsive. A later generation always starts with a new bitmap.

Sharing the presentation code keeps these rules consistent without introducing a global stream. Sharing the live helper between independently selected windows would also couple their Stop actions. The [packet fixture](../tasks/vision/Lifecycle.cs) checks generation changes while a consumer holds a frame and verifies a displayed pixel. It exercises no game input.

The source baseline for these checks is `3f28978`. Experimental stages remain separate from the public installer.

| ID and priority | Source and evidence | Correction and verification gate |
| --- | --- | --- |
| RC-AUD-009 · P0 | `VisionPersonDetector.Submit` never accepted another request after held startup or response. A malformed RVF1 header faulted `VisionFrameSession.ReadPackets` with a prior frame still live. | Reproduced and corrected. The Windows tests require retirement of the exact worker, one fresh retry, a terminal second timeout, an independent reader and no stale output. |
| UP-01 time · P0 | `VisionFrameInfo.AgeMilliseconds` clamped a future time to zero. A strict reader alone lost a real WGC stream. `src/vision.rs::decode` accepted a future UTC value. | Keep the producer time, defer briefly or drop, reject invalid input at the consumer. The fixture checks generation, time and dimensions. Real window checks cover resize, minimize, restore and loss. A simulated reset does not establish hardware recovery. |
| UP-01 delivery · P0 | `VisionFrameSession.WithLatest` ran a slow consumer under the reader lock. A 25 ms hold blocked publication. A periodic WPF timer also missed updates. | A synchronous buffer loan and coalesced dispatcher notification pass the held-pixel, latest-frame, disposal and bitmap readback checks. |
| RC-AUD-048 · UP-01 matching · P0 | A cancelled comparison could still show a result and write vectors. The header omitted the matching handler. Cache serialization also ran after the last owner check. | [Matching lifecycle](CHROME-LOCAL-PAGE.md#find-saved-images-by-subject). Exercise local and header Stop, held worker exit, no late publication, normal retry and selection changes. |
| RC-AUD-049 · UP-02 · P0 | The Rust World State fixture accepted inconsistent transitions and had no header-time witness. | [Frame evidence](#world-state-frame-evidence) binds the subsequent readback to a single source, session, frame and deadline. Malformed-input tests are distinct from live WGC qualification. |
| UP-03 and UP-04 · P0 | [Native CLIP](../src/vision/clip.rs) accepts bounded decoded image data and short descriptions. The media adapter owns selection, file checks, caching and delivery. | [Short-lived CPU sessions](CHROME-LOCAL-PAGE.md#refining-a-subject-search) retain the pinned models, crop and scoring rules. [Paired checks on eight photographs](BENCHMARKS.md#media-hunter-refinements) preserved all 32 multilingual rankings. No live-window inference or input authority follows from this change. |

The Windows two-window paint fixture passed foreground ownership, occlusion exclusion, resize generation, minimize/restore and source loss. On Windows build 26300, ten controlled updates at a 30 FPS cap yielded 18.75 updates/s with a frame-reader age of 16.47 ms p50 and 17.29 ms p95. This sample measures the reader for a synthetic paint workload. Game performance, Sandboxie identity and background game rendering require separate qualification. [Window capture interop](https://learn.microsoft.com/windows/win32/api/windows.graphics.capture.interop/nf-windows-graphics-capture-interop-igraphicscaptureiteminterop-createforwindow) and [frame-pool documentation](https://learn.microsoft.com/windows/apps/develop/media-authoring-processing/screen-capture).

A repeat run on the same host yielded 25.30 controlled updates/s, 7.52 ms p50 and 24.62 ms p95. An isolated GoldSrc window delivered 150 nonblank 480×360 frames in five seconds at a 30 FPS cap while showing a connection screen. The frame contents stayed static. These samples do not establish active match capture with a separate game client in the foreground.

A subsequent owned Dust II test captured a menu-free Sandboxie spectator while a separate direct client held foreground. The spectator was identified by its process and server role. The 15 FPS cap delivered 93 frames in 6.5 seconds, 14.29 FPS, with capture-to-reader ages of 32.56 ms p50 and 45.30 ms p95. Detection was off. These figures measure capture and reading in that short run. The separate WinForms fixture measures occlusion exclusion and source replacement. The match sample did not measure total game and detector load.

The standalone moving WinForms preview completed 20 measured frames per backend with a 15 FPS cap and person detection disabled. Windows Graphics Capture delivered 14.75 FPS at 38.46 ms p50 and 74.30 ms p95 capture-to-paint age, with 26.50% of one CPU core and 101.22 MiB of peak private memory in the preview host. Foreground Direct delivered 12.83 FPS with 9.13 ms p50 and 9.52 ms p95 grab-to-paint time, 19.05% of one core and 99.93 MiB of peak private memory in the host. The timing origins differ, and these process samples exclude the native capture helper and GPU load.

Run `powershell.exe -STA -NoProfile -File tasks/Test-ReflexVisionWindow.ps1 -AllowVisibleFixture` to repeat the measurement on an unlocked desktop.

### Selected-window lifecycle regression check

A disposable Studio and two real loopback GoldSrc clients were started on the Windows host. The detached WPF window remained visible and had no Win32 owner after the Studio window was confirmed minimized. The detector status still reported 3.0 fresh results per second at a 5 Hz setting. The separate 15 FPS run on an active Sandboxie game window returned 18 fresh detector results and person-candidate boxes in 56 of 70 measured frames.

The two-client sample used 40 measured frames at each preview ceiling with detection requested at 5 Hz. Actual preview rates were 5.01, 14.69, 27.71 and 32.25 FPS for the 5, 15, 30 and 60 FPS ceilings. Fresh detector results including warmup were 23, 11, 5 and 1. Capture-to-reader age p95 was 211.55, 87.22, 49.00 and 35.55 ms. This latter scene returned no person candidates at any ceiling. It verifies worker results at each rate and does not establish detection recall. Preview CPU measurements exclude the worker, the native capture helper and the game. An actual OBS session and manual Sandboxie window dragging were outside this check.

## Legacy desktop compatibility and fixtures

The detached launcher defaults to `-Capture Direct`. Use `-Capture CpuScale` to select desktop capture with CPU scaling. Keep the game foreground and unobstructed. Leave room beside or below the game for its preview. **Stop Capture** or the PowerShell stop action closes the preview. **Ctrl+Alt+F10** triggers [emergency stop](EMERGENCY-STOP.md). The compatibility path checks an owned lobby or single-human loopback listen server.

**Start Offline Plant Drill** opens a second panel with the real position of the ReflexCore player, the route and the controller's progress. The fixture launches a dedicated loopback server with no human clients. The player moves through ordinary game ticks and holds Attack with C4 equipped inside an engine-confirmed plant zone. The Rust result requires the owned actor's plant event. The panel's Stop button cancels that run. The movement display is a route view, while ReflexVision displays video from a windowed client.

### Replayable offline match

**Play Offline Match** opens the owned-server match panel. Select Dust II for automatic adversarial practice or **Original lab (saved route)** for the replay regression. The original preset starts an owned loopback instance of de_reflex_lab. ReflexCore navigates the route, plants C4, and uses normal Glock input against a local AMX fixture defender. The defender patrols and attempts to retake the site after the plant. No stock difficulty is implied. The panel requires an independent GoldSrc log containing the selected actor's plant, CT bot kill and same-round Terrorist win.

The match starts an HLTV recorder on the next port after the practice server. **Copy spectate command** copies the loopback-only console command for live viewing. **Recordings** opens the saved HLTV demo and its redacted result in the local replay directory. To replay from a separate client, place `de_reflex_lab.bsp` in `cstrike/maps`, place the recorded `.dem` in `cstrike` and run `viewdemo <recording-name>` in the game console. A recording is saved only after the game's HLTV recorder finalizes the directory.

Build and enable the current practice plugin in the isolated lab. The match requires the Hamsandwich AMX Mod X module and the lab's `hltv.exe`. The existing Plant Drill uses the same private server settings and still supports the stationary fixture.

## Capture and observations

The explicit Direct compatibility path scales the visible desktop client rectangle into a reusable top-down DIB. The CpuScale comparison captures that rectangle at full resolution and downsamples on the CPU. Window capture uses neither desktop path. Preview with detection disabled needs no model, image encoding, temporary video or Python worker.

The classical detector uses sparse red connected components in the scene and gold-pixel occupancy in the lower HUD ROIs. It emits candidate visual cues and HUD regions. The scores are heuristics. Red cues can be scenery. Gold HUD colors and layouts can change between themes and games. The detector does not identify opponents, read the numbers, classify plant sites or prove a plant. The tracker associates same-class boxes by overlap, confirms on two consecutive observations and retains an ID for brief occlusion up to 350 ms. Missing detections are omitted immediately.

The relay replaces data/bridge/reflexvision.json with the latest live observation at up to eight writes per second. Pause, resume and stop publish on the first detected state change. An unchanged paused state no longer rewrites the file. Tracks are cleared across capture interruptions and changes in output dimensions. Each live frame has a schema, monotonic per-process sequence, capture timestamp, dimensions and a bounded list of track IDs, classes, scores and pixel boxes. Rust rejects non-live, oversized, invalid and expired snapshots. CS16 can read a fresh observation with `reflexcore cs16 vision`. No pixels, prompts, player names or window titles enter that protocol. Existing movement and verification use independent engine evidence.

### Visual person candidates

Live capture offers optional visual person candidates alongside the existing heuristic regions. Select **Enable person detection** in Studio or **Detection** in the standalone preview. The configured detection rate is independent of the preview FPS cap. The detector only accepts fresh captured frames, so unique frame availability and inference cost limit the achieved rate. Candidate output is sampled between new frames and removed when stale. It is kept out of the Rust relay. General scene recognition remains unverified for the live worker.

Place the official YOLOX-Tiny ONNX export at `%LOCALAPPDATA%/ReflexCore/vision/yolox_tiny.onnx`. Install the worker dependency with `py -3 -m pip install --target "%LOCALAPPDATA%/ReflexCore/vision/python" opencv-python-headless` from Command Prompt, or use the equivalent expanded path in PowerShell. The worker validates the release file SHA-256. The worker remains available for development. Its input masks the radar and lower HUD while preserving frame coordinates. [YOLOX official ONNX exports](https://github.com/Megvii-BaseDetection/YOLOX/tree/main/demo/ONNXRuntime)

### Current observation consumers

- Studio and its detached preview draw sampled YOLOX person candidates from the selected capture generation. The same drawing path can display an actor window or a spectator window.
- The standalone desktop-compatibility preview can publish the legacy color and HUD snapshot outside a fixture or managed lobby lease. `reflexcore cs16 vision` reads that snapshot. Its accepted categories are red cue, health, armor, clock and ammo, with a 650 ms freshness bound.
- Studio capture frames and person candidates have no World State or game-controller consumer in this revision. A spectator box carries only the spectator view, region and detector confidence. It supplies neither actor-local perception nor verified team identity.

## Repeat a measurement

~~~powershell
powershell.exe -NoProfile -STA -File .\tools\ReflexCore-ReflexVision.ps1 -Action SelfTest
powershell.exe -NoProfile -STA -File .\tools\ReflexCore-ReflexVision.ps1 -Action BenchmarkFixture -Capture Direct
powershell.exe -NoProfile -STA -File .\tools\ReflexCore-ReflexVision.ps1 -Action BenchmarkGame -Capture CpuScale -Samples 120
powershell.exe -NoProfile -File .\tools\ReflexCore-ReflexVision.ps1 -Action Stop
~~~

Run foreground benchmarks sequentially. The game test needs an already running offline listen match. The fixture paints a moving red component and a gold HUD cue. Results include FPS, p50/p95 capture-to-paint time, average CPU as a percentage of one logical core and process working set. See [Windows measurements](BENCHMARKS.md).

## Set up a portable Plant Drill lab

Use an isolated Windows Valve HLDS legacy install. The tested setup uses ReHLDS 3.15.0.896, Metamod 1.21.1-am and AMX Mod X 1.10.0.5488 with cstrike, fakemeta and csx. Compile games/cs16-practice/reflexcore_practice.sma with amxxpc and enable the plugin in the isolated server only. Generate de_reflex_lab.map, its original textures and its route using examples/build_cs16_lab_map.py. Compile the map with GoldSrc-compatible tools and copy the BSP into the isolated cstrike/maps folder. Configure that server's rc-practice.cfg with sv_lan 1, rc_practice_enabled 1, sv_cheats 0, mp_freezetime 0, mp_autoteambalance 0, mp_limitteams 0 and log on.

Create the private data/settings/cs16-practice.json. Set schema to reflexcore.cs16.practice.launcher.v1, runner_exe to the project-local release binary, mailbox to the isolated server's cstrike/addons/amxmodx/data/reflexcore directory and route to the generated waypoint JSON. Set stationary_opponent to true. Automatic routing requires the current compiled practice plugin and a fresh engine-confirmed round on the owned loopback server. Set server_exe to the isolated hlds.exe and port to its loopback port to let the panel run and close that server. Dependencies, logs, route outputs and configuration stay local.

For automatic routing, choose an installed demolition map in the Plant Drill panel and press Start. The runner binds the observed spawn to a new engine round generation. It keeps short hops where a shortcut lacks lateral standing clearance. After a measured stall, recovery uses a fresh actor position and excludes the blocked direction for the first hop. Up to two recovery attempts are allowed. A stale pose, discontinuity or missing round evidence stops the drill. An engine-confirmed plant zone can complete automatic navigation before the final planned waypoint if the pose is still valid. The panel distinguishes reaching a zone from a verified plant. Enable Record replay for the automatic drill to save its HLTV demo under Recordings when the owned server has a recorder. The drill still runs if the recorder is unavailable. Full rounds with an active defender are assessed separately in the lab match preset.

Run `tasks/Test-CS16AutoRoute.ps1 -Server <owned-loopback-hlds.exe> -Map <de_map>` to reproduce the automatic drill and independently verify the actor's plant from the fresh game log. The script expects a compiled project release and the current practice plugin installed on the isolated server.

The practice fixture runs without any global keyboard or mouse input. For an independently scored run, pass the new segment of the engine log to `reflexcore cs16 benchmark <server.log> --player <userid>`.

## Local experiment coach

Add `-Coach` to `tasks/Test-CS16AutoRoute.ps1` to review an independently verified run after the owned server has closed. You can also call `tools/ReflexCore-CS16Coach.ps1 -BenchmarkReport <Rust benchmark JSON>` directly. The coach reads the existing SQLite pulse statistics through `reflexcore learning registry`. An optional `-VisionReport` from the scorer below is a separate dataset. Pass `-VisionScope synthetic` for test labels. The automatic drill accepts a measured vision report via `-CoachVisionReport`.

Ollama receives aggregate counts only. It selects one allowed investigation, such as measuring actual shot outcomes, and has no action channel. Rust and the engine remain the authority for game evidence. Missing, malformed or unavailable model answers use the deterministic recommendation. The current version assumes the 2B Qwen model installed locally, with an optional `-Model` override on the coach script. The coach does not load a different model while another is resident.

## Offline detector scoring

Run `node tools/score-reflexvision.mjs <private-frame-records.jsonl>`. Each line contains a unique integer `frame`, a `scene` of `menu`, `console`, `loading`, `match`, `dead` or `spectator`, and arrays `truth` and `detections`. Match frames require an integer server `tick`. A truth box is `[x,y,width,height]` in frame pixels. A detection has `box` and a `score` between 0 and 1. Use empty truth for non-match scenes and empty corridors. The scorer streams JSONL and uses one-to-one matches at IoU 0.50. It reports precision, recall and the compatible total count of negative frames with detections. It also splits false boxes outside the match from false boxes in empty match frames. Input is bounded to 128 MiB, 100,000 frames and 256 boxes per list in a frame. Box extents must be finite and fit within 16,384 pixels.

Prepare synchronized server ticks, frame numbers and visible ground-truth boxes before scoring. Server positions alone cannot label visible boxes without camera projection and occlusion checks. Keep datasets and recordings outside Git.

## Evaluate annotated client frames

Keep full-resolution recordings private. Export only the clean game client area at capture resolution. Create a local JSON array with an image filename, scene and hand-checked truth box list for each frame. Supply a server tick only when it was synchronized with the frame. The replay tool tags manually labeled inputs as annotated clips and the scorer reports how many match frames have a tick.

~~~powershell
py tools/evaluate-reflexvision.py <manifest.json> <local-model-directory> <observations.jsonl>
node tools/score-reflexvision.mjs <observations.jsonl>
~~~

Pass --raw to evaluate detections in all scenes. Default replay runs YOLOX only on annotated match frames and suppresses output for menu, console, loading, death, spectator, unknown and stale labels. Replay age measures loading, masking and inference to result creation. This excludes live capture and tracking. This offline scene gate is separate from the live visual candidate display.

## Observe a saved client frame

Run the installed local Ollama vision model on an owned game frame with no labels or route. The observer receives pixels before HUD masking. Only its match prediction enables the existing CPU YOLOX person detector. The JSON result contains the scene, model status, processing time and boxes. A person box carries no team identity. A single still cannot establish freshness. This offline tool supplies no live control input.

```powershell
$vision = Join-Path $env:LOCALAPPDATA 'ReflexCore/vision'
py tools/reflexvision_scene.py .\match.png $vision
py tools/evaluate-reflexvision.py .\manifest.json $vision .\observed.jsonl --scene-model qwen3-vl:2b-instruct
node tools/score-reflexvision.mjs .\observed.jsonl
```

Use a new output filename for each evaluation. The existing default evaluator uses human scene labels to isolate detector quality. The model mode uses labels only during scoring. Unknown and service failures suppress the detector, and the scorer counts missed matches and unavailable observations separately. Only explicit local replay inputs go to the loopback Ollama service.

The [YOLOX postprocessor](https://github.com/Megvii-BaseDetection/YOLOX/blob/main/yolox/utils/boxes.py) combines objectness and class confidence before suppression. ReflexVision retains that person detector independently of scene classification. [Microsoft UFO](https://github.com/microsoft/UFO) separates responsibilities across specialized agents. Here the scene observer proposes a bounded label and independent replay annotations evaluate its usefulness.

The stock opaque VGUI console has a fast negative scene check before Ollama. It checks the fill and header geometry on a subsampled image and abstains on other layouts. On a manually reviewed Dust II HLTV replay, the three sampled images showed spectator, console and menu. The stock-console check matched only the console. Raw YOLOX returned zero boxes on those three negative frames. There were no labeled visible players in them, so player recall is undefined. With those images and the two prior annotated frames, the in-memory console check took 0.210 ms median and 0.228 ms p95 (50 warm calls). This excludes capture, decoding, model loading and inference.

## Read-only World State refresh fixture

Build the Windows runtime and capture helper in the same output directory.
From the source root on an unlocked desktop, run:

~~~powershell
cargo build --locked --release --bin reflexcore --bin reflex-vision-capture
.\target\release\reflexcore.exe world visual-fixture
.\target\release\reflexcore.exe world visual-fixture wpf
.\target\release\reflexcore.exe world visual-fixture wpf-status
~~~

The diagnostic creates the existing nonactivating WinForms fixture and selects
only its process instance and witnessed window. Windows Graphics Capture
reports the sampled client geometry. A fresh change requests one new read of
the existing World State stream. A separate Win32 client-area read verifies the
transition, and the fixture closure retires the source. The command keeps no
pixels or private window labels and sends no operator input. The fixture
generates its own resize and repaint. A capture reset alone cannot authorize a
refresh or prove current geometry.

Reports carry the exact opaque fixture generation, capture generation, sequence,
desktop perspective, provenance, corroboration and age. Status-only, missing,
stale, invalid and replaced samples supply no usable geometry. One refused
ordering or timestamp sample can trigger one repaint of the synthetic fixture
within the original deadline. A refused frame does not advance the capture
watermark. Repeated invalid samples end the trial.

The `wpf` variant runs an independent nonactivating WPF process and uses the
same capture, freshness and refresh path. It verifies source closure and shows
that a fresh frame from a replacement process with the same title cannot
continue the prior source. The Notepad attempt was refused because the launched
process did not own the resulting document window and foreground changed.
An isolated Chrome profile was also refused when startup changed foreground.

The `wpf-status` variant samples five central BGRA pixels in the fixture's
fixed-size client area. A witnessed waiting-to-ready color transition requests
one fresh World State read. UI Automation checks the fixture status
independently. The sample can confirm what the capture actually rendered.
Native UI Automation remains the direct route to logical status. The
classifier applies only to the fixture's defined marker and does not store
frames, give actions authority or affect the spectator, actor perception or
YOLOX contracts. See the [paired measurements](BENCHMARKS.md#reflexvision-desktop-refresh-fixture).

### Rendered-state discrepancy qualification

The owned fixture starts with a native Ready value and a visible green Ready
marker. Three fixed cases compare the same native interface with the same
capture path:

| Case | Native value | Rendered marker | Expected discrepancy |
|---|---|---|---|
| `obscured-ready` | Ready | Blue Waiting surface covers Ready | Yes |
| `present-ready` | Ready | Green Ready | No |
| `present-waiting` | Waiting | Blue Waiting | No |

Run each case explicitly from a Windows source build:

~~~powershell
.\target\release\reflexcore.exe world visual-fixture wpf-discrepancy obscured-ready
.\target\release\reflexcore.exe world visual-fixture wpf-discrepancy present-ready
.\target\release\reflexcore.exe world visual-fixture wpf-discrepancy present-waiting
~~~

UI Automation reads the logical value. A separate WPF RenderTargetBitmap pass
draws the live visual tree off-screen and classifies a 7 × 7 sample. WGC
independently samples the selected on-screen source. The off-screen witness
releases only the class and saves no image. A missing class or disagreement
refuses the result. The selected frame must correspond to the current source
and geometry and stay fresh through independent verification. Each trial also
requires age rejection against a fresh gate, actual source closure, and refusal
of a same-title replacement.

The unchanged control preserves the status marker. An unrelated corner pulse
requests a repaint in all three cases. The capture samples the marker, so the
unchanged control establishes consistency of the marker and logical state.
The native-only comparison reports the logical value and leaves presentation
unknown. Each combined result reports
capture age and time to complete independent verification separately. This
fixture grants no action authority and does not select production perception
or model routing.

### Capture timestamps and freshness

The helper carries the compositor's QPC timestamp from
`Direct3D11CaptureFrame.SystemRelativeTime` through RVF1 in 100 ns units.
The native helper and World State share the 40-byte RVF1 header and payload
bounds. Studio uses one frame descriptor for capture and Oracle OCR. Writers
check the exact BGRA byte count before emitting a live header.
World State samples QPC when the header arrives and checks time again after
reading the payload and verifying window ownership. A future or expired
frame is drained without growing the OCR pixel buffer. This preserves the
next packet boundary and the original freshness and ordering checks.
Integer conversion to 100 ns truncates less than one unit.
Windows documents a cross-thread ordering uncertainty of one QPC tick.
[WGC frame timestamp](https://learn.microsoft.com/en-us/uwp/api/windows.graphics.capture.direct3d11captureframe.systemrelativetime),
[WinRT TimeSpan units](https://learn.microsoft.com/en-us/uwp/api/windows.foundation.timespan#fields),
[Windows QPC guidance](https://learn.microsoft.com/en-us/windows/win32/sysinfo/acquiring-high-resolution-time-stamps)

RC-AUD-043 retains the original release refusal and the two earlier diagnostic
refusals whose frame timestamps led consumer QPC by 7.648 ms and 2.986 ms.
In a separate producer diagnostic, 12 owned resize trials verified one refresh
and closure in every trial. The producer measured 10 MHz QPC in all 24 frame
records. Four of the 12 resized frames carried WGC timestamps 0.268–1.800 ms
ahead of QPC on the same thread immediately after metadata retrieval and
before the pixel copy. Every timestamp was at or before QPC by publication,
and every trial finished without a consumer refusal. This establishes that
the sampled leads already existed upstream of the pipe. The reason WGC
reported those timestamps remains open. The freshness gate continues to
refuse future frames.

The strict Rust refresh gate is called by the explicit `world visual-fixture`
diagnostics. The exact-head WinForms control later retained the repeated
ordering-or-timestamp refusal. Studio preview uses the same WGC producer and
its own consumer. The diagnostic refusal does not execute in Studio preview.

One installed Windows check at `de87115` used the nonactivating WinForms fixture.
The client changed from 504 × 201 to 604 × 246 pixels. The changed sample
took **1.798 ms** from capture to consumption. The separately timed World
State refresh took **114.818 ms**, measured around the observation call
after acceptance. That second clock excludes the earlier frame delivery and
the later independent geometry check. The new size matched, the sequence
advanced once, the source closed and foreground ownership stayed unchanged.
No frame was rejected in this run. Rejected samples and the one-repaint
limit remain covered separately. This single observation is not a latency
distribution or a Studio preview measurement.

### World State frame evidence

On development main after Preview 6, the owned `world visual-fixture`
commands add a historical `frame_evidence` record. The RVF1 pipe and existing
report fields are unchanged. Studio keeps its own presentation policy.

- **Source and timing.** The record binds the exact fixture entity and its
  generation, the World State session and sequence, and the capture generation
  and frame sequence. Times are local QPC in 100 ns units. They cover capture,
  receipt of the header, acceptance after reading the payload and checking the
  source, and independent verification. A frame from the future at header
  receipt cannot become valid by waiting for the payload. Verification must
  finish within 650 ms of capture. The existing single repaint opportunity for
  an invalid live timestamp or ordering remains inside the original deadline.
- **Signals and pixels.** A signal must keep the last frame sequence. Retaining
  an image for display supplies no new evidence. A resize or reset after a
  live frame needs a new generation. Unsupported capture, denied access and
  source loss retire the stream. An inconsistent signal or geometry refuses
  the observation. Packed BGRA8 dimensions and stride describe the selected
  client area. The identity transform applies only to these fixtures, which
  compare the captured dimensions to native client geometry.
- **Readback.** `client_geometry` reports the client rectangle.
  `native_status` pairs the sampled marker with a matching logical status.
  `rendered_marker` independently checks a WPF render. A covered Ready
  control can have a Waiting marker. The logical fact stays separate.
  The native observation must begin after the selected visual sample is
  accepted and belong to the same owned stream.

The record grants no execution authority. No image, title, raw UI text,
model inference or training label is recorded. Read the
[qualification boundaries](BENCHMARKS.md#world-state-frame-evidence) before
comparing this path with presentation timing. This covers the explicit Windows
diagnostics and leaves the broader perception and semantic adapters open.
