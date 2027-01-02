## Unreleased

- Replay can suggest a familiar pair of search filters partway down a list in another app after you repeat the same choices at both ends. If the list scrolls after review, Replay skips the remaining changes.
- [Resume inside Settings](docs/REFLEXREPLAY.md#teach-an-action-in-one-app-and-use-it-in-another) after stopping a Replay lesson. When the option was already visible and never touched, review and apply just that option without reopening the tab.
- After stopping a two-option lesson, use **Check result** to review what changed. **Apply step 2** is available only if Replay can still verify the first change and has never tried the second. It needs fresh approval and gives no extra credit for completing the pair.
- The [Windows exercise](docs/REPLAY-DECISIONS.md#pick-a-retained-lesson-by-task) can keep separate demonstrated search settings in a local registry. It checks the original and new documents, distinguishes opted-in examples from controls, and shows when different actions have the same model inputs. The installed skill list stays unchanged.

- Open [ReflexReplay](docs/REFLEXREPLAY.md) from **Workspace**, just below **Agent**. Reopen the same window and keep the current Studio page.
- [Studio scrolling](docs/BENCHMARKS.md#studio-wheel-input) now keeps rapid wheel input between layout passes, changes direction immediately and lets the outer page scroll at a panel edge.

- When a Replay exercise loses a reply, it [checks the last application record](docs/REPLAY-DECISIONS.md#inspect-an-interrupted-exercise) automatically. It can distinguish a Windows Find checkbox change from a completed search. Partial results stay out of learning.

- [Choose a demonstrated search setting](docs/REPLAY-DECISIONS.md#choose-between-saved-lessons) by intent. Replay checks that the original lesson still matches the selection and skips studies from incompatible builds.

- Replay can check a saved filter in [Windows Find](docs/REPLAY-DECISIONS.md#include-windows-find) inside its test notebook. Two searches measure the effect before and after the change. The original demonstration and its training settings remain unchanged.

- Replay history separates confirmed examples from UI results. Missing or changed training rows cannot count as a verified pair.

- [Reuse a demonstrated search option](docs/REPLAY-DECISIONS.md#use-the-lesson-in-a-new-process) in a fresh Windows exercise. Confirm the named filter once. Replay finds it on three documents without another example or a new training vote.

- Replay history checks the original lesson, capsule and source retention together before showing a preview again. Each matching step includes the time from the decision to independent readback.

- After stopping a suggested pair of search settings, use **Check result** to see whether Replay can finish only the unsent second step. It asks again before changing anything.

- The Windows Replay exercise announces when to demonstrate a search option. The two test windows now build from both Windows PowerShell 5.1 and PowerShell 7.

- Inspect [Replay exercise history](docs/REPLAY-DECISIONS.md#inspect-an-interrupted-exercise) without reopening applications. See which step was interrupted and compare earlier search counts with the application's own record.

- Replay now waits for the last independent target check and a clean exit before showing a skill in the exercise registry. An interrupted exercise keeps earlier verified examples without publishing the skill.

- Replay can suggest two familiar search settings together in a smaller app. It checks that both choices repeated with the extra option on and off or at different list positions.

- **Check result** now follows a search lesson through Settings or straight to an option in a different layout. After a stop it reports the last identified control for one minute without retrying or counting a success.

- **Check size** reads the original Paint canvas after a stopped resize. It leaves pending dialogs alone and never repeats the command or records a lesson.

- [Compare source replay](docs/TRANSFER-LAB.md#matched-source-replay) with two target-only schedules that have the same adaptation budget. In the fixed synthetic study, replay slightly improved source retention and reduced target utility. No policy was activated.

- [Replay decision qualification](docs/REPLAY-DECISIONS.md) now connects an observed search option to a frozen lesson, an independent result from a second Windows application and a return to the original app. Training examples and local preview admission are separate opt-ins in this developer exercise.

- **Preview next file** and **Preview next size** open a new Paint preview from the result. A corrected selection can reuse the same windows. A changed editor tab requires a new choice.

- Replay now waits briefly when Windows still reports the old selection after a drag or the old canvas size after a Paint resize. It reads the result again without repeating the action.

- In **Replay → Tasks**, choose **[Size by file](docs/REFLEXREPLAY.md#resize-by-file-code)** to look up dimensions from a selected Explorer name and preview a resize in Paint. When a code repeats, show the first or last size directly in the list. **Correct code order** lets you change that choice, even if the previous row had the wrong aspect ratio. This order also works in **File status**.

- In Replay **Tasks**, request **Size from text** or **Размер из текста**. Replay checks for an extra dimension on either side of the selection. After a successful resize, **Next size** checks a fresh selection in the same editor tab and previews it in Paint. Front and back labels help distinguish stacked Notepad windows.

- **[Size from text](docs/REFLEXREPLAY.md#resize-from-selected-text)** reads a pixel size selected in an editor, calculates a proportional resize for the current Paint canvas and checks the result twice. Choose whether to keep the percentage for future tasks.

- Replay gives you 90 seconds to confirm a demonstrated resize in Paint, starting at **Ready**. Numeric lessons accept a selected line ending. If a number needs rounding, Replay suggests which multiples to use instead.

- **[Teach a percentage](docs/REFLEXREPLAY.md#reuse-a-scale-in-paint)** in the Replay draft. Show **12 → 9** and **24 → 18**, then apply **75%** to an open Paint canvas. A resize demonstrated in Paint can also drive a numeric search in another app. Replay requires exact whole results.

- **[Same log + guide](docs/REFLEXREPLAY.md#reuse-two-editors)** offers the last verified pair of editors in a new Replay task. Pick a different source and preview the current answer. Changing the active tab blocks the shortcut.

- **[Explain a status](docs/REFLEXREPLAY.md#explain-a-status)** in Replay follows a code from Explorer or a text selection through a log to a separate guide. Teach an order once and switch sources. A partial code or conflicting explanation leaves the current selection alone and offers a fresh check.

- **[File status](docs/REFLEXREPLAY.md#find-a-status-by-file-code)** in Replay uses the code in one selected Explorer name to find the corresponding value in an open editor. Show a first or last record once, then change files and choose **Check again**. An invalid first selection can now be corrected in place.

- **[Teach an exact code](docs/REFLEXREPLAY.md#teach-an-exact-code)** in Replay. If a partial or lowercase match hides the record you wanted, show the first or last complete identifier. Replay can use that correction on other codes while keeping your ordinary match preference.

- **[Correct a live match](docs/REFLEXREPLAY.md#correct-a-live-match)** in the Windows Replay draft. Show which copy you wanted in the current document. Try a new input in the same windows or carry the choice into another task.

- **[Check the next number](docs/REFLEXREPLAY.md#teach-a-number-rule-with-two-examples)** in the Windows Replay draft. After teaching a rule in two windows, try a fresh input in place. A first or last match lesson now distinguishes a standalone number from the beginning of a longer one.

- **[Teach a number rule with two examples](docs/REFLEXREPLAY.md#teach-a-number-rule-with-two-examples)** in the Windows Replay draft. Show inputs and answers in separate apps. Review the one operation that fits both pairs, then try it on another number or a Paint canvas. **Check again** now survives an invalid selection when switching sources.

- **[Reuse a scale in Paint](docs/REFLEXREPLAY.md#reuse-a-scale-in-paint)** in the Windows Replay draft. Teach a multiplier in Calculator and preview both dimensions in Paint. Or demonstrate a proportional resize, save the operation and use it to find a different value in an editor. Every image change needs a separate approval. Replay leaves saving to you.

- **[Choose three editors together](docs/REFLEXREPLAY.md#choose-the-three-editors-together)** in the Replay draft. A verified lookup can offer the same windows after a move or reuse their arrangement with a new journal, history and guide.

- **[Go straight to the guide](docs/REFLEXREPLAY.md#go-straight-to-the-guide)** in Replay Tasks combines an optional calculation, a learned lookup and a status with a single final preview. A whole numeric journal field now excludes decimal and code fragments.

- **[Follow a calculated amount](docs/REFLEXREPLAY.md#follow-a-calculated-amount)** in the Replay draft. Use a demonstrated operation to find a reference, its status and an explanation across windows. If a repeat finds two numbers in a file name, correct the selection and use **Check again** while the original window choices are still available.

- **[Reuse a calculation](docs/REFLEXREPLAY.md#reuse-a-calculation)** in the Replay draft. Show one finished operation in Windows Calculator. Find the result for a different number selected in an editor or in a File Explorer name. **New source…** keeps the chosen destination. Window position labels stay consistent when a picker hides windows already in use.

- **Show + move** in Replay can highlight a live result and place its window beside the source with one approval. A changed input triggers a fresh preview. You can still highlight without moving or undo only the move.

- [Keep a result beside its source](docs/REFLEXREPLAY.md#keep-a-result-beside-its-source) in the Replay draft. Reuse a taught window position while keeping another app clear. Calculator can now supply a placement example. Preview the move and undo it without resizing either window.

- **[Look up answer](docs/REFLEXREPLAY.md#use-an-answer-in-a-guide)** in the Replay draft can carry a learned result into a third editor. For example, find a shipment status and highlight its meaning. Teach which history record to use without picking all the windows again.

- Replay now distinguishes three or more windows of the same process by position when there is a clear order. Hints stay consistent as you choose the source and journal.

- **[New source](docs/REFLEXREPLAY.md#keep-the-documents-and-change-the-input)** lets you keep the same journal and history open while switching between a selected file, Calculator and a text selection. Each new lookup has its own preview.

- **[Teach order](docs/REFLEXREPLAY.md#show-the-answer-beside-a-key)** lets you refine a single-record example when the next reference has several answers. Show the first or last answer once. The existing journal lookup stays in place.

- **[Reuse a lookup with File Explorer](docs/REFLEXREPLAY.md#use-a-number-from-file-explorer)** in the Replay draft. Select one item and use the number in its displayed name. Tasks also offers Calculator and Selected text. Two demonstrated selections can transfer between these sources without opening the selected file.

- **[Teach the answer](docs/REFLEXREPLAY.md#show-the-answer-beside-a-key)** in the Replay draft. Show the status beside a reference once. Replay can find that status for a new input even if the columns swap sides. You review the line before it highlights anything.

- **[Teach a record link](docs/REFLEXREPLAY.md#teach-a-link-by-showing-one-record)** with a selection in a journal. Follow it into another editor and try a fresh input. Replay retains compatible lookup rules separately from the destination preference.

- **[Check again](docs/REFLEXREPLAY.md#find-a-value-from-another-app)** reads new values in the same windows for up to a minute after a live search. A fresh preview lets you confirm the new match. The window picker shows relative positions when two windows share a process and have distinct centres.

- **[Follow a reference across two documents](docs/REFLEXREPLAY.md#follow-a-reference-across-documents)** in the Replay draft. Show which field links the documents. One task can then find a value in a journal and locate its related code in a second window.

- **[Search with a value from another app](docs/REFLEXREPLAY.md#find-a-value-from-another-app)** in the Replay draft. Use a Calculator result or a selection from another editor. Replay reuses your match preferences, checks both windows and requests a fresh review when the source value changes.

- **[Teach Replay which match to show](docs/REFLEXREPLAY.md#teach-which-match-to-show)**. Demonstrate a first or last selection in one document and reuse the preference with another query. Override it once, correct it by example or forget it on this PC.

- **[Find a match in an open editor](docs/REFLEXREPLAY.md#search-an-open-document)** in the Replay draft. A single request combines independently taught search settings. Check the match count and line before letting Replay select and reveal the result. It checks the selection and text again.

- **[Ask Replay for an app skill](tests/replay_apps/README.md#ask-for-a-suggestion)** from Overview or Tasks. Type **Suggest an app skill**, choose a window and review the proposed change. Closing the picker without a selection cancels the request. Applying still takes a separate click.

- **[Review two familiar choices together](tests/replay_apps/README.md#combine-two-familiar-choices)** in the Replay draft. Separately learned search options can now share one approval. Review both changes or narrow the preview to the first one. After a stop, **Check result** shows the current values of both options without changing them or adding credit.

- **[Teach a search option in Windows Find and use it in another program](tests/replay_apps/README.md#try-windows-find)** in the Replay draft. The picker distinguishes a standard dialog from its owner. After an interrupted check, **Check result** reads the original option without toggling it again or crediting the attempt.

- **[Teach a preference and correct it across two apps](tests/replay_apps/README.md#teach-a-preference-and-correct-it)** in the Replay draft. Try `-ManualChoices` to see how showing or hiding results changes the suggestion. Replay now rechecks controls that arrive late and rejects a lesson when a different button covers the option you clicked.

- **[Suggest a learned search choice in a simpler window](docs/REFLEXREPLAY.md)** in the Replay draft. When one control is missing, Replay checks whether you made the same choices across its different states and explains the comparison before you apply it.

- **[Combine two separate lessons](tests/replay_apps/README.md#combine-separate-lessons)** in the Replay draft. Show how to open Settings in one window and how to change a search option in another. Preview the combined steps before using them. Only a verified option change counts. The preview notice moves away from covered controls when there is room.

- **[Transfer a tab action to and from Windows Calculator](tests/replay_apps/README.md#try-windows-calculator)** in the Replay draft. Show either end of a visible tab row and preview it in another app. Replay identifies supported apps inside Windows frames, moves its prompt away from the controls and lets you restore a minimized window before a fresh preview.

- **[Teach a search option inside Settings](tests/replay_apps/README.md#open-settings-and-change-an-option-that-starts-hidden)** in the Windows draft. Replay can open the matching tab in another app and find an option that only appears there. When the destination has the same option directly on its search panel and no Settings tab, Replay offers to skip the first step. A native child panel taking focus no longer cancels the lesson.

- **[Teach Replay an action in one Windows app and use it in another](docs/REFLEXREPLAY.md#teach-an-action-in-one-app-and-use-it-in-another)** in the draft branch. Use **Add a step** to extend an existing search action while keeping the original. Replay can also find the leftmost or rightmost tab when names and counts change. Correcting a pair resets only its history. Conflicting examples can block a suggestion. Closing the target cancels its preview. [Try it with two local notebooks](tests/replay_apps/README.md).

- **[Replay keeps up to three report checks](docs/REFLEXREPLAY.md#learn-from-your-choices)** in the Windows draft. A new reference selects the check by column count for review. Each ordered rule has separate file preferences, so choosing the largest price list can coexist with choosing the newest build report. Refresh pending suggestions across both panels when the underlying lesson changes. [Results with five Windows jobs and three orders files](tests/replay_export/RESULTS.md#keeping-a-second-report-check).

- **[ReflexReplay can learn from your file choices](docs/REFLEXREPLAY.md#learn-from-your-choices)** in the Windows draft. With learning enabled, mark results in Tasks, show Replay a folder of existing copies or confirm a copy. If date and size both fit, Replay can ask for another example when the choices differ. It can suggest the newest or largest files in a different batch, including one per folder. Pass a verified column check between Tasks and Record & check in either direction with one fresh reference. Clearing memory keeps the current check usable. Changing folders clears the old search selection. [Windows results](tests/replay_export/RESULTS.md#learning-from-selections).

- **[Find the newest or largest files](docs/REFLEXREPLAY.md#tasks-preview)** ranks matches across a folder and its subfolders, even beyond the first 5,000 results. A follow-up copy uses just the list displayed. Searches with skipped items no longer teach a selection rule.

- **[Continue a Replay task](docs/REFLEXREPLAY.md#continue-in-the-same-session)** keeps a saved selection limit and an approved report check when you change folders or switch between CSV and TSV. Every copy still starts with a preview.
- **[Reuse a file selection](docs/REFLEXREPLAY.md#save-a-task-for-another-pc)** offers a newest or largest rule when exactly one explains a verified choice. Open a saved task beside local `In` and `Out` folders to preview fresh matches. Checked copies can pick up one reference in the same step.
- **[Reuse a report check](docs/REFLEXREPLAY.md#reuse-a-report-check-with-one-new-example)** lets Replay learn from three CSV or TSV examples directly in Tasks. Save a verified copy with its column checks, then open it in a new session with one local reference. You review the rule and the selected files before copying.

- **[Save task](docs/REFLEXREPLAY.md#save-a-task-for-another-pc)** exports a verified file search or copy to a small text template. Drop the file or paste its text into **Ask Reflex** to review it. Standard folders resolve locally. Personal paths and permission to write stay out of the file.

- **[Replay Tasks](docs/REFLEXREPLAY.md#tasks-preview)** accepts English and Russian requests in Overview, Agent and Replay. Search for files, act on the exact results, or filter incoming reports with a rule you approved. Check Temp and DirectX cache sizes, then review individual old files. Photo searches use Openverse and Media Hunter. A Reddit title opens in the browser for manual review and posting.

- **[Teach from a playback file](docs/REFLEXREPLAY.md#teach-from-a-file-you-just-exported)** lets you mark three different reports as correct, review a proposed column rule and check later exports against it. The rule stays in the open Replay panel.

- **[Compare exports](docs/REFLEXREPLAY.md#compare-exports-from-different-apps)** checks up to 12 local files. Compare exact contents, column layout or all CSV and TSV values against one example. With **Stable columns**, review a rule inferred from three correct reports. A price list can keep product IDs and names in order while allowing new amounts. Replay explains differences by column or record, overlaps file waits and forgets the examples when you close the panel.
- **[Play + check](docs/REFLEXREPLAY.md#check-a-result-after-playback)** now watches the screen for 5.5 seconds even without a file. Replay shows the frame age and time left, then reports whether the view still matches. Stop cancels a pending sample read. Screen readers follow the current button labels.
- **[Export transfer lab](tests/replay_export/README.md)** uses one demonstrated click and a new preview per layout in two dedicated Windows test apps. The user binds the expected result separately in each window. Both apps now announce the file revision they published so a matching copy from a different writer cannot complete the check.
- **[Desktop observation study](docs/SKILL-TRANSFER.md#owned-desktop-study)** compares learned and fixed reading orders on the same recorded screen and file events. The CLI inspects receipts. Only the opt-in test fits a table.
- **Tray** opens Studio once on a double-click. A second launcher now allows the first Studio time to publish its window controls.

## 0.7.1 Beta 1 Build 35

[Windows Setup and matching add-on](docs/WINDOWS-DOWNLOADS.md) · [Package checks](docs/WINDOWS-DOWNLOADS.md#build-35)

- **Reload game** preserves more detail in small inactivity prompts on larger windows with the earlier guest controller. The game window stays at its current size.

- **ReflexReplay** can check the visible result of a recorded task and compare a new export with a sample file. **Remember view** and **Play + check** keep the reference in memory until the panel closes or the selection changes. Studio rechecks each result over at least 1.25 seconds to catch short-lived confirmations and early rewrites. The observer never repeats input.

- Studio can show a conflicting final panel separately from the live meter. The new reader needs a matching signed controller. Conflicting scores stay out of learning.

- **Fight here** reads the remaining cards on supported controllers without requiring Experimental. A joined battle no longer teaches Studio an opening from damage already dealt. The controller source now checks the visible ends of the troop bar when hero icons cover its middle. That last change requires a matching signed update.

- **Random village** uses the live cards on older guest controllers that tied army recognition to a particular spell. The menu reader retries the green Attack label separately from the tabs. Live view clears the waiting message once a field is found.

- **Random village** can keep the current window size with an earlier signed guest controller. The button uses simulator coordinates without changing Agent settings. Studio gives persistent Battle and My Army captions a second reading at higher contrast.

- **Random village** waits for game content before measuring a dark window. It now checks narrow black bands on the right and bottom, even when a bright border covers part of them. The reader can recover a faint **My Army** title using the tab's own background colour. These changes require a matching controller update.

- On fields 480–639 pixels wide, **Random village** checks the first troop count against the pixels that survived scaling. A faint digit can rule out a reading but cannot confirm it. Tiny captions use a sharper image of the same frame.

- **Random village** can read small **Find a Match** labels and retry a faint **My Army** title at the current window size. A compact label needs both words on the same line and a clear distinction between the two Battle cards.

- Fixed a missed retry on large **Random village** menus. The reader keeps the window size and can recover a fading **Find a Match** caption before committing a tap. [My Army](games/strategy/lab/README.md#reading-my-army) now distinguishes an unclear number from a changed panel, a changed stack, conflicting reads and a stale frame.

- The ordinary [village reader](docs/BENCHMARKS.md#ordinary-village-reader) now scans the boundary and card dividers once per frame. The planner still checks its proposed opening on a fresh frame.

- [Experimental](games/strategy/lab/README.md#experimental-attack) can follow a small camera shift without moving the card bar. If a spell target leaves the usable area, the controller tries another ranked region.

- **Random village** and **Scan only** can wait for a late troop count in **My Army**. A clear count still takes two frames. No extra tap is sent.

- The Game X field reader reuses the red boundary within one frame. On [generated fields](docs/BENCHMARKS.md#landing-points-on-generated-fields), both readers returned the same ordered points. Timing gains varied by terrain.

- **Keep playing** lets you move the emulator without stopping guest touch when the window size and DPI stay the same. Zoom follows the field center.

- Game X can read final scores when resizing skips part of a digit. The reader also preserves faint edges on the two lines of **Return Home**. [Resized score checks](docs/BENCHMARKS.md#reading-a-resized-score).

- **Train on villages** can compare wide and focused openings across 3, 5 or 8 private matches with a compatible training controller. **Remember verified openings** keeps results locally when enabled. The ordinary button still requests one match. [Setup and stop shortcut](games/strategy/lab/README.md#train-on-villages).

- Game X checks the latest field before deploying. If selecting a card reveals a red line across every entry, Experimental replans once before the first drop. A compatible controller can zoom out in the background without moving the desktop pointer. [Camera and entry checks](games/strategy/lab/README.md#experimental-attack).

- **Random village** keeps the emulator at its original size. The reader can locate the field when the game leaves black bars on the right and bottom. It retries hard-to-read labels in **My Army** and checks the four troop cards independently of the spell order.
- **Keep playing** works with either setting of **Background mode**. It uses simulator touch for that battle and leaves the shared Agent preference alone. Press **Ctrl+F10** to stop. Sun now uses soft pools of light around the window. Windows controls its own capture indicator.

- Experimental battles can now show how many hero cards dimmed while their health bars stayed visible. The controller checks later frames without pressing the card again. See [what the count means](games/strategy/lab/README.md#hero-card-feedback).

- Game X can read the inactivity dialog before scaling a large window down to the battle grid. The controller checks all six labels again before it can press Reload. [One background test](docs/BENCHMARKS.md#background-battle-on-windows) also verified the final score while Studio was minimized.

- The private [Game X controller](docs/BENCHMARKS.md#controller-startup) compiles three Windows helpers together. The measured median for this startup step fell from 1,467 to 888 ms on one laptop. Each request still gets a fresh worker.

- **[Strategy Games](games/strategy/lab/README.md#background-battles)** shares Background mode with Agent. With a matching signed controller, village battles can send touches directly to the enrolled simulator. **Keep playing** lets you work in another app during the attempt. **Ctrl+F10** stops background control.

- **[Strategy Games](games/strategy/lab/README.md)** can recognize a scaled final percentage that previously left a finished attempt unscored. In Experimental, five newly active health bars can separate siege and heroes from the remaining spells on an unfamiliar army bar. The controller checks each hero again and retargets later charges using fresh movement. Requires a matching signed controller. [Read the evidence and limits](docs/BENCHMARKS.md#private-village-result-readback).

- **[Strategy Games](games/strategy/lab/README.md)** shows the captured size in Field lab and hides the route on likely match and army menus. Live view rechecks its position when the game resizes during match setup. Recheck controller lists both incompatible components in one pass.

- **[Game X controller source](games/strategy/lab/README.md)** retries small menu captions at capture resolution. Random village can temporarily fit a hard-to-read window before a match. Live control still requires a compatible signed update.

- **[Private CS 1.6 matches](docs/CS16-OWNER-SERVER.md#managed-private-match-backend)** now remove the temporary server copy after confirmed shutdown and check that it is gone. Match logs, session settings and the installed server stay separate. A failed cleanup is visible in Studio.

- **[ReflexReplay](docs/REFLEXREPLAY.md)** adds five local mouse presets, per-preset speed, shortcut selection, a scrubber and feedback in Skill Flow. Recording starts on request. The active preset appears in a Studio notice.
- Windows shortcuts and Studio now share the same taskbar identity and stable icon. A missing runtime and an outdated controller have separate recovery messages.
- The [Game X process lookup and CS startup parser](docs/BENCHMARKS.md#windows-process-and-server-checks) do less repeated work. Window ownership, fresh input checks, port ownership and Stop still apply.
- **Field lab** follows a centered 16:9 field, including matching black bars. The map clears when the source is minimized or stretched and resumes on fresh frames. The home screen has its own waiting message.
- **Wide line** can favor entries near different patches of the field. Gold dotted links show the proposed approaches in both Field lab views. The card reader checks for continuous borders to separate scaled cards from empty slots.
- The private controller source and Field lab share a pixel mapping from 480 × 270. The standard campaign planner can use one measured troop stack and two empty neighbours without counting the empty slots. The counter distinguishes narrow pairs such as ×17 and checks large two-digit labels at higher contrast. Live input still requires a matching signed controller.
- **Connect Codex** checks the local ReflexCore marketplace directly. A disabled registration stays disabled.

## 0.7.1 Beta 1 Build 34

[Windows installer and checksums](https://github.com/triple6xseven/ReflexCore/releases/tag/v0.7.1-beta.1-windows.34) · [Source at 1e3bdd3](https://github.com/triple6xseven/ReflexCore/tree/1e3bdd3836ebaabcb057ea71d6efedc1a03aba7f) · [Release checks](docs/WINDOWS-DOWNLOADS.md#build-34)

- Open **Strategy Games → Try sample → Pop out** to inspect entry points, possible targets, visible cards and the elapsed planning time. **Watch window…** follows a selected window locally. Game input needs separate private enrollment.
- Use **MCP settings → Connect Codex…** to set up Bridge 0.7.0. Optional developer setup checks out the matching revision. When the queue is busy, an exact submission lookup retains the original task ID and reports its state as unknown.
- Install the matching **CS 1.6 add-on** to restore a missing practice folder. Isolated startup now surfaces a waiting sandbox prompt and distinguishes it from server readiness.

### Engineering notes

The entries below include source experiments. See the [feature catalogue](docs/FEATURES.md) for what ships in the installer.

- **Strategy Games** checks both sides of a partly hidden card divider against nearby spacing. On a dense strip, a missing divider no longer turns two cards into a single target between them.
- **Field lab on Windows** reads the first frame when a UTF-8 console prefixes the binary pipe with its byte-order mark. Repeated, partial and mid-session marks are rejected. The installation check now distinguishes a missing reply, a timeout and an inconsistent scan.
- **Codex on an installed PC** keeps the developer preflight available even when Studio has no Git checkout. An explicitly enrolled workspace keeps its branch and directory checks when it becomes the default.
- **Restart and recovery** keep a pending Stop visible while an existing worker exits. The queue checks terminal receipts against the task. Goal status reads a consistent sequence for one run and rejects partial, conflicting or substituted evidence.
- **Media and search** share worker deadlines across the Studio views. A blocked request can be cancelled, and the next request can start cleanly. Monitor setup verifies the watched folder inside the transaction that creates its indexes. Stopping that operation rolls all three indexes back together.
- **Vision** releases the session’s source buffers after a long idle period. An active callback can finish with its own frame. Idle notifications cannot make old pixels fresh. A resumed stream can reuse the same window and display a new scan.

- **Strategy Games** adds a read-only window watcher and a detachable map. The map shows measured card slots, possible target cells, the proposed opening and per-scan Rust measurements. Experimental can recheck remaining stacks on an unfamiliar army with a compatible signed controller. [Windows measurements and reproduction](docs/BENCHMARKS.md#field-lab-on-windows).

- **CS 1.6 practice** accepts a matching Beta add-on. Studio offers the matching download when the practice folder is missing or needs repair. Isolated startup reveals the launcher's dialog and accepts cancellation while waiting for the user. Builders can reuse a local archive cache after verifying every dependency against the pinned inventory.

- **Skill Transfer** adds an offline CLI for testing how to handle uncertain outcomes across different tasks. The optional Studio observer records bounded event categories and elapsed times. It is off by default and cannot issue orders.

- **Queue and indexed search** preserve a worker's cancellation status and release SQLite operation hooks when a request ends. The source tree includes a Citadel check against the native CLI and a standalone reader for historical RNS1 checkpoint files.

- **Observation reports** distinguish a witnessed route step from getting closer to a goal. Offline inspection rejects repeated movement evidence and can compare recorded route distances and matching static geometry. Existing qualification rules and live controls are unchanged.

- **Connect Codex** in MCP settings installs the packaged skills and registers Studio on request. With Git for Windows, the same dialog checks out the public release on a new branch, pins the bundled observer and opens the project in Codex. Existing profiles are checked for conflicts and backed up before changes.

- **Strategy Games** includes an offline field lab, a generated chart, local PNG and JPEG checks, both Rust readers and portable numeric practice references. Live profiles remain separate. Studio can now distinguish mismatched runtime pins from a changed army.
- **Experimental** measures the current hand independently of preset size. Different formations get per-card attempts outside the boundary with separate dispatch and observation counts. Offline checks cover partial hands, a changed roster and an empty screen. Live matches on the updated controller remain unverified.
- **Windows Setup** includes the observer binary for development and checks the field reader and observer from the fresh installation.
- **Shelf** fits 4:3 and 3:2 thumbnails into Studio's existing 160 KiB response limit. The scaler preserves premultiplied pixel rounding. Media Hunter keeps its own preview dimensions.
- **Project Oracle** keeps the displayed sharing action and its Windows accessibility name in sync when observation starts or stops.
- **Codex** can read an [exact field](docs/MCP.md#exact-literal-evidence-lookup-development-source) from a scoped, committed knowledge record and check its digest. The response preserves the source revision and evidence status.

- **Codex development plugin (source 0.7.0)** adds a [one-time frame check](docs/MCP.md#check-a-displayed-oracle-frame) to a manually started Oracle preview. The response includes frame dimensions, sequence and age. It sends no image or text and grants no input. The [desktop skill](docs/REFLEX-DESKTOP.md) routes explicit button requests through the existing sharing controls.

- **World State and OCR** reject invalid spatial evidence before temporal comparison and keep the final freshness check. CLIP tokenization reuses a bounded buffer for Unicode word fragments.
- **Flow** preserves the previous complete diagnostic when publishing a replacement fails. Existing saved-text admissions can become stale. [Repeat qualification and review](docs/SKILL-SDK.md#upgrading-from-a-build-with-the-previous-flow-report-writer) before reuse.
- **Transfer Lab** adds four opt-in comparisons on synthetic tasks. The targeted acquisition study did not establish an advantage over uniform sampling. No study changes the active policy.

- **Codex development plugin (source 0.6.1)** reconciles a lost typed submission reply with one read-only lookup of the recorded original request. A missing or staged reservation is not approval, completion, or permission to replay. Observation does not create, lock, or rename ledger records. Exact typed task reads distinguish REVIEW, accepted cancellation, terminal cancellation and retained receipt verification; pending tasks with an accepted Stop no longer ask for approval. Read/cancel requests reject extra fields. This does not change execution or approval authority.

- **Codex development plugin (source 0.5.2)** can read the current MCP connection instance, launcher source comparison and declared local runtime stamp before an approved typed workflow. Reconnects do not renew grants or prove receipt continuity. No queue or Studio effect is performed by the read.

- **Codex development plugin (source 0.5.1)** documents the existing approved background composition fixture. Saved release-check presets report bounded advisory readiness before submission, without queue changes or extra permissions.

- **MCP settings** can arm a one-time Studio connection test. The developer Bridge can request only the local test indicator, then read the same receipt without repeating the action. Closing or stopping the grant revokes it; no application input or expanded desktop permissions.

- Studio now counts time spent sending a media request toward its deadline. Cancelling a blocked Shelf lookup releases the reader. A save that has already published can still return its receipt.

- **Sun** stays above pinned Live strategy panels. Advanced glow adds drifting violet, pink and gold light on the observed display. The Classic preview no longer draws a second outline. Windows controls its own capture indicator.

- **Strategy Games → Watch & review** separates Experimental results from live damage, stopped attempts and ability commands. Optional local saving keeps up to 24 attempts across restarts. It starts off. The selector still learns only from confirmed finals in the current session.

- **Codex plugin 0.6.0** adds [local Studio control](docs/MCP.md#control-one-window). Share selected Windows buttons in Project Oracle or allow tests on a private Strategy Games window for 15 minutes. **Reload game** checks Home without entering a battle. The developer MCP client waits locally and can recover a reply by ticket.

- **Experimental** spreads a troop stack across nearby landing points in order. A successful drop no longer skips the next point or moves the line toward a distant fallback. Heroes still follow the latest confirmed landing.

- **Random goblins** retries the loot label on the same frame when the first reading misses thin letters. This can prevent `GX-40` on an open Single Player map without extra clicks.

- **Strategy Games** follows the centered five-spell bar when a loadout change shifts every card. Studio shows which Experimental cards are still lit or unclear after the last spell. The summary keeps troop and spell stacks, siege and hero health bars, and immediate command responses separate. The final score reader now checks for an exact duplicated column inside the percent sign on narrow captures.

- **Experimental** keeps the wave on the measured or projected boundary. A quick check sends confirmed leftovers before spells. A clipped reinforcement on the wide bar can cast first. Choose Default, Rust only, Force AI model or Rust + forced AI with a compatible private profile. Local CLIP ranks changing regions for the first cast. Live view reports the actual method and any fallback.

- **Strategy Games** adds a session-only Experimental switch for one private field at a time. Estimated entry points and unreadable counts can continue into siege, heroes and spells. Live view separates commands from observed changes. Only final scores inform the next opening. Standard mode can deploy a recognized siege machine after the main wave.

- **Strategy Games** commits the full lead stack even when the air line falls back to a smaller set of entry points. Matching plans can start earlier. Random goblins and Fight here retry an unreadable opening card on the same field.

- **Strategy Games** follows hero health while deploying support troops. On the wide army bar, the controller waits for a moving portrait to settle and checks counts that touch the selection border.
- **Strategy Games** reads the health bar above wide hero cards and checks the portrait inside its frame. If a hero order loses confirmation after the full line, Studio can keep watching the score with input off when two fresh frames still match the field.
- **Strategy Games** follows raised hero portraits and reads support counts on the wide army bar. It checks the selection frame against the original slot before sending a deployment.
- **Random village** separates the multiplier from the number on the third army card. A stray stroke could make eight units look like eighteen and stop the search at My Army (GX-27).
- **Random goblins** keeps tracking the damage meter when hero equipment partially covers the middle of the army bar. Opening a field still requires the complete divider.
- **Strategy Games** adds Random goblins for compatible private profiles. It picks a visible solo target and keeps its timing history separate from ordinary searches.
- **Strategy Games** can read an open single-player map at 0% without a countdown. Fight here checks the troop bar height, identifies the main group in a supported mixed air army and follows the measured wave with recognized heroes.
- **Studio** opens new profiles in Nord with Ultra, Sun and Advanced glow. The taller layout keeps the sidebar clear. Middle-click over a control to switch between the last two pages.
- **Strategy Games** checks small camera shifts against the original field and can use a second healing charge on a separate group. Failed starts and unreadable armies have distinct history messages.
- **Strategy Games** keeps the lead selected through the last drop on a measured air line. The four hero turns now precede the support pair and spells. Other formations wait for a stable count when switching back to the lead.
- **Strategy Games** can finish a confirmed 17-unit air line even when the optional reserve calculation runs out of time. Live view distinguishes an unreadable card, a changing field and a missing formation. The last scan now explains older GX-30 history entries too.
- **Sun** uses a soft indigo-to-gold glow without a solid stroke or red highlights, including advanced display lighting. The Windows capture indicator is separate.
- **Strategy Games** spreads the matched 17-unit air stack along one measured edge with no reserve. The first hero behind the line is the support card. Live view shows landing points and estimated first targets. Random village spends longer comparing the edge before committing.
- **Random village** compares recent routes before deploying troops. Live view shows how often the latest entry was chosen. **Fight here** skips the extra wait.
- **Strategy Games** checks each hero separately when a skin or selection animation obscures the first card. It tracks the raised portrait border and health bar independently. The final score reader rechecks narrow displays for duplicate columns in the digits.
- **Strategy Games** shows all four hero outcomes in screen order. After the lead, ReflexCore uses the visible shortcut for the card with a mode picker and clicks the other two portraits directly. Each selection needs two fresh readings before placement. The ability watch compares a raised health bar with the deployed portrait even if a flash briefly obscures it.
- **Strategy Games** now sends the army first, then up to four recognized heroes through the same entry in the private simulator. Each hero needs a confirmed selection. If a health bar disappears, the next hero can still deploy. Only confirmed bars enable abilities.
- **Strategy Games** shows how long a private search has taken. The first field starts the battle clock, so a slow search leaves time for support and the final result.
- **Strategy Games** follows shrinking health bars on confirmed heroes and checks the private session as health starts to fall. A short strip alone cannot confirm a deployment.
- **Strategy Games** checks the actual hero landing for movement. After the last reserve, losing the camera reference can end control while Studio continues watching for a verified final score.
- **Strategy Games** can wait for a fresh advance after a busy entry and shows the wait in Live view. Only a new rise in damage and a protected route can lead to a first hero shortcut.
- **Strategy Games** keeps damage progress observed during a reserve deployment and tracks cover separately from moving spell targets in the private Game X lab.
- **Strategy Games** can send the first hero behind the advancing wave before healing in the private Game X lab. When the entry is busy, it checks again after the healing decision.

- **Strategy Games** can compare the health bars of several deployed heroes in one frame. In the private Game X lab, Live view reports ability presses and how many cards visibly dimmed afterward.

- **Strategy Games** tracks the raised portrait against its original appearance. In the private Game X lab, up to three heroes can follow the first one using the keys shown in the current formation. Live view separates a selection, a confirmed health bar and a held order.

- In the private Game X lab, a raised portrait can stay selected without its painted corner looking like a health bar. Spells can follow short, consistent movement even when the tile scale is unclear.

- The private Game X view keeps confirmed troop shortcuts visible through the end of the attempt. The result reader can recognize a percent sign with doubled edges on a narrow display.

- In the private Game X lab, Live view separates a single ability press from the following card observation. The updated signed profile checks for a sustained health drop and keeps the moving group in range when comparing shared spell targets.

- **Appearance → Window capture** previews the selected style for four seconds. **Sun** follows a moving window and stays visible when a watched window is still. Switch on **Advanced glow** for light around the active display or turn off the softer **Cursor glow** separately. Classic and the Windows capture indicator remain available.
- Private Game X sessions can select troops, spells and a ready hero using visible number and letter labels. Reassigned labels work within the supported set. Unclear labels keep mouse selection available before any key press.

- In the private Game X lab, a hero can follow moving cover behind the leading wave. Boost and heal now use separate motion estimates. Matching troop key labels allow a verified keyboard selection. The result reader also checks compact source pixels on narrow windows.

- Oracle and ReflexVision share a Rust observation library. Expired frames skip OCR buffer growth. The reset note prepares both views in one buffer.

- Dev preview and Stop require the same live spectator and an unambiguous game session.

- The lab route selector remembers several blocked turns per actor and rejects movement from a stale command.

- The repository observer can retrieve earlier intent and Companion studies by ID. Missing evidence remains uncertain.

- The Ultra title ribbon uses a hardware shader when supported. Other rendering modes keep the existing fallback. The capture picker respects Stop before accepting a source.

- Shared Control explicitly reports unresolved requests when stopping. The live strategy reader keeps its 12 ms frame budget.

- Local file readers share Windows identity and link checks. File Intelligence retains its existing storage and snapshot verification.

- Goal shares its planner with Flow and World State. A missing claim or uncertain cancellation marker stops later actions. Status reads only published events.

- Media Hunter can reuse a local subject model for up to 16 comparisons. Unload the model explicitly or leave the panel. Saved vectors release the image encoder.

- Group independent branch reviews with -Stacks and inspect a bounded sample of current PRs using the read-only GitHub attention command.

- Companion ignores incomplete release markers during a middle drag. Studio explains how to restore a missing capture helper.

- **Practice controls** share visible contact checks and view projection. The selector checks the selected identity again before publishing a position. Stale cached attacks are revoked.

- **Owner console** supports duel and 2v2 presets in source. Single and grouped admissions recheck human capacity after engine callbacks. The ten-seat test build stays separate from the four-seat package.

- **Chrome extension** can open and verify a section by label on a trusted local page. Choose a nested path for up to three sections. Ambiguous labels stop the action. Disabled sections stay closed.

- **Branch review** lists every remote-tracking branch outside the selected history with `Compare-IntegrationBranches.ps1 -Remote origin`. The detailed comparison distinguishes ancestry from equivalent patches and flags commits omitted by `git cherry`.

- **Studio previews** can show the first fresh picture even if a heartbeat reaches the window first. Oracle and ReflexVision distinguish a broken packet from a closed source.
- **File Intelligence** opens existing snapshots for search, Agent, content and Delta reads. Stale requests and inaccessible folder selections leave a missing index alone.
- **Media Hunter** keeps a verified save usable when Stop arrives after publication. If the order is unclear after restart, Studio asks you to check the destination.
- **Reflex Batch** releases its unfinished PNG on NTFS even if Windows terminates the converter. A completed publication survives. Existing files are never replaced.
- **Goal Agent** preserves cancellation and uncertain outcomes when a Flow report, progress event or queue receipt cannot be saved.

- **Project Oracle and ReflexVision** share the Studio preview code. If the capture helper exits during a resize or graphics reset, Studio clears the picture and offers a restart. Each viewer keeps its own source selection, expiry limit and controls.

- **Strategy Games** gives a moving group time to clear a brief burst on the edge before choosing a hero. The decision needs three new matching views and an updated damage reading.

- **Strategy Games** can recover the final score in a narrow window when scaling distorts the percent sign or the return button. Earlier unconfirmed attempts stay unchanged.

- **Strategy Games** checks where the group is moving after support. If one approach fades, the hero can follow a clearer one before selection. Studio shows the change or explains why the hero stayed in reserve.

- **Strategy Games** can read a small green final percentage when Windows misses it. If the wider panel misses part of the return button, ReflexCore checks both words together in a closer view. The battle meter alone still cannot supply a final score.

- **Strategy Games** fixes a false Stop after reserve deployment. ReflexCore can now read the next frames and decide whether to send support. A new Stop signal still ends control.

- **Strategy Games** gives a sparse field time to form a plan before zooming out. The Game X reader can recover one clear side when scenery hides the others. It also checks the divider above the cards to keep green terrain out of the health reading.

- **Strategy Games** reassesses the approach before each of the last two archers. A retreat can redirect them. An unconfirmed hero placement keeps both back. Studio shows the chosen entries or the reason for holding them on the enrolled Game X profile.
- **Strategy Games** can hold or release one matched hero card after the reserve and healing decisions. Studio explains the choice and reports health and movement separately. Unclear orders are never repeated. This change requires the matching private Game X profile.

- **Strategy Games** checks the current display in the private lab. A stored Android report from an earlier freeze could make one game window appear twice. Ambiguous focus still stops control.

- **Agent → Codex limit note** can save both available reset times with **Ctrl + left Alt** in Codex or **Save limits now** in Studio. Turn on **Read resets directly from Codex** to skip the hover step. The visible-menu mode stays available. Studio checks the published file before showing success and preserves text outside its section.

- **Strategy Games** can follow several moving groups while selecting a spell. After the reserve goes in, the private controller can reinforce a push or try another scanned entry. **Live view** shows the decision and new hero health bars on one supported formation. Menu transitions wait for a fresh frame without repeating a click. Requires a matching private controller. The public installer is unchanged.
- **Strategy Games** recognizes **Find a Match** beside a gray tournament status. After a brief camera shake, deployment waits for two fresh views of the original field. Small stock labels and live damage have new readers.
- The private result reader checks a compact score area on dark end screens. It requires three consecutive matching results, including zero-star defeats, and rejects totals below the last observed damage.
- After selecting a spell, the private controller checks the moving group again before placement. **Live view** distinguishes a confirmed unchanged percentage from an unreadable meter while waiting for the result. These changes require the updated private profile and Studio. The public Beta 1 installer is unchanged.

## 0.7.1 Beta 1

[Windows Setup](https://github.com/triple6xseven/ReflexCore/releases/tag/v0.7.1-beta.1-windows.1) · [Installation and verification](docs/WINDOWS-DOWNLOADS.md#windows-beta-1) · [Source](https://github.com/triple6xseven/ReflexCore/tree/c58e56b178b1a07188a918e66ddeb31df4278c7a)

- **Project Oracle** brings local window observation, small counters and World State to the Windows download. **Connect Chrome** is available on Overview and Agent.
- **Strategy Games** can display estimated support areas and remaining time after a confirmed inventory change. The private controller compares overlapping groups and can recover a hard-to-read final percentage using two alternate readings. Game X input still requires a separate private profile.

- **Fight here** starts from a visible, untouched private field. **Random village** still starts a new match. **Practice** and **Watch & review** group the secondary tools. **Watch in Oracle** is the former read-only Scout action.
- Strategy Games now tracks changes to the first troop counter across frames, checks the reserve against observed entries and reads the private result separately from the live meter.

- **Strategy Games → Random village** adds a single private simulation request for a signed lab profile. The field diagram, selected entry groups, remaining units and any observed result are separate from practice scores. The public installer contains no private enrollment.

- Fixed an oversized engineering memory entry that prevented Bridge from looking up even unrelated topics. Strategy Games now has its own group within the existing catalogue.

- **Scout new village** compares a two-second wait with the previous wait on the same counter. **Meter timing** shows the observed delay, both errors and how many comparisons were interrupted. Stop keeps the last result visible. The comparison never sends input or changes the reserve.

- **Scout new village** can re-read a compact counter that Windows interpreted as letters. Scout checks the current digits in a previously tracked slot and waits for a second frame before reporting a drop.

- **Scout new village** now deducts a repeated count drop from the previous limit and waits for the delay observed before the last meter rise. Hover over the estimate to see the drop, remaining limit and observed delay.

- **Strategy Games → Scout new village** checks once for a newly opened window when the list is empty. Scout checks a revised reserve against two later readings of the same field. A stall can reopen a limited proposal. New progress withdraws it. **Stop observation** keeps the last three events for review. Unfamiliar fields remain read-only.

- **Strategy Games → Try Auto-adjust** and **Test new village** show the estimate for a route that can still be checked when its alternative becomes unavailable. A missing view or a new sequence no longer looks like a lost route. **Switch vs keep** compares the cost of each revision with keeping the old route and lists unrated changes separately.

- Scout keeps the opening reserve across repeated changes in the same counter. **Same counter** starts a fresh comparison for the new amount.

- **Strategy Games → Scout new village** can follow the planned counter through the first change into battle. An opening comparison shows the first two confirmed readings and keeps the preview reserve. No earlier score is assumed.

- **Test new village** opens a checked plan automatically for a counter seen across all six views. **Next change** steps through revisions. Use **What if** to try a different count on the same field without sending input. **Scout** keeps the next confirmed reading beside its five-second check in the local timeline.

- **Scout new village** now checks a five-second progress target after a count drops. It can reduce a proposed follow-up or keep the entire reserve. **Try Auto-adjust** lets you change group size in one click and compare plans at the same frame.

- **Strategy Games → Try Auto-adjust** opens a saved field, marks the size of each group and pauses at a plan change. **Test new village → Auto-adjust** uses one repeated count from the captured field. **Scout new village** checks the next confirmed HUD reading after a visible count drops and revises a reserve suggestion. All three are read-only.

- **Strategy Games → Test new village** lets you compare two opening decisions on the six views you just captured. Try a repeated counter as a whole group with a reserve. In **Review scans** the timing switch now stays in place.

- **Strategy Games → Review scans → Compare timing** shows what happens if a slower route needs a second view to justify its extra coverage. Switch between both plans on the same recorded frame. Live control is unchanged.

- Windows Setup now uses the Studio version with a separate package number. The hosted upgrade check starts from Preview 6.

- **Review scans → Replan → Next change** pauses at a revised decision. Compare switching and keeping the previous route on the following view. Numbered buttons switch recordings directly.

- **Test new village** now turns on text reading before route comparison. Starting from a stopped reader used to capture frames without producing a comparison.

- **Test new village** compares six fresh views of an open field without sending input. Inspect the routes after capture stops. **Replan** also compares adaptive and fixed plans on later recorded views.

- **Strategy Games → Review scans → Replan** runs the current Rust planner on the recorded diagrams with old choices withheld. Compare the previous and new split under the same conditions. Scout also shows when a proposal changes.

- **Strategy Games → Study attacks** lets Rust choose a split from saved route costs before you reveal the actual attack. Only earlier matched, request-bound outcomes can change the choice. This offline mode sends no game input.

- **Scout new village** can compare whole-unit plans for one repeated counter during a timed opening. The rings and the reserve reflect that count. Other stacks stay separate and the observer sends no input.

- Added an opt-in Windows study of small marked counters using the existing Rust neural runtime. The [held-out comparison](docs/BENCHMARKS.md#can-an-isolated-reader-recover-missed-counters) measures recognition only. Studio continues to use its existing reader.

- During **Scout new village**, Studio can keep following visible counts when the field outline disappears. It compares a single confirmed drop against a stable second count and shows the pace needed by the next check.

- **Scout new village** can compare two five-second forecasts with a later damage reading and switch methods during observation. The comparison stays in memory. **Scan only** explains a failed private session check separately from a reader failure.

- **Scout new village** now distinguishes the army menu, preparation, a running field, replays and results. Visible slot counts require repeated evidence. An expired opening disappears even when the timer goes missing.
- **Scan only** can recover one read-only scene from the same window when the private session passed but the reader failed to start. Practice history separates decisions linked to verified execution and outcomes from older scores.

- **Scout new village** in Strategy Games opens a live, read-only route comparison for the selected window. Project Oracle marks proposed approaches and compares progress at the same work budget.

- Oracle now presents completed text readings without waiting for another repaint. During a live field review it can refresh corroborating text sooner. The evidence still expires after 650 ms.
- **Find a field** asks the local model for an exact reviewed label or an explicit refusal. Studio keeps the original screen order. See [field selection results](docs/BENCHMARKS.md#reviewed-field-study).

- Project Oracle can compare holding a reserve with redirecting it after a missed first contact. The live view explains the expected coverage and the cost of changing the plan.

- Added optional route comparisons to Project Oracle and local outcome estimates to Strategy Games. Studio can choose the Rust planner based on matched practice outcomes. The practice controller and its permissions are unchanged.

- Moved the native package, Studio and StudioHost to 0.7.1 Beta 1. The title now identifies the running application independently of the original installer stamp. Windows Preview 6 remains the published alpha.
- Added the [Game X case study](docs/PROJECT-ORACLE.md#from-one-scan-to-a-verified-result), [three native timings](docs/benchmarks/game-x-strategy-windows.json) and a withheld request. Individual observations cover two calibrated exercises.
- Project Oracle can surface coherent movement of visible text rows. In Strategy Games a zoom step clears the previous field and its age before a rescan.

- [Strategy Games](docs/PROJECT-ORACLE.md#strategy-games) now shows decision source, relative route costs and observed deployment progress in Live view. Review scans replays local field estimates separately, when available. The read-only [Rust field study](docs/BENCHMARKS.md#field-observations-without-an-exercise-label) adds scenery controls and a bounded comparison on two private sequences. It grants no additional control.

- Added one-shot [Bridge practice](docs/MCP.md#one-private-practice) for enrolled Strategy Games labs. Studio owns execution after acceptance, verifies receipts locally and marks interrupted requests unresolved. Existing manual checks and history stay separate.

- Added local attempt history and per-strategy results to [Strategy Games](docs/PROJECT-ORACLE.md#strategy-games). Incomplete attempts remain visible. Manual checks cannot increase the win count. Compatible private profiles can report an early end or a confirmed zero-star result.

- Made **Scan & Battle** the primary [Strategy Games](docs/PROJECT-ORACLE.md#strategy-games) action. Studio checks for a stale selection, waits briefly for focus and shows the current phase. The private v3 profile supports one supervised idle recovery and signed updates. **Scan only** and **Plan only** stay read-only.

- Added [Strategy Games](docs/PROJECT-ORACLE.md#strategy-games) to Studio for a privately enrolled solo lab. Review the field, preview a local strategy or request one supervised attempt. The local history distinguishes final scores from in-battle readings. The private adapter stays outside the installer.
- Fixed blank field feedback and worker startup after launching Studio from a different PowerShell edition. Added a detachable **Live view** with map layers, route costs, deployment status and explicit decision source. **Rust only** previews and plays without a model. The lab remains limited to two enrolled exercises.
- In [Oracle → World State → Find a field](docs/PROJECT-ORACLE.md#find-a-field), review nearby labels and ask a local model which field matches a goal. A fresh reading must corroborate its position before Studio emphasizes the value. The model has no input controls.
- Studio folder checks and Oracle now share request ownership and cancellation. Withdrawing a submitted request discards the result while the runtime accounts for provider completion.

- In [Project Oracle](docs/PROJECT-ORACLE.md#observe-a-window), try **Read text → Small counters** for small bright quantities or percentages. This experimental view can miss digits. Switch back to ordinary text for prompts. The reader now resets text tracking on two more English inactivity phrases.
- In [Project Oracle](docs/PROJECT-ORACLE.md#observe-a-window), **World State** shows where possible words appeared and which ones repeated. Studio clears links after interruptions. Corrected the projection of angled OCR boxes after a generated label disappeared.
- Oracle can outline visible text using the local Rust runtime and Windows OCR. **Read text** starts off. **Light on dark** can help with bright labels. Read the [private laboratory results](docs/BENCHMARKS.md#game-x-private-laboratory-test) for failure cases.
- [Project Oracle](docs/PROJECT-ORACLE.md) adds an experimental observation page to Studio. Select an authorized window, see its live frames and age, and stop without sending input or calling a model.
- The Windows package builder checks the renderer, avatars, notices and .NET prerequisite before packaging. See [the input inventory and outstanding attribution](docs/COMPANION-ASSET-LICENSE.md#windows-package-inputs).
- Maintainers can [check a separate MCP launcher](docs/MCP.md#test) for queue reader drift. Windows transport tests now distinguish a delayed startup from a stalled response and cancellation.

- Goal runs check all selected Flow documents before the first action and use the same definitions for execution and reliability history. An incomplete UI scan cannot establish a unique target. See [input limits](docs/COGNITIVE-RUNTIME.md#what-the-goal-agent-runs).

- **Bridge usage** starts off in Studio → MCP settings. Cached reads stay local. A failed account check no longer blocks managed task receipts or makes an old allowance appear current.

- **[Tip-Top](docs/TIP-TOP.md#when-a-checkpoint-is-ready)** now distinguishes a recorded draft from a checkpoint ready to resume. Save, Check and Discover report missing evidence, pending work and completed tasks consistently.

- **Queue & History** shows [what remained after an interrupted Compose text task](docs/QUEUE.md#review-an-interrupted-composition). A different file with identical bytes cannot pass the original copy check. The tray preserves the first observation and never retries the write.

- [Shared Control](docs/STUDIO.md#shared-control-in-private-practice) checks the selected private player, window and session before input. A second client with the same executable name cannot inherit the selection.

- [Handoff reports](docs/HANDOFF-FOLDER.md) can be published in deep local folders across the Windows 260-unit path boundary. An existing report still wins a name collision.

- [Recover an interrupted model load](docs/NEURAL-MANAGED-EXECUTION.md#interrupted-model-loads) without repeating the request when the provider already confirmed completion. The Model Console text test now respects shared admission and Stop.

- Review the exact folder and report before approving a check in [Queue & History](docs/QUEUE.md#review-a-request). The tray waits for a complete approval, Studio checks the report bytes, and late results stay in recent history.

- Start [Chrome pairing](docs/CHROME-LOCAL-PAGE.md#check-a-chrome-window-from-studio) from Overview or Agent. Return to the same code during its one-minute lifetime. Studio distinguishes Chrome codes from task descriptions, supports pasting a multiline draft and opens the queue or its approval and readback view directly from Overview.

- Find Windows Setup and the [add-on menu](docs/WINDOWS-DOWNLOADS.md#add-ons) at the top of the project and Wiki. The [Chrome guide](docs/CHROME-LOCAL-PAGE.md) starts with the included Media Hunter extension. [Current triage](docs/audit/TECHNICAL-AUDIT.md#current-triage) separates local practice from optional server discovery.

- The owned World State visual diagnostics now bind a frame to an independent readback in the same session. They reject invalid geometry and signal transitions, timestamps that were in the future at header receipt and observations that expired during verification.
- Studio now shows the proposed PNG path and its confirmation together after an Agent preview. Previously the path could remain below the viewport even when the confirmation button was visible.
- **Agent → Try: Preview WebP → PNG** checks one WebP added from Shelf and shows the proposed Batch destination. English and Russian requests support the same preview. Creating a file still requires **Convert to PNG**.
- **Stop task** now cancels local Media Hunter image matching. Studio discards late results, distinguishes a stop request from confirmed exit and keeps a cancelled cache write from replacing saved vectors.
- ReflexVision accepts only valid capture times, retires failed streams and limits the optional detector to one fresh retry after timeout. Studio coalesces updates while the reader continues on separate buffers. See [measurements and limitations](docs/BENCHMARKS.md#reflexvision-frame-delivery).

## 0.7.1-alpha.2-windows.6 - Windows Preview 6

[Download and checksums](https://github.com/triple6xseven/ReflexCore/releases/tag/v0.7.1-alpha.2-windows.6) · [Source 8af05c8](https://github.com/triple6xseven/ReflexCore/tree/8af05c8d6ebaf815d3a35ff1a6571cb22d38c5fa) · [Setup verification](docs/WINDOWS-DOWNLOADS.md#windows-preview-6)

Since [Preview 5](https://github.com/triple6xseven/ReflexCore/releases/tag/v0.7.1-alpha.2-windows.5), you can use the following workflows in Studio.

- Check a small folder for empty files, exact nonempty duplicates or all files tied for largest. These explicit Agent checks run locally without a model. Search an indexed folder for today's largest log and select a verified winner in Explorer.
- Connect the bundled Chrome extension, then review one image or approve a page watch. Media Hunter supports PNG, JPEG and static WebP up to 4K UHD within its byte limit. Review progress in the widget, change filters, cancel a job and check interrupted saves.
- Collect temporary references on Shelf, preview WebP to PNG conversions in Batch, and compare indexed metadata against a named Delta checkpoint. Subject matching requires a separate local model.
- [Windows Setup](https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-alpha.2-windows.6/ReflexCore-Setup-win-x64.exe) and its [SHA-256 manifest](https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-alpha.2-windows.6/SHA256SUMS.txt) are the Preview 6 assets. The portable and CS 1.6 downloads stay at Preview 4.

### Implementation history and qualification notes

- Package the matching Chrome extension and local Codex plugin sources with Windows Setup. Preparing a Windows candidate now checks managed installation, data retention and rollback on a disposable runner. Publishing remains a separate maintainer action.

- Preview a static WebP with an embedded ICC profile in Media Hunter and Shelf. These small previews use the encoded color channels. Batch still declines conversion when the PNG would lose the profile.

- Preview a direct folder check in **Agent** in English, Russian or a mix of both. Choose a folder to list every largest file, find empty files or group byte-identical nonempty files. The check uses the registered verifier locally without an index or a model. The separate model-assisted workflow is still available.

- Review and save 4K UHD images in Media Hunter with ReflexCore Local Page 0.7.1. Use **4K UHD wallpaper** or choose **Max pixels** in a new collection. Existing watches keep their 8 MP ceiling. Shelf previews, local subject matching and WebP to PNG conversion share the new 8,294,400 pixel ceiling. The original size limit remains 8 MiB.

- When no saved image meets the chosen similarity threshold, use **Show closest** to review up to three suggestions below it. An excluded subject still takes precedence. The review rechecks the preview files without repeating inference.

- Keep Windows Runtime active across text and image model loading in a single Media Hunter search. The first uncached comparison could terminate its worker before any results appeared.

- Search recent verified Media Hunter saves by subject in **Agent → Media Hunter queue → Match by subject**. Compare an optional exclusion, review matched previews and choose which images to send to Shelf. Local CPU matching needs the optional, separately installed image model. Saving image vectors is off by default.

- Use **Agent → Media Hunter queue → Edit filters** to change an automatic collection without restarting Chrome. Studio rechecks waiting images, keeps the original budget and leaves active saves and published files alone.

- Choose **QHD wallpaper** or **Phone wallpaper** in the Chrome collection editor. Review and adjust the minimums before enabling the watch. **Reset minimums** restores the selected image width while preserving other limits.

- Set optional minimum and maximum file sizes for automatic Chrome image collection. Media Hunter shows excluded downloads under **Skipped**. Choose whether to skip identical files already saved in this watch. Existing files stay untouched.

- Turn on **View → Show Thumbnails** in the expanded Media Hunter widget to recognize completed downloads. Only visible verified images are read locally. Refresh checks them again.

- See received bytes in Agent and the Media Hunter widget during longer saves. A percentage appears only when the server supplies a size. Verified output remains a separate result. The file column now yields room for dimensions at small widget widths.

- Choose minimum width and height, shape, supported formats and an image limit for a Chrome page watch in Studio. Local Page 0.7.0 also filters a manual scan without changing the saved rule. Disable restrictive rules before downgrading.

- Chrome Local Page 0.6.1 uses the selected image's decoded pixel size for responsive image review and automatic width checks. A `2x` image no longer fails save verification simply because Chrome reports a smaller CSS size. The window summary labels its measurements in CSS pixels.

- Choose **Cancel this download** for a single queued or downloading Media Hunter image. Other jobs can continue. The application distinguishes a pending request from worker confirmation.

- Filter recent Media Hunter jobs by filename and state in Agent and the expanded widget. Arrange columns, compare image sizes and return to **Download order** without changing job priorities.

- Send an individual File Intelligence search result to Shelf. Select a collection and choose **Hash and add** to check the file and save a temporary reference.

- Choose **Match Batch outputs** in **File Intelligence → What changed?** to see which new files match the last saved Batch run. Other differences stay unattributed. This comparison uses committed metadata and leaves files untouched.

- Name PNG copies in **Agent → Reflex Batch** using the original filename, position or image dimensions. Move rows before converting and check for collisions in the preview. Originals stay in place.

- Choose **Add to Shelf** on a verified Media Hunter result. Pick a collection and confirm **Add here** to recheck the original download and keep a temporary reference. No second download or file copy.

- Choose **Preview** or press **Space** in an expanded Shelf to check and view one local PNG, JPEG or WebP. The image stays in memory. Selecting another item removes it.

- Choose **Add to Batch** on a local WebP in Shelf. Preview and conversion now recheck the selected reference through publication. Removing it invalidates a pending approval.

- Open Shelf from the tray, including when Studio is closed. A busy tray status file no longer changes the outcome of a queued task. Inspect interruptions and recovery under **Logs → Tray**.

- Group local files and verified Batch PNGs in temporary Shelf collections. Open the floating window from Agent or Companion & Widgets. Headless tasks can keep separate inventories, check references and explicitly share a verified item.
- Exercise interruption before and after the saved Batch list is published. Restart reads the last complete list and ignores uncommitted output.

- Opt in to save references to verified Batch PNGs for 24 hours. Check the latest saved run on this PC or forget the references. Shelf never removes your output files.

- Agent → Reflex Batch previews up to 16 selected static WebP images and creates new PNGs after review. Studio verifies pixels and reports each result. The optional local activity read now includes Batch counters.

- Compare a named metadata checkpoint with the latest indexed observation in File Intelligence → What changed?. Review changed paths and logical directory growth locally. No source file is modified.
- Filter Chrome, Media Hunter and Delta events in Studio Logs. Explicitly enable Share activity with MCP for a bounded, on-demand developer summary while Studio is open.

- Set High, Normal or Low on pending Media Hunter downloads from Agent or the expanded widget. The queue keeps arrival order within each level and shows the actual waiting position.

- Connect Chrome from Studio Agent without a setup script or copying an extension ID. Verify the current-user host, approve a profile in Chrome and repair or remove the owned link from Studio.

- Add JPEG (.jpg and .jpeg) and static WebP alongside PNG in Media Hunter. Save the original format directly or through the queue. Existing PNG-only rules require renewed consent to include photos.

- Use Studio styling for the Media Hunter title bar, menu and controls. Restore the compact widget position on restart. Add direct links between the widget, Agent and Chrome review.

- Let an explicitly authorized Chrome page submit matching PNGs to Media Hunter after the popup closes. The optional watch limits downloads by origin, width, time and address count. Disable it in the queue.

- Add interrupted PNG verification and a bounded Media Hunter queue to Studio Agent. Pause, resume or stop approved background work and view recent results in a separate WPF widget.

- Review one same-origin direct PNG in Chrome and save it from Studio with bounded native decoding, no replacement and independent file readback.

- Add an explicitly approved Chrome window summary in Studio Agent with one saved profile pairing, tab counts and optional active-page image and video measurements. The existing loopback heading task retains separate authorization.

- Add an opt-in Studio task for an exact Chrome heading lookup and verified highlight on a user-bound local test page.

- Batch exact continuation details through the guarded local Observer and provide compact verified Discover output. Older Observers retain the paged path. Keep checkpoint, evidence, Git and prompt verification.
- Set developer QA for owned games and desktop applications as the first commercialization hypothesis. Record candidate control profiles, independent test oracles and qualification criteria.

## File Intelligence development history

- Support a process-scoped Studio launch that leaves the file index and its live monitoring outside unrelated workspace checks.
- Let Studio Agent find exact or partial filenames in a chosen indexed folder and show up to five independently verified paths.
- Add **Find largest log today** to Studio Agent. Rank a selected indexed folder, verify the unique result's identity, size and modification time, then offer the existing explicit Explorer selection.
- Add explicit whole-word content search for a bounded sample of indexed TXT and Markdown files, with verified file identity and visible coverage.
- Let Studio Agent show a single verified file in Explorer on request and independently confirm its selection.
- Qualify experimental FIDX search in an isolated Studio host and compare both native search paths on materialized Windows NTFS project trees. The shipping File Intelligence store is unchanged.

- Add an experimental FIDX monitor request that can re-enumerate affected directories under a continuous watch and falls back to a full scan when evidence is incomplete.
- Reuse the held enumeration directory for experimental FIDX link witnesses. Verify same-name substitution and publish matched NTFS measurements on real project files.
- Add opt-in monitoring for selected local indexed scopes, with per-scope Pause, Resume, Stop and catch-up when Studio reopens. Keep serving the last committed metadata snapshot during reconciliation.
- Re-read affected directories before publishing changes. Detect notification gaps and report stale, partial or unavailable coverage. Show watcher-session activity and worker resource samples in Studio.
- Use a scoped directory and extension index for combined location and extension searches. Keep earlier snapshots readable before the next refresh prepares that index.
- Display the first ordered search page while Studio retrieves the exact match count. Cancel superseded work and keep both responses bound to the same snapshot.
- Reuse one Studio-owned native process across completed searches. Retire the process after inactivity, cancellation or a broken response.
- Speed up index scope maintenance with a parent lookup and compact ordering keys. Stop scope removal from Studio and verify the outcome from the saved index.
- Use bounded covering lookups to accelerate exact totals for selective File Intelligence path, extension and size filters.

- Qualify read-only What changed comparison for the standalone FIDX experiment, with paged details, explicit hard-link uncertainty, and partial-coverage safeguards.

## Chrome Local Page development history

- Add an experimental Chrome toolbar popup for owned loopback pages. Filter visible headings, highlight one with computed-style readback, and revoke the bound document observation with Stop.

## Unreleased - Private Reflex team sizes

- Keep the selected private server isolation preference when starting a trusted LAN lobby. Verify the isolated server against the selected LAN address and port.
- Add a saved custom Reflex match preset with independent T and CT counts of one or two. Verify each team's actual roster before enabling Join and Watch.

## Unreleased - CS account protection

- Offer manual joining from the already open Steam-library CS client and leave the player's game and Steam session alone. Qualify server-side development in isolated fixtures without personal account access.

- Preserve the last usable Dev test window bounds when a tracked window is hidden or temporarily too small to restore.

## Unreleased - Optional CS 1.6 integration checks

- Move Integration & Setup below the CS play controls. Keep automatic file audits off by default and show the last completed check time separately from live server readiness.
- Make the on-demand audit cancellable and report the specific outcome when it completes.

## Unreleased - Private HLDS failure reporting

- Preserve confirmed Steam initialization errors from the owned HLDS log or dialog. Check process exit and release of its UDP listener before reporting a clean stop.

## Unreleased - Dev test preview readback

- Check the current detached ReflexVision surface, source identity and frame freshness before reporting that Dev test is watching ReflexCore. Report an interrupted preview independently of the F9 connection.

## Unreleased - World State fixture ownership

- Keep the newly created World State scratch directory bound through setup and cleanup. Independently witnessed files and directories scope deletion. Preserve normal owned copy publication.

## Unreleased - Concurrent read-only Focused inspection

- Allow an independent deterministic flow while the read-only Focused fixture awaits inference. Keep exclusive ownership for the discovery window and effect-authorized operations.

## Unreleased - Focused provider completion evidence

- Retain the exact complete provider witness on cancellation while refusing its semantic result. Keep an unresolved reservation when the complete response is unproved.

## Unreleased - Deterministic owned copy admission

- Route the explicitly authorized Focused copy fixture directly through the verified composition even when a model is configured. Keep semantic diagnostics read-only and report cumulative controller verification time.
- Reject byte-identical replacements of an owned source and retain an unowned replacement during teardown.

## Unreleased - Focused owned copy pilot

- Execute one explicitly authorized disposable WinForms copy through the existing skill executor. Report independently verified publication, progress during inference, and the zero-model baseline.

## Unreleased - Focused controller verification

- Add an opt-in asynchronous Focused fixture. The controller checks registered saved-text evidence while a local provider returns one bounded intent.
- Reject changed fixture evidence while a request is pending and report observed controller check timing.

## Unreleased - ReflexVision desktop observation

- Add an owned Windows fixture where a fresh geometry change from the capture helper requests a new read-only World State observation. Verify the geometry independently and retire capture when the source closes.
- Exercise the same refresh and source retirement with an owned WPF window. Compare a pixel-triggered status refresh with independent native UI Automation and reject a same-title replacement source.
- Add an experimental owned WPF diagnostic for a Ready marker covered by a Waiting surface. Corroborate the rendering independently and qualify matched-state, unchanged, stale and replaced observations.

## 0.7.1-alpha.2-windows.4 - Windows Preview 4

- Add a separate setup for a managed Valve HLDS copy, checked upstream server extensions, prebuilt ReflexCore modules and the supported Dust II routes.
- Add file verification and repair actions to Studio. Keep live server and player readiness separate.
- Add **Start Dev test** for the owned Sandboxie spectator, detached ReflexVision and the ordinary player's scoped F9 connection. Preserve client bindings and remember the verified game and Studio window positions.
- Select the installed CS 1.6 folder to install the Add-on. Setup finds ReflexCore and automatically acquires the official HLDS files. Existing compatible server folders remain available in Advanced options.
- Include the Windows ReflexVision capture helper in Setup and Portable.

## Unreleased - Owned Studio practice supplies

- Stock a living local teammate owner and Reflex with one HE grenade, one smoke grenade, and two flashbangs. Refill up to the normal inventory limits in the Studio practice lobby.
- Keep the stock nine-minute round clock, ordinary C4 and round outcomes, and existing teammate and practice controls.

## Unreleased - Local quick join

- Prepare the selected client's F8 destination when the owned Studio server is ready. Clear the matching destination on stop and retain the verified Studio Join path on clients whose main menu ignores F8.

## Unreleased - Studio lobby connection

- Show join progress and server errors on the server card. Copy the running lobby's address for Favorites or copy its console join command.
- Explain trusted LAN admission and offer a private start when LAN cannot start.
- Disable stock idle kicks on the Studio server and request prolonged buying and the stock maximum round length.

## Unreleased - Local player control candidate

- Add a consent-based F9 toggle for the local human player and a separate prepared Dust II listen profile. Report the player's server userid, life and current control mode.
- Correlate Off, Observe and Learn with the owned session and the module's actual acknowledgement. Show live approach counters and retained training history separately.
- Add explicit lobby visibility, team-specific practice bots and a bounded aim drill. The desktop demo checklist records the required interactive checks for this candidate.

- Show one Start/Stop control for the Studio server and separate joining a server from connecting a New Game profile. Allow explicit player disconnect while the game stays open.

## Unreleased - Studio lobby controls

- Show a single Start/Stop control and the private server's terminal state. Ordinary launches now use the selected game installation. Explicit game probes use the replay fixture.

## Unreleased - Learning controls

- Show the Learning mode and approach counts reported by the running lobby. Match each confirmation to its request and session, including repeated selections of the same mode.

## Unreleased - File effect verification

- Resolve MCP task IDs independently of the Studio projection and enforce cancellation scope under the queue decision lock.

- Require a matching live task supervisor for Studio approval and ordinary Stop. Bind activation and lifecycle commands to their runtime and process generation.

- Bind extension rename approval, the Windows move, and post-move verification to the same file identity.
- Preserve accepted queue cancellation and independently verified folder effects as separate outcomes.
- Bind Handoff report publication and independent readback to the same Windows file identity. Preserve published reports with unknown effects when verification cannot finish.

## 0.7.1-alpha.2-windows.3 - Windows Preview 3

- Refresh the managed Setup and Portable x64 payloads from qualified source `10af12f54b92e3c16b8d03e474ff8bc2c2933f36`.
- Include the updated Studio layout, theme and font controls, task queue and supervised file workflows.
- Include the local teammate, selected-window ReflexVision and current scoped experiment status. Game executables and optional models remain separate. The deterministic policy stays active.
- Include the current editor and file runtime, skill and state inspection, and Model Console lifecycle fixes. Developer plugin installation remains separate.
- Preserve the managed upgrade and data-retention layout. Publish Setup, Portable ZIP and SHA-256 checksums as a new prerelease.

## Unreleased - Local CS 1.6 teammate

- Add inline controls for the owned loopback lobby and selected-window ReflexVision.
- Separate target visibility, shot eligibility, weapon readback and independent damage evidence.
- Keep local training outputs inactive and report reservations and owned server policy separately.

## Unreleased - Model Console lifecycle

- Fence load, residency verification and lease publication against competing watchers and loads.
- Report cancellation and provider cleanup separately without killing a cooperating load on Stop All.

## Unreleased - Engineering recovery protocol v3

- Add snapshot-bound evidence and task detail pages, archived task state, unresolved operation lists and exact CI attempt references.
- Cover current Neural Engine dependencies and all five Codex SessionStart sources in the developer observer.

## 0.8.4 - World State Engine

- Qualify state-aware preview, separate exact approval and independently verified WinForms execution.
- Reconcile exact UI and disk predicate findings within a checked fixture generation and capture window.
- Track owned fixture generations, loss and recovery with bounded entity and transition history.
- Add read-only fixture observations with process-local identity, bounded freshness and independent disk comparison.

## Unreleased - Skill SDK

- Validate and inspect bounded local skill packages with typed ports and exact dependency fingerprints.
- Qualify, review, reuse and revoke packages through the existing owned Windows fixture, operator console and Skill Memory. Show recorded package evidence in Studio Skill Flow.

## Unreleased - Studio native workspaces

- Add configurable host CPU, GPU, RAM and workspace capacity to the status bar. Update the ambient sheet, emblem highlights, tooltips and Windows theme buttons.
- Group local play, capture and recordings in the CS 1.6 workspace. Open the ReflexVision test scene independently of a game and reuse a single team lobby. Update the ZXC bare-leg material.

- Render the Overview emblem with twisted translucent ribbons and share ambient lighting across the title bar and workspace. Add a themed sidebar history menu and mouse navigation.

- Add native Overview, Agent and Queue & History with the existing queue approvals, cancellation and verified evidence.

- Add a command palette, a shared ambient renderer and an effects master switch with resource presets.

## 0.7.1 Alpha 2 — Windows Preview 2

- Add a per-user Setup wizard with custom folders, optional shortcuts and startup, and launch on completion.
- Preserve user data through managed upgrades, recover interrupted installation transactions, and allow personal data retention during removal.
- Publish Setup and a separate portable ZIP with source provenance and SHA-256 checksums.
- Record the deferred ZXC happy-pose assertion and foreground Notepad focus limitation.

## Repository consolidation closeout

- Reset the owned lobby actor's life-scoped state at join and respawn while retaining map patrol memory.
- Refresh branch dispositions and consolidate current architecture, workflow and version guidance in the engineering entry point.

## Repository unification maintenance

- Bound collision probes in the owned local teammate lobby and stop the Shared Control timer with its operator window.
- Restore the exact Unicode comparison in queued Notepad composition.
- Poll scoped cancellation while waiting for an owned Notepad target and distinguish an OS foreground activation denial.
- Add an on-demand branch comparison and document protected-main qualification with source-backed branch decisions.

## Unreleased - main stabilization

- Preserve the installed companion overlay and hidden tray startup in the integrated source.
- Document the verified Phase C baseline, foreground Notepad qualification boundary, and isolated Phase D discovery candidate.
- Validate local documentation links, plugin skill files, and durable knowledge routes in Windows CI.

## Unreleased — 0.8 integration

- Combine the qualified Phase C runtime with worktree-bound recovery. Partition Git-backed knowledge and add scoped lookup by dependency, skill or tag. Preserve the approved runtime queue across developer integration upgrades.

## Unreleased — 0.8.3 universal skill foundation

- Qualify interruption during terminal receipt commitment and measure a feature-gated, independently orchestrated end-to-end baseline.

- Submit single- and double-copy editor compositions through Studio or MCP, review the immutable request, and track the attempt through the queue. Cover abrupt worker exit and contain the owned WinForms fixture.

- Support a second verified copy from a verified intermediate with the same sequential executor. Expose composition descriptors through read-only MCP discovery.
- Add a direct verified text-copy composition with explicit permissions and no-overwrite publication.
- Add opt-in, single-use NTFS source validation for saved-text fixture transfers.

- Bind queued WinForms and Notepad success to the supervisor's expected editor
  and launch ID. Missing or foreign evidence leaves a save unverified. An
  accepted stop before terminal publication also wins after worker exit.

- WinForms and Notepad now share a bounded native verifier for the exact text
  saved to their own output. The background WinForms save can use one isolated
  UIA worker throughout the Goal. Notepad checks the installed binding before
  creating its document.
- Studio Skill Library shows supported editors, foreground requirements and
  retained verified results. Studio and read-only MCP results identify the
  skill and adapter that produced the evidence for a selected run.
- Added a synthetic transfer comparison and negative checks for absent capabilities,
  unsupported versions, changed files and foreign receipts. See the
  [implementation checkpoint](docs/UNIVERSAL-SKILL-RUNTIME.md).

## Unreleased — Verify a Handoff Folder

- Add opt-in native execution sessions for the owned Windows UI Automation fixture. Compare disposable and session workers on 1, 4, 20 or 100 actions and inspect per-action initialization, discovery and readback in Studio Diagnostics.

- Wake the UI Automation supervisor when its worker exits. Keep the 25 ms cancellation check interval and the existing run-scoped verification.

- Record how long the owned Windows fixture takes to become discoverable. Find its window directly from typed observations.

- Studio Diagnostics shows the UIA adapter round-trip time for each measured Flow step, including retries. Historical reports remain readable.

- Discover the teammate lobby in the LAN browser, buy rifles and ammunition, follow or hold through the H menu, remember stalled patrol headings and preview the local dedicated client. Insert toggles held-jump assistance.

- Add a private Dust II team lobby, two-window client launch, H team menu and GoldSrc buy/practice keys.
- Detect the stock console in offline replay frames before requesting model inference.
- Add a paired offline AK-47 fixture with run-bound weapon evidence, cancellation checks, and read-only MCP comparison.
- Discover saved release checks in Codex, show approval context in Studio, and publish redacted offline lab outcomes through MCP.
- Add a local MCP server for skill discovery and approved handoff checks, with scope and enable controls in the Studio sidebar.
- Add a themed Studio skill library with read-only SQLite movement statistics and an installation picker.
- Apply the active Studio palette to match replays. Verify opposing teams on the owned CS 1.6 server and distinguish a shot request from an actual discharge.
- Browse finalized CS 1.6 replays from Shared Control and label new recordings with the build version, test time, and map.
- Add the owned Dust II adversarial round experiment with automatic routes, AK-47 combat telemetry and isolated replay scoring.
- Add a persistent Agent execution mode with a non-activating background UIA fixture and native folder tasks.
- Chain a verified folder check and an explicitly approved extension rename, with a run-bound Studio result and queue cancellation.
- Record bulk extension changes in a private, timestamped journal and stop before a move if its intent cannot be logged.
- Add a visible folder task input and previewed bulk extension changes with English and Russian commands.
- Add opt-in checklist drafting from English or Russian requests, with an editable review step and zero model calls.
- Add a CPU-only CLI and Studio task for reusable handoff checklists, optional SHA-256 verification, and independently verified local reports.


- Add versioned Goal manifests with fresh AutomationId predicates, a pinned foreground window, and final readback.
- Keep reliability across cost and order changes. Seed matching legacy rows by exact manifest and Flow fingerprint.
- Isolate the simulation under the legacy-demo command and retain its original aliases.

## Guarded Goal transitions and benchmark correlation

- Add a two-skill Windows fixture run with fresh preconditions, postconditions, and independent file readback before the Goal receipt.
- Publish a private Flow report for each benchmark invocation and reject reports with a different run ID. Reference the queue serializer in the submission benchmark.

## Task verification and cancellation

- Correlate private UIA worker replies with their requesting run and action. Bind verification to a supported effect contract.
- Carry verified, unverified, interrupted and cancelled outcomes into the task queue. Exclude unsuitable attempts from skill reliability updates.
- Cooperatively stop queued work before an asynchronous owned-worker fallback. Claim legacy control commands atomically.

## Studio and tray interface

- Theme the task queue, Diagnostics run count, Studio sliders and tray menus.
- Preserve the task queue's scroll position on refresh and allow deletion of selected terminal history entries.
- Group Appearance and Companion settings by purpose.

## Classic Live Status

- Add a setting to replace graphics card names with numbered GPU labels while retaining utilization and memory readings.

## Companion controls

- Keep the companion menu available with left-click through enabled, and control Classic Live Status from that menu.
- Expire stale Citadel activity in the companion bubble.

## ReflexVision capture and evaluation

- Invalidate tracks on focus loss or resize, publish capture state changes immediately and slow down status text updates.
- Reuse CPU scaling offsets, avoid redundant copies and keep sparse dark frames with nonzero pixels.
- Stream detector evaluation and separate false positives outside a match from empty frames during a match.

## Local CS 1.6 experiment coach

- Combine verified GoldSrc results, optional ReflexVision scoring and SQLite skill statistics in bounded local Ollama advice after an offline drill.

## Automatic CS 1.6 practice route recovery

- Wait for a new engine round and a matching spawn observation before automatic routing.
- Preserve narrow standing paths, use precise steering for automatic routes and replan away from a blocked heading after a confirmed stall.
- Report destination, engine-confirmed zone entry, recovery and C4 verification separately. Add an isolated run, independent log check and optional HLTV recording for verified automatic drills.

## Emergency stop and ReflexVision validation

- Extend Ctrl+Alt+F10 to cancel supervised jobs, Shared Control, preview and managed practice runs.
- Suspend live player inference pending verified client scene state. Add radar and HUD masking for the player worker and offline scoring for annotated frames.

## Companion window magnet and monitor edges

- Expand usable window seating, add adjustable magnet strength and manual drop seating, and share visible-body bounds between dragging and release.
- Coalesce rapid pose status writes and hold the faster frame cadence through adjacent transition phases without reducing render quality.

## Companion high-scale rendering and GPU

- Preserve selected MSAA at 200%, reduce redundant rig projections and native input-region updates, and show the actual graphics adapter in Studio.
- Request the Windows high-performance adapter for an unconfigured Godot renderer path.

## Automatic local CS 1.6 plant routes

- Discover brush bombsites from the current BSP and plan from the actual Terrorist spawn. Replan once on a stalled route.
- Select a demolition map from the isolated server in Studio and retain the existing match baseline.
- Record bounded, privacy-filtered movement outcomes from live GoldSrc readbacks in the existing SQLite store.

## Local skill and learning experiment

- Reuse the Goal Agent planner for capability-matched motion skills and keep a bounded, private replay history.
- Train and validate a compact CPU movement policy with separate checkpoints and publish the fixed-seed comparisons.
- Preserve the verified local CS 1.6 match as a regression baseline.

## Companion hands, dress panels and stockings

- Keep wrists clear of the hips during locomotion and place seated palms on the thighs or at the side for support.
- Refit Lunar, Velvet Enchantress and Velvet Bloom skirt panels on the garment joints so they hang separately from the knees.
- Give black stockings a readable fabric finish and contrasting welt. White stockings visibly change coverage from 5 to 40 den.

## Verified local Counter-Strike match

- Add a Studio action that runs an isolated bot round, verifies the C4 plant, bot defeat, and round win, and retains a finalized HLTV replay.
- Render tracked color and HUD regions as purple rectangles in ReflexVision.

## Windows notifications and seated poses

- Make native Windows activity notifications opt-in and keep Classic visibility independent of the 3D companion.
- Alternate the top leg in window and cloud seats, and make the tucked-knee cloud pose less frequent.

## Companion animation hot path

- Reuse the rig frame and seated knee positions across arm calculations.

## Companion pose transitions and black stockings

- Add black as a separate stocking color and smooth the shift from cloud seating to standing and walking.
- Guide both palms around the knees during the tucked cloud pose and soften the blend of wrist and elbow targets.

## Legwear, ZXC and Velvet Bloom

- Choose dark, white, lilac, plum or burgundy stockings at 5, 10, 15, 20, 30 or 40 den for fitted editions or in the character editor.
- Rework the ZXC face, body and outfit toward the Lunar Temptation concept with the existing humanoid rig.
- Add Velvet Bloom as a separate skin with its own outfit and accessories. Its outfit and hair are also available in the character editor.

## Companion Dev previews

- Add on-desktop animation previews for the active companion from the Studio Dev tab.

## Companion character editor and seated motion

- Mix fitted outfits, hairstyles, heads, and legwear from the local wardrobe in Studio. Custom selections persist separately from the other presets.
- Stabilize cloud facing and attention, and let an already-started Free Roam stand-up transition finish despite pointer motion.
- Refine ZXC shoulder, waist, calf, and ankle proportions in Blender. Fit sleeves to the arm pivots and reduce hair and drape geometry.

## ZXC dress, feet and cloud turns

- Fit the ZXC body to the humanoid rig in Blender, join shins and forefeet, fit an opaque velvet underlayer and weight the dress panels to the skirt bones. Add an alternating seated ankle stretch and a continuous cursor-directed turn on the cloud.

## Cloud knee-hug transitions

- Lift and lower each leg along a phased arc, guide wrists around the shins on Original as well as the other editions, and settle back to the standard seat before the next variation.

## ZXC leg silhouette and hands

- Restore the first ZXC thigh and calf widths, shape knee and ankle depth, refine the heel and arch, and model separate fingers on both legwear variants.

## Remote window seats and ZXC anatomy

- Free Roam and Window Companion alternate a cloud approach and a heart portal for distant visible ledges. Validate the destination throughout travel. Reshape ZXC arms, calves, heels and forefeet in both legwear variants.

## ZXC companion edition

- Add a locally built ZXC mesh with front and rear painted atlas, separate barefoot and stockings files, and two facial morphs on the existing humanoid motion system.

## Companion overlay at large scales

- Bound transparent padding above 100% scale and reuse the input region for small idle movements. At 200% the overlay measures 848 x 1096 instead of 1008 x 1192.

## Velvet Enchantress and directional hover

- Add Velvet Enchantress beside Lunar, with split pleated overskirt, butterfly ornaments and matching legwear variants. Hover now banks and balances arms and legs with flight velocity.

## Window edge crossed-leg animation

- Alternate the existing window sit with a supported knee-over-knee pose and eased leg lift when sitting motion is enabled.

## Cloud sitting poses and Studio caption

- Cycle through dangling legs, tucked knees and side sitting on the cloud. Rest the hands on the lap and raise the transition frame budget. Inset the custom caption when Studio is maximized.

## Alternating companion animations

- Alternate classic interactions with new head-pat, smile, drag, flight, impact, landing, climb, thinking and work gestures. Window and cloud seats independently alternate leg-swing accents.

## Companion window visibility

- Place companion window controls on the Character page. Fullscreen visibility follows the companion topmost switch.

## Diagnostics navigation contrast

- Replace native tab headers with themed section buttons and place the measurement note above the content.

## Diagnostics theme

- Theme Diagnostics tabs and chart from the Studio palette and fit the embedded dashboard footer to the available height.

## Studio layout and cloud flight

- Keep Agent status above the action buttons, widen the sidebar, and target at least 48 FPS while the cloud is travelling.

## Lunar wardrobe and desktop motion update

- Tailor the Lunar neckline, sleeves and side panels, add an opaque lavender liner and sculpt barefoot toes. The dark stocking variant has a higher scalloped hem.
- Align desktop walking with the work-area floor. Add cursor-aware Hover and short Free Roam cloud flights. Rework walking and cloud-summon arm movement. Blend out of window and cloud seats before leaving, with drag taking priority.
- Add Show over fullscreen apps in Studio. Preserve capture suspension and cap MSAA on enlarged overlays to limit rendering cost.

## Lunar Temptation

- Add a separate private Lunar VRM pair with layered ponytail locks, side strands, flared sleeves and a split overskirt. Simplify the Studio edition list and articulate walking and cloud gestures in rig space.

## Diagonal throws

- Fix a typed-array error that interrupted flight in Taskbar, Stationary and Follow Cursor modes. Preserve short mouse flicks at release, combine successive side and ceiling contacts into a corner rebound, and recognize side-to-floor corner landings.

## Companion touch and impact reactions

- Add face smiles, foot tickles, directional drag lean and speed-sensitive contact rings. Free Roam approaches a distant cursor during its existing walks. The approved seated baseline is tagged companion-seated-classic-1.

## Companion seat visibility and reactions

- Keep seated click and hover gestures in the avatar frame, separate the knees, and recover the intended overlay position after Windows moves it. Exclude the desktop shell and maximized captioned windows from fullscreen suspension.

## Studio widget controls and Midnight Nocturne

- Persist the themed title bar and theme animations. Organize widget settings into four sections and save edits automatically for the live renderer.
- Keep Godot outside the taskbar. Start its transparent surface offscreen, retain the ReflexCore launcher as the visible app, and align standing feet with the taskbar.
- Add Midnight Nocturne with new ear and outfit geometry, longer hair and three refinements to the seated motion. Free Roam waits for attention before leaving a cloud.

## ReflexCompanion seated motion and interaction

- Install Midnight Atelier Refined as the default barefoot edition when its local assets are present.
- Give clicks and drags priority over autonomous movement. Let Free Roam leave a cloud rest for a short walk. Show the ReflexCore icon on the Windows taskbar.
- Refine the Atelier proportions, face textures, hair, seated poses and restrained leg motion.

## ReflexCompanion Midnight Atelier

- Add a separate visually upgraded VRM edition with fitted harness panels, a bevelled crest, sculpted hair, new eye and face textures, and a lightweight toon material.
- Add a surprised expression and soften the window-seat wrist and ankle poses for Atelier.

## Windows launcher

- Add a native windowed launcher, a shared ReflexCore icon, and a desktop shortcut installer. Launch Studio directly and keep PowerShell consoles off the taskbar.

## Citadel visible deployment

- Calibrate Windows cursor drags using the browser pixel ratio and keep the deck card and target on screen. Stop safely if the browser moves or either point is covered.
- Verify deployments from a game snapshot taken at placement, before waiting for 3D frames. Record the failed stage and reason in Agent Observability and Export Trace. Hold the start control until a cancelled run finishes cleanup.

## ReflexCompanion Midnight Edition

- Add a separate skinned shorts and fitted-top VRM with bare feet and optional dark stockings.
- Add persistent Midnight sitting styles and intensity. The active overlay switches local VRMs in place.

## Companion menu and seated hem

- Allow an outside body press to dismiss the menu and start a drag immediately. Shape each seated front and side skirt segment independently.

## Companion seating reactions

- Preserve mounting and landing poses during clicks and reduce seated skirt lift.

# Changelog

## Unreleased

* Retire the legacy 2D avatar while keeping the Classic telemetry widget and its position.
* Add a tray switch to restore 3D mouse interaction after click-through is enabled. Extend the avatar's grab area to the outfit and occupied cloud.

* Replace the companion's native context popup with an overlay menu that releases clicks outside its controls.
* Limit native hit-testing to the visible companion area on Windows. Align the seated legs and ankles to the avatar's forward axis.

* Keep the full avatar inside the transparent viewport during throws. Allow immediate re-grabbing during falls, climbs and cloud seating.
* Refine seated poses for window edges and clouds. Align the hips to the actual support in screen space.

* Restore Classic and 3D widget visibility on launch, save pending widget changes on close and add top-level Restart and Exit to the tray.
* Preserve a Preview 3D request sent while the previous renderer is still stopping.
* Recover lost mouse releases during companion drags. Let newer gestures preempt older reactions and render magic platforms behind the avatar in 3D.

* Keep the 3D companion seated as its real support window moves. Release on a fast move, window closure or occlusion and restrict climbs to exposed edges within reach.
* Add a procedural approach-to-seat sequence, grounded magic cloud support, damped grabs, directional throws and arm IK for seated reactions.
* Keep seated knees and hands facing forward on the default rig and retain the skirt bone rest transforms.
* Add Studio controls for Magic Platforms, Original and Midnight Edition, and edge smoothing. Add Restart 3D to the tray and hide the renderer from the Windows taskbar.

* Hide the 3D companion's bubble while idle, turn the avatar in its walking direction and remove periodic random pacing. Anchor the seated pose to a reachable window edge.
* Apply clothing changes during the current Godot session. Keep one alternate outfit in memory for switching and defer model imports while the context menu is open.

* Add a private Godot ReflexCompanion 3D renderer, rigged avatar import, desktop physics and independent widget settings in Studio. Allow dragging the existing Classic widget and keep its location across restarts.
* Verify the Windows renderer on the GTX 1650 Ti. Inspect desktop transparency and confirm a real avatar drag and landing. Cover moving and disappearing supports in a deterministic physics test. Document remaining installed UI checks and renderer limits in [ReflexCompanion](docs/REFLEXCOMPANION.md).

### ReflexVision v0.1

* Simplify the tray menu and add a combined Classic and AI Companion mode. Keep hardware metrics visible together and reserve the companion bubble for task activity in combined mode.
* Match the theme in the Agent queue and Models controls, reduce duplicate Agent actions, and apply the gallery's smooth scrolling to hosted pages.

* Add AI Companion as an optional tray widget mode with an original animated avatar, live status and replaceable local poses.

* Show each physical GPU separately in the tray HUD with utilization, dedicated video memory and shared memory usage. Join Windows GPU counters to DXGI adapters by LUID.

* Add a Windows preview with low-copy capture, classical HUD and scene cues, confirmed track IDs, bounding boxes, adaptive cadence and an independent stop signal.
* Expose fresh typed observations through the existing CS16 command. Validate blank, lost and stale observations.
* Add the separate offline Plant Drill and display the controlled player's real route and progress. Verify planting inside the isolated GoldSrc fixture using the server event.
* Translate Studio, Shared Control, the tray and browser Citadel to English. Display live CPU, RAM, GPU, VRAM and recent model throughput in the tray HUD.

* Add a Counter-Strike 1.6 benchmark that measures one actor's rounds using GoldSrc server events. Report plant evidence, spawn and freeze-end timing, failures and optional easy-bot results.
* Add loopback listen-server discovery, GoldSrc demo pose parsing and bounded waypoint drafting and validation. See [CS 1.6 offline benchmark](docs/CS16-BENCHMARK.md).
* Generate walking routes from an installed GoldSrc BSP and validate the standing hull and target volume. Static checks passed for both Dust II plant volumes.

## 0.7.1-alpha.2 · Supervised desktop queue

* Queue Studio's UIA and two Notepad actions in the existing tray. Keep a bounded local history with selected approval and cancellation.
* Serialize workers across tray generations. Require fresh approval for old pending jobs and record lost claims as interrupted.
* Preload a cold visual model before opening the owned editor. Poll for cancellation during local inference and revalidate the foreground before input.
* Exercise the real Studio buttons, separate worker processes, stop and recovery on Windows. See [acceptance measurements](docs/BENCHMARKS.md).

## 0.7.1-alpha.1 · Experimental

* Route a new-file Notepad task through Windows UI Automation, with an optional Ollama visual check and native Unicode editing fallback. Verify both the editor and the saved file.
* Retain verified editor methods. Add a bounded SQLite reliability estimator to the manifest-driven Rust Goal Agent. Index outgoing edges during planning.
* Use the selected local model and bounded settings for visual requests. Add a reproducible 2B/4B comparison.
* Add a visible Notepad task control, host CPU and available RAM, visibility-aware diagnostics, and a six-page WinForms smoke test.
* Port the zxcLagLab WPF navigation, material and control templates, original theme data and artwork, gallery, scrolling, and window controls to the public ReflexCore Studio. Preserve the six operator panels through an in-process WindowsFormsHost.

The prior Windows source identified itself as VisionLoop 0.7.0 Preview3 FIX4. Its Rust package manifest still reported 0.1.0. See docs/BENCHMARKS.md for the measured baseline.

- Consume the owned GoldSrc actor's pending spawn view on first combat input and record lethal fixture damage even when the round closes. Add an offline pixel-only Ollama scene observer with independent YOLOX gating and scene scoring.

## Developer infrastructure preview

- Add scoped worktree checkpoints, release provenance inspection and an opt-in silent Codex hook adapter.

- Added an opt-in bounded native Ollama transport for Focused and a cooperating per-port lease shared with Vision.

Focused diagnostics now distinguish attempted generation, provider response and provider-reported completion, including native client cancellation before a response. An available prefill duration is reported independently of decode time.

## Neural Engine managed execution checkpoint

Managed model work now uses a shared per-user reservation. The source-only CPU lab can recover interrupted owned jobs while retaining their campaign debit.

## Unreleased - Neural evaluation

- Score frozen diagnostic evidence with exact terminal receipt identity and explicit PASS, FAIL and INCOMPLETE outcomes.
- Inspect final-case prerequisites against paired validation and six pinned transfer comparisons.
