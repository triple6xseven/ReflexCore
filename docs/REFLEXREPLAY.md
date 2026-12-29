# ReflexReplay

**Included in [Windows Build 35](WINDOWS-DOWNLOADS.md).** Open **Overview → ReflexReplay** or **Skill Flow → ReflexReplay**. You can also search for Replay in **Find action**.

## Make your first recording

For a safe first target, open the [offline exercise](diagrams/reflex-replay.html). On GitHub choose **Download raw file**, save the HTML file and open it locally in a separate browser window. Try **Clicks** first. After recording the three clicks, save in Studio and use **Reset** on the page. A successful replay shows **Matched** and the elapsed time. The page checks the result independently and has no access to the Studio library.

1. Pick a numbered preset and give it a name. Choose the app window from the list. Use a disposable document or a local test page for your first run.
2. Select **Record** and switch to that window within ten seconds. Wait for the notice with your preset name and **Recording**. Click, drag with the left button or scroll vertically. A complete take can last up to two minutes or 1,600 pointer events.
3. Return to Studio to save the complete gestures. Press **Esc** while recording to discard the take. **Undo replace** exchanges the latest two recordings in that slot.
4. Choose **Preview** or drag the timeline to inspect the steps. This draws the path inside Studio without controlling another window.
5. Restore the original app view and choose **Play once**. Switch to the selected window and release the mouse buttons and modifier keys. **Esc**, **Stop task** or manual pointer input stops playback.

**Recording starts on request.** ReflexReplay cannot reconstruct earlier activity. It stores no typed text, screenshots, window titles, clipboard data or idle mouse paths. It captures positions and timing inside the selected client, including where you click. Avoid accounts, purchases and irreversible actions.

## Check a result after playback

Use **Play + check** to catch regressions in a repeatable desktop task, such as exporting a fixed report. **Play once** and its shortcut keep their existing behaviour.

1. Record the steps. Leave the correct result visible and still in the selected window. Choose **Remember view**, switch to that window and wait for three readings.
2. For a repeatable export, choose **Check file…** and select the correct sample. Move the sample aside yourself so the next run can create the same filename. Replay only reads the chosen path. It will stop before input if the path is occupied.
3. Reset the application to a visibly different starting state. Select **Play + check**, then switch to the same window. Replay checks the starting view and sends the take once. It then looks for at least three fresh matching frames spanning 1.25 seconds. A mismatch starts the count over. An uncertain result never triggers another click.
4. Read the visual and file results separately. An app can display the right confirmation while writing an incomplete file. A file can match even when a clock, animation or focus highlight changes the window. **Worked** and **Missed** remain your decisions.

Use a nonempty, deterministic file on a fixed local drive, up to 4 MiB. Linked files, cloud placeholders and changing paths are unsuitable. Replay compares the file identity, last write time and contents across two reads at least 1.25 seconds apart. A match establishes byte equality at the selected path during those reads. Replay cannot identify which program wrote the file or predict later changes.

The visual check compares quantized pixels in the client at up to 320 pixels wide. Use static views with a clear change. A countdown, blinking caret or an elapsed time such as the one in the offline exercise can prevent a match. If the last click landed on a recognized small pushbutton, Studio explicitly excludes that button's area to ignore hover. Use a separate result indicator. A screen match alone cannot verify disk state.

The reference lives only in this open panel. **Forget view**, changing the preset or window, replacing the recording, or closing the panel discards the visual fingerprints and any file reference. These checks do not save screenshots, upload data, or teach a model automatically.

## Optional shortcuts

Turn on **Global shortcuts** and select **Apply**. Use **Customize** to change the function keys or assign a shortcut to select each of the five presets. F1 through F11 are available where Windows allows them. An assigned preset key only changes the selection.

| Default | Operation |
| --- | --- |
| Ctrl + Shift + F6 | Start recording in the focused app or finish and save |
| Ctrl + Shift + F7 | Play the selected take once or stop it |
| Ctrl + Shift + F8 | Select the next preset |
| Esc | Cancel the current recording or playback |

Studio must be running. When you reopen Studio, select the target again before playback. The window handle only lives in memory. An executable and window class signature helps catch a different app. It cannot recognize a document, web page or account.

## How it adapts

**Worked** and **Missed** are your ratings. Each completed dispatch can be rated once. Adaptive playback starts at 100%. It compares ratings for the same recording at 75%, 100% and 125%. A failure can suggest a slower replay. The faster speed needs at least two successful ratings at that speed. You can choose a fixed speed per preset.

Skill Flow shows counts from this private library. A rating does not certify an outcome, grant a capability or train model weights. A verified skill still needs its own preconditions and independent evidence of the result.

The [library](../ui/ReplayLibrary.cs) is protected for the current Windows user in `%LOCALAPPDATA%\ReflexCore\replay`. The current file and one previous generation stay on this PC. An app update can invalidate its window signature. If the aspect ratio changes by more than about 2%, restore the old shape or record a new take. Relative positions adjust to proportional resizing. A different layout can still put a different action under a point.

## Troubleshoot with Codex

When you choose to [share Studio activity](MCP.md#read-current-studio-activity), Codex can read recent event codes for recording, playback, stops and ratings. Sending every gesture only produces `ReplayDispatched`. Rate the outcome in Studio. The activity reader cannot retrieve your recordings, control playback or edit a preset.

## Implementation

- [Replay transport](../ui/ReflexReplay.cs) owns the shortcut registrations, elapsed clock, cancellation and one playback at a time.
- [Windows target](../ui/ReplayTarget.cs) verifies the foreground client and control class. It releases a pending button on exit.
- [Visual check](../ui/ReplayCheckpoint.cs) applies a bounded [pending-effect policy](SKILL-TRANSFER.md#desktop-result-checks) to fresh window frames. The optional [output check](../ui/ReplayOutput.cs) reads only the operator-selected file.
- [Panel](../ui/ReplayPanel.cs) draws a rehearsal and reports the active preset through the same notice window as the Codex limit note.
- [Storage checks](../tasks/Test-ReflexReplay.ps1) exercise the local library. Studio's UI smoke opens an isolated preview. Neither test sends input to a third-party app.
