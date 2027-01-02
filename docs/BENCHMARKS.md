# Windows acceptance measurements

## Retained search lessons

On one Windows PC at `e7965a3d`, a test operator using Computer Use demonstrated each of two search options once in an owned WinForms window. The actual Replay mouse hook captured the gestures. A distinct teaching action made the intended filter older than the most recent setting. Numeric examples were enabled for both demonstrations. The test documents were generated and the possible actions were known.

| Check | Result |
| --- | --- |
| Source, changed target, source retention and final target | 8 of 8 verified across the two lessons |
| Stop, stale preview and an application reversal in both apps | 12 control outcomes as expected, zero examples from controls |
| New process, one approval per lesson, four applications of each saved rule | 8 of 8 verified, zero new lessons or examples |
| Windows Find inside the test notebook | 7 → 3 matches with case sensitivity and 7 → 4 with whole words, one toggle and two searches per run |
| Experience | 4 verified examples, 1 distinct chosen input after excluding age, no model update |

The [independent checker](../tests/replay_apps/check-replay.mjs) recomputed 32 records and rejected a return session paired with the other lesson. The last target repeats an earlier check. These counts establish deterministic reuse in this exercise. They do not measure prediction quality or success on arbitrary software. See the [procedure and negative attempts](REPLAY-DECISIONS.md).

### Can the inputs explain the counts?

The [paired check](REPLAY-DECISIONS.md#can-the-examples-distinguish-the-actions) read two opted-in demonstrations from the `00c3d1f1` kit. Both documents started with 87.5% of rows matching. The two filters ran in separate sessions on the same generated document for each phase.

| Document | Initial matches | Removed by Match case | Removed by Whole words only |
| --- | ---: | ---: | ---: |
| WinForms source | 70 of 80 | 40 | 30 |
| WPF adaptation | 77 of 88 | 22 | 44 |

The four records shared one selected input after excluding age. Adding the requested filter distinguished two groups. Adding the initial match fraction left the same two groups. In each group the fraction removed differed across documents. Reversing the input order gave the same counts. A repeated session, mixed kits, disabled collection and a return substituted for a demonstration all failed the comparison.

The experiment changes the document and application together. It cannot attribute the difference to either one. These four observations measure input ambiguity only. No retention case entered the comparison and no model was fitted.

### Stop between two Windows searches

At `00c3d1f1`, a fresh kit repeated the two demonstrations, the 12 control cases and both four-document returns. All eight original and eight return effects matched the application records. The registry still had two lessons and four examples after the returns. The new kit required its own demonstrations.

In a separate return, Computer Use pressed Esc in Replay after the WPF result changed from 72 to 24 matches. The Windows notebook recorded one checkbox notification, one search and seven matches. No second search or later step was recorded. Replay reported step 1 verified and step 2 unknown. Inspection after exit and the independent checker agreed. The stopped session added no example or lesson. Its process exited with an error as expected. Two earlier attempts to interrupt the previous build with a moving Stop button missed the action window and finished normally. Neither counts as a successful interruption.

### Combining separately taught options

The WinForms exercise supplied two examples of each filter at the top of a list and two at the bottom. On `ae58a319`, Replay offered no pair in a Russian WPF window showing rows 36–47 (zero-based). The count stayed at 70. On `f01b7112`, the same window and examples produced a pair. The application reported 70 → 30 → 10 matches, one change per filter and the same visible rows. Examples at just the top were insufficient on both builds.

The [choice exercise](../tests/replay_apps/README.md#combine-two-familiar-choices) passed 23 checks on `f01b7112`. Separately, 31 Settings checks passed on `ae58a319`, including resuming an untouched option after a stop. These checks use supplied gestures against running Windows applications. They test the suggestion and its effect independently of mouse recording. No model weights changed.

In a separate run on `f01b7112`, Computer Use clicked **Teach one action** and used the live Replay hook in WinForms. Two demonstrations per option at the top and one at the bottom did not produce a suggestion. The second demonstration at the bottom for each option completed the pair. One timed-out recording added no example. One approval in the Russian WPF notebook reduced the match count from 70 to 10. Each filter changed once. Rows 37–46 stayed visible. The lesson still had four demonstrations after use.

### Scrolling after review

On `323101bf` the WPF list moved to rows 18–29 after the first filter. Replay applied the second filter anyway. A first local fix covered separately learned choices but still failed for a pair taught as one lesson. On `e207628a`, both paths checked the original controls and scroll position. The application counters below come from the supplied-gesture exercise.

| List movement | Match case changes | Whole word changes | Matches left |
| --- | ---: | ---: | ---: |
| None, including an approved continuation | 1 | 1 | 10 |
| Before applying the suggestion | 0 | 0 | 70 |
| Between filters, either teaching method | 1 | 0 | 30 |
| After reviewing the remaining step | 1 | 0 | 30 |

Replay uses the [scroll percentage that WPF reports](https://github.com/dotnet/wpf/blob/ed59e16a27cee51eea0d10171abaa20101fd8d4f/src/Microsoft.DotNet.Wpf/src/PresentationFramework/System/Windows/Automation/Peers/ScrollViewerAutomationPeer.cs#L187-L195) for the active check. The fixture records row numbers independently. Identical scroll percentages do not establish that the text of the rows is unchanged.

The same Studio assembly passed 26 choice checks, 15 two-step checks, 31 Settings checks and 10 Windows Find checks. These are assertions in four supervised runs on one Windows PC.

### One busy record

The Windows Rust test held one source-retention file open without sharing, with one additional eligible lesson and one ineligible study. Six repeated catalog reads on each side of the change used the same synthetic setup and debug profile on a PC with 7.4 GiB usable RAM.

| Closed history read | Median | p95 (nearest rank) | Correct available lesson |
| --- | ---: | ---: | ---: |
| Before (`51b53ddc` with measurement loop) | 492.7 ms | 502.1 ms | 6/6 |
| After (single read, included in `ca533882`) | 94.7 ms | 98.8 ms | 6/6 |

The timing covers registry read and catalog creation within a process. It excludes process startup, live UI and training. The p95 is the slowest of six samples. Filesystem caches and background load were uncontrolled. The blocked lesson became available again after the handle closed. Live actions still allow up to 400 ms for the application to finish writing its counter file.

## Studio wheel input

The [Windows check](../tasks/Test-StudioScroll.ps1) raises wheel events in a WPF window and applies the layout after a burst. It supplies a fixed 1/60 s step to the animation. Both runs used the same PC and Release configuration. The baseline used the same sequence with the older constructor. No system mouse input, elapsed latency or frame rate was measured.

| Input | Previous Studio | Updated Studio |
| --- | ---: | ---: |
| Eight direct notches before layout, expected 768 units | 96 | 768 |
| Frames to finish one smooth notch | 20 | 8 |
| Frames to finish eight smooth notches | 25 | 8 |
| First frame after reversing, rounded | 404 → 412 | 448 → 396 |
| External scroll to 200 during motion | 200 | 200 |

Both smooth bursts ended at 1,068 from a starting offset of 300. The updated check also covers four quarter-notches, a 200 ms step and a nested panel reaching its end. These results cover wheel handling and WPF layout only. Page content, display scaling and rendering load can still affect perceived speed.

## Delayed observations

In a fresh Windows profile for Replay, one drag on line 6 taught the last size for **Q-75**. For **B-43**, Replay found the value in the other column on line 7. After approval, Paint showed **648 × 324 → 324 × 162**. A file with two codes produced no preview. With **RX-913** selected, **Tasks → Next size** used line 8 without another window choice. Paint showed **162 × 81** after a second approval. Both changes were undone. The exercise used a blank canvas.

The [controlled checks](../tasks/Test-ReflexReplay.ps1) supplied the previous value at 0, 200 and 400 ms and the new one at 800 and 1,000 ms. Only the last sample confirmed the change. A reversal, an unchanged value at 2,600 ms and a first change at 2,700 ms all failed. The Windows exercise checks the workflow. It did not induce or measure that delay.

## Correct a size in place

Two [supervised Windows runs](../tests/replay_apps/README.md#correct-a-size-in-place) used separate lesson profiles, Explorer, Notepad and a blank Paint canvas. All four approved changes reached the requested dimensions, independently checked in Paint. The two runs used successive builds on one PC.

| Run | What changed | Independent observation |
|---|---|---|
| 1 | The first row gave **81 × 40** for a **162 × 81** canvas. Showing the last row changed the plan. | No resize on the incompatible row. After approval, **324 × 162**. |
| 1 | A new code offered **150%**. Showing the same row kept the order. The opposite row led to **200%**. | The old preview disappeared. After a new approval, **648 × 324**. |
| 2 | With last selected, a unique code still reported **unique row** and offered **25%**. | No correction button. After approval, **162 × 81**. |
| 2 | Swapping files with the same code blocked correction. A fresh request for a different code went from **300%** to **400%** after a new gesture. | The stale attempt left **162 × 81** intact. The approved change reached **648 × 324**. |

In the first run the same selected text, `324x162 px`, was refused inside a three-axis measurement on either side. Selecting it after the word `Box` offered **200%**. That preview was cancelled. No image was saved. These observations test a predefined workflow and an editable order preference.

## From file status to an image size

A second [Windows exercise](../tests/replay_apps/README.md#resize-by-file-code) began in **Tasks → Size by file** with a clean lesson profile. Changing the selected file before teaching stopped the lesson. A drag over part of the size also saved nothing. Showing the full last size on line 6 for **B-43** taught **Last exact code**. With **Q-75** selected before **Preview size**, Replay offered line 5, **25%**, without asking for the windows again. One approval changed the Paint canvas from **648 × 324** to **162 × 81**. Saving **÷ 4** and supplying **36** in a different Notepad window selected **9** in a third document. Independent reads confirmed the canvas size and the selected character.

An earlier build of this lesson accepted a first-row example for **Q-75** and used that order to select the first **B-43** status in another document. The final reader also rejects a code that resembles dimensions when the operator selects the key itself. That last case was checked in the local test suite.

In [a supervised Windows exercise](../tests/replay_apps/README.md#resize-by-file-code), Replay initially stopped on two sizes for **Q-75**. A single drag over the last status for **B-43** in another Notepad window taught the order. Repeating the size request for **Q-75** used line 5 with the columns reversed. One approval resized a blank Paint canvas from **324 × 162** to **162 × 81**.

After **Next size** previewed **200%**, switching to another file with the same code blocked the old request. An invalid size on line 7 also left the canvas unchanged. With a fresh selection, **Next size** found line 6 without choosing windows again. A new approval restored **324 × 162**. Paint's status bar independently confirmed both changes. This checks exact row selection and composition on one machine. It does not measure image quality or model training.

## Resize from selected text

In a second session, **Размер из текста** led to a preview from **162х81** with a Cyrillic separator. Three stacked Notepad windows had the same dimensions and process ID. The picker distinguished them by stacking order. Paint went from **324 × 162** to **162 × 81**. A tab change blocked **Next size**. Restoring the tab and selecting the original size produced a fresh **200%** preview without another window choice. An independent status bar read confirmed **324 × 162** after approval. Declining to save the new scale preserved **÷ 2**. A repeated request for the current size offered no change, and forgetting the operation cleared the window pair.

In [one supervised Windows exercise](../tests/replay_apps/README.md#resize-from-selected-text), a blank **270 × 135** Paint canvas stayed unchanged after two checks. A **324 × 161** request had incompatible proportions. Changing the selected size after a **324 × 162** preview invalidated that approval. A fresh request for **324 × 162 px** produced **120%**. After approval, Replay verified the canvas twice. An independent UI Automation read confirmed the Paint status bar.

Saving the rule and supplying **35** in another Notepad window selected **42** on line 7, skipping **420** and **42.5**. The independent read confirmed two selected characters. This exercise checks explicit dimension transfer and exact arithmetic on one machine. It does not measure image quality or training of model weights. No image was saved.

## Transferring a percentage

In a follow-up on the same PC, Paint accepted a demonstration about 55 seconds after **Ready**. The canvas went from **180 × 90** to **270 × 135**. For **35** the resulting **150%** rule suggested an even number. Selecting the line with **12** through its line break and using **Check again** selected **18** on line 2. A separate **200%** observation expired after 90 seconds. Paint still showed the open dialog, the canvas dimensions were unchanged and Replay retained **150%**.

In [one supervised Windows exercise](../tests/replay_apps/README.md#transfer-a-percentage), Replay learned **75%** from two Notepad pairs, selected **27** for a new **36** and resized a blank Paint canvas from **160 × 80** to **120 × 60**. In the reverse direction, one observation expired while the dialog stayed open. The previous operation survived. On a fresh observation, pressing **OK** changed the canvas to **180 × 90**. Replay offered **150%** and then selected **54** for **36**. A fractional result left the selection alone. A separate UI Automation read checked the two ranges and pixel sizes. No file was saved. This checks exact calculations and dimensions only.

## Reusing a log and guide

One [supervised Windows exercise](../tests/replay_apps/README.md#reuse-a-verified-pair) verified three selections. A Notepad selection established the pair, a new Explorer request reused it, and a new Notepad request used it again. The operator chose both editors together in the last two requests. The intermediate log selection stayed unchanged. Activating a blank guide tab blocked the preview and using the log as input hid the shortcut. Reuse after a calculated journal lookup has plan tests only.

## Code to explanation

In the [three-window exercise](../tests/replay_apps/README.md#explain-a-code) the operator chose the windows and approved the final selection. The first Windows build verified four selections across Explorer and Notepad, including switching the input both ways. Changing a code to one with conflicting explanations before approval prevented selection but lost the retry controls.

The revised build preserved the route after an initial partial selection, an absent code, a conflicting explanation and a partial selection at approval. A drag over the last B-43 status taught the order. The three valid selections matched in Notepad, first from selected text and then from two Explorer items using another guide. A separate read confirmed the expected text and the unchanged log selection. One rapid guide pick cancelled before preview and required reopening the task. These are supervised checks on synthetic examples. Rejections and already-selected results are excluded from the selection counts.

## Explorer code to status

Two supervised Windows runs used [generated items and an open Notepad log](../tests/replay_apps/README.md#transfer-a-code-to-explorer). In the first build a correction to the last complete RX-913 in Notepad transferred to B-43 and Q-75 in Explorer. The resulting status selections were on lines 4 and 6. After forgetting the order, a demonstration on the first B-43 status changed Q-75 to line 2. All three selections matched the expected text. One rapid second-window pick cancelled the request before a read. Selecting the windows again worked.

The second build also recovered from an ambiguous name on the first read. Switching to a different file carrying the same code invalidated a pending lesson. Showing the full Russian status on line 4 then led to the expected Q-75 status and the exact code itself on line 6 in two separate requests. Both approved selections were visible with unchanged text. These are small, operator-driven transfer checks across two builds. They measure neither arbitrary document understanding nor unattended completion.

## Exact identifier correction

With the same generated [shipment list](../tests/replay_apps/README.md#correct-an-identifier), literal Last again offered the lowercase code on line 7. A single drag over **RX-913** on line 5 taught **Last exact code**. Replay then selected **RX-44** on line 8 and **RX-913** on line 5. Replacing both tabs rejected the old repeat. With a fresh pair of documents, **B-43** on the right of a Russian status was selected on line 4, skipping **B-430** and **B-43-1**.

Switching focus before the next demonstration settled cancelled it. After choosing the windows again, a drag over the first **Q-75** changed code order to **First**. **B-43** then selected line 1. All four approved selections passed Replay verification and a separate Windows UI Automation readback. Forgetting code order preserved general Last. These are guided examples in Notepad. The learned rule resolves identifiers by spelling, boundaries and order. It does not interpret shipment status.

## Correcting a live match

In the Windows [two-example exercise](../tests/replay_apps/README.md#correct-the-proposed-row) a drag over an unrelated repeated word failed. Selecting the last **36** instead of the proposed first taught **Last**. All three approved selections verified. Calculator **38** led to **19** on line 2, a Notepad selection of **72** to **36** on line 3, and a correction after verification to **36** on line 1. Changing the source before correction refused the lesson but hid **Check again**.

After the retry fix, changing the selected code before correction kept both Notepad windows available. The new **RX-913** on line 1 verified. A single drag over the last **RX-44** taught **Last**, then Replay selected it on line 5. Reversing the window roles found the last of five literal matches for **RX-913** on line 7. All three selections verified against the actual editor. That last row was lowercase and marked **ignore**. Matching the demonstrated order alone did not identify a useful shipment record. These are guided observations on generated documents, across two builds.

## Learn a rule from two windows

Two Windows sessions used the same Calculator and Notepad [exercise](../tests/replay_apps/README.md#teach-from-two-examples). Showing **36 → 18** and **360 → 180** left **÷ 2**. With **72**, **Check next** selected nothing until approval. **Show match** revealed **36** on line 1. Switching to an empty tab prevented a repeat. Teaching the last **36** initially failed because **360** counted as another copy.

After correcting numeric boundaries, a new session accepted the drag on line 3. The same examples and **72** now led to the last of two matches on line 3. Changing the input to a selection of **72** in a separate Notepad window gave the same verified result. An intervening request for **38** highlighted **19** on line 2, but opening another window during verification produced **unknown**. That attempt is excluded from verified completions. These are individual observations across builds.

An operator showed [two pairs](../tests/replay_apps/README.md#teach-from-two-examples) in Windows File Explorer and Notepad in a fresh Replay lab. With **36 → 18**, Replay counted two candidates and offered no save. A repeat and **72 → 18** were rejected. Correcting the second pair to **72 → 36** left **÷ 2**. The operator approved that rule once.

| Subsequent task | Observed outcome |
|---|---|
| New input **Invoice 144.txt** and a separate Russian journal | Selected **72** on line 1. Counted two whole matches, excluding **172**, **72.5** and **720** |
| Switch to a selection of **36** inside **360**, then correct it | Declined the partial number. **Check again** on standalone **36** selected **18** on line 3 |
| Switch back to a two-number file name, then correct it | Declined the ambiguous name. **Check again** on **144** selected **72** on line 1 |
| Use the same rule on a blank Paint canvas | After **Resize once**, Paint reported **4 × 2 → 2 × 1 px**. No file was saved |

The first build lost the retry option after switching to an invalid selection. The table covers the corrected run. Each selection was checked separately through the editor with the document still unmodified. Paint's status bar confirmed the final dimensions. These are guided examples on one PC with one held-out input. The rule space contains four arithmetic operators. No general accuracy or unattended completion rate was measured.

## Calculator, Paint and a document lookup

An operator used [the isolated Replay panel](../tests/replay_apps/README.md#transfer-a-scale) with Windows Calculator, Paint, File Explorer and Notepad. In the first build the managed point lookup failed before opening the resize dialog. The next build changed the canvas but missed two teaching examples when Paint removed fields during a read. The revised reader discards an interrupted sample and requires two fresh matching dimensions.

| Action on the revised build | Independent Windows observation |
|---|---|
| Learn ×2 from 3 × 2 = 6 and approve a resize | Paint reported 4 × 2 → 8 × 4 pixels |
| Enter 50% manually and confirm after Ready | Paint reported 4 × 2 pixels. Replay offered ÷2 |
| Apply the saved division to the changed canvas | Paint reported 2 × 1 pixels |
| Select Payment 36.txt and show the result in Notepad | Selected exactly 18 on line 5, skipping 180 |
| Select Invoice 72.txt and check again | Selected exactly 36 on line 1, the first of two matches |

The editor stayed unmodified. An active selection and a fractional output did not offer a resize. Cancelling a 200% example preserved ÷2. This was an assisted functional check on a tiny blank canvas in English. It establishes neither image quality nor throughput, file persistence, localized coverage or generalization to arbitrary programs.

## Reusing three editor roles

An operator demonstrated **36 ÷ 2**, a Batch field and the last status in an isolated Replay panel on Windows. The first implementation offered no shortcut for overlapping Notepad windows. The revised picker recognized those same windows by identity and required a clear arrangement to transfer to a different set. The operator approved each preview and checked selected text independently in Notepad.

| Request | Window choice | Journal / history / guide lines | Selected text |
|---|---|---|---|
| File 72 ÷ 2 | Three individual choices | 3 / 4 / 2 | Dispatched today |
| Calculator 18 | Same windows, overlapping | 5 / 6 / 3 | Warehouse received |
| File 36 | Same windows, rearranged | 3 / 4 / 2 | Dispatched today |
| File 144 ÷ 2 | Three new editors in the same order | 4 / 3 / 1 | Ready for pickup |
| File 36 ÷ 2 | Check again in the new editors | 3 / 2 / 2 | Order accepted |
| Calculator 18 | Original editors restored | 5 / 6 / 3 | Warehouse received |

All six selections matched the expected result in one assisted run. A fourth visible editor and a single replacement each suppressed the group option. The intermediate selections and all 17 example files remained unchanged. This measures a [specific exercise](../tests/replay_apps/README.md#transfer-to-three-new-windows) on one desktop. It provides no estimate of success on arbitrary layouts or unattended tasks.

## Calculation to shipment status

In a separate [direct guide](REFLEXREPLAY.md#go-straight-to-the-guide) run the same input **36** produced **Warehouse received** from an Explorer label with division by two and **Dispatched today** directly from Calculator. Independent inspection after each approval confirmed the final selection and both unchanged intermediate selections. Cancelling at the history picker left the guide selection alone. Clearing the option restored the single-step preview. A regression check first misread **144.5** as **144** when transferring from a plain selection. The whole-field rule now excludes that fragment. The check used text fixtures, not a third live input.

In one [assisted Windows exercise](../tests/replay_apps/README.md#follow-a-pack-count), Calculator showed **12 ÷ 2 = 6**. The operator demonstrated a batch reference and a last-record status in separate Notepad windows. An Explorer selection then drove three documents. Independent inspection of the guide selection confirmed both results.

| Input | Calculated | Journal / history / guide lines | Selected text |
|---|---:|---|---|
| Invoice 72.txt | 36 | 3 / 4 / 2 | Dispatched today |
| Payment 36.txt | 18 | 5 / 6 / 3 | Warehouse received |

Between these inputs, a two-number name produced no new selection. The initial implementation dropped the route. The revised build kept the window choices and **Check again** used the corrected input. A missing journal match also allowed correction. Changing the file between preview and approval produced a fresh preview without selecting anything. All 14 exercise files retained their original hashes.

The operator selected windows, demonstrated the rules and approved the final selections. One teaching attempt lost focus and was repeated. A separate regression fixture initially placed two numbers next to each other with only a space, which the integer matcher treats as possible digit grouping. The corrected fixture separates the fields explicitly. These observations cover one machine and a small set of structured examples.

## Reusing a calculation across windows

In the [manual Windows exercise](../tests/replay_apps/README.md#transfer-a-calculator-operation), one **7 × 4 = 28** demonstration was followed by four approved selections. An Explorer label supplied **18**, Notepad supplied **36**, and switching back to Explorer supplied **18** again. A new task used **36** from Notepad. Independent inspection of the selected text in a separate Notepad window returned **72**, **144**, **72**, **144** in that order. Both the short editor list and **Other apps…** were used. All 14 exercise files retained their original hashes.

Between previews, replacing a selected **36** with **19** before approval triggered a fresh search. There was no **76** in the target. No new selection was sent and the previous **72** remained selected. After selecting **36** on a different row, **Check again** recovered the task. An earlier build mislabeled the middle editor as the right editor when filtering the source menu. The final run retained **Middle**. This is one operator-guided exercise on one Windows machine. The four checks reuse two inputs and one operation, so they do not estimate task success on unseen applications.

## Comparing an answer with its source

The combined **Show + move** path took one approval after the search preview. The separate path took three clicks for **Show match**, **Beside source** and **Move once**. This compares clicks in one exercise, not task duration.

In an isolated Windows run, changing Calculator from 144 to 72 before approval left the selection empty. An early build lost the combined option at this point. In the revised build the preview changed from line 1 to line 2. After fresh approval, Replay verified the window positions and a separate read of Notepad’s selection returned exactly 72. Undo restored the position and kept the selection. Switching the destination tab after a second preview stopped the operation and left the other tab's 18-character selection intact.

In the opt-in [two-window exercise](../tests/replay_apps/README.md#compare-two-windows), the ordinary position lesson would have covered the fixed window. The adjusted WPF frame had no overlap with the WinForms frame. The apps reported unchanged sizes, an exact return to the original position after undo and no move when the fixed window closed before approval.

A desktop agent then tried generated examples in real Windows apps. In two Notepad windows, a search selected `delivered` on line 6. After a move and undo, changing the source selection to `shipped` found line 4 without picking the windows again. Both selections matched independent readback. Two initial picker clicks cancelled the request. Keyboard selection worked.

The first build rejected Calculator's hosted window as a popup. After binding its frame and content separately, Replay learned that window's position, found 72 in Notepad on line 2 and placed the document to the right of Calculator. The selection still matched 72 after moving. Replay verified the undo and recognized the existing selection on a repeat. These are supervised examples. The preferred position comes from the demonstration. The choice of a free side uses geometry.

## Following a learned answer into a fourth window

A desktop agent demonstrated a batch code and one shipment status in an isolated Windows Replay session. The guide was a third Notepad window. After one additional drag to resolve a first-versus-last tie, the agent continued without reselecting any document. Each row represents a separate preview and approval.

| Live input | History records for the exact key | Selected explanation, independently read from Notepad |
| --- | ---: | --- |
| Explorer, 144 | 1 | Handed to carrier |
| Calculator, 15 | 2 | At destination |
| Calculator, 72 | 3, with the last answer on the other side | Collected by recipient |

Switching the input file between preview and approval left the prior 22-character selection in place. All 13 generated files retained their hashes. An earlier build dropped the document choices on the tie. It also rejected an intervening history tab change. The [exercise](../tests/replay_apps/README.md#interpret-the-answer-in-a-guide) checks a supervised workflow on chosen samples. Only the lookup rule and answer order came from demonstrations. The guide match is deterministic.

A separate clean session used a different journal and a bilingual guide. After two demonstrations on 36, Replay selected the exact 16-character English explanation for a Russian status. At 18 it selected the 18-character explanation on the opposite side without another example. Both were checked in Notepad. Switching the final tab before approving a third preview blocked the selection. This is phrase matching against supplied translations.

## Changing the input without choosing the editors again

On Windows, a desktop agent chose a selected Explorer item, two Notepad windows and the reference and answer examples. **New source** changed the input to Calculator at 15. The unique example left two possible answers. The previous selection held until the agent demonstrated the last record. With fresh approvals Replay selected the expected text for Explorer (last of three, 9 characters), Calculator (last of two, 9) and a selection in a third Notepad window (one, 7). The three results matched independent checks of the selected text. Switching the journal to an empty tab blocked a new lookup. The picker closed at expiry. The 13 generated files retained their hashes.

The two editors were chosen once for the first two results. The third followed a fresh request after the changed-tab check. Switching sources took a button and a menu choice. The test did not measure speed or discover the documents automatically.

## Refining a one-record demonstration

In another supervised run, Explorer supplied 144. The desktop agent showed the journal key and the only shipment status. At 72, Replay found three exact records, left the original seven-character selection unchanged and offered **Teach order**. One additional drag demonstrated the last status, on the left of the key. With 15 from Calculator, Replay found the key on journal line 8. After approval, Notepad exposed exactly the nine-character status on the right of that key on line 7. The similar key on line 8 was skipped. All twelve generated files retained their hashes. This is a single [rule refinement exercise](../tests/replay_apps/README.md#refine-a-single-answer). It measures neither accuracy on a population nor neural training.

## File Explorer and Calculator as interchangeable inputs

In a supervised Windows run with generated files, the initial Explorer reader failed with two tabs. Both exposed item lists. Binding the active shell tab first recovered three literal matches for 36 on the same input. A name with two numbers was rejected.

A desktop agent demonstrated a batch and its status using 36 in Calculator. With 36 still displayed, selecting the file numbered 18 in Explorer and choosing two Notepad windows led to journal line 5 and a 16-character status on shipment line 6. A second pair of documents reversed the columns and changed languages. Switching from 144 to 72 during review produced a new preview without moving the selection. After fresh approvals, Notepad exposed the expected nine characters on line 8 for 72 and seven on line 5 for 144.

With a fresh store and the **Tasks** buttons, the agent taught the reverse route from Explorer at 144. Calculator at 72 and a new Explorer request at 144 produced the same two expected selections. Selecting six items left the previous answer unchanged. All eleven generated files retained their hashes. The operator picked windows, showed examples and approved each selection. These are individual checks of a bounded lookup, with no estimate of success on arbitrary applications.

## Calculator and two Windows Notepad windows

**Two demonstrated selections.** With a fresh store, a desktop agent demonstrated a batch code on payment line 4 for 144 and a seven-character status beside its last exact occurrence on shipment line 5. After the preview expired, a fresh request with 72 highlighted the nine-character status on line 8. The payment selection remained unchanged.

The same lessons then ran on a second pair of generated documents. The lookup label changed from Russian to English and the status moved to the left of the code. For 36, Replay used journal line 3 and selected 18 characters on shipment line 4. For 18, **Check again** used journal line 5 and selected 16 characters on shipment line 6. Windows exposed the expected phrases. Switching the destination tab cancelled the shortcut. Choosing that new tab explicitly found a three-column row and produced no selection. All five sample files retained their hashes.

These are supervised Windows observations on constructed data. The operator selected windows and approved each highlight. No application was trained to understand arbitrary tables or to infer the meaning of the status.

**Single selection trial.** In a fresh session a desktop agent selected a six-character batch code on line 4 of a generated payment journal while Calculator displayed 144. The first prototype retained the lesson but mistook the hosted Calculator for its frame during handoff. After binding both, Replay derived the last whole amount and selected the first exact code on shipment line 1 after approval. Changing the display to 72 and checking again selected a different code on line 3 from journal line 5. The first selection stayed in the journal. Both files retained their hashes. No other search options were demonstrated. These two observations used a deliberately distinguishing example and a known label vocabulary. They measure neither generalization across users nor a success rate.

### Separate lessons before adding example-based links

In a subsequent three-window exercise a desktop agent demonstrated a Batch field using four digits in English, last match with a different word in Russian, and whole-word search in the Windows Find dialog. A single Russian request supplied no numbers. Replay read 144 from Calculator, chose the last of two matching payments on line 4 of a new Russian journal, and resolved its alphanumeric batch code. It highlighted the six characters on shipment line 5 in a second Notepad window. The journal caret stayed on line 1. A separate query with two different batch numbers on line 7 stopped at that line and preserved the shipment selection. An operator chose both windows and approved the final highlight. The exercise used generated data, a known bilingual field vocabulary and local UI Automation.

After implementing **Check again**, the operator demonstrated the field with a different example and repeated the three-window exercise. Changing the live result from 144 to 72 moved the preview from journal line 4 and shipment line 5 to journal line 5 and shipment line 8. This required one click and no new window selections. After approval, Notepad showed five selected characters on line 8. Switching the journal tab and checking again stopped the lookup without disturbing the shipment selection.

### Direct transfer before adding the lookup step

In an isolated draft session a desktop agent demonstrated whole-word search and last match in separate windows. With 144 on the Windows Calculator display, Replay found three whole numbers among 46 literal matches in a generated 260-line ledger. It selected the third on line 217. After a later change to 72, the original build cancelled a stale preview. A fresh request found the last match on line 222. Using that selection as the next input located 72 on line 5 in a second window, skipping 72B, 1722 and 720.

After adding preview refresh, a reverse change from 72 to 144 produced a new preview for line 217. Notepad stayed at line 1 until a new approval. Its status bar then reported three selected characters at line 217. A count in the second window returned three and preserved its selection. Both generated files retained their original hashes. The operator chose the windows and approved highlights. These are individual Windows observations with generated data.

## Searching a real editor with lessons from two windows

On 31 December 2026 the [Windows Notepad exercise](../tests/replay_apps/README.md#search-in-windows-notepad) used one generated ten-line document. With the same request, the Replay draft counted **9 → 6 → 4 → 7** matches after successive demonstrations of case on, whole word on and case off. An independent count agreed at all four stages. The second stage was preview only. At the other three stages Notepad showed five selected characters on lines **10, 8 and 10**. The file hash remained unchanged. Repeating the third request produced no second selection. These are supervised checks on one document. The two teaching windows were test applications, one hosting the system Find dialog.

In a second exercise, a desktop agent selected the last copy of an English word in Notepad. Replay transferred the direction to a different Russian word in another tab, located match 5 of 5 on line 194 of a 260-line sample and revealed four characters. Switching tabs after a later preview cancelled that action. The first exercise in drag recognition had rejected a valid short gesture. After using [message coordinates](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getmessagepos), repeating that drag taught last. Selecting the fifth of ten occurrences left the preference unchanged. These observations do not estimate accuracy across input devices.

## Using a lesson in another window

Three [interactive Replay checks](../tests/replay_apps/README.md) on 31 December 2026 used separate English WinForms and Russian WPF sample notebooks. A desktop agent demonstrated each action through the source UI and approved the destination preview. Each notebook wrote its own counters.

| Demonstration | Destination after one approval | Independent check |
| --- | --- | --- |
| Last tab in a row of three | Last tab in a row of five | One switch in each notebook, indices 2 and 4 |
| Open Settings, then enable Match case | Open Настройки, then enable Учитывать регистр | Both counts fell from 70 to 30. Each recorded one switch and one case change. Whole word stayed off. |
| Same two steps, destination has no Settings tab | Preview offered the visible toggle alone | The Russian app still showed 70 matches after preview. It recorded one case change, zero whole word changes and 30 matches after approval. Previewing again reported Already set. |

These were development builds with controlled data. A WinForms child pane taking focus initially interrupted the automated Settings run. After the fix, the expanded `-PagesOnly` group passed all 14 cases including the direct route in both directions. A missing, duplicate or unrelated option earned no verification. The automated host supplies gesture samples. The three interactive checks above went through the panel. This measures a small set of Windows controls.

## Suggesting a learned action in a changed window

The [Replay preference check](../tests/replay_apps/README.md#checking-the-choice-without-a-desktop) holds the two available search actions constant and changes the visible controls. In the Windows draft, comparison of previous choices gave 16 correct suggestions on 16 synthetic cases. Exact lookup alone made none. Always choosing the same action gave eight correct and eight incorrect. Replay abstained on all twelve separate ambiguous cases. These are decisions on structured inputs. See [the interactive procedure](../tests/replay_apps/README.md) to check Windows actions separately.

The expanded check on 31 December 2026 covered 59 expectations. The four familiar views, sixteen changed views and twelve ambiguous views above are part of that total. The remaining cases include competing lessons, corrected examples and changes to recent choices.

| Synthetic cases | Correct suggestion | Correctly left to user | Wrong decision |
| --- | ---: | ---: | ---: |
| Familiar or changed views | 20 | 0 | 0 |
| Split or conflicting choices | 0 | 12 | 0 |
| Mixed single and paired actions | 5 | 4 | 0 |
| Updates to choice history | 10 | 8 | 0 |

These are regression cases used during development. A previous version missed eight of nine mixed cases. An intermediate version still missed six of eighteen history updates. The final check kept the same memory digest before and after scoring. It measures the choice of a lesson, independently of target recognition and execution.

## Watching an export until the deadline

On 30 December 2026 two local Windows apps accepted 138 exports and zero unintended previews across 160 starts. A separate observer confirmed 89 of 90 ordinary exports. All 129 uninterrupted observation windows sampled the screen in the final 650 ms. On the same 48 held-out WPF recordings, checking both sources through the last pair of reads resolved 26 successes and six mismatches. The original observation schedule resolved none. Learning the reading order tied the fixed schedule. [Results, cancellations and limits](../tests/replay_export/RESULTS.md#second-windows-panel)

## Comparing eight local reports

On 30 December 2026 the median time to [compare eight small CSV and TSV reports](REFLEXREPLAY.md#compare-exports-from-different-apps) fell from **10.08 s to 1.27 s** on one Windows PC. Replay now overlaps the waits between reads. It still reads one file at a time, checks each twice and preserves the order of the results. Both versions returned the expected verdict and explanation for all 40 measured comparisons. This measures the comparison code with an example already loaded. [Method, timings and a failure on large files](../tests/replay_export/RESULTS.md#batch-comparison)

## Checking a desktop export

On 29 December 2026 a Windows test app delayed its export by 900 ms. We recorded one click on **Export**, taught [ReflexReplay](REFLEXREPLAY.md#check-a-result-after-playback) the expected three-row result and varied the screen and file independently. The test host supplied the sample path directly to the file reader. Each run below used the Studio **Play + check** control and the app received exactly one export request.

| App reported | Rows on disk | Visual check | File compared with sample |
|---|---:|---|---|
| Saved 3/3 | 3 | Match | Identical |
| Saved 3/3 | 2 | Match | Different |
| Saved 2/3 | 3 | No match | Identical |

Two further attempts sent no input. One started at the expected view and one had an occupied output path. An earlier 95% visual threshold missed a changed digit. Strict matching then rejected a correct export because of button hover. The reader now checks every sampled tile outside the recognized pushbutton. These are controlled cases in one desktop app. They do not measure accuracy across apps or demonstrate model training.

In a separate Windows file test, the original watcher reported a match at 378 ms. A second write at 1,089 ms left an incorrect file. With 1.25 seconds between matching reads, the same test detected the wrong contents at 4,079 ms after a rewrite at 1,096 ms. These are individual observations. Writes after the last check remain possible.

We repeated the three table cases with the Studio file picker, the revised watcher and at least three matching screen samples spanning 1.25 seconds for a visual match. All three outcomes agreed with the original table. The test application logged one export per run and produced files of 30, 20 and 30 bytes against the 30-byte reference.

## Background battle on Windows

In one private Game X match on 27 December 2026, the game and Studio both showed **90% damage and one star**. Studio ran in the background for the final part of the match. The operator typed 7 in Windows Calculator and clicked 8 while the controller was active. Calculator showed 78 and the attempt continued. In a separate attempt, **Ctrl+F10** from Calculator stopped control before a match started.

The 1323 × 744 client ran with Studio `1d2f9487`, a matching local controller, Experimental, [Background mode and Keep playing](../games/strategy/lab/README.md#background-battles). The operator had to reconnect manually after an earlier start stopped at GX-22. From the connected home screen the controller navigated to the match, selected a wide line and issued the orders. The session lasted 134.4 s.

| What the controller measured | Reading |
| --- | --- |
| Rust opening search alone | 8 openings at 3 entries in 11.96 ms |
| Commands and immediate visual changes | 33 sent, 24 changes |
| Final check of the deployment bar | 4 troop and 5 spell slots empty, siege and 4 hero bars seen |
| Hero abilities | 4 commands. This revision always reported zero observed changes for abilities. |

These are observations from one match. Immediate changes do not prove which command caused them. The result gives no win-rate estimate. The local profile, input history and images stay private. The public installer alone cannot reproduce this setup.

The subsequent [hero card check](../games/strategy/lab/README.md#hero-card-feedback) uses two fresh frames. In a synthetic four-card sequence, two portraits dimmed with health visible, one went blank and one lost its bar. The controller counted only the two matching transitions. Duplicate frames, stale frames and a single dim frame did not count. This fixture cannot establish an ability's effect in a match.

## Large window menu readback

On 28 December 2026 Windows OCR read generated menu controls at six large widths (970, 1024, 1111, 1323, 1600 and 1920 pixels). Bold Arial and Segoe UI at 14 and 16 pixels were drawn at client scale. The fixture applied the [capture helper’s integer sampling rule](../src/bin/reflex-vision-capture/wgc.rs) with a 960-pixel cap, then called the compiled [Studio viewport](../ui/StrategyViewport.cs). For example, 1323 × 744 reaches the reader as 960 × 539 before normalization. Directly sampling from the original client gave different results and is excluded here.

| Valid panels | `f65081aa` | With contrast and title retries |
|---|---:|---:|
| Ordinary Battle alongside a gray button | 18/24 | 24/24 |
| Ordinary Battle alongside another Find button | 13/24 | 24/24 |
| My Army | 16/24 | 24/24 |

On these six sizes both readers rejected all 120 wrong panels. Controls at 882 and 960 pixels went from 18 to 24 of 24 valid panels. Across the 72 large positives, reading one panel took 25.6 → 31.5 ms at p50 and 171.2 → 81.5 ms at p95 (nearest rank). This includes any contrast retry. The desktop was in use. Timing excludes image generation, capture, viewport conversion, navigation and input.

After testing the first 32 widths, we added linear interpolation on a missed caption. It fills gaps between samples in the text crop, leaving the field and the emulator window unchanged. Across those 32 widths this recovered **370 of 384** valid controls, up from 355 in `f9516c0c`. The reader declined all 640 negative cases, including a missing heading and a plus in place of a faint close icon.

On 12 additional widths (654, 710, 798, 854, 912, 988, 1036, 1132, 1228, 1538, 1648 and 1856), valid reads rose from **119/144 to 135/144**. Neither version accepted any of the 240 wrong panels. Nine misses remained at widths 654, 798, 1036, 1228 and 1648. All groups used the same two fonts.

A separate menu loop used five selected layouts and simulated input receipts. Compared with `1d2f9487`, the number of ordinary, interrupted-caption and direct-entry cases reaching My Army rose from 10/30 to 30/30. Resize requests fell from 11 to zero across 40 cases. Neither version requested a search on ten left-hand Ranked panels. Generated controls cannot establish a live match start or identify the cause of an individual GX-26.

## Compact army counts

On 28 December 2026 the [first stack reader](../games/strategy/lab/controller.ps1.in) was compared with the direct reader in `f65081aa`. Generated labels used the existing digit library, three combinations of tint, spacing and glyph variants, nearest and bilinear sampling, and widths of 649, 667, 690, 712, 747, 796, 813, 824, 866, 886, 893, 923 and 947 pixels. Each width used every number from 0 to 99. The detector must reject an ambiguous label or a count outside 2–60.

| First stack | Direct | Source grid |
|---|---:|---:|
| Correct in range | 3,176 | 4,556 |
| Wrong in range | 105 | 0 |
| Unreadable in range | 1,321 | 46 |
| Out of range accepted, of 3,198 | 601 | 0 |

The direct reader recovered 46 of 78 labels showing 17. The source grid recovered all 78. The generator and reader share digit shapes, so this measures resampling behavior. It cannot establish the cause of an earlier GX-27 or predict recognition on a new game font. The [regression cases](../tasks/Test-VillageObservations.ps1) exercise the reader and the two-frame confirmation separately.

## Private village result readback

On 2026-12-27 a supervised **Random village** run in a private Game X simulation used Studio `ad675c2` and a 1323 × 744 client. A notice interrupted the first visit to Battle. After the operator dismissed it, Studio handled the next attempt from home through deployment. Experimental measured 13 cards, compared 40 openings across seven entries in 15.89 ms in Rust, and reported 28 orders with 20 immediate changes. The timing covers the opening search only. The final screen showed **51% and two stars**. The running controller stopped at a 47% in-battle reading and recorded no final. That run remains unscored.

On three paired captures of that same final screen, the original reader returned no score on all three. The revised reader returned 51% and two stars on all three. Scaling to 960 × 539 left a 14 × 15 percent sign. The reader now checks its outline and inner glyph before aligning the digits. This comparison covers one result screen. It does not measure win rate or establish that a different deployment policy would have improved the score.

### Starting from the home screen and reading the result

On 2026-12-29 a local Studio test build with controller 0063 ran **Random village** from the home screen of a private Game X simulation. Experimental and background input were off. The observed client stayed at 1323 × 744. The run lasted 102.7 s with 33 commands and 22 immediate visual changes. The game showed 66% and two stars. Studio retained a live estimate of 68% and could not confirm the final score. Earlier attempts also included interrupted runs and a failed late rejoin.

On three further reads of that same final panel, the revised source reader returned 66% and two stars on all three. A conflicting total is display-only and cannot teach an opening. This is one result panel, not a win-rate estimate. On a separate army screenshot resized seven ways, the revised fifth-frame retry recognized the action label at all seven sizes versus zero with the earlier retry. This measures a caption on one image, not seven matches.

### Reading a resized score

On 2026-12-28 the [controller](../games/strategy/lab/controller.ps1.in) was checked against the reader in `3e489927`. A 960 × 540 reference panel was sampled at pixel centres at widths of 641, 743, 827, 881 and 939 pixels. Heights were rounded to 16:9. The test used the second digit shape where available, a one-pixel shift left and down, and every whole percentage from 0 to 100. The normalized panel went through the C# score reader without Windows OCR.

| Generated cases | Earlier reader | Updated reader |
| --- | ---: | ---: |
| Correct totals | 266 / 505 | 505 / 505 |
| Incorrect totals | 0 / 505 | 0 / 505 |
| Accepted a missing, cut or filled percent sign | 0 / 1,515 | 0 / 1,515 |

The shapes come from the reader's own numeric library. This measures the effect of resizing on known shapes. Different fonts, moving overlays and real battle outcomes need separate evidence. [The regression check](../tasks/Test-VillageObservations.ps1) covers the lost baseline at 832 × 468 and requires a complete sign.

A separate Windows OCR check used 96 plain text samples across four system fonts and six widths. Both lines of the return button were recognized in 72 cases, up from 30. Correct totals rose from 8 to 24. **Only 17 of 96** samples yielded both a readable button and a correct number, up from 3. Neither reader returned an incorrect number on this set. This leaves 79 incomplete readings and does not establish that a live series will finish.

### Camera motion during an Experimental opening

The [controller](../games/strategy/lab/controller.ps1.in) was checked against [the earlier implementation](https://github.com/triple6xseven/ReflexCore/commit/209457f23d5a5f9f51ee430d9996d07a17967ebc) with the same seeded texture and a simulated destination. Both passed the two stationary cases. The new reader also passed 14 translated cases, two pans beyond its limit and four sequences with transient, changing or missing field evidence. In total, 22 of 22 met the expected coordinate or hold decision, up from 2 of 22. The card stayed fixed. The ordinary reader returned identical counts for 672 sector comparisons.

The [regression test](../tasks/Test-VillageObservations.ps1) checks that the two visual model crops show the same patch after a pan. It also checks a clipped spell target and a return to the original camera position. These checks used generated pixels and no game input. They do not measure battle performance.

### Landing points on generated fields

The [silhouette reader](../games/strategy/silhouette.rs) computes each smoothed sample in a 26 × 26 patch once. [Projected entries](../games/strategy/lab/assault.rs) reuse the same frame's red mask. Each entry keeps its 15-pixel clearance check, including the last pixel below the mask.

On 28 December 2026 both readers produced identical ordered sites, perimeter samples, map cells and projected points on 168 generated 960 × 540 fields. There were 28 fields with measured sites, 70 with only projected sites and 70 with no site. All 51,744 paired disk checks agreed.

| Generated terrain | Earlier p50 / p95 (ms) | Updated p50 / p95 (ms) |
| --- | ---: | ---: |
| Measured sides | 9.784 / 33.545 | 7.295 / 23.421 |
| Projected sides | 2.305 / 4.332 | 1.739 / 4.294 |
| Bottom edge | 3.018 / 4.322 | 3.040 / 4.260 |
| Mixed textures | 4.798 / 8.340 | 4.844 / 6.613 |
| No outline | 1.503 / 2.004 | 1.390 / 2.088 |

One Windows process compared [the baseline](https://github.com/triple6xseven/ReflexCore/commit/db33c1a088388e1a58d0d9851681f769e81cabcc) with the updated sensor using Rust 1.100.0 and `-O`. Each group used four generated frames, eight warmup pairs and 100 timed pairs with alternating order and nearest-rank percentiles. The harness projected entries when the reader found fewer than three measured sites. The bottom and mixed groups ran slightly slower at the median. The blank group had a higher p95. These timings exclude capture, route scoring, OCR and input. They measure a single host under variable load and cannot predict battle results.

### Ordinary village reader

The [field reader](../games/strategy/lab/field.rs) now shares one observation with its forecast. The [baseline](https://github.com/triple6xseven/ReflexCore/commit/8e00d19d5ce9ae40b4219fb512102ef8120b6f6f) scanned the same outline and card dividers twice. On 28 December 2026 both readers returned the same fields, excluding elapsed time, for all 384 paired requests. These included 138 proposed plans and 246 replies without a plan. The comparison covered eight generated sequences, including a missing bar, a partial outline and a card offset from its divider.

| Generated field | Earlier p50 / p95 (ms) | Updated p50 / p95 (ms) |
| --- | ---: | ---: |
| 45 px card spacing | 41.115 / 44.048 | 30.431 / 32.722 |
| 60 px card spacing | 40.358 / 47.028 | 30.464 / 33.898 |
| 61 px card spacing | 40.125 / 41.701 | 30.248 / 33.362 |
| No outline | 22.642 / 28.018 | 21.346 / 23.855 |

Two Windows processes built with Rust 1.100.0 at optimization level 3 received identical 960 × 540 frames in alternating order. Each sequence used eight warmup pairs and 40 timed pairs with nearest-rank percentiles. Timings include pipe transfer, analysis and the response. Capture, OCR and input fall outside this measurement. Repeated frames exercise consistency on a single machine. They do not measure success on new layouts.

## Field lab on Windows

On 26 December 2026, a Ryzen 5 4600H laptop with 7.4 GiB usable RAM ran the [Rust field reader](../games/strategy/lab/assault.rs) on the generated 960 × 540 BGRA scene supplied by [Studio](../ui/StrategySnapshot.cs). It contains a textured outline and four generated card slots. Both modes saw all four slots on all 60 measured reads. A blank frame cleared the prior plan. No model or game service ran as part of this measurement.

| Mode | Scored openings per read | Shortlisted points | Native p50 / p95 | Local round trip p50 / p95 |
| --- | ---: | ---: | ---: | ---: |
| Wide line | 183 | 7 | 21.345 / 22.217 ms | 22.802 / 24.288 ms |
| Focused push | 99 | 4 | 21.317 / 23.068 ms | 22.865 / 24.603 ms |

One warm worker alternated the modes. Each row excludes five warmups and uses 30 reads with nearest-rank percentiles. Native time covers edge detection, potential targets, opening selection, card geometry and map construction. Local round trip includes the managed call, pipe transfer, native work and validated reply. Both exclude starting the worker, window capture, rendering, input and any battle. The two rows measure different search spaces on one scene. They do not establish a win rate or a general latency bound.

An opening is an ordered pair of distinct points inside the controller's reach ellipse. A point with no eligible neighbor contributes one option. Duplicate coordinates are removed. A shortlisted recovery point may sit outside the primary line. The older practice study below counted groupings under a different planner. Adding those counts or summing successive frames would inflate the amount of distinct work.

To reproduce, use a Windows installation containing the field lab and the [matching source check](../tasks/Test-StrategySnapshot.ps1). From the repository run `powershell.exe -STA -NoProfile -File tasks/Test-StrategySnapshot.ps1 -Root "<runtime folder>" -Measure`. The test uses the installed DLL, native reader and reference data. The [measured implementation](https://github.com/triple6xseven/ReflexCore/tree/b4fa425ba18888874e64351bde4f25c58c012522) includes the fixture and the test. The local reader SHA-256 was `DD3341D6E651C36156A90A6A6084EFE4659EA6C534796AE6847C82D726A7EC52`.

**Windows display check.** A separate process rendered the generated scene. Windows Graphics Capture delivered it to Studio and a pinned map. Both views agreed on 183 openings, seven entries and 17 possible target cells. A blank frame cleared the readings. Restoring the scene restored the proposal. Stop and leaving the page ended the watcher. This check covered a generated window only.

**Resize cost.** Thirty paired calls after five warmups alternated the old and new nearest-neighbor routines on identical seeded BGRA arrays. At 882 × 496, the median fell from 4.7005 to 1.7471 ms and p95 from 5.0093 to 1.9049 ms. Output SHA-256 matched at 480 × 270, 882 × 496, 960 × 540, 1280 × 720 and 4096 × 2304. At native size the copy path was essentially unchanged (p95 0.1135 to 0.1151 ms). Resize time is separate from the table. The test omits capture and GPU load.

### Build 34 installer measurement

We extracted [the public installer](WINDOWS-DOWNLOADS.md#build-34) on Windows and repeated the same two-mode test with the packaged Studio assembly and field reader. After five warmups per mode, each of the 60 reads recovered four slots. Every read in a given mode returned the same number of openings and shortlisted points.

| Mode | Scored openings per read | Shortlisted points | Native p50 / p95 | Local round trip p50 / p95 |
| --- | ---: | ---: | ---: | ---: |
| Wide line | 183 | 7 | 22.019 / 23.125 ms | 23.455 / 24.506 ms |
| Focused push | 99 | 4 | 22.061 / 22.707 ms | 23.552 / 24.401 ms |

The installed reader has SHA-256 `0D3B50ABBA2029872DBD09FE4B445A8F8B74F533D8D0C24D51748784440EC9E0`. [Source and fixture](https://github.com/triple6xseven/ReflexCore/blob/1e3bdd3836ebaabcb057ea71d6efedc1a03aba7f/tasks/Test-StrategySnapshot.ps1) · [Windows build](https://github.com/triple6xseven/ReflexCore/actions/runs/51936964236)

We also watched the generated window through the packaged viewer. The main and detached maps agreed. Removing the scene cleared the plan, and restoring it produced a fresh reading. Starting and stopping observation worked without game input. These timings exclude the capture and display work. Background load can differ between machines and runs.

#### Card strip limits

On 96 generated strips, the [reader](../games/strategy/lab/assault.rs) recovered every expected slot on 72. All 36 scale cases passed at nine resolutions from 480 × 270 to 1920 × 1080. All 24 partly covered strips passed. The 12 fully hidden dividers and 12 large vertical offsets still produced incomplete readings. No reported center was more than two normalized pixels from a real slot in this set. These checks cover geometric positions. They cannot establish unit identity, deployment success or the outcome of an attack.

## Windows process and server checks

Two small comparisons on 26 December 2026 used Windows PowerShell, four warm-up pairs and 24 measured pairs with alternating order. Times in milliseconds cover one process lookup or a sequence of 20 log samples. Whole-match latency, model speed and game outcomes are outside these measurements.

| Work on the same laptop | Earlier p50 / p95 | Updated p50 / p95 | Result |
| --- | ---: | ---: | --- |
| Identify a local emulator process family | 67.150 / 92.357 | 6.574 / 9.410 | Same parent and sibling set in 24/24 pairs. Rejected an unrelated process. |
| Read progress from 20 CS 1.6 startup log samples | 20.503 / 26.746 | 6.645 / 8.496 | Matching progress and errors in 24/24 pairs. Parsed 7 distinct consecutive states instead of 20. |

[Game X](../ui/GameXPeer.cs) switched from querying CIM to a fresh Windows process snapshot. The lookup excludes socket checks and dispatch. The [owner server](../tools/ReflexCore-CS16OwnerMatch.ps1) reads the current log on every poll and reuses the most recent parsing only when the text matches exactly. The fixture used the [roster trace](../tasks/Test-CS16OwnerMatch.ps1), including repeated text, a same-size team change, an engine error and truncation. It excludes disk reads, process checks and port ownership queries. Less repetition leaves less work to save. Windows scheduling and warm caches affect both comparisons.

Source pairs are [066484a](https://github.com/triple6xseven/ReflexCore/commit/066484aa5dd5b8122739752f9d846bb7575c5ba3) → [1517546](https://github.com/triple6xseven/ReflexCore/commit/1517546c1c58d58f403ab30dde7d7cf2fe945683) and [8b191b2](https://github.com/triple6xseven/ReflexCore/commit/8b191b29d3debcd0079685af276ad665c089200f) → [45f8053](https://github.com/triple6xseven/ReflexCore/commit/45f8053519fee6779a36b4b69b5492d0e0dfb341). The comparison harness SHA-256 values were `9a57fae62af69657cc4d86bb3fb0f0be5f0276c36f92e8693082437c433a255c` and `41239ba4c402c206f2da62698c12967e843ff149c3f4bb37e78e934a4ead6abd`.

## Can one request update two Codex countdowns?

On Windows, the [isolated check](../tasks/Test-CodexLimitNote.ps1) passed a five-hour and a weekly window through the same parser and saved both in one temporary note. The reader also accepted a weekly-only reply. Mixed accounts, an account transition during reading, a repeated duration, a cancelled write and an expired reset left no partial new pair.

A separate check located the installed Codex package. The decoder matched both local reset minutes and remaining percentages from one current Codex usage sample with a substituted test identifier. This checks timestamp and percentage conversion. The test did not press the live shortcut or save a personal note.

## Can a slow first read recover a visible limit?

The original reader on [a0a1c81](https://github.com/triple6xseven/ReflexCore/commit/a0a1c8119061304a27f1e7c3141c7e9c5b07f5eb) returned an incomplete reading after 659 ms on one Windows start. A separate read of the same operator-supplied image took 242 ms and matched a 170-minute timer. The frame lifetime was 650 ms in both cases.

For a controlled recovery check, the [reader](../ui/CodexScreen.cs) received an initial sample marked 659 ms old, then fresh pixels and a separate confirmation. It matched the displayed profile, period and reset time using only the fresh observation. Changing a profile pixel on the second sample or a timer pixel at confirmation stopped the result. [Local checks](../tasks/Test-CodexLimitNote.ps1) also cover repeated expiry and focus loss. The old timestamp is injected in this check. These observations establish a recovery path only. They do not measure live shortcut reliability, account availability or a latency distribution.

## Can an isolated reader recover missed counters?

On 16 December 2026 a single Windows host ran the current compact Windows reader and a test-only Rust classifier on identical generated 112 × 40 BGRA panels. Each panel contained one token. A success required exact spelling and all four bounds within two pixels of the visible ink. No expected rectangle or spelling went into either recognizer. The split in [the frozen protocol](../tasks/vision/counter-contract.json) separates training, development and held-out typefaces. Token strings recur across the last two splits.

| Set and reader | Exact | Case only | Missed | Wrong value or location | Accepted negatives | p50 / p95 per panel |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Development · compact | 17/384 | 1 | 366 | 0 | 0/384 | 0.64 / 4.33 ms |
| Development · glyph | 270/384 | 0 | 114 | 0 | 0/384 | 2.16 / 3.51 ms |
| Held · compact | 32/480 | 7 | 441 | 0 | 0/480 | 0.69 / 6.38 ms |
| Held · glyph | 300/480 | 0 | 180 | 0 | 0/480 | 2.47 / 5.69 ms |

These are paired debug-build observations with the compact reader first, including its quick rejections. Panel times exclude fitting, OCR initialization and capture. The candidate had a slower median and missed 37.5% on the held set. A uniform black background and known token isolation leave clutter, outlines, localization and live accuracy open. Nothing here measures play quality.

The test reuses the runtime's dense CPU updates. Of 4,256 generated single-character panels, 4,255 supplied 16,895 bounded training variants. The 4,453 parameters started at SHA-256 `bc5c0c95a009749f8d6940bccb0983c1e6146ac23d0c4d63be98e8c1a2b47205` and ended at `440bd23181ebb84f65be96dbbdcb59c29fdea866c6a2b7ff2822e446987ba57b` after 2,200 batches of 24. Both processes started from seed 901231 and independently reached the same digest, taking 15.85 and 20.20 seconds including data preparation. No model file was written. One held evaluation followed the development run.

To reproduce with Windows OCR and the listed fonts, create the empty folder `%LOCALAPPDATA%\ReflexCore\testing\oracle-counter-227`. From the repository run [New-CounterPanels.ps1](../tasks/vision/New-CounterPanels.ps1) in Windows PowerShell with that absolute `-Scratch` path and `-Pass development`. Set `REFLEXCORE_COUNTER_SET=development` and run `cargo test --locked --bin reflexcore generated_counter_comparison -- --ignored --nocapture --test-threads=1`. Freeze the reader before generating and scoring `held` with the same steps. Keep the aggregate output and remove only the three generated GCV files.

## Oracle selected-window observation

A read-only Windows 11 probe used the installed `b94326f` Studio assembly and native Windows Graphics Capture helper against the same 882 × 496 client at 96 DPI. The host had a Ryzen 5 4600H, 7.37 GiB visible RAM and integrated Radeon / GTX 1650 Ti graphics. The probe borrowed 24 frames per cap. Ages measure WGC SystemRelativeTime to the consumer callback in the same QPC domain. CPU and peak working set describe the helper process only.

| Cap | p50 / p95 age | Elapsed | CPU time | Peak working set |
| --- | ---: | ---: | ---: | ---: |
| 5 fps | 151.1 / 157.4 ms | 5.44 s | 343.8 ms | 30.75 MiB |
| 8 fps | 90.5 / 96.0 ms | 3.36 s | 203.1 ms | 30.12 MiB |

All 23 adjacent frame pairs per run differed on sampled pixels. Both workers exited on disposal. The higher cap reduced observed age in this short run. The two durations differ, so CPU time is not a matched-duration efficiency result. Sampling differences do not establish recognition, action success, presentation time or a private server identity. No input, image retention or inference was used for these timing samples.

A separate Windows test drove the new WPF page against a generated window. One trial took 592 ms from Start to the expected central pixel in the displayed bitmap and 3.33 s for the sequence including resize, minimize, restore, Stop, navigation, global stop and loss of the source. It left no capture helper. This single sample includes worker startup and excludes physical monitor latency.

A separate Windows OCR calibration returned zero words at native resolution. Upscaled contrast variants recovered some labels inconsistently. This result is unsuitable for action selection.

Run `powershell.exe -NoProfile -STA -File tasks/Test-OracleObservation.ps1 -RuntimeRoot <build-root> -AllowVisibleFixture` with the matching Studio and capture helper. This is a separate interactive [Oracle](PROJECT-ORACLE.md) UI check. It uses a generated source, observes WPF bitmap pixels and counts startup time separately from frame age.

### Game X private laboratory test

#### Controller startup

The [private worker](../games/strategy/lab/controller.ps1.in) builds its capture, input and image helpers once per request. Compiling all three sources together saved **579 ms** at the median in five interleaved pairs on one Ryzen 5 4600H laptop with 7.4 GiB usable RAM.

| Helper compilation | Samples in run order (ms) | Median | p95¹ |
|---|---|---:|---:|
| [Three assemblies](https://github.com/triple6xseven/ReflexCore/commit/1d2f94875026dfdc02208f431debcbda9ba8118b) | 1467, 1385, 1534, 1380, 1500 | 1467 | 1534 |
| One in-memory assembly | 903, 821, 827, 1104, 888 | 888 | 1104 |

Each sample used a fresh Windows PowerShell 5.1 process on build 26300. Pairs alternated which path ran first. The timer covered helper compilation and the shared source check after loading Studio. All ten runs resolved the same four types and passed both window sizing checks. Peak working set of the PowerShell process rounded to 126 MiB in each run, excluding the compiler child. Two archived menu frames and a blank control kept their previous classifications.

¹ Nearest-rank p95 is the maximum with five samples. Scheduling and filesystem caches can affect this small comparison. It excludes process launch, live capture, guest input and battle outcomes. The controller template SHA-256 prefixes were `89B97B4F7120` and `3D8108AFD714`. Both runs used Studio `EF9BEAAB9008` and identical C# bodies.

#### A narrow window with an 18% result

On [fa28402](https://github.com/triple6xseven/ReflexCore/commit/fa2840257b490a316672c8880f164325f30b9d3f), one supervised **Random village** request ran with Live view closed and no manual tactical input. Rust compared 14 candidates across three entries in 71.8 ms. The controller used all 17 main units, two balloons, one archer, one boost and one heal. It held the hero at an active boundary and kept the second archer back after the approach changed. The field ended in a loss at 18% and zero stars. Studio saw 18% during play and missed the final. This row remains ineligible.

The [reader change](https://github.com/triple6xseven/ReflexCore/commit/c0cb02e8e152abf2421264480fa6a77e9637c50b) was checked on five later JPEG observations of that same 882 × 496 panel in memory. The old reader accepted 0/5. Reading the button at source resolution recovered both words on 5/5, but the first percentage check passed only 3/5 with no three consecutive matches. Checking the faint edge of the percent sign across additional green thresholds recovered 5/5. A separate 50% one-star example stayed unchanged. A higher prior meter or lost test connection blocked confirmation. This replay used simulated ownership and issued no commands. Live capture under the revised reader and performance across different fields remain open.

A separate private run on [23ce248](https://github.com/triple6xseven/ReflexCore/commit/23ce248b93180b1ec2131a152105e63b2fe2a70f) exposed a different failure at the same resolution. **Random village** stopped before the first drop. **Fight here** used the untouched field and confirmed 17 units, one boost and one heal. The final screen showed zero stars and 18%. Studio kept the last meter reading but missed the final score.

The digits were readable. Mapping 882 columns to 960 duplicated both outer columns of the percent sign. On four fresh views of that same panel, the original glyph check accepted **0/4** and the source-aware check read **18% on 4/4**. This is one panel observed four times. No score was added to the earlier run.

#### When the total disappears from text recognition

In one supervised run on [f47bcd2](https://github.com/triple6xseven/ReflexCore/commit/f47bcd2442e7a3ecf5eefc8bde9c1059a10198e2), the Rust planner ranked 494 candidate approaches in 61.265 ms. The controller used 17 primary units, two balloons, two archers, one boost and one heal. It held the hero because readiness was uncertain. The visible loss was 16% with zero stars. Studio tracked the live meter to 16% but missed the final score. This attempt remains ineligible for timing comparisons.

The earlier reader confirmed zero of five later frames of that panel. The green digit reader recovered the percentage on all five. A wide button crop still missed a word once. Checking both words on the button brought the combined result to five of five. A separate supplied one-star panel stayed at 50%. The five frames came from one screen after an idle disconnect. The in-memory check used a 7% prior meter, rejected a 17% prior meter and withheld a score when the test connection check failed. It sent no input and added no history. These are replay checks, with no estimate of success on other fields.

#### Stop during the reserve decision

One supervised Game X run on [021e517](https://github.com/triple6xseven/ReflexCore/commit/021e5173fff90aaaed9a07f05377a423789322ee) confirmed all 17 primary units and one boost. At 8% damage the controller reported GX-05 after 32.4 seconds. The independent final screen showed a loss at 26% with zero stars. The session has no final reading. The later observation stays separate.

The Windows PowerShell [regression check](../tasks/Test-VillageObservations.ps1) ran the production stop guard inside the reserve decision with a pre-existing signal. The prior controller stopped because a local percentage shadowed the session start time. With separate variables the same observations selected the advancing route. A signal one tick newer than the start still stopped the run. The check used simulated observations and sent no input.

#### Recovering one approach

A supervised Game X attempt on [7f89676](https://github.com/triple6xseven/ReflexCore/commit/7f896762f8ce13cfaf5c711efa6eaafe13937a49) stopped at GX-30 without deploying. The operator-visible result was a loss at 0%. Five later frames from the same field reproduced zero approaches. One outer edge had 108–115 supporting columns and the next had 23. Lowering the threshold would have counted a short outlying stroke.

The revised [Rust reader](../games/strategy/silhouette.rs) kept the original clearance and found the same two exterior patches in all five frames. The first frame supplied a portrait reference for an isolated check. Three subsequent observations and one more at confirmation produced one route with 13 opening units and four in reserve. The Windows controller accepted the numerical responses with a simulated count of 17 and rejected a final change to 16. The same frames exposed green terrain above the cards that looked like two health bars. A full-width divider separated them from the status area. No input was sent during replay. Landing acceptance, hero use and the resulting score remain unmeasured on that field.

#### Redirecting the last two archers

The [Windows controller fixture](../tasks/Test-VillageObservations.ps1) ran eight follow-up cases with a simulated pointer. The second order switched entries when the observed front shifted. It stayed back when the readings alternated. Four cases sent no placement, including an unresolved hero order. One placement with no confirmed count change stopped the sequence. A separate [Rust check](../games/strategy/lab/vanguard.rs) covered a nearby entry overlapping a retreat, a stronger alternative and uncertain scale. These checks measure decisions and receipt handling only. No battle score was collected.

#### One hero decision

The [controller fixture](../tasks/Test-VillageObservations.ps1) passed 14 cases on Windows with input replaced by a counter. Eight cases withheld placement. Six sent one placement each. In one of those six the damage meter rose without a health bar. The result stayed unconfirmed and the controller never repeated the order. The [Rust checks](../games/strategy/lab/vanguard.rs) also show how activity at the boundary, uncertainty about scale and a stale frame change the choice.

A separate local check read two existing private images and seven controlled card variations. The initial formation bound the portrait. The same portrait remained readable on a depleted bar, which could not establish a fresh formation on its own. The variations exercised selection, health, dimming, partial strips, replacement and a missing neighbor. These are isolated visual checks. No battle was started for this measurement, and neither a damage improvement nor a win rate follows from it.

A later Windows comparison replayed ten scripted observations through the old and revised controllers with input disabled. The original controller placed on one sequence. The revision placed on three. It recovered a single missing neighbor and changed from entry 2 to 1 after the original approach became exposed. Seven sequences still blocked placement, including a lost neighbor after selection and an unstable alternative. These are decisions on supplied signals. The separate [Rust checks](../games/strategy/lab/vanguard.rs) cover ambiguity, overlap and exposure. Neither experiment measures damage gained.

A separate ten-sequence Windows comparison isolated a burst at the boundary. The earlier controller proposed one placement. [The revision](https://github.com/triple6xseven/ReflexCore/commit/95ec33054829bc8c9e2e6a55e486e71468c2d733) proposed four. It waited through a burst on frame one or two and also found a distinct approach that opened later. Six sequences still withheld placement for repeated or persistent activity, a shallow or disappearing group, exposure after selection or a stale frame. The [Windows fixture](../tasks/Test-VillageObservations.ps1) separately rejected a cached damage reading. These checks used simulated readings and counted decisions without sending game input. They cannot establish a change in win rate.

#### Earlier observations

Game X is an alias for the operator-selected application. The operator authorized observation. The identity of any service behind the window was not independently verified. These tests sent no input. No game-specific adapter, recorded frames, prompts, account data or service details are included.

**Installed viewer.** On the same Windows PC, the installed Studio at `2c83462` selected the existing 882 × 496 client at 96 DPI. A separate UI Automation process read 15 distinct sequence numbers from one generation. Start to first displayed live status took 768 ms. Displayed ages ranged from 82 to 201 ms with a 113 ms median. Stop to confirmed blank view and worker exit took 116 ms. Sampling includes polling delay. These are control readbacks, not display scan-out times. Across the 1.936 s from first to last sampled status, the largest sampled Studio and helper working sets were 126.1 and 30.2 MiB. The helper CPU delta was below the resolution of this short readback. The earlier capture-only timings above use a different boundary. A separate generated source exercised resize, minimize, restore, navigation, global Stop and source loss with that installed assembly.

**Local scene interpretation.** We expected the pre-interaction state on one calibration screen. We tested the same local `qwen3-vl:2b-instruct` with a constrained output vocabulary and no action channel. Each completed row began with an unloaded model. Elapsed time spans the managed request and response. Provider load and prompt processing are components reported by the provider. Preparation of the input, capture and OCR are excluded.

| Input | Prompt tokens | Load | Prompt processing | Request | Result |
| --- | ---: | ---: | ---: | ---: | --- |
| Original frame | — | — | — | ≈112 s | Provider failure, no classification |
| Reduced frame, 448 × 252 | 1,122 | 10.34 s | 137.54 s | 149.02 s | Active, uncertain |
| Ten matched OCR tokens | 126 | 9.51 s | 0.58 s | 11.11 s | Active, uncertain |
| Matched tokens on another capture | 126 | 8.43 s | 0.61 s | 10.01 s | Active, uncertain |
| Same latter tokens grouped by screen region | 131 | 13.11 s | 0.74 s | 15.18 s | Interrupted, uncertain |

**Limitations.** None of the four completed classifications was correct. All are too late to establish a current frame. The text probes used an allowlist from the visible calibration example, so they measure transport and interpretation on selected words. They do not measure end-to-end OCR accuracy. A separate warm read-order trial was deferred under host memory pressure. The original provider error left an unresolved reservation that needed a separate, evidence-based local recovery. It was never counted as a completion. There was no training or change to weights.

On a single private calibration frame, Windows OCR matched 4 of 19 distinct reference tokens after 2× enlargement and a fixed threshold. A 3× contrast and edge treatment matched 10. A separate inverted 3× treatment matched 7. These counts exclude localization and false positives. A 710 ms recognition sample on that frame exceeded the 650 ms evidence lifetime. These private experiments informed the read-only reader below. They are separate from installed viewer measurements.

**Paired reading on changing frames.** A separate probe used the protected main build `ca99770` on this PC. Each of 21 pairs after one warm-up used the same 882 × 496 capture, 3× light-text treatment and en-US Windows OCR on both paths. Preparation order alternated. Native recognition always ran first. Percentiles use nearest ranks in milliseconds.

| Stage | Optimized C# calibration p50 / p95 | Rust worker p50 / p95 |
| --- | ---: | ---: |
| Prepare and populate the bitmap | 77.77 / 145.63 | 7.82 / 13.33 |
| Windows OCR on the prepared bitmap | 57.50 / 82.87 | 44.34 / 66.14 |
| Sum of those intervals within each frame | 137.89 / 212.84 | 51.53 / 79.47 |

The calibration harness constructed two enlarged BGRA planes. Rust uses one Gray8 plane with a rolling row. The harness also pays interop costs. The different data layout, warming order and measurement boundaries prevent attribution to language alone. The Studio reader call through the worker pipe to completed readback took 54.34 / 82.66 ms. It excludes capture, drawing and the comparison path. The excluded warm-up call took 130.69 ms. All 21 native readings stayed within the capture deadline and agreed with the reference on ordered, trimmed, lowercased words. The reference changed on 11 transitions including the transition from warm-up. No interruption hint was observed. This is cross-path agreement, with no independent word-accuracy score.

The native worker's sampled working set reached 17.23 MiB and sampled private commit 5.79 MiB. Its process peak working set reached 44.43 MiB. The capture helper peaked at 30.20 MiB. Native reader and capture consumed 1,109 and 469 ms of process CPU time between the end of warm-up and the last sample. The 16.75 s harness also ran the reference, so these deltas cannot estimate an independently running Studio's CPU percentage. The reference shares a process with the test driver. It has no isolated memory reading. Device-wide VRAM was 634 MiB at both endpoints. These endpoints cannot bound peaks or attribute memory to Oracle.

**Failed Studio acceptance.** The same build showed no words for the generated `READY 125` label. A separate generated rendering produced both words with an estimated 4.5° clockwise rotation. The original filter dropped readings above 1°. This stopped deployment despite a passing build and matching private pairs. The correction projects every rectangle back into capture space. The generated viewer check independently counts bright text pixels inside the boxes, checks consecutive evidence and inserts a reconnect prompt without sending input.

**Reproduce the viewer check.** Add `-CheckLabels` to the command above on a Windows desktop with English OCR resources. Use matching Studio, capture and runtime binaries. The generated source shows two different words and counters on either side of a blank interval and a resize. The test checks label bounds, changes, disposal and recovery independently of the recognizer. Initial display time, time from enabling recognition to the first expected text and per-frame preprocessing and recognition timings have different boundaries. This fixture cannot establish accuracy on Game X.

#### Small counters

On 29 December 2026 the earlier Game X reader rejected the inactivity prompt on a 1323 × 744 client. Four of six required words matched on its 960 × 539 capture. With a 1280 × 719 source and bilinear sampling of the same dialog, the unchanged reader found all six words and the same button centre in three fresh frames. This checks one prompt at one size. Reconnection also requires a working private session and two Home readings.

**Game X, private laboratory test.** On the same Windows PC, the selected 882 × 496 source had an inactivity dialog in front of two still visible counters. Each pair used the same frame and alternated the order of the installed ordinary reader (`16042b0`) and a native experiment with the [counter code](../src/world/visual/counters.rs). One warm-up pair excluded, 21 measured over 10.591 s. The harness sampled at roughly half-second intervals. Capture, display and source selection were outside the timed intervals.

| Reader | p50 / p95, ms | CPU time, ms | Peak working set | Max sampled private commit | Both marked values | Inactivity words |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Ordinary text, preparation + Windows OCR | 100.65 / 106.96 | 2,031 | 32.50 MiB | 6.46 MiB | 0/21 | 21/21 |
| Small counters, detection through projection | 6.01 / 7.50 | 266 | 15.68 MiB | 5.14 MiB | 21/21 | Not requested |

These modes answer different questions. CPU deltas are process time after warm-up. The experimental process includes the measurement driver. Peak working sets include initialization. No Studio latency or model speedup is inferred. The source stayed interrupted throughout. Ordinary text read adjacent inactivity words. A separate light-text sample missed a title word. Counters do not inspect prompts. An earlier filter removed ambiguous regions before packing the image and lost one counter on all 21 pairs. Keeping the positions stable and rejecting at projection recovered it on this scene.

**Generated Windows text.** A separate GDI+ set used four previously unused typefaces, four sizes, six new pairs of marked values and three pairs of bare digits per combination. Of 192 marked fields, 23 matched exact spelling and position, five had the right value with a capitalized unit, one had a wrong digit and 163 were omitted. None of the 96 bare fields was accepted. An earlier sample exposed a missing trailing digit. The revised detector excludes nearby detached stems. Rerunning the four-font set after changing the packing order produced the same counts. These repeated inputs are regression coverage. They do not establish accuracy on new sources.

Development receipts identify the private comparison binary as SHA-256 `63a2cd913c3c62d8d757b5e84c8858545f438412d2010a090b704f830ba6e947`. For a public integration check use the generated `-CheckLabels` fixture above. It switches modes, changes both values, shows bare digits, then returns to words. It cannot reproduce the private scene.

On installed Windows revision `3e583b2`, the generated window passed mode switching, retained words, interruption handling, size change, source loss and Stop with no owned worker left. The fixture reported 503 ms to first paint, 189 ms to the first ordinary OCR read after activation and 773 ms to its tracked reading. These are single observations with different starting points. They do not measure counter accuracy in another application.

#### Reviewed field study

For [Find a field](PROJECT-ORACLE.md#find-a-field), score selection separately from text recognition. The eight predeclared English lists cover changed goals on identical rows, reordered input, indirect wording and a missing match. Compare always choosing the first row, literal word matching and a single local model call with a refusal option. Require the exact offered ordinal. Count invalid, unavailable, interrupted, declined and wrong responses separately. A second test must show the selection in Studio on a newly rendered owned window. No model accuracy is inferred from validating the wire contract.

### Private solo study

**Three recorded decisions.** See the [Game X case study](PROJECT-ORACLE.md#from-one-scan-to-a-verified-result) and [machine-readable observations](benchmarks/game-x-strategy-windows.json). These are selected runs on different builds, with different elapsed-time boundaries. They cannot establish a typical latency or a win rate.

On Studio `4421087` with private controller 0007, a repeat from the result screen found 19 entries, ranked **721** sets in **31.943 ms**, then selected three groups. It observed 59 of 59 changes and confirmed a 100% three-star final. Worker observation lasted 87.337 s. The peak sampled working-set sum reached 298.9 MiB. This was the one automatic final among four diagnostic requests across changing controller versions. Two other visible wins needed manual result checks and one request stopped before deployment.

**Installed Studio `6ceb1da` · private profile 0008 · 16 December 2026.** One supervised **Auto-detect → Rust only → Scan & Battle** request reached an automatic 100% three-star final on the ground exercise. The operator reported the home screen at the start. The controller chose one group from costs 338, 386 and 449. Studio observed 26 of 26 deployment changes. The final and attempt records matched by ID. There was no manual result check or tactical guidance from the engineering client. The build did not independently count human interventions. One calibrated exercise cannot establish an unseen-layout success rate.

The attempt took 207.594 s in Studio. Native interpretation and ranking for 981 initial combinations took 16.724 ms. The first observed capture worker appeared 10.140 s after the profile process started. Across 523 samples the peak simultaneous sum of Studio and observed workers was 267.0 MiB and sampled CPU time was 46.31 s. Sampling can miss short-lived processes and counts shared resident pages per process. The game is excluded. This measurement predates the Bridge change.

**Installed Studio follow-up, 16 December 2026.** On build `4421087`, one supervised Game X **Scan & Battle** request reloaded an idle private session, found the ground exercise and chose one group with **Rust only**. Native scoring took 28.9 ms for the initial 2,890 combinations and 19.6 ms for the recheck. Studio observed 26 deployment changes. The final screen showed 100% and three stars, but the worker kept only the live reading. **Scan only** confirmed the same result after the window returned to its original size. This is one battle with a failed automatic final read. It is not two wins.

The sampled peak sum of Studio and observed workers' working sets was 314.9 MiB. Their sampled CPU time was 85.1 s, including the wait for final verification. The figures exclude the game and can include shared pages more than once. Sampling can miss short-lived processes. A subsequent **Find practice** request passed the intended row and stopped in the list without starting another exercise. See [Strategy Games](PROJECT-ORACLE.md#strategy-games) for the distinction between local readings and game progress.

Two later Game X exercises ran on the same operator PC in an explicitly authorized private practice session. This session had a separate identity check before interaction. The lab adapter used the installed `8dcc9cc` runtime and capture, a 960 × 540 view and a single local `qwen3-vl:2b-instruct` decision per attempt. These are individual runs launched by the private controller before Studio integration. They measure neither general success rates nor the latency of pressing a Studio button.

| Exercise | Initial combinations scored | Rust scoring, initial / recheck | Model request including load | Observed expenditures | Outcome |
|---|---:|---:|---:|---:|---|
| Air | 1,175 | 117 / 114 ms | 12.12 s including 9.37 s load | 59 | Three matching final readings, 100% and three stars |
| Ground | 1,126 | 155 / 132 ms | 12.40 s including 9.59 s load | 26 | Control released on operator activity. Last recorded frame showed 74% and two stars. The operator reported a win. Final score unknown. |

The air exercise used an earlier planner with two selected fronts. The later ground run used three fronts and a revised exterior check. The model chose high-level options from the observed alternatives. Rust generated the alternatives. The adapter checked each visible expenditure separately from the result. Earlier air trials reached 65% and 57%. There were no weight updates. The in-game Practice list did not reliably reflect observed results.

**What counts as a combination?** Rust scores admissible sets of one, two or three exterior points. It filters nearby pairs and invalid support locations, compares approach distances, coverage and spacing, then keeps the lowest-cost route per group count. Matching prior observations can affect scoring. The 1,175 combinations were geometry evaluations on one view, not full match simulations. Their 117.036 ms exclude session checks, screen capture, OCR, model time, input and the match itself.

**Field scan repair.** On the operator's shifted air view, the first revised detector matched all four cards but found no targets or plan. A wider landmark search with shared scale and orientation checks recovered three targets, eight exterior points and 47 valid combinations in 56.227 ms on the same captured frame. Another air view with clipped edges yielded zero entries. A separate live preview on the shifted field returned 47 combinations in 51.513 ms and one local model decision in 13.939 seconds. That preview did not send input. Counts and timings depend on camera position and visible evidence. These individual measurements do not establish a general speedup or a victory rate.

**Boundary regression.** Three private pre-action frames from two exercises yielded 12 intact cases including translations and mirrors, three absent fields and two partially masked fields. The earlier detector proposed entries within a 10 px exclusion margin on five cases. The revised detector compared the full silhouette against exterior support lines. All 12 intact inputs returned three plans each, with a minimum estimated clearance of 14.3 px against independent hand traces. None of the five negative inputs returned a plan. The trace has approximately 5 px tolerance. These variants share calibration data and do not establish performance on unseen bases.

**Score readback.** A separate replay of the two recorded HUDs checked persistence across three distinct frames. The new reader agreed at all 47 previously annotated percentage transitions on the air recording. Touching digits initially hid the final visible 74% on the ground recording. Splitting only an unambiguous pair recovered that reading. Neither a live HUD reading nor a local history entry proves that the game saved progress.

The [Studio fixture](../tasks/Test-StrategyGames.ps1) checks typed status ordering, complete maps, stale and contradictory scores, interruption and local history using an owned temporary directory. It requires no private adapter, model or game.

#### Field observations without an exercise label

**Meter timing, controlled capture timestamps (December 17).** The [Rust fixture](../src/world/visual/field_context.rs) fixed both predictions at the second counter drop, before a later percentage was visible. With a previous wait of 800 ms and a fixed wait of 2,000 ms, the absolute errors were as follows.

| First confirmed increase | Previous wait error | Fixed wait error |
|---:|---:|---:|
| 800 ms | 0 ms | 1,200 ms |
| 1,400 ms | 600 ms | 600 ms |
| 2,400 ms | 1,600 ms | 400 ms |
| 5,400 ms | 4,600 ms | 3,400 ms |

These are deliberately chosen timestamps. They test arithmetic and continuity, with no measured win rate or live timing advantage. The [Studio reader checks](../tasks/Test-StrategyGames.ps1) independently reject changed predictions, incorrect errors, missing continuity and attempts to replace the first rise with a later one. Both methods remain observational.

**Reserve check (Windows, December 17).** A generated WPF window showed a count falling from 27 to 12 with a second counter fixed. The HUD went from 20% to 30%, then held at 30% on the next confirmed observation. Studio waited, suggested up to six units after two flat seconds, and kept all 12 once the meter reached its 32% target. The same-frame flat-time limit was six. The compact view originally hid the timeline from the fixture. The corrected check verified the visible summary when comparison closed and its removal on the next observation. In a separate Rust check with a 33% goal, readings of 30–33% after the quiet interval gave limits of 6, 4, 2 and 0. No gameplay, action attribution or outcome score.

**After the reserve decision (Windows, December 17).** In one isolated [generated window](../tasks/OracleObservationFixture.cs) run, local capture, OCR and the Studio view followed two cases. At the five-second check the first meter read 30%. The next confirmed view still read 30%. At the two-second recheck, 32% was below the new target of 33% but rising, so the proposed limit fell from six to zero. In the second case the meter held at 32% from the check through the recheck. Studio raised the limit from zero to two and withdrew it at 34%. A new drop from 12 to 2 kept the opening reserve and cleared that comparison. The first OCR result took 608 ms. The full window exercise took 41.8 s, including deliberate waits. Neither duration measures combat performance. The previous producer and reader each failed the new follow-up contract before the change. These observations establish no causal effect, game outcome or weight update.

**Auto-adjust on a later view (Windows, December 17).** Two previously used local recordings contain 40 and 19 diagrams. The bar is absent from both. With a hypothetical group of 27, Rust returned 55 proposals. The first two views of each recording had no proposal. Each plan and a single-site control used the same count and reserve. Neither could choose a replacement entry when scored on the next diagram.

| Recording | Lower delayed work than single | Tied | Higher | Unavailable | Total early coverage difference on comparable pairs |
| --- | ---: | ---: | ---: | ---: | ---: |
| 40 views | 32 | 0 | 0 | 5 | +236 patches |
| 19 views | 5 | 4 | 7 | 0 | −2 patches |

Ten decisions replaced a route. Five had a comparable next view and all five cost less projected work than keeping the displaced groups. Two switches ended without a later view. On a separate readback of the same recordings at `073d201`, only the earlier split could be checked for two of the other three switches. Neither route was available for the third. The previous Studio display hid the two surviving estimates. The [updated readout](PROJECT-ORACLE.md#auto-adjust) identifies the available alternative without treating it as a win. The shorter recording had more losses than wins against a single site. Allowing repeated small improvements to trigger a switch increased losses on the longer recording with two units from one to seven. We dropped that variant. Truncating the input at the decision preserved its choice. The two existing recording modes matched the earlier runtime on all 118 outputs, including absences.

In a single visible Windows fixture run the six-view sample took 3,028 ms and the stopped adjustment took 96 ms. With a simulated drop from 27 to 12 and a flat visible score, Studio first kept the reserve and then suggested 6 with 6 held. Adjacent views are correlated. This measures a geometric estimate and a display path. It supplies no deployment, damage attribution, win rate or training label.

**Opening scenarios on a fresh field.** In one Windows Studio fixture on 17 December 2026 a generated, static field took 2,984 ms to reach the six-view review. From menu selection to the observed text update, the two-unit case took 102 ms and the two timing policies together took 93 ms. The fixture used a Debug WPF assembly and release Rust executable. It checked one assigned and one held, a separate count of 27, four later ties on identical geometry and a superseded request. These are single UI observations, with no battle input or outcome.

**Is delaying a switch worth it?** On 16 December 2026 the Windows candidate replayed two local Game X recordings without the stored choices. The ordinary pass reproduced all 55 proposals' costs and revision flags from `c0a153f`. The timing trial waits only for costlier changes to a competitive plan that would protect more patches during a stall. [Compare timing](PROJECT-ORACLE.md#strategy-games) scores incoming proposals on the following view, before the next selection. Both use the same one-group horizon on that view.

| Frames | Revisions, immediate → wait | Later delayed work, summed | Wait lower / tied / higher | Stall coverage, immediate → wait |
|---|---|---|---|---|
| 40 | 18 → 12 | 284,247 → 282,773 | 5 / 26 / 0 | 846 → 838 of 1,782 |
| 19 | 5 → 5 | 299,653 → 299,653 | 0 / 15 / 0 | 203 → 203 of 1,007 |

Across 59 views, four had no plan. The paired totals exclude the two last proposals, two identical opening controls and five unavailable follow-ups. The first recording gave up eight covered patches despite less estimated work. The second showed no difference. Both recordings informed development. These estimates do not measure battle results or generalization. The trial stays optional in replay.

**Screen transitions, 16 December 2026.** An owned Windows surface kept the geometry constant while Studio read an army menu, a preparation caption with a repeated `x27` and an active battle. Only the preparation screen showed the timed opening. Removing the active caption did not revive that opening. The first candidate run presented a pixel after 512 ms, the first OCR reading after 1,008 ms and a linked reading after 1,471 ms. These are individual viewer observations on generated inputs. They measure neither game response time nor attack success. The small-window check now waits for WPF layout to settle before applying the original size thresholds.

On the earlier installed `f224768` build, the private reader stopped during startup on two window sizes after the session check. Scout saw the army menu at both sizes. A successful Scout reading cannot qualify private control.

On installed `600463c`, one manual **Scan only** stopped at the private session check before the reader could start. Studio logged 12,698 ms from request to withheld. In a separate **Scout new village** observation, 861 ms elapsed from start to first frame. The viewer displayed the army menu, then stopped with no capture worker left. These intervals describe different operations. No game input occurred and the four local practice files retained identical hashes.

**Can Scout spot a slowdown?** In a generated 960 × 540 Windows window, the meter moved from 20% to 30%. Studio displayed 40% for the next check. At 32%, the prediction stayed at 40% until the check. Holding at 30% missed by two points and following the previous pace missed by eight, so the next estimate switched to holding at 32%. Removing the timer cleared the estimate. The candidate completed the full window exercise in 22.243 seconds, including the two five-second intervals. This is a forecast check, not a result on an unseen village.

The first trials missed a large percentage and lost continuity with a smaller one. After adding a targeted second read, the large value appeared but intermittent missing numbers still broke the comparison. Even between OCR calls the displayed number sometimes disappeared. The test now presents a complete frame with double buffering. The run above passed with both font sizes. The individual contribution of the second read is unmeasured. Real gaps still withdraw the comparison.

The optional ROW2 diagram shows the final proposal on a 30 × 16 grid. The progress comparison counts visible patches reached halfway through the ordinary one-group work estimate. The same cutoff applies to the selected plan, slower movement and a delayed start for each group in turn. These are geometric projections. They do not measure elapsed battle time, actual damage or win probability. A missed probe deadline omits this comparison without changing the selected route.

Game X, private Windows lab. The operator requested one assisted transition to a timed field. There was no deployment or verified result. An installed solo request separately stopped at screen recognition (GX-03, 9.367 s, sampled process working sets up to 288.1 MiB). A previous solo victory is separate evidence.

The [Rust observer](../games/strategy/lib.rs) compared two sequences of local aggregates without input. The first excerpt omits ten preceding frames without a boundary. The second uses a different acquisition interval and a revised contrast detector. Neither establishes an independent layout family or a controlled before-and-after comparison.

| Excerpt | Field observations | First estimate after field | First alternatives | First split and reserve | Observer p50 / p95 |
|---|---:|---:|---:|---|---:|
| A | 40 (38 estimates) | 2,017 ms | 200 | 45% + 45%, 10% held | 0.425 / 0.586 ms |
| B | 19 (17 estimates) | 500 ms | 4 | 90%, 10% held | 0.323 / 0.532 ms |

Nearest ranks across all excerpt frames, one offline pass per sequence. Time covers the aggregate observer including route scoring. Capture, extraction, waiting between observations and WPF rendering are excluded. In A the first comparison favored two groups (3,053 versus 3,711 for one). On 29 observations a previously checked split stayed within the score tolerance. In B the only represented sector yielded equal first costs. Geometric cost does not predict stars or prove legal entry. Five earlier observations of a dark surface yielded no contour.

**Reserve decision on the same recordings.** The [conditional planner](../games/strategy/support.rs) changed the opening on one frame in each sequence. On A it increased estimated coverage from 31 to 34 of 48 patches if a group failed, at a typical work cost of 3,683 → 3,853. On B it went from 13 to 20 of 66 at 6,417 → 6,696. Both sides could redirect their own reserve after the same late-contact rule, with an identical deadline per frame. Five unresolved frames produced no proposal. These are relative work units and modeled failures on overlapping observations. Actual damage and win rates were not measured.

The [color controls](../games/strategy/palette.rs) keep one analytic boundary fixed against six flat backgrounds. Tests check clearance, a missing segment and distractors. This controls for tint only. Varied textures, themes and real occlusion remain unqualified. The separate [clock](../games/strategy/timeline.rs) models a 30 s preview and a 180 s action phase. Early deployment starts the latter immediately. A late observation cannot invent remaining preview time. A replay grants no budget.

Reproduce the public controls with `cargo test --locked --lib --test strategy_observer` and the [Studio protocol test](../tasks/Test-StrategyGames.ps1). The source contains no private captures, exercise adapter or observation excerpts. Preview 6 does not include this work.

## Goal and Flow attribution

Run `powershell.exe -NoProfile -STA -File tasks\Test-FlowAttribution.ps1 -Native <path-to-reflexcore.exe>` on an interactive Windows desktop with Python 3 available through `py -3`. The script creates its own form and private goal memory.

On Windows at `f880163`, a first skill replaced the second skill file. The second text box received the replacement's value. Its event handler restored the original bytes. Checking the path after execution could no longer identify which version ran.

The regression checks the second box during substitution and compares both stored route digests with independently computed SHA-256 values. Separate controls refuse an oversized second document and an invalid path before the first effect. A wide tree and a direct path both stop at three enumerated nodes. An exact root path fits in one slot. A complete tree scan establishes one match with enough capacity. This is a correctness test. It makes no claim about execution speed or learning quality.

The candidate wrote `original` to the second field while `replacement` was present on disk. Two of two history digests matched the original definitions. The whole-tree control visited 73 elements. At the three-element limit the walker visited the root and scheduled two children, then stopped without changing the field. The direct path stopped before inspecting a target. All three size refusals and the invalid selector left the first field untouched.

## World State frame evidence

The Windows regression suite uses independent RVF1 bytes and controlled
clock readings in [rvf1_tests.rs](../src/world/visual/rvf1_tests.rs).
With these tests against `a2705bf`, five checks failed in the existing Rust
consumer. It accepted changed geometry after a heartbeat, missed a future
header when readback was later, admitted out-of-range unsigned identifiers,
accepted a signal that advanced the sequence and accepted pixels after an
unsupported capture. These are input-validation failures. The tests do not
establish that the Windows helper emitted any of those sequences.

Run `cargo test --locked --release --bin reflexcore -- world::visual world::tests`
for the packet and readback checks. The independent evidence includes cases
for source replacement, a stale observation, native readback before the
sample, a different session and a disagreement between the logical and
rendered state. The [real WGC checks](REFLEXVISION.md#world-state-frame-evidence)
require owned desktop fixtures. The existing producer timestamp anomaly
RC-AUD-043 remains open. This change sets no new throughput, recognition or
driver recovery claim.

## ReflexVision frame delivery

**Recovery check on Windows, December 20.** The [packet test](../tasks/Test-ReflexVisionLifecycle.ps1) reproduced a stalled reset on `6a00ef3` when the helper closed its stream after a device reset. With the receiver in `b92a360`, both reset and geometry exits surfaced as lost capture. A silent geometry wait expired and a healthy reset resumed. A generated 160 × 96 frame was also read back from WPF after two arrivals. A generation change during the observer callback invalidated the frame and the next generation was displayed. This fixture uses scripted packets. The timings below describe the earlier capture experiment.

**Main after Preview 6.** Windows 11 build 26300, Ryzen 5 4600H, 7.37 GiB visible RAM. A non-activating owned 360 × 240 window painted changing colors. The WGC helper requested a 320 px output width and a 60 FPS ceiling. Both schedules used the same updated helper and strict receiver. A used the previous 15 ms background DispatcherTimer at this ceiling. B used [the coalesced dispatcher](../ui/VisionFrameDispatch.cs). The harness checked BGRA, wrote a WPF bitmap and read one center pixel back. It also checked the borrowed pixel after each hold. No game, model or personal window was used.

Each row contains 120 measured frames across three processes after a first-frame warmup. Order was AB, BA, AB. Age is the original capture time to pixel readback, before the optional hold, with pooled nearest-rank percentiles. FPS counts completed callbacks. Skipped sequences include frames superseded before delivery. CPU is producer plus observing host time per measured callback, including painting. Memory is the maximum sampled sum of those two processes, excluding the compositor.

| Schedule and callback | Readback age p50 / p95 ms | FPS | Skipped | CPU ms / frame | Working set / private MiB |
| --- | ---: | ---: | ---: | ---: | ---: |
| A · no hold | 2.00 / 19.71 | 39.07 | 36 | 14.45 | 139.4 / 100.9 |
| B · no hold | 1.78 / 9.41 | 42.16 | 24 | 11.72 | 139.4 / 100.6 |
| A · timed 30 ms hold | 12.58 / 36.46 | 17.50 | 203 | 17.06 | 139.7 / 101.2 |
| B · timed 30 ms hold | 12.97 / 31.59 | 25.38 | 98 | 13.41 | 139.3 / 100.7 |

The median with a timed hold rose by 0.39 ms. An earlier 30 ms sleep gave unequal callback medians of 32.38 and 41.71 ms. In that run B regressed from 19.48 to 25.22 ms p95. The separate hold comparison above used one relative waitable timer per process, with callback medians of 30.55 and 30.40 ms. No system timer setting changed. These are small, single-host bitmap measurements. They exclude monitor latency and do not establish detector accuracy or game FPS.

**Why the timing boundary matters.** A 25 ms injected consumer held the old reader lock. A 25-sample packet fixture measured p95 publication delay of 45.08 ms before and 13.98 ms after releasing the lock. The old receiver reported zero age for future frames. A strict receiver alone failed on an actual WGC stream. A separate trace saw 165 of 263 headers up to 10.52 ms early. After bounded producer deferral a diagnostic trace observed no early headers in 356 packets, but its slow phase exceeded its five-second harness deadline. That failed session is excluded from throughput estimates. The six paired real capture sessions completed. A simple polling harness still saw ordinary p95 frame age increase from 16.45 to 17.42 ms. The WPF comparison above isolates dispatch with the corrected timestamp handling on both sides.

## 4K UHD media boundary

The [Windows transfer check](../tasks/Test-BrowserMediaRecovery.py) uses a generated RGBA8 PNG with an independent, uniform pixel oracle. It checks refusal at 3841 × 2160 before HTTP, rejects a truncated 3840 × 2160 response and verifies the exact saved bytes and 96 × 54 thumbnail. The [browser fixture](../tasks/Test-ChromeLocalPage.mjs) also exercises 2x responsive sources, portrait JPEG, static WebP, Shelf and a bound conversion. Tests use disposable profiles.

Run [the optional subject test](../tasks/Test-MediaSubjects.ps1) with `-Uhd` to replace one illustration and its duplicate with the same 3840 × 2160 RGBA8 drawing used in Chrome. It measures the native processes separately from WPF and reports working set and sampled private bytes. Sampling may miss short peaks. Keep the original small drawing and held-out photograph results separate. These checks cover resource admission and delivery. They do not measure semantic accuracy on a new collection of 4K photographs.

## Media Hunter subject ranking

The [drawing set](../tasks/MediaSubjectFixtures.mjs) contains 12 generated images with neutral filenames and one description per image in each language. An independent Windows ML CPU comparison on a Ryzen 5 4600H with 7.37 GiB of visible memory used the same images and scored each text against all 12 by cosine similarity. These are top-one counts out of 12 per language, before Studio integration.

| Quantized encoder pair | English | Russian | Ukrainian | Polish |
|---|---:|---:|---:|---:|
| TinyCLIP ViT-8M-16 / Text-3M | 9 | 2 | 3 | 3 |
| CLIP ViT-B/32 with original text | 12 | 2 | 1 | 2 |
| Same image vectors with multilingual text | 12 | 11 | 11 | 8 |

The smaller pair evaluated an image in 17.45 ms median and 20.69 ms p95. The B/32 image graph took 33.34 and 40.28 ms. These nearest-rank samples include the first evaluation after session creation and exclude model loading, decoding, Studio and verification. The multilingual text probe took 5.56 and 7.00 ms over 48 inputs, before the final dense projection. The higher retrieval counts motivated the [pinned multilingual pair](CHROME-LOCAL-PAGE.md#find-saved-images-by-subject). Thresholds were explored on the drawings, so this is calibration evidence only.

Run `powershell.exe -NoProfile -STA -File tasks/Test-MediaSubjects.ps1 -RuntimeRoot <protected-main-root> -ModelSource <verified-model-folder>` on Windows with Node 24. The isolated test uses a loopback source, independently checks every file, rejects replacement under the same name and checks UI cancellation, selection changes, explicit Shelf confirmation and cache clearing. The optional `-Photographs` directory must contain the eight original [scikit-image 0.24.0 samples](https://github.com/scikit-image/scikit-image/tree/v0.24.0/skimage/data) named and SHA-256 pinned in [the test source](../tasks/Test-MediaSubjects.mjs). No network download is part of the test.

Report the 32 photo queries separately. Keep the 0.27 cutoff fixed, including misses and extra matches. Measure the first eight-image encoding separately from subsequent requests that reuse vectors. Each search starts a fresh process. The timer includes model verification, loading and fresh file checks. CPU time is summed across threads. Working set and private bytes are sampled every 20 ms while the process runs. The Studio test clears the isolated vector cache before measuring one uncached ranking, generating its preview and observing the result control.

The first protected build of #186 failed local acceptance. The worker faulted in the second Windows ML model load with an access violation in an unloaded module. No ranking latency or accuracy is attributed to that run. Require a verified preview with one freshly encoded image and zero cache hits before accepting a new build.

### Held-out photographs on Windows

The corrected #187 main build used eight separate public photographs with neutral names and the fixed descriptions in the test source. Each of the 32 queries had one expected image and seven alternatives. The cutoff of 0.27 was picked on the drawings before these measurements. The same processor and Windows ML CPU backend were used. All 21 fixture downloads were checked independently.

| Language | First of eight | Within first three | Expected image above cutoff | Other images above cutoff |
|---|---:|---:|---:|---:|
| English | 7/8 | 8/8 | 5/8 | 0 |
| Russian | 7/8 | 8/8 | 5/8 | 0 |
| Ukrainian | 7/8 | 8/8 | 4/8 | 0 |
| Polish | 7/8 | 8/8 | 2/8 | 0 |

The grass photo outranked the brick texture for all four brick descriptions. Balanced returned an empty list for 16 of 32 queries. Replaying the same scores at 0.24 would have retained 23 expected images and seven extra images. This trade-off motivated a separate, optional review of the closest results. A below-minimum suggestion still counts as a miss. These are eight photos with related translations, too few for a general accuracy claim.

The first eight-image photo batch took 1,640.5 ms wall time with 3,609 ms of CPU time. In the next 31 requests, cached image vectors reduced the work but each fresh process still verified the models and loaded the text encoder. Wall time was 701.39 ms median and 723.81 ms p95. Native p95 was 670 ms. The sampled peak working set at p95 was 281 MiB and sampled peak private memory was 355 MiB. The Studio drawing test took 1,970 ms from the button to a verified uncached preview in one observation. The timing excludes original downloads and user review. No GPU measurements or neural updates were made.

### Media Hunter refinements

The Windows CPU test used a Ryzen 5 4600H with 7.37 GiB usable RAM. [Run the subject fixture](../tasks/Test-MediaSubjects.ps1) with `-NativeOnly -ReferenceNative <one-shot.exe>`, the build root and the pinned model directory. Run the workers sequentially on one isolated queue. The [comparison](../tasks/Measure-MediaRankSession.ps1) checks the ordered scores, exclusions, unavailable IDs, encoding counts and cache result. It measures worker requests without Studio preview rendering.

| Generated image workload | One process per query | Reuse both encoders | Release the image encoder after caching |
| --- | ---: | ---: | ---: |
| First uncached image, one observation (ms) | 1,244.20 | 1,163.60 | 1,159.02 |
| 13 cached items, nine refinements, p50 / p95 (ms) | 665.05 / 739.64 | 38.05 / 47.41 | 38.22 / 63.84 |
| Current working set / private bytes after last reply (MiB) | Exited | 395.2 / 487.9 | 216.9 / 269.8 |
| Peak session working set (MiB) | Separate processes | 395.4 | 395.2 |

The first six session requests used one uncached image. The first switch to saved vectors took 63.84 ms with release versus 42.57 ms without. Peak residency barely changed. Nine samples make the nearest-rank p95 the slowest observed request. The one-shot column comes from the release trial. Its counterpart in the earlier trial measured 667.89 / 761.12 ms on cached items. Each variant matched its one-shot control on all 15 requests. The final session exited 20.06 s after the last reply, and a separate 16-request session released the model within 50 ms of reply 16. The asset could then be opened exclusively.

With `-Uhd` and the [pinned photograph set](../tasks/Test-MediaSubjects.mjs), all 21 source digests survived. All 32 translated queries matched the reference scores. Each language still returned the expected photo first on seven of eight queries. The earlier threshold misses remain. This is a local CPU comparison of unchanged weights. It does not measure general search accuracy or GPU use.

Native SHA-256 values in column order are `55E22385803871DA4C6C890F5298981BB8323EBEAFEBE4976FCEE545D3BEC5C0`, `5DEFDFE1F6C6256165A083B180ABE6189E93E227BCFE2EF8D7C2D3762EE3FA77` and `77C40FDB4DCFC8A20CDDA6DCBD2C7205DF34DF84E9A622E8930BD14030C376F5`.

## PNG publication and queue

Run `py -3 -B tasks/Test-BrowserMediaRecovery.py --exe target/release/reflexcore.exe` on Windows. Use only its generated folder and local HTTP origin. Count actual requests and independently read output identity and bytes, including cancellation, forced exit, duplicate, conflict, pause and fresh-process resume. The Rust test `verify_exact_publication_only_after_owner_loss` terminates a child on either side of the final rename and tests replacement with identical bytes, changed bytes, a switched directory, repeated recovery and corrupted state. These checks do not measure public network speed or guarantee power-loss recovery. Run the existing isolated Chrome witness separately for the paired Studio controls.

## One-page collection

The isolated Chrome `--studio` witness checks default refusal, enables an owned rule through the native interface, closes the popup and adds a narrow PNG and a matching PNG to the page. Verify the actual output bytes, one independent Rust HTTP request and no second publication across a repeated observation and explicit watch restart. Disable the rule and verify refusal. This covers one generated origin. Interactive setup, broad site support and unattended restart across multiple tabs have different acceptance boundaries.

## Browser window inventory

Run `node tasks/Test-ChromeLocalPage.mjs --inventory` on a Windows machine with an isolated Chrome fixture. Sample 10, 40 and 80 real tabs including lightweight blank tabs. Verify the window membership independently before and after each series. Record the first observation separately, then the median and nearest-rank p95 of 21 popup-to-worker requests. This measures the tab API and extension messaging. It excludes user approval, WPF startup, Native Messaging, media scanning, fixture preparation and CDP overhead. The first call at each scale does not guarantee a cold worker. Use `--studio` separately to test the signed end-to-end exchange.

## Agent Explorer selection

An interactive Windows fixture indexed one generated text file and kept a
same-name decoy in another folder. After an explicit request, native Shell
selection readback and a separate Shell Automation witness both confirmed
the exact file. A second request recognized the existing verified selection.
The fixture closed the new Explorer window and verified unchanged source and
index hashes. The noninteractive Agent fixture independently refused a
mismatched path and volume, equal-bytes replacement, and an obsolete
generation. This is a functional check of the exercised Explorer
configuration. It is not a timing or general Windows Shell compatibility
benchmark. [Interactive fixture](../tasks/Test-ExplorerSelection.py).

See the [engineering evidence overview](EVIDENCE-OVERVIEW.md) for selected results and reproduction links.

## File Intelligence isolated Studio and real NTFS comparison

A read-only test host used the canonical WPF assembly, a separate local
profile, and a sealed FIDX generation. It navigated to File Intelligence,
displayed the expected exact-name row before the final count, accepted the
terminal result, and displayed an empty later search. The host supplied the
scope list from the native receipt and deliberately held terminal delivery
until the row was realized. UI timing from that barrier is a diagnostic
observation. The final WPF trial used 733 indexed project entries. Source
digests matched before and after the test.

The direct Windows comparison uses a pinned public Git tree and 125 locked
Cargo packages materialized as regular files on NTFS. The larger tree
contains four independent materializations of the same bytes. This keeps
the content and name mix stable while varying scale. The SQLite runtime
is the canonical v144 binary and FIDX is the v168 bounded-scan experiment.
Both read the same physical tree. Their ordered search rows and exact
counts matched for all measured workloads. The fixture independently
checked coverage, filter membership, metadata and source preservation.
Both engines excluded the same SDK credential-named subtrees. The small
benchmark completed its native query pairs before an initial WPF test
timed out on an outdated automation label. The corrected visual check
ran separately.

Windows 11 build 26300, Ryzen 5 4600H, 8 GiB installed RAM. Twelve warm
pairs on the single corpus and 21 on the quadruple corpus followed one
discarded warm-up per workload. The table shows nearest-rank p95 for the
quadruple corpus. Timings include request/reply transport. The cache stayed
warm and cold exact refers to a fresh process, including full FIDX
validation. Each index build is a single observation, measured separately
from search.

| Search on the quadruple corpus | Exact matches | SQLite first page / terminal | FIDX first page / terminal |
| --- | ---: | ---: | ---: |
| Warm exact filename | 508 | 6.84 / 9.04 ms | 1.45 / 2.03 ms |
| Fresh-process exact filename | 508 | 39.54 / 41.33 ms | 39.91 / 40.36 ms |
| Warm common substring | 5,716 | 9.32 / 17.55 ms | 1.54 / 3.84 ms |
| Warm rare substring | 4 | 12.05 / 17.76 ms | 1.83 / 1.96 ms |
| Warm no match | 0 | 11.80 / 17.13 ms | 1.57 / 1.72 ms |
| Warm extension and size ranking | 24,912 | 7.62 / 35.02 ms | 2.72 / 3.84 ms |

| Corpus | Indexed files / entries | SQLite build / FIDX build | SQLite disk / FIDX disk |
| --- | ---: | ---: | ---: |
| Single | 9,028 / 11,072 | 454 / 296 ms | 2.24 / 1.76 MiB |
| Quadruple | 36,112 / 44,291 | 1796 / 1275 ms | 9.03 / 7.16 MiB |

| Quadruple-corpus memory, SQLite / FIDX | Warm common | Fresh-process exact |
| --- | ---: | ---: |
| Median current working set | 9.20 / 13.02 MiB | 8.84 / 12.67 MiB |
| Maximum lifetime peak working set | 10.98 / 13.32 MiB | 9.25 / 12.93 MiB |
| Median private commit | 2.21 / 1.66 MiB | 1.66 / 1.09 MiB |

The disk measurement covers allocated SQLite files and the allocated
FIDX snapshot before search. The FIDX scope manifest is additional.
Working set includes resident mapped pages. Private commit measures
process-owned committed memory separately.

Run [Measure-FidxRealComparison.py](../tasks/Measure-FidxRealComparison.py)
with the two pinned executable hashes, the frozen Git revision, and
the matching local Cargo archive cache. Use
one or four copies and optionally add the pinned Studio assembly for
a single-copy WPF check. Use the project-only profile to reproduce the
733-entry UI test. [Raw timing, CPU, page faults and memory samples](benchmarks/fidx-studio-real-ntfs-windows.json).

This qualification covers snapshot search and the displayed read-only
Studio results. Migration, the production Studio transport, live scope
management, cancellation and safe scope removal remain cutover gates.
The larger corpus is still below the FIDX experimental scan ceiling.

## File Intelligence refresh of affected NTFS directories

The experimental FIDX monitor opts in through the existing monitor command.
A new watcher still seals a full baseline. The same armed handle can then
serve one follow-up when every queued event refers to a known regular file
with a stable identity. The follow-up re-enumerates the direct parent
directories, verifies their identities and unchanged membership, and
rechecks link evidence. It copies other rows from the sealed predecessor
and clears their singleton-link flags. The writer still serializes and
checksums a full generation.

Loss or an unbounded notification drain uses a full traversal. Changes in
directory topology, ambiguous or multiply linked identities and previously
partial coverage do the same. A fresh worker has no continuity across
restart. A notification arriving at the publication barrier refuses that
stage. The worker can make one full retry with a new watcher and a new
owner permit. Stop revokes publication. A real Windows fixture independently
verified a nested-file edit, directory move, same-name replacement, hard
links, prior pair preservation on late edit, owner loss, and Stop. A bounded
batch test exercised explicit lost notifications. Windows directory events
cover the watched tree and give no evidence for activity through an
unobserved external alias.

The same pinned project and dependency NTFS copies were tested on the
physical Windows laptop described below. Each corpus retained 12 measured
pairs after two warmup pairs. The new monitor runs first because it owns the
original file edit. The previous binary then refreshes the same source
in a fresh process. Both final generations must match by path, identity
and observed metadata, with singleton bits checked independently against
each arm's actual observation scope. Staging and independent readback are
outside the intervals. Filesystem caches stay warm, and the fixed order
and differing process lifetimes remain potential confounders.

| Median by arm, prior full / new live | Complete project | Expanded project, partial coverage |
| --- | ---: | ---: |
| Collection (ms) | 43.0 / 1.0 | 684.5 / 688.5 |
| Worker response (ms) | 91.356 / 58.538 | 755.063 / 764.589 |
| Working set at publication barrier (MiB) | 6.07 / 6.37 | 9.51 / 9.77 |
| Private commit at publication barrier (MiB) | 2.57 / 2.60 | 5.67 / 5.83 |
| Lifetime peak working set (MiB) | 6.49 / 6.46 | 10.42 / 10.71 |

The prior worker time starts at launch after the edit. The new live time
starts at the external edit and ends at the receipt. The collection stage
for the directory path includes parent reads and assembly of reused rows.
The live lifetime memory peak includes the initial full scan. Resident
working set and private commit at the owner barrier are paired separately.
Observed maxima and original samples are retained by the benchmark.

The complete project revisited 8 direct files in 1 directory. The prior full traversal visited 670 files in 64 directories. The expanded profile continued to re-enumerate 9028 files in 2045 directories because the three expected SDK exclusions make the predecessor partial. The clean summaries include 12 and 12 pairs respectively. Retries stay visible in the raw samples.

[Raw Windows samples, hardware, corpus identities and binary digests](benchmarks/fidx-affected-directories-windows.json).

To repeat, use the candidate and prior binary and frozen corpus revision
from the machine-readable results. Both private test roots are disposable.

~~~powershell
python -B tasks/Test-FidxDirectoryRefresh.py $candidate --sha256 $candidateDigest
python -B tasks/Test-FidxDirectoryRefresh.py $candidate --sha256 $candidateDigest --baseline $previous --baseline-sha256 $previousDigest --repository . --revision $revision --profile project --pairs 12
python -B tasks/Test-FidxDirectoryRefresh.py $candidate --sha256 $candidateDigest --baseline $previous --baseline-sha256 $previousDigest --repository . --revision $revision --profile project-deps --pairs 12
~~~

## File Intelligence refresh after one real NTFS file edit

The v166 experimental FIDX worker refreshed two frozen real source trees on
the same physical Windows NTFS laptop as the prior directory-handle study.
Each measured pair began with two independently sealed equivalent
predecessors. The fixture owner appended a marker to its owned copy of
README.md, preserved the file identity and made its write time distinct.
An armed native watcher reported the edit. The original observation remained
selected until an explicit refresh. Twelve measured pairs per corpus
alternated the order of metadata-only and single-link refreshes, after
two excluded warmup pairs.

| Median by arm, metadata only / with link witnesses | Project, 670 files | Project + dependencies, 9,028 indexed files |
| --- | ---: | ---: |
| Refresh wall time (ms) | 64.197 / 105.981 | 314.816 / 819.962 |
| Native traversal (ms) | 10.0 / 46.5 | 246.5 / 751.5 |
| Process CPU time (ms) | 31.250 / 78.125 | 281.250 / 789.062 |
| Peak working set (MiB) | 6.42 / 6.42 | 10.36 / 10.38 |
| Private commit at publication barrier (MiB) | 2.57 / 2.58 | 5.67 / 5.68 |
| Predecessor and stage at barrier (KiB) | 236 / 236 | 4220 / 4220 |
| Final generation allocated size (KiB) | 108 / 108 | 1804 / 1804 |
| Independent snapshot verification and reopen (ms) | 55.529 / 54.877 | 271.442 / 283.588 |

Wall time covers worker launch to exit, including the owner publication
handshake. Native traversal and CPU are separate. The independent
verification interval starts after the worker finishes and includes full
snapshot readback, the predecessor digest and a fresh native read of the
active pair. Source staging, edit, watcher observation and complete input
hash checks sit outside these measures. Windows filesystem caches remain
intact. The allocation sample contains the previous committed snapshot and
the staged snapshot when both coexist. It excludes other stores, control
files and unobserved allocation peaks.

Both modes revisited the full indexed tree: 670 files in 64 directories
and 9,028 files in 2,045 directories, including the root. The larger fixture
reported partial coverage for the same three excluded SDK directories.
Traversal counters measure file and directory observations. They do not
count Windows metadata calls. Source inspection confirms the opted-in
link path performs a per-file attribute probe for eligible identified files.
The writer encodes the complete successor and re-reads its body to seal
the checksum. A one-file edit therefore still pays whole-scope refresh
costs. This is the baseline for a future bounded refresh.

Each accepted pair independently checked the exact path set, coverage,
file ID, singleton flags and the edited size and write time. Other paths
kept their observed metadata, the previous snapshot's bytes and identity
remained intact, and a fresh process reopened both generations. Source
bytes and identity were read back again before fixture cleanup. Separate
Freshness and Lifecycle runs with the same executable verified rejection
of a late change before publication, survival of the previous committed
pair, recovery, and stale state after owner loss.

The pilot passed separately. All formal pairs on both materialized trees completed and were retained.

[Machine-readable timings, process memory, allocations and all 24 measured pairs](benchmarks/fidx-one-file-refresh-windows.json).

To repeat, use the exact corpus revision and build the standalone FIDX
binary from the source commit recorded in the results. The expanded
profile uses existing pinned Cargo archives. The Windows workflow runs
a two-pair correctness check on the project tree.

~~~powershell
python -B tasks/Measure-FidxSparseNtfs.py $candidate --sha256 $candidateDigest --repository . --revision $revision --profile project --pairs 12
python -B tasks/Measure-FidxSparseNtfs.py $candidate --sha256 $candidateDigest --repository . --revision $revision --profile project-deps --pairs 12
~~~

## File Intelligence borrowed directory handles

The standalone FIDX link scan opens each leaf relative to the directory
handle that produced its NTFS record. This removes repeated ancestor opens
per file. The attribute-only open accepts one screened name and disallows
reparse traversal. It verifies the volume and file ID before accepting a
single-link witness. A missing witness leaves an inferred move uncertain.
Text content reads and Studio SQLite behavior are separate paths.

A Windows test interposes a same-byte, different-ID file between enumeration
and the leaf open. The old row keeps its original ID and loses its singleton
witness. Comparing two fully validated snapshots gives an uncertain result
and zero confirmed moves. A new observation of the replacement succeeds.
A two-link control stays unproved. Renaming the enumerated parent fails
while its handle is open and succeeds once closed. Separate Windows Changes
and Freshness fixtures exercise the managed CLI and coverage rules.

This follow-up used the same two real corpora and physical Windows NTFS
laptop described below. Each corpus has 18 measured groups in all six
balanced arm orders and three excluded warmup groups. A runs candidate
metadata-only mode. B uses the v165 single-link scan. C uses the candidate
single-link scan. All three start from equivalent v5 predecessors written by
the baseline binary and use the same watcher and publication barrier.
First-time staging is outside the measurement. Windows filesystem caches
were left intact and background OS activity was uncontrolled.

| Median by arm, A / B / C | Project, 670 files | Project + dependencies, 9,028 indexed files |
| --- | ---: | ---: |
| Process wall time (ms) | 58.361 / 140.058 / 91.319 | 335.225 / 2,686.464 / 1,010.072 |
| Native traversal (ms) | 9 / 92 / 43 | 258 / 2,616 / 931 |
| Process CPU time (ms) | 31.250 / 109.375 / 78.125 | 296.875 / 2,640.625 / 968.750 |
| Peak working set (MiB) | 6.48 / 6.52 / 6.49 | 10.41 / 10.47 / 10.42 |
| Private commit at publication barrier (MiB) | 2.58 / 2.58 / 2.59 | 5.69 / 5.72 / 5.67 |
| Allocated snapshot size (KiB) | 108 / 108 / 108 | 1,804 / 1,804 / 1,804 |

The paired median wall-time savings were 47.666 ms and 1,667.582 ms.
In the larger profile, the median paired change was −50 KiB for peak
working set and −42 KiB for private commit at the barrier. Working-set
deltas varied in both directions. The three policy-skipped SDK subtrees
account for four of the original 9,032 files. Every accepted group checked
the exact eligible path set, coverage, snapshot checksum, normalized
metadata and each single-link flag against Windows link counts. Both
fixtures were verified unchanged and retired.

Two earlier attempts on the larger profile were excluded. The first
stopped at a normalized snapshot mismatch after seven complete groups.
The second refused one metadata-only publication during warmup. The complete
repeat held the same validation gates. The original causes remain
unresolved. Medians and observed ranges describe this workload. Peak working
set includes mapped pages and private commit is sampled at the publication
barrier.

[The 36 measured groups, ranges and exact binary digests](benchmarks/fidx-borrowed-directory-windows.json).

To repeat, build the candidate and baseline from the recorded source
commits. Use the same corpus revision and add the baseline executable
and digest to the commands below. Set the candidate and baseline paths
and compute their SHA-256 values before running.

~~~powershell
python -B tasks/Measure-FidxRealNtfs.py $candidate --sha256 $candidateDigest --baseline $baseline --baseline-sha256 $baselineDigest --repository . --revision $revision --profile project --pairs 18
python -B tasks/Measure-FidxRealNtfs.py $candidate --sha256 $candidateDigest --baseline $baseline --baseline-sha256 $baselineDigest --repository . --revision $revision --profile project-deps --pairs 18
~~~

## File Intelligence real NTFS link witness cost

The standalone FIDX executable from protected main
`3545340d9b416f9e8f47b6d34e90dbf7882ef6d8` was measured on a physical Windows
laptop with a Ryzen 5 4600H, six cores, twelve logical processors, and
8 GiB installed RAM (7.37 GiB visible). The machine ran Windows 11 Pro
build 26300. The owned fixture and its snapshots lived on the same local
NVMe NTFS volume with 4,096-byte allocation units.

The first corpus used **670 actual tracked ReflexCore files**, totaling
52,953,266 logical bytes. The second added **125 pinned Cargo registry
archives** to the same project content, for **9,032 real files** and
278,633,198 bytes. Staging verified the project bytes against their Git
blob IDs and the existing archive bytes against the exact lockfile
checksums. Source IDs and timestamps were assigned by NTFS when the
test copies were materialized. Both arms used the same staged root within
each corpus.

### Results on the laptop

Each corpus contributes 16 measured pairs with balanced AB/BA ordering,
after two excluded warmup pairs. Both modes opened a fresh worker, used
the same watcher and publication challenge, and advanced an equivalent
independently sealed v5 predecessor. A used `resume`, which records
ordinary metadata. B used `advance-changes`, which also probes
identity-bound single-link evidence. Windows filesystem caches were left
intact after materialization and source readback. The run did not attempt
to reproduce a cold filesystem cache or isolate background OS load.

| Measurement, median | Project A → B, 670 files | Project + dependencies A → B, 9,028 indexed files |
| --- | ---: | ---: |
| Native traversal | 9.0 → 92.0 ms | 225.0 → 2,340.5 ms |
| Process wall time | 57.264 → 139.125 ms | 301.498 → 2,424.084 ms |
| Process CPU time | 31.25 → 109.375 ms | 265.625 → 2,375.0 ms |
| Peak process working set | 6.50 → 6.51 MiB | 10.42 → 10.49 MiB |
| Private commit at the staged barrier | 2.58 → 2.59 MiB | 5.69 → 5.72 MiB |
| NTFS allocation of the published snapshot | 108 → 108 KiB | 1,804 → 1,804 KiB |

The median paired wall-time cost was **81.819 ms** on the project
(range 78.628–89.304 ms) and **2,118.407 ms** on the expanded tree (range
2,077.054–2,172.288 ms). Median paired peak working-set changes were
8 and 66 KiB respectively, with deltas on both sides of zero. Native
traversal includes file-link probes. Process wall time also includes
startup, predecessor validation, staging, the owner checkpoint and
publication. Working set includes mapped file pages. Private commit was
sampled while the stage was open. The 16 pairs support medians and
observed ranges. The raw samples contain per-run times and memory
counters.

### Correctness and repeatability

Independent path and size readback matched every expected indexed entry
and found identical normalized metadata in both modes. Normalization
removed only the new single-link flag from the sealed row payload.
The benchmark separately checked scope, root identity, predecessor and
successor generation, and full snapshot SHA-256. Independent NTFS link
counts confirmed positive witnesses for all 670 and 9,028 eligible
singletons in the measured corpora. The archives contained only
single-link files after materialization. The separate What changed
fixture exercises ambiguous aliases.

The expanded corpus has three public Windows SDK directories named
`Credentials`. The normal source safety rule omitted those subtrees,
including four files and four directories. The independent oracle named
the three exact paths and verified that every other path was represented.
Both modes reported partial coverage with three skipped roots. The
project-only corpus had complete coverage. Both owned test copies were
checked unchanged and removed.

The added cost concentrates in traversal and CPU. The measured snapshot
allocation is equal. The optional scan captures one extra property of
each live file through attribute handles and path-component validation.
It is an explicit input to What changed. These measurements do not
establish costs on other hardware, user home folders, or searches in
the Studio SQLite backend.

[Machine-readable hardware, corpus identities and individual pairs](benchmarks/fidx-real-ntfs-windows.json).

Run from a Windows NTFS checkout with Python 3.12 or later and the
Rust Windows toolchain:

```powershell
cargo build --release --locked --manifest-path experiments/file-intelligence-native/Cargo.toml --target-dir target/fidx-timing
$candidate = (Resolve-Path 'target/fidx-timing/release/reflex-file-index-native.exe').Path
$digest = (Get-FileHash -LiteralPath $candidate).Hash
$revision = '3545340d9b416f9e8f47b6d34e90dbf7882ef6d8'
python -B tasks/Measure-FidxRealNtfs.py $candidate --sha256 $digest --repository . --revision $revision --profile project --pairs 16
python -B tasks/Measure-FidxRealNtfs.py $candidate --sha256 $digest --repository . --revision $revision --profile project-deps --pairs 16
```

The runner disables Git line-ending conversion when reading the project archive and still requires byte-for-byte Git blob identity.

The dependency profile reads the exact pinned archives from the existing
Cargo registry cache. Pass `--crate-cache` with the absolute cache
directory when the default crates.io cache layout differs. The benchmark
opens an isolated profile, writes its receipt under the owned fixture
evidence directory and removes the materialized corpus. Hosted Windows CI
runs a two-pair project smoke check without timing thresholds.

## Experimental FIDX comparison of two observations

A standard-user Windows NTFS run compared two sealed managed observations.
Independent file IDs, link counts and source digests established one added
path, one absent path, two observed moves, three metadata changes, and seven
uncertain rows. One file with unchanged bytes and write time was replaced at
the same path. A file with an alias outside the indexed root had one visible
name in each observation and remained uncertain. A change to the original
creation time also prevented a confident move.

A legacy successor preserved unknown link evidence. A separate limited
pair omitted an owned subtree whose files still existed behind a junction.
Neither pair emitted a confident move or missing row for those controls.
Five three-row pages reproduced all 14 details with exact totals. Stale
generation requests and invalid limits refused. Early owner EOF returned
no page. Source and committed file identities and digests remained intact.

Three fresh comparison processes returned the first page in 29.23–30.39 ms.
The measured peak working set was 6.14 MiB. This small generated scope
measures launch, full validation and exact totals before the first page.
It establishes no tail latency, full-scope scale, or cost of gathering
single-link evidence on a large drive.

## Experimental FIDX Pause, Stop, and Stale lifecycle

An owned Windows NTFS run reopened the same scope from separate processes.
Pause and Stop remained visible after the existing worker exited and while
external source files changed. Terminating the exact monitoring process
left an enabled scope Stale. An idle legacy watcher sample did not clear
it. Explicit monitored Resume re-armed the native watcher and committed a
verified replacement snapshot containing changes made without a listener.
A delivered native event made the running scope Stale, preserving the
committed snapshot. A competing worker and a late publication after Stop
were refused.

In three primary runs each observed generation held two to five files.
Pause to worker exit took 163–185 ms and Stop to worker exit took 48–61 ms
for live idle watchers. Resume samples took 59–84 ms from launch
through scan and publication to the first reply. In a separate quiet-window
run the owned observer expired 30.10 seconds after invocation. A fresh
status process reported Stale with `watch_expired`, and explicit Resume
verified a file created after expiry. These small fixtures establish no
latency distribution for large scopes or staged cancellation.

Source replacement, a multiply linked control file and an incomplete
journal record refused safely. Independent readback checked all six sealed
generations in the primary runs, with unchanged source files in every run.

The automated fixture tests real missed changes while a listener is
absent and one real delivered event. Native buffer overflow, sustained
background resource use, interrupted physical writes, and multi-session
monitoring remain unqualified. The shipped SQLite backend is untouched.

## Experimental FIDX notification sampling and explicit resume

One standard-user Windows NTFS run used a generated scope with two to four
files. An external create after watcher readiness produced a real native
notification. An idle sample following an unwatched edit returned
`no_hint_observed`. The previous committed rows remained readable. Explicit
resume then captured the missed rename, removal and size change. After
terminating an owned watcher, another resume captured a file created in
the unwatched interval.

A second native observer verified an external edit at the publication
barrier. The writer refused the staged snapshot and preserved the committed
pair. A clean retry published, and a competing writer for the superseded
generation refused. Replacing the source directory at the same path made
watch sampling unavailable and blocked resume. The harness independently
compared row names and sizes, checked source identity and digests, and
removed the fixture.

Four successful resume process runs took 43.42–48.04 ms including startup,
enumeration, synchronization, publication, and exit. Peak working set was
about 5.26 MiB for those runs. The live-create observer took 39.16 ms from
invocation to exit. These single fixture measurements do not establish a
latency distribution or large-scope resource cost.

The native tests inject a notification loss or error to verify fail-closed
publication. This Windows run did not induce a native buffer overflow. The
final notification sample precedes the rename and does not provide an atomic
filesystem snapshot. Persistent Pause and Stop, unattended monitoring and
Studio integration remain pending. The installed backend remains SQLite.

## Experimental FIDX managed generation qualification

A Windows NTFS fixture initialized an empty private scope and started two
independent writers at the synchronized publication barrier. One completed
the committed rename. The competing writer refused the changed generation.
An earlier bootstrap writer also refused after the scope advanced and
retention made its original target name vacant. Owner EOF and process
termination before rename preserved the previous pair. Closing the stdout
read endpoint before allowing a valid rename produced exit code 1. A new
active process still opened generations 3 and 2 from disk.

Retention deferred an older mapped generation and removed it only after
the reader closed. A checksum-corrupt newest file refused active selection
and left the previous known pair intact. A misnamed file, a copied scope,
an individually valid but unmanaged FIDX file and a stale retention request
also refused. The eighth committed generation blocked another publication
until explicit retirement reclaimed space. Owner fixtures confirmed that
staged and unrelated files were left untouched by maintenance and source
observations were unchanged.

The four one-process active readbacks on the tiny owned fixture took
29.57–37.13 ms from invocation to reply and exit. The two competing prepared
stages occupied 496 bytes each according to Windows allocation information.
These small-file observations exclude the scope directory and filesystem
bookkeeping. They do not measure write throughput, live monitoring or
holding many concurrent stages. Both fixture roots and compile scratch were
removed. The installed backend remains SQLite.

## Experimental FIDX direct NTFS publication

The standalone Windows binary reuses the native Win32 traversal and passes
typed metadata to the FIDX writer. Its private test profile remained empty.
The reference SQL scanner ran independently in a disposable fixture for order,
row and coverage comparison. On 2,048 generated files plus control entries,
the three committed generations contained 2,062, 2,063 and 2,063 rows with
complete, complete and partial coverage. Launch through authorized publication
and exit took 55.5, 54.9 and 50.2 ms in one run each. Native process lifetime
peak working sets were 5.67, 5.73 and 6.03 MiB. Each final snapshot allocated
260 KiB. The largest staged file in the three sampled commit barriers
allocated 296 KiB. These are isolated writer observations and do not estimate
latency or resource use at the collection cap or a full drive.

Exact Windows readback verified Unicode, ordered rows, hard-link identities,
source preservation, root replacement refusal, and retention of the prior pair
after owner EOF or an invalid early acknowledgment. The original buffered
acknowledgment reproduced unintended publication and was preserved; the new
challenge is issued after sync. A Cyrillic file selected from the direct
snapshot returned independently verified SHA-256, keyword counts and a date
cutoff. No semantic embedding, background content indexing or production
cutover is qualified. The existing SQLite native fixtures also passed Live
Index and scope maintenance with the shared traversal.


## Experimental FIDX v4 observation binding

Two completed scans of the same disposable Windows NTFS root supplied their
generation-bound UTC observation times. The experimental writer sealed those
times with the existing whole-file checksum. A new process reopened the chosen
pair and reported both coverages. Untimed legacy generations, missing and
incompatible baselines, partial coverage and corrupted time fields were
exercised separately. This fixture measures the stored observation contract.
A row-level difference and installed Studio behavior remain separate gates.

A matched search regression repeated the existing protocol with 100,000
synthetic records, 21 warm samples per case and three cold-process samples for
selected cases with the normal OS file cache. All 14 workload outputs matched
the shipped SQLite reference and the previous FIDX build on the legacy
search format. FIDX warm first-page p95 for the previous and candidate build
was 0.225/0.252 ms for exact, 0.954/1.006 ms for common substring, 2.531/2.290 ms
for a miss, 1.369/1.647 ms for narrow filters and 3.604/3.282 ms for broad
ranking. Common-substring lifetime peak working-set p95 was 13.67/14.01 MiB.
Narrow-filter terminal p95 moved from 1.779 to 2.200 ms. These measurements
report observed variation on the tested host and do not establish an overall
speedup, v4 pair scaling or readiness for a production cutover.


## Experimental FIDX v3 selected text content

A real standard-user Windows scan produced a bound FIDX v3 snapshot of an
owned NTFS folder. Six explicitly selected UTF-8 TXT/Markdown files yielded
four matches for two Cyrillic whole words. A file with just one of the
requested words did not match. Independent digest and count witnesses
verified two byte-identical copies, and the optional modification cutoff
excluded the older match. The local one-shot request took 34.81 ms including
process start and full snapshot validation. This is one small fixture sample.

Incorrect scope, generation, missing or repeated IDs, repeated keywords,
invalid UTF-8, control bytes, unsupported extensions and oversized input
were refused without partial output. The tests independently replaced a file
while preserving its original size and modification time, and redirected a
parent to the original file through a junction. Both reads were refused.
Corruption outside the selected result failed the full snapshot checksum.
The fixture source witnesses and original snapshot remained intact and the
owned fixture was removed. The prior source-bound refresh witness passed
again on the same candidate, including version 2 parity.

Run `py -B tasks/Test-FidxContent.py <candidate.exe> <exact-v144-reflexcore.exe> --sha256 <digest>`.

## Experimental FIDX v3 refresh with two real NTFS scans

The qualified v144 scanner read a generated NTFS tree twice. A single
read-only SQLite transaction exported each generation's volume, root file
ID, coverage and ordered rows. On the exact v153 executable, the first
export built a source-bound snapshot and the second refreshed it. All 2,487
and 2,488 ordered rows agreed with the SQLite reference. Independent Windows
enumeration checked paths, counts and metadata. The second scan observed a
move with retained identity, new identity at the old name, deletion, creation
and a change from 3 to 30 bytes. Both generations reported partial coverage
because the scanner skipped the owned junction.

One normal scan and write were timed for each generation on the same machine.
Scan wall time includes process startup and exit. The scanner's own measured
operation was 34 and 30 ms. Writer wall time includes process startup, replay
of a frozen export, sync and exit. Generation 2 also validates generation 1.

- Generation 1: scan 383.83 ms, export 35.68 ms, FIDX write 91.67 ms.
  Scanner and writer lifetime peak working sets were 9.83 and 4.63 MiB.
- Generation 2: scan 93.95 ms, export 19.53 ms, FIDX refresh 42.67 ms.
  Scanner and writer lifetime peak working sets were 9.79 and 4.96 MiB.
- Each snapshot used 324 KiB of allocation. The largest observed generation 2
  coexistence sample (both snapshots, the frozen export and isolated SQLite
  files) was 1.44 MiB. One allocation sample was unavailable during the write.
  Writer sampled private commit was 1.96 and 1.97 MiB.
- Seven paired, warmed exact-name requests per generation gave FIDX median
  first page and terminal times of 0.18/0.30 and 0.21/0.32 ms. SQLite measured
  5.13/6.46 and 4.94/6.61 ms. FIDX current working set was about 4.51 MiB.

A separate refresh held EOF after feeding generation 2. An existing reader
served generation 1 while the exact writer and stage were live, then served
it again after publication and refused a generation 2 request on that reader.
At the held boundary the reader and writer working sets were 4.51 and
4.96 MiB, measured separately. The held and normal writes produced identical
generation 2 bytes. The entire previous file retained its identity and
digest. Bit-flipped bytes outside the exact result caused a checksum refusal
before any response. Test files and both snapshots were removed.

The timing describes one bounded fixture with ordinary Windows cache state.
It does not establish a general refreshed-scan speedup, a disk-usage ceiling,
or live watcher continuity. Run
`py -B tasks/Test-FidxScannerV3.py <exact-v153-fidx.exe> <exact-v144-reflexcore.exe>`
to reproduce the measured path with a new owned scope.

## Experimental FIDX v3 source-bound refresh

A standard-user Windows fixture submitted two generations for a generated
local NTFS directory. The old snapshot stayed byte-identical and independently
queryable after truncated input, a missing root, a replacement at the same
path and a terminated writer. A refresh input carrying the replacement's
genuine identity could not update the original scope. Both directory and
ancestor rename attempts against the live writer returned Windows sharing
violation 32. The fixture held back the rest of the refresh stream, witnessed
the exact staged object and terminated its owner. Recovery marked only that
orphan through the verified handle. After the original root was restored,
generation 2 published to a new filename and served the expected changed row.
The old generation still served its row.

The version 2 layout remained byte-identical to exact v149 on equal input and
remained readable. Using it as the previous generation for refresh was refused.
Bit flips in the source binding and in payload outside the exact result
prevented all output. A separately resealed snapshot with an invalid coverage
value was also refused. Both source fixture trees retained their witnessed
identities and file contents.

The reader still validates full snapshot integrity. The fixture covers bounded
import and named generations with read-only cached queries. It does not qualify
automatic selection, source change reconciliation, power-loss durability or
production migration.

Run `py -B tasks/Test-FidxRefresh.py <current-native.exe> --sha256 <digest> --legacy-v149 <exact-v149-native.exe>`.

## Experimental FIDX v2 parity on a real Windows filesystem scan

The qualified v144 scanner read 328 generated NTFS entries in an isolated
profile and skipped one junction. An independent native enumeration
checked entry metadata and counts. The exact v149 importer replayed one
frozen export of that SQLite generation. The FIDX reader returned the
same ordered rows and exact totals as the v144 process on all nine query
shapes, including Unicode, duplicate names, hard-link aliases, a long
path, ranked metadata filters and pagination. Both refused a stale
generation. FIDX served the same snapshot with the fixture SQLite files
absent, and rejected a truncated import while preserving the previous
snapshot. Source identities and file contents remained unchanged.
The qualified store refused fresh inspection after a separate root
replacement. The FIDX snapshot has no equivalent root identity or
coverage field.

There were six paired warm samples per shape and four cold-process
samples for exact Unicode and ranked filters. These are medians,
including native transport, on one small generated scope (Ryzen 5 4600H).

- Warm exact first page and terminal: SQLite 5.30 and 6.46 ms, FIDX
  0.20 and 0.33 ms. Median current working set was 8.67 and 4.20 MiB.
- Warm ranked filters: SQLite 6.10 and 7.53 ms, FIDX 0.50 and 0.81 ms.
  Median current working set was 8.82 and 4.59 MiB.
- Cold-process exact first page: SQLite 38.88 ms, FIDX 26.68 ms.
- The SQLite main file used 108 KiB of allocation. With the shared
  memory file and empty WAL it used 140 KiB. FIDX used 56 KiB.

The scan took 517.1 ms including process startup and exit. Export took
6.31 ms. FIDX import took 130.35 ms including process startup, pipe
transfer, output publication and exit. These results cover a scan
followed by immutable snapshot search. Large-scope regressions, live
reconciliation, interrupted refresh and migration remain separate gates.

On standard-user Windows, run
`py -B tasks/Test-FidxScannerParity.py <exact-v149-native.exe> <exact-v144-reflexcore.exe>`.
The harness verifies executable digests, uses owned fixture profiles,
retains the raw qualification receipt and removes generated files.

## Experimental FIDX v2 staged-file recovery

A standard-user Windows witness ran the exact v149 executable in an
owned directory. It captured the writer process handle and the staged
file's volume serial and 128-bit file ID before termination. The witness
kept an unknown stage, kept the live writer's stage, and kept a different
file placed at the witnessed name. After the exact owner exited, it used
the matching file handle to remove only the proved orphan. A separate
destination collision preserved the other writer's bytes. A new snapshot
reopened through the real reader and returned the independently expected
scope, generation, result ID and count. The owned fixture retired its
six recorded paths and 2,007,382 logical bytes.

Run `py -B tasks/Test-FidxStageRecovery.py <exact-v149-native.exe>`.
The fixture requires a live receipt and a supported local Windows file
identity. It establishes no general recovery for stages whose ownership
receipt was lost, directory-sweep cleanup or power-loss durability.
The production store does not use this experiment.

## Experimental FIDX v2 storage admission and publication

The Windows importer takes the smaller of caller-available space on the
target volume, the 512 MiB format cap and the requested logical-byte limit.
A named stage in the destination directory holds the single payload.
After sealing and syncing it, the writer publishes the held file by
same-volume rename with replacement disabled. The reader keeps its
existing full validation. Free-space sampling provides no reservation
against concurrent writers, quotas or allocation overhead.

A standard-user Windows fixture replayed the same 100,004 records through
three rotated exact v148 A/A and candidate runs. All nine snapshots were
byte-identical. The final snapshot measured 9,689,052 logical bytes and
9,691,136 allocated bytes. The sampler observed the stage in all candidate
runs. Its maximum observed allocation for stage or final was 9,691,136
bytes, with two to three sharing-related sample gaps per run. Maximum
observed coexistence with the frozen export and SQLite fixture was
35,774,464 allocated bytes. The process did not create an additional payload
copy. These samples do not set a bound on filesystem allocation overhead.

A CLI budget of 1 byte refused before staging. A limit one byte below the
exact output length refused during import and cleaned the stage. An owned
process killed before EOF left its final path absent and a 5,863,978-byte
stage. That exact file refused both serve and build, and the fixture owner
verified and removed it. Eight Rust tests also exercised an exact-fit budget,
injected disk-full and sync-path errors, and a late destination collision.
The provisional stage was removed after handled failures. A 100,004-row
reader cohort matched exact v148 and qualified v144 across 17 search cases.

Reproduce with the README command and
`--native-reference <exact-v148-native.exe> --import-only --rows 100000 --samples 3`.
The physical drive was left in ordinary operation. Real volume exhaustion,
crash durability after a successful rename and automatic stage recovery
remain unqualified. The working index was outside the experiment.

## Experimental FIDX v2 importer memory

The importer now writes the fixed sections directly at their final offsets
through bounded buffers on the same handle. It retains the packed keys in
chunks until the arena length is known. There is no auxiliary disk file.
The heap still scales with the packed-key bytes and bounded header and
extension data. The importer hashes the completed payload from the output
file and checks its length before writing the header. The reader and
whole-snapshot validation are unchanged.

On the same Windows 11 Ryzen 5 4600H, one frozen JSONL export of 1,000,004
generated rows was replayed into the exact v147 binary and the candidate.
Each of the three rotated trials ran v147 A, v147 A-repeat and the candidate.
All nine output files had the same SHA-256 and occupied 92.09 MiB. The
timing interval includes process startup, replay through stdin, persistence
and process exit. It excludes generating the export. Values below are medians
within each arm, in v147 A / v147 A-repeat / candidate order.

- Peak working set was 77.12 / 77.13 / 22.29 MiB.
- Win32 lifetime PeakPagefileUsage was 98.41 / 98.43 / 19.62 MiB.
- Maximum sampled private commit was 84.38 / 84.38 / 19.11 MiB. This is a
  sampled lower bound on the peak, independent of the lifetime counter.
- CPU time was 875 / 859 / 891 ms and all process page faults were
  26,649 / 26,640 / 5,894.
- Wall time was 2.96 / 3.53 / 3.55 seconds. The A/A variation and three
  samples per arm limit conclusions about elapsed time.

A separate controlled interruption observed an arena write before input
EOF and terminated the owned process. The candidate refused to open or
reuse the partial output, whose file identity and SHA-256 remained stable
until the fixture owner removed it. A 100,004-row comparison against exact
v147 and v144 passed all 17 search cases and matched the FIDX output bytes.
Five Rust tests include cross-buffer writes, truncated input, corruption and
the mapping ownership boundary.

Reproduce with the README harness command and add
`--native-reference <exact-v147-native.exe> --import-only --rows 1000000 --samples 3`.
Use `--ranked-only-measurement --rows 100000 --samples 3 --cold-samples 0`
in place of the import-only run for reader parity. The benchmark uses
owned synthetic scopes and an isolated profile. No installed path uses FIDX.

## Experimental FIDX v2 metadata access

The FIDX reader now fetches only the fields needed by active filters and the
chosen sort. Numeric ranking reads the selected value and the row ID. Path
ranking reads the folded directory and filename keys. The reader decodes full
rows for returned entries. Both serve modes keep the existing whole-file
digest and structural validation. The importer and on-disk format are unchanged.
The two FIDX builds produced byte-identical snapshots occupying 92.09 MiB.

The Windows 11 Ryzen 5 4600H comparison uses the exact v146 executable
(source 0104f2ca1998aea139dce2bd1a184e54c9037ca2), the candidate and the
qualified v144 SQLite reference. Each mode verifies 17 parity cases on
1,000,004 generated rows, including Unicode aliases, both null orders and
a ranked page at offset 4,500. Both modes refused stale generations and
preserved the generated sources. The six measured warm workloads use
21 rotated samples per arm. Cold process medians use seven samples with
normal OS file caching. Latencies cover native framing and exclude Studio.

With the original resident mapping, FIDX v146 to candidate warm p95
first-page and exact-terminal times in milliseconds were:

- Selective size rank (5,209 matches), 42.04/42.63 to 9.76/10.21.
- Broad size rank (250,002 matches), 58.62/59.18 to 18.84/19.50.
- Deep size rank (250,002 matches), 172.36/172.68 to 73.96/74.47.
- Modification range (11,238 matches), 41.92/42.37 to 7.64/8.01.
- Name order with a minimum size (1,003 matches), 2.63/40.49 to 1.19/8.40.

FIDX v146 A/A p95 first-page ranges were 43.05–44.38 ms for the selective
rank, 57.48–58.19 ms for the broad rank and 164.43–165.79 ms for the deep
rank. Broad-rank CPU p95 fell from 62.50 to 31.25 ms and deep-rank CPU p95
from 171.88 to 78.12 ms. These process CPU samples have 15.625 ms resolution.
On the broad rank, current working set stayed near 97 MiB (96.77 to 96.73)
and process-lifetime peak stayed near 97 MiB (96.80 to 96.82). Private commit
was 1.62 to 1.61 MiB and request page faults were 54 to 61. The deep rank
showed 96.76 to 96.41 MiB current and 98.52 to 98.24 MiB lifetime peak.

Cold exact median first-page latency was 133.99 to 135.45 ms, with 38.10 ms
for v144. Cold broad-rank median first page fell from 189.41 to 152.58 ms.
The candidate broad-rank warm first page is still slower than v144
(15.13 ms p95), and the deep page remains slower than v144 (36.11 ms p95).
Every FIDX ranked page computes the exact total within the ranking pass.

With the same experimental remap mode on both builds, the broad rank
improved from 58.99/59.46 to 19.27/19.82 ms at warm p95. Current working set
dropped from 96.73 to 54.38 MiB. Lifetime peak was 96.81 to 95.98 MiB
and private commit was 1.56 to 1.62 MiB. The deep page improved from
164.76/165.24 to 63.84/64.48 ms, and current working set fell from 96.75 to
54.41 MiB. The path-ranked query still needs both folded key sections and
had a current working set of 75.57 MiB. Cold broad-rank page latency fell
from 232.93 to 181.51 ms and median request all-fault counts fell from
48,430 to 37,568. Cold exact page latency was 154.22 to 152.97 ms, versus
39.33 ms for v144. Full validation still sets the process lifetime peak.

Reproduce with the experimental README harness command and add
`--native-reference <exact-v146-native.exe> --ranked-only-measurement`.
Use `--rows 1000000 --samples 21 --cold-samples 7` and set both
`--reference-mode` and `--candidate-mode` to the same mode,
`serve` or `serve-remap`. Raw measurements and negative controls are in the
local qualification receipts. No installed or production path uses FIDX.

## Experimental FIDX v2 name layout

The v2 experiment moves folded keys out of cold metadata into one packed
UTF-8 lane. A 32-bit end offset per implicit ordinal delimits a key and the
same ordinal locates its 52-byte metadata row. The key is stored once.
The reader still digests and validates the whole immutable file before any
query. A separate experimental mode remaps the verified file through the
same still-open deny-write handle. It changes residency, with the same
validation and lifetime peak. No production path uses either mode.

The three-way Windows control uses exact v144, exact FIDX v1 and v2 on the
same generated metadata stream, with rotated order, recorded A/A controls,
21 warm trials per primary workload and 7 cold process samples for measured
primary cases. There are 14 parity cases at each scale. These intervals
include the native request and output protocol and exclude Studio. Cold
processes leave the OS file cache in its normal state.

At 1M generated rows plus four controls, stable allocated size for SQLite,
FIDX v1 and FIDX v2 is 149.42, 95.90 and 92.09 MiB. The layout-only common
substring p95 first-page/terminal times are 7.31/137.32, 1.11/31.36 and
0.99/29.67 ms. For no matches the same timings are 133.78/245.37,
15.25/15.41 and 14.14/14.23 ms. The rare terminal p95 regressed from 27.99
to 31.07 ms between v1 and v2. For the broad ranked workload, first-page
p95 is 15.25, 56.17 and 59.17 ms and terminal p95 is 757.26, 56.97
and 59.49 ms. Both native loops compute the exact total within ranking.

Cold exact median first-page latency is 37.25, 136.79 and 134.41 ms.
Common-query p95 current working set is 9.44, 100.54 and 96.64 MiB.
The corresponding peak working sets are 18.15, 100.62 and 96.71 MiB
and private commit is 2.68, 1.64 and 1.53 MiB. Common CPU p95 is
140.625, 31.25 and 31.25 ms. Warm request page fault deltas (all faults)
have p95 2,298, 49 and 59. Cold exact median all-fault counts are 2,303,
25,706 and 24,727.

FIDX v1 and v2 fixture import took 10.30 and 11.07 seconds. This includes
reading the same SQLite export, pipe transport and publication, and excludes
filesystem enumeration. Lifetime importer working set rose from 57.74
to 77.11 MiB and its peak pagefile usage from 54.53 to 98.44 MiB.
The packed lane uses an additional buffered string section during import.
The sampled coexistence of v144, v1 and v2 artifacts reached 337.44 MiB.

A separate small exact-search witness with a pinned Windows file handle and
trusted manifest root validates scoped integrity behavior. It rejects
required-block corruption, cross-block order inversions, malformed offsets
or strings and stale scope/generation. It can return an unaffected result
when an unrelated block is corrupt and refuses that block when requested.
Whole-file validation rejects the same generation at open. Neither default
v2 nor the remap experiment adopts this deferred detection boundary.


The remap cohort repeats the 1M comparison without changing the snapshot
format or digest validation. On the common query v1 and v2 remap p95
current working sets were 100.53 and 25.90 MiB. Peak working sets were
100.61 and 96.00 MiB, and private commit was 1.63 and 1.55 MiB. Common
warm p95 first-page/terminal latency was 0.95/30.93 versus 1.03/29.69 ms.
Cold exact median first-page latency was 39.01 ms in SQLite, 139.13 ms
in v1 and 152.87 ms with remap. Common cold median fault counts were
4,634, 25,783 and 30,267. The broad ranked warm first-page p95 was
15.55, 56.32 and 58.96 ms. With remap its p95 current working set reached
96.73 MiB and cold median first-page latency reached 234.76 ms.
The compact layout and remap remain experimental. The cold startup, peak
and ranked first-page regressions block promotion.


## Experimental native File Intelligence snapshot

This isolated Windows experiment compares the exact deployed v144 runtime at
43bf8cc54213d72e087d8fbfe5078b4223d7747b with the stand-alone Rust package in
experiments/file-intelligence-native. There is no SQLite dependency in the
candidate executable. Its search session reopens a persisted read-only binary
snapshot. The comparison used an AMD Ryzen 5 4600H, Windows x64 build 26300,
and generated metadata for 100,000 and 1,000,000 entries plus four controls.
Each primary workload used 21 interleaved pairs after warmup. A/A controls
used seven pairs per arm. Cold-process measurements used seven pairs without
flushing the OS cache. These are native process boundaries, excluding WPF.

At one million entries, the following process-plus-protocol p95 values measure
time to first page and to the final exact total in milliseconds.

| Workload | v144 first | Native first | v144 terminal | Native terminal |
| --- | ---: | ---: | ---: | ---: |
| Exact name | 6.19 | 0.24 | 7.38 | 0.38 |
| Common substring | 7.87 | 1.02 | 136.48 | 31.68 |
| Rare substring | 6.90 | 1.12 | 138.16 | 26.66 |
| No matches | 131.24 | 13.98 | 250.10 | 14.06 |
| Narrow combined filter, size sort | 31.45 | 41.75 | 64.19 | 42.40 |
| Broad combined filter, size sort | 19.51 | 55.98 | 893.45 | 56.51 |
| Late page, name sort | 162.01 | 15.73 | 283.15 | 29.86 |

The ranked native branch counts during the ranking pass. Its post-preview
counter time cannot be compared directly to v144's separate exact-count
operation. For the common query, p95 child CPU time was 140.625 versus 31.25 ms.
Its p95 current working set was 9.46 versus 100.55 MiB, and lifetime peak
working set was 18.33 versus 100.63 MiB. Private commit was 3.70 versus
1.59 MiB. The mapped resident pages explain the difference between the
candidate's working set and private commit. They still use physical memory.

Cold-process median to first page was 36.80 versus 137.96 ms for an exact name
and 38.85 versus 136.51 ms for a common substring. The native process
checksums and validates the whole mapping on open and retains it for its
lifetime. v144 opens and validates its database for each framed request while
retaining the worker. At 100,000 entries, common first-page p95 was
7.77 versus 0.79 ms and current working set was 9.39 versus 14.25 MiB.

Allocated steady artifacts were 14.69 versus 9.63 MiB at 100,000, and 149.42
versus 95.90 MiB at one million, a 35.8% reduction at the larger scale. The
observed native artifact high water during import was 96.31 MiB, and it was
245.76 MiB with the reference file still present. SQLite fixture construction
peaked at 300.04 MiB allocated in the sampled main file and sidecars.
Construction and import are different pipelines. The native figure excludes
the original SQLite build. The samples do not bound SQLite sort scratch or
production migration storage.

All 14 shapes matched ordered rows, metadata and totals at both scales.
Controls included Unicode, aliases, NULLS LAST, late pages and directory
selection. The probe refused a stale generation, searched after the owned
SQLite files were displaced and verified the reference digest and source
witness after the run. The two Rust tests also covered interrupted import,
corrupt data, overwrite refusal and sharing of a live view. A separate bundled
v144 WAL fixture held a native preview reader through three native refresh
commits. The WAL reached 309,032 logical and 327,680 allocated bytes before
release. This fixture used 288 generated source files. Its observed high
water does not establish a resource cap.

The experiment stays behind its own command line. The working-set increase,
cold startup and ranked first-page regressions fail the deployment gate.
The next experiment isolates hot keys from full metadata and separately tests
chunk validation and reader retirement, using these raw samples as the control.


## File Intelligence selective exact counts

A paired Windows subprocess benchmark compared reused native search
sessions on the same generated index of approximately one million
entries. The query combined location, extension, size and creation date.
For 5,209 matches, native exact-count p95 fell from 677.57 to 27.91 ms
and the terminal response p95 fell from 698.28 to 47.90 ms. First-page
p95 was 18.65 and 17.74 ms. Per-query native CPU p95 was 687.50 and
46.88 ms. Each performance control used 21 samples after warmup and
rotated the arm order.

A broad path and a narrow size range remain on the existing planner.
For the broad-path rare-size control the native count p95 was
1.69 and 1.68 ms. For the narrow-path rare-size control it was 1.64
and 1.66 ms. The latter terminal p95 was 17.36 and 18.19 ms.
Both arms returned the same ordered pages and totals across all ten
cases, including Unicode ties and late pages. The one-shot CLI agreed.
These measurements used the earlier index layout and do not include
Studio debounce or rendering. The exact-name control is a functional
fallback check.

Use `py -B tasks/Measure-FileIntelligence-CountPlan.py <candidate-reflexcore.exe>
<prior-reflexcore.exe>` for the owned Windows benchmark and pass
`--rows 100000 --samples 11` for the smaller check. The benchmark writes
synthetic metadata to a private fixture index and retires the fixture when
finished. The optimization adds no database index and keeps the previous
search path for requests that cannot prove a selective candidate set.

## File Intelligence scope maintenance

A native Windows fixture compared two generated scopes of 100,000 rows
each, with a WAL reader holding the target's previous generation. One
release run took 3,498 ms before the change, 819 ms with the index
migration and removal, and 461 ms for removal after migration. Native CPU
time was 3,469, 797 and 422 ms respectively. Peak native working set was
19.7, 26.5 and 19.8 MiB. The two remaining scope reads and the previous
binary returned identical metadata. A separate interrupted operation
preserved both scopes and the pre-migration key layout.

The existing database used 28.56 MiB allocated before and after the
operation. With the reader held, the total logical size of the main file
and sidecars was 42.11 MiB for the old removal, 47.89 MiB for migration
and removal, and 42.39 MiB for the new removal after migration. The WAL
and shared memory files retired once the reader closed. Unused pages in
the database remain reusable.

The bundled SQLite index breakdown on 100,000 generated rows removed
1,409,024 live bytes by trimming redundant ordering keys and added
1,073,152 bytes for parent lookup. Twenty ordered query and count cases
matched. This live-page comparison does not imply immediate file shrinkage.
Insertion cost and WAL growth remain separate measurement boundaries.

Reproduce the Windows ownership and interruption checks with
`py -B tasks/Test-FileIntelligence-Scope.py <candidate-reflexcore.exe>`.
Pass a qualified prior executable as `--baseline` and select
`--rows 100000` for the larger generated fixture.

## File Intelligence persistent search transport

On the Ryzen 5 4600H Windows development host, the existing one-shot CLI,
a new-session request and a reused-session request were compared on the
same one-million-entry synthetic index. Each workload used 21 samples per
mode after a warmup. The benchmark rotated execution order, verified ordered
rows and exact totals, and held the OS cache condition comparable. A cold
session means a new process. The one-shot terminal measurement includes
process exit. Neither measurement includes Studio debounce or rendering.

First-page p50/p95 in milliseconds, in one-shot / new / reused order:

- Exact name: 38.06/40.21, 38.14/43.23, 5.38/6.11.
- Common substring: 39.89/47.89, 40.01/52.85, 6.27/8.35.
- No matches: 168.35/184.26, 167.40/182.05, 134.14/144.64.
- Combined path, type, size and date filters: 52.02/58.90, 50.46/56.20,
  17.27/18.61.

Terminal p95 changed from 46.12 to 7.22 ms for exact name, 212.77 to
150.53 ms for the common substring, 317.28 to 273.26 ms for zero matches
and 905.32 to 865.11 ms for the combined filters. This keeps the same query
plans and exact count computation. Exact-name native page p95 was
0.25 ms for one-shot and 0.29 ms for reuse. The larger differences are
outside the SQLite page computation.

For the common substring, CPU time p95 for the native process changed
from 203 to 156 ms per request. Lifetime peak working-set p95 increased
from 17.69 to 18.29 MiB. The native process handle includes all of its
threads. These measurements exclude Studio and the verifier. On the small
idle fixture, the worker retired within 30.03 seconds with no detectable
CPU-time increase. The generated index allocated 147.50 MiB, and the sum
of logical database and sidecar sizes peaked at 296.16 MiB. The owned
test store was removed after the run.

The [Windows session verifier](../tasks/Test-FileIntelligence-SearchSession.py)
checks frame limits, same-process reuse, a concurrent generation change,
cancellation with filled pipes, bounded terminal output, process loss
and inactivity. The optional `--baseline <verified-executable> --scale
1000000` run compares all three transport modes. The measurements do
not increase the real enumeration limit or qualify whole-PC search.

## File Intelligence synthetic search plans

The early-page Windows runner uses the same metadata store for both arms,
compares the ordered rows and exact count, and measures native page time,
time from process start to the preview frame, native count time, and time to
the terminal response separately. Windows Studio records grid readiness after
layout separately from these transport timings. Grid readiness does not
measure desktop presentation.

An initial one-million-row run on the Windows development host used 21
samples per case and an exact v136 baseline. For the common substring,
process p95 went from 171.28 ms for the complete synchronous result to
39.66 ms for the first frame and 172.24 ms for the complete result.
For a no-match query, first-frame p95 was 171.34 ms and completion p95
was 288.72 ms. An empty page still has to examine the candidates.
These preliminary results predate the final cancellation cleanup correction.
The benchmark uses synthetic metadata and leaves the enumeration limit in place.

Reproduce the Windows ownership, generation and cancellation checks using
`py -B tasks/Test-FileIntelligence-Preview.py <candidate-reflexcore.exe>`.
Use an exact `--baseline` binary and an explicit `--scale` for the
optional synthetic benchmark. The owned Windows fixture holds the first
frame behind an anonymous pipe while a writer advances the saved generation,
then verifies that both of the reader's responses use its original snapshot.

The separate native combined-filter candidate uses the same Windows x64
host with a Ryzen 5 4600H, serialized metadata in 61 directories, and 21
warm query cases per size after one discarded warmup. Each sample starts
the native executable. Engine timing covers exact count plus the first
30 ordered rows. Process timing also includes startup and transport.

At one million rows (4,099 matches), engine p50/p95 improved from
293.335/322.142 ms to 17.988/31.688 ms. Process p50/p95 improved from
340.307/368.207 ms to 71.247/134.484 ms. At 3.6 million rows (14,755
matches), engine p50/p95 improved from 1,082.415/1,162.407 ms to
43.159/82.603 ms and process p50/p95 from 1,134.868/1,219.435 ms to
90.869/161.563 ms. The full-root path control with 900,000 matches at
3.6 million rows improved engine p95 from 1,521.205 to 75.783 ms.

Exact-name engine p95 measured 0.315/0.282 ms at one million and
0.339/0.354 ms at 3.6 million. At one million the no-match, rare and
common substring p95 values measured 261.721, 145.313 and 139.272 ms
after the change. The new query plan only applies to the combined filter.
Serialized database allocation grew from 128.46 to 145.89 MiB at one
million and from 463.48 to 525.73 MiB at 3.6 million. Seeding took
7.98/10.02 s and 30.49/36.11 s respectively on baseline/candidate.
Both fixtures verified exact counts and cleaned their temporary stores.
This procedure measures synthetic row queries. Source enumeration,
Studio rendering, first-page-only latency and WAL high-water usage are
separate boundaries. The enumeration limit still applies.

The v132 [native benchmark](../tasks/Test-FileIntelligence.py) recorded engine
p95 of 0.391 ms for exact names, 179.914 ms for rare substrings, 205.643 ms for
common substrings, 380.307 ms for no match, and 528.069 ms for combined filters
at one million entries. The exact-name process-plus-page p95 was 65.726 ms.

An isolated prototype compared the v132 SQL with directory-first filtering
using a new `(scope,parent,extension)` index and with a bounded FTS5 candidate
probe. It loaded synthetic metadata into the v132 schema and kept one warm
CPython SQLite 3.45.3 connection. The Windows 11 host used a Ryzen 5 4600H with
7.37 GiB RAM. Every variant checked exact expected counts and identical ordered
first pages of up to 30 rows. The timing boundary excludes process startup,
filesystem enumeration, Studio debounce and rendering. The native search
queries and the scope limit remain unchanged.

| Rows | Query and candidate | Matches | Count and page p95 before and after | Page alone p95 before and after |
| ---: | --- | ---: | ---: | ---: |
| 1,000,000 | Extension and path, directory-first | 4,099 | 273.258 → 14.652 ms | 12.889 → 14.487 ms |
| 3,600,000 | Extension and path, directory-first | 14,755 | 1053.490 → 44.861 ms | 64.413 → 50.504 ms |
| 1,000,000 | No match, bounded FTS5 candidate probe | 0 | 255.256 → 0.346 ms | 137.616 → 0.260 ms |
| 3,600,000 | No match, bounded FTS5 candidate probe | 0 | 928.570 → 0.552 ms | 504.051 → 0.352 ms |
| 1,000,000 | Rare substring, bounded FTS5 candidate probe | 1,989 | 134.277 → 95.247 ms | 0.103 → 59.629 ms |
| 3,600,000 | Rare substring, bounded FTS5 candidate probe | 7,158 | 504.299 → 351.004 ms | 0.129 → 222.720 ms |

The one-million-row run used 21 samples and the 3.6-million-row run used 11.
The rare synthetic names sort first and favor the baseline page-only path.
In a 100,000-row pilot unconditional FTS5 regressed the common substring
from 9.611 to 66.190 ms for count and page. With a bounded probe the
one-million-row common substring still increased from 138.791 to 179.323 ms.
Short queries retained the baseline predicate, and exact-name equality used
the existing index. The prototype matched 27 Unicode and literal search cases
and verified scope isolation and posting updates and deletions.

At 3.6 million rows, the composite index added 52.53 MiB and built in 4.107 s.
The trigram table added another 111.17 MiB and built in 14.583 s. The largest
observed database and SQLite sidecar footprint was 728.52 MiB. The synthetic
databases were removed after the trials. These results support testing the
smaller composite in native search and measuring page delivery before exact
count. Native writes, pagination, large live scopes and installed response
time require separate evidence.

## Owned CS 1.6 v2 acquisition without build overlap

A second prospective run kept the 24-start plan and the same withheld
12-start panel. It used the installed deterministic baseline
`b819f349b083b0f41366b7fc41f73e8560535100` and the disposable fixture
compiled from `b8489aae2ad2fc2c7393f648c82e562283d1e8f1`. Its module SHA-256
was `f3495da8c7eeb353dbf622c1a3c44ab0b5a930f33a0853aebe3e00cd53061464`.

All 24 starts reached a terminal marker in 331.06 s including setup and
teardown. Independent readback retained 25 approaches and selected 19
first outcomes. Across all rows there were nine arrivals, ten elapsed
horizons, six interruptions, and one corroborated engagement. The
eligible rows contained nine arrivals, zero corroborated engagements,
zero stall, and zero damage received. The engine independently logged
two plants across the run. The available alternatives had the same
effective model inputs for 16 of the 19 eligible decisions.

Available-memory and commit-headroom minima from the hard-floor sampler
were 2,472 MiB and 7,099 MiB. The owned server peaked at 125.10 MiB working
set and 115.14 MiB private memory and used 10.81 CPU s. The separate
resource-attribution series recorded five preflight, seven copy, one Pawn
compile, 59 live server and one cleanup sample. Live samples found zero
Rust compiler, observer, vision capture, or Ollama runner processes.
The pre-existing idle Ollama daemon held no loaded model. The same
series logged 2,915 MiB of available memory after teardown. A Rust build
run after gameplay used approximately 390 to 444 MiB private memory in
two snapshots. Past overlap is a plausible contributor to the historical
stop. The historical telemetry is insufficient to attribute that stop.

## Owned CS 1.6 v2 acquisition on repaired routes

The prospective fresh acquisition used installed controller baseline
`b819f349b083b0f41366b7fc41f73e8560535100`, owned Dust II, and the pinned
YaPB opponent. The isolated fixture was compiled from
`d055039c5059586b9f4826cc83d0c753309b7896`.
The engine reached six of 24 scheduled starts and terminated five. Six
approaches were read back, three with eligible first-decision witnesses.
Three horizons ended and three attempts were interrupted (two goal
changes and one replan). There were two engine-attributed actor damage
events across the run, zero independently corroborated useful approach
engagements, zero approach arrivals, and zero plants.

The run stopped after 117.35 s including setup and teardown. Sampled host
available RAM reached 1,347 MiB, 189 MiB below the 1,536 MiB floor. The
server used 3.656 s of sampled CPU time and reached 114.82 MiB of sampled
private memory. The campaign stopped before training eligibility. It used
zero fit admissions, zero fitted updates and zero evaluation starts. All
12 withheld starts remain unused. This is a partial acquisition result.

## Owned CS 1.6 first-play follow-up

The Windows candidate's detached ReflexVision window continued reporting fresh detections while Studio was minimized. Four measured capture ceilings, positive person-box evidence and limits are in [ReflexVision](REFLEXVISION.md). The paired site A camera diagnostic and six-trial ready-rifle comparison are in [Local teammate](CS16-PLAYABLE-TEAMMATE.md). The separate 24-start acquisition pilot retained 34 attempts with one independently useful contact and 28 interruptions. Its evidence and resource spending are in [Approach learning](CS16-LEARNING.md). The scorer and the held-out comparison were outside the acquisition run.

## Native UIA execution sessions

Run `cargo build --release --locked` and then
`tools/Measure-NativeSession.ps1 -AllowVisibleUI` on an unlocked Windows
desktop. The harness runs the same executable in A/B/B/A blocks. A uses
one UIA process per action. B reuses one isolated UIA process per owned
Flow. Each block excludes one verified warmup. A four-action run uses the
historical Goal, writes the fixture input, checks it, invokes Apply and
checks the output independently. A single action reads the initially empty
input. The 20- and 100-action fixtures append independent UIA output reads
to the four-action Flow. This characterizes reuse on a stable target.

The phase breakdown uses monotonic Windows QPC microseconds. Parent request
preparation and window resolution precede dispatch. Spawn time measures
the process creation call; spawn-to-worker-entry includes it and the child
loader. Do not add these overlapping values. The child measures COM entry,
UIA instance construction, element discovery, operation and readback.
Operation includes capability queries and dispatch. Readback includes result
construction after the provider call. Response writing covers serialization
and publication. Parent validation includes reading the disposable response
file; for sessions, the I/O thread decodes the bounded frame before waking the
parent. The child publication stamp splits response handling from exit or
acknowledgement. Session shutdown is recorded once per Flow. Root and child
CPU are cumulative Windows process counters and may have coarse resolution.
Aggregate private memory sums adjacent samples of the live parent and worker.
These samples exclude the PowerShell fixture, the benchmark harness and
Studio. They can miss short-lived memory peaks.

Latency percentiles use nearest rank. The denominator for verified runs
includes all measured attempts; timing and phase aggregates include only verified attempts.
The comparison refuses repeated run IDs or iteration numbers, mixed worker modes within one
session, or inconsistent outcomes between session summaries, history and per-run receipts.
Local session IDs identify the run records
in Measurement Lab. Compare selected sessions again with
`tools/Compare-NativeSession.ps1 -Sessions $ids`. Compare inputs and the
binary hash before combining runs. Per-action percentiles pool completed
actions. Zero model calls follow from the native execution path. Each run
starts a fresh parent and fixture. System caches and desktop load are uncontrolled.

## UIA worker exit notification

On the reference Windows laptop (Ryzen 5 4600H, 8 GB), compare the parent
sleep loop at `c101774` (A) with waiting on the child's process handle (B).
Use the same interactive desktop and fixture. Build with
`cargo build --locked --release` at each revision and run
`tools/Run-ReflexBenchmark.ps1 -Runs 5 -Warmups 1 -AllowVisibleUI` in
A/B/B/A order. Each attempt starts a fresh fixture and four disposable
workers. Each session excludes one warmup. OS caches were uncontrolled.

| Session | Build | Verified | Total p50 / p95 (ms) |
| --- | --- | --- | --- |
| 48e737a532994670 | A | 5/5 | 1092.18 / 1093.06 |
| b078bc8432504af7 | B | 5/5 | 1039.63 / 1107.71 |
| 08d807fc10044fe7 | B | 5/5 | 1041.72 / 1063.02 |
| 3c1559df5ef74b19 | A | 5/5 | 1107.81 / 1130.63 |

Across ten measured runs per build, nearest-rank total p50/p95 went from
1092.18/1130.63 ms to 1040.01/1107.71 ms. Flow p50 went from 516 to
480 ms. Median fixture readiness was 466 ms for both builds. Maximum sampled
root-process private memory was 1.42 MiB for both. All 20 measured runs
verified the expected output; the deterministic route made zero model
calls. With ten samples p95 is the slowest observation. The first candidate
session had a higher maximum than the first baseline session. These results
cover one workflow and do not establish general tail latency or child memory.

Fixture SHA-256: `7A4BEB5A153067E6CC69C5B4503E60BA0F647433AC224CC6930F3B989557F36A`.
Binary SHA-256 A: `39FF7980FA818A970AFB41A4F07B5DD5AEAE63A3205207C99F664DCBD7D29545`.
Binary SHA-256 B: `12E08AA9B4833065ADE80854775392E39B20EA0DDC5C1E87A95318582A4189E8`.

## Fixture readiness breakdown

Windows 11 Pro, Ryzen 5 4600H, 8 GB installed. The same CPU-only fixture and
verification gate were used throughout. Each session had one warmup, five
measured launches, five verified results and zero model calls. Nearest-rank
p95 is the maximum at this sample size.

| Session | Total p50 / p95 ms | Mean ms | Flow p50 ms |
| --- | --- | --- | --- |
| Baseline at `3e48482` (`cff323b9736b4483`) | 1154.68 / 1248.64 | 1168.73 | 519 |
| 50 ms readiness polling trial (`95e5615d5f934666`) | 1195.02 / 1742.02 | 1360.19 | 598 |
| Typed lookup and readiness timing (`ced43fd6e29c4e6f`) | 1084.51 / 1091.39 | 1076.60 | 498 |

Final fixture readiness p50/p95 was 465.48/466.47 ms and sampled root Rust
peak private memory was 1.42 MiB. Readiness includes launch and polling.
Baseline readiness is unavailable. The 50 ms trial showed no end-to-end
gain and the 150 ms interval was restored. The final median was 70.17 ms
lower than the baseline in these sequential sessions. Uncontrolled desktop
load and sample size prevent attributing the difference to typed lookup.
Run the same build and interactive benchmark commands shown below at each
revision. Inspect Fixture ready in Studio Diagnostics under Evidence / decisions.

## UIA adapter timing on the reference laptop

Windows, Ryzen 5 4600H, 8 GB installed. The owned four-action Windows Forms
Goal ran on CPU with zero model calls. Each series had one excluded warmup
and five measured launches, each with a fresh fixture and fresh UIA workers.
Percentiles use nearest rank. With five samples p95 is the maximum. Cold OS
cache and GPU usage were not measured. All 15 measured goals verified.

| Build | Session | Total p50 / p95 ms | Mean ms | Flow p50 ms | Sampled root peak private MiB |
| --- | --- | --- | --- | --- | --- |
| Existing release binary | 5f3e00cbccd54430 | 1056.59 / 1083.83 | 1061.48 | 495 | 1.42 |
| Experimental process-handle wait | ee316a0ccf3d4e9e | 1128.06 / 1305.80 | 1176.14 | 542 | 1.41 |
| Shipped instrumentation | e20dd0e878f24daa | 1109.44 / 1144.25 | 1106.96 | 518 | 1.41 |

The baseline binary's Rust sources match the feature branch base. All sessions
used fixture SHA-256 `7A4BEB5A153067E6CC69C5B4503E60BA0F647433AC224CC6930F3B989557F36A`.
Sessions ran sequentially on an interactive desktop. Load and filesystem cache
were uncontrolled. The measured median increased by 52.85 ms. These data
cannot attribute that difference to timing instrumentation. Replacing the
25 ms worker poll with a timed process-handle wait showed no end-to-end gain
in this trial and was dropped. Roughly half of the median task time is outside
Flow. That interval also includes planning and PowerShell fixture startup.

Reproduce at each revision with `cargo build --release --locked` then
`powershell -ExecutionPolicy Bypass -File tools/Run-ReflexBenchmark.ps1 -Runs 5 -Warmups 1 -AllowVisibleUI`.
In Studio, open Diagnostics, select a run and open Evidence / decisions.
Each run keeps its binary hash, fixture hash and action results locally.
Adapter round trips include retries and worker overhead. They are part of
step elapsed time. The peak memory column covers sampled root Rust memory only.

The UIA Goal benchmark passes a unique run ID to each owned subprocess. It accepts the run-scoped report only when its schema and ID match and the subprocess succeeds. The latest Flow snapshot stays available for local diagnostics. Run `tools/Run-ReflexBenchmark.ps1 -SelfTest` to check the fixture and rejection of unrelated or truncated reports.

## Supervised task stop and receipts

Windows synthetic comparison with eight runs per revision, using the same queued PowerShell worker and the same legacy stop-all command. The worker polls a cancellation marker and acknowledges it before returning. The harness measures the command handler on the WinForms thread and polls for the terminal queue entry every 20 ms.

| Revision | Terminal p50 / p95 | Handler p95 | Cooperative acknowledgements |
| --- | ---: | ---: | ---: |
| 3ec8e09 | 206.41 / 1158.29 ms | 1154.50 ms | 0/8 |
| Correlated receipts and cooperative stop | 160.88 / 342.79 ms | 30.00 ms | 8/8 |

The harness observed a WinForms timer tick before the terminal entry in all eight runs per revision. This measures progress in a controlled UI event loop. Handler latency separately measures where the baseline could block that loop. Candidate poll p95 was 69.69 ms. These measurements are synthetic and do not estimate cancellation latency for real UIA providers or model unloads. Reproduce with `tasks/Measure-TaskStop.ps1 -Runs 8`, passing the baseline checkout to `-SourceRoot` for the comparison.

## CS 1.6 automatic plant routing

### Fresh-round and recovery validation

The earlier Inferno failure reproduced on the isolated server: one movement command was followed by `PoseDiscontinuity` and no plant. The controller now waits for a changed, live round generation and pairs it with the exact observation tick. Automatic steering and path simplification use stricter geometry checks. The engine's confirmed plant-zone flag can complete navigation early when the pose is valid. This fixed the Aztec case in which the player had entered the valid zone while the next planned waypoint still appeared unreachable.

The test uses a stationary CT fixture on loopback. `Test-CS16AutoRoute.ps1` additionally checks the fresh GoldSrc log for a plant by the same owned actor. `de_train` was selected before tuning the candidate and was held out from route/steering tuning. Count match wins separately. The four controller runs below use one observed spawn per map and do not establish arbitrary-map or arbitrary-spawn reliability.

| Map | Engine-confirmed zone and independently verified plant | Total wall time | Recovery attempts | Spawn to plant from game log |
| --- | --- | ---: | ---: | ---: |
| de_inferno | Yes | 46.84 s | 0 | 44 s |
| de_train (held out) | Yes | 39.75 s | 1 | 38 s |
| de_dust2 | Yes | 42.80 s | 1 | 41 s |
| de_aztec | Yes | 48.81 s | 1 | 46 s |

A separate Studio-panel run with Record replay enabled verified the Train plant again (40.2 s, one recovery) and saved a 389,117-byte HLTV demo. The plant was independently verified for the actual actor ID in the GoldSrc log.

The earlier Dust II and Aztec totals below were shorter. The candidate uses smaller steering corrections and preserves more waypoints in narrow areas. These are single-run comparisons and do not isolate the cost of each change.

Tested on the owned localhost GoldSrc server with a stationary CT fixture. These trials start from the actual actor spawn and use auto-discovered bombsites. The pass criterion is a fresh C4-plant acknowledgement from the engine.

| Map | Verified C4 | Navigation | Total | Movement commands |
| --- | --- | ---: | ---: | ---: |
| de_dust2 | Yes | 28.55 s | 36.63 s | 258 |
| de_aztec | Yes | 31.00 s | 39.96 s | 269 |
| de_inferno | Initial route and same-site recovery stalled | 26.98 s | 33.62 s | 172 |
| de_inferno (alternate-site build) | Stopped after a pose discontinuity | 0.04 s | 6.63 s | 1 |

The static walker found routes from a representative spawn on Dust II (24 waypoints), Inferno (25), Aztec (25) and Nuke (24). It refused Office because the map has no brush bombsite. A successful static search does not verify an executable path. The full-match win benchmark remains the separate de_reflex_lab baseline.

Across the real local map trials, 450 of 459 forward pulses produced plausible acknowledged movement. Acknowledgement latency was 110 ms p50 and 114 ms p95. Readback failures and discontinuities do not count as successful movement.

## Local learning experiment

Windows release build on AMD Ryzen 5 4600H. Training seed 701242, final evaluation seeds 710352 and 710362, 256 independent cases per fixture, common cases across policies. Ground uses an approximately linear pulse response. Arena uses a nonlinear response and a different delay effect. The source-only policy enters Arena with an unchanged Ground checkpoint and no Arena training. Inputs are normalized distance, measured progress and delay, with no map coordinates.

| Fixture and selector | Success | Failed | Overshoots | Mean simulated duration | Mean CPU decision |
| --- | ---: | ---: | ---: | ---: | ---: |
| Ground fixed | 244/256 | 12 | 125 | 608.9 ms | 36 ns |
| Ground untrained MLP | 206/256 | 50 | 0 | 922.7 ms | 122 ns |
| Ground adaptive, model-free | 256/256 | 0 | 0 | 528.4 ms | 39 ns |
| Ground trained with replay | 256/256 | 0 | 0 | 531.8 ms | 170 ns |
| Arena fixed | 242/256 | 14 | 0 | 677.2 ms | 38 ns |
| Arena untrained MLP | 166/256 | 90 | 0 | 1053.7 ms | 120 ns |
| Arena model trained only on Ground | 256/256 | 0 | 0 | 530.6 ms | 157 ns |
| Arena adaptive, model-free | 256/256 | 0 | 0 | 530.6 ms | 38 ns |
| Arena trained with replay | 256/256 | 0 | 0 | 533.2 ms | 164 ns |

Durations include simulated settle time and a probe where used. CPU decision times are approximate microbenchmark averages and include timer overhead. The adaptive and neural paths have the same measured-gain safety limit. The overshoot counter counts crossing the target outside tolerance. The trained checkpoint passes the lab gate against fixed pulses and changes the outcomes of the untrained network. It does not outperform the simple adaptive rule across both fixtures.

The two training phases took 3.177 ms and 3.712 ms, measured on the CPU path in a standalone process with a 7,143,424-byte peak working set (6.81 MiB). No GPU calls were made. This is not a system VRAM measurement. The checkpoint contains 87 parameters and takes 1,036 bytes serialized. Baseline weights SHA-256 `46da14fd42f372210bd6f354e750fb0f4dbdb700243e9f152be557a5f8243093`. Candidate SHA-256 `ab902e569d79bfcc384ad11d5c75dffa57a668dadd0d213d6ffba80bbeb26497`. Real-game and Windows task performance are outside this transfer benchmark.

Run `target/release/reflexcore.exe learning experiment` from the project root. See [mode configuration and checkpoint validation](LOCAL-SKILL-LEARNING.md).

### CS 1.6 regression baseline

The isolated `de_reflex_lab` match in the `2a61c29` implementation was independently rechecked from the GoldSrc console log using `cs16 benchmark <round.log> --player 2 --require-plant-kill-win`. The carrier planted at 13 seconds and defeated the owned CT with the Glock at 15 seconds. The team win and round closure were observed at 15 seconds. One verified round with second-resolution timestamps is a regression reference, not a success-rate estimate. The route runner follows a map-specific waypoint file, observes live pose and plant flags, and uses engine visibility for the match reaction. Studio gates this match preset to `de_reflex_lab`. The offline plant drill can take a compatible route for another map, but rejects a map mismatch.

Private artifacts under `data/private/cs16-baseline-v1` retain the route, map, anonymized one-round evidence, JSON metrics and demo. Map SHA-256 `6f125d6509ffc60d635a804abe64275b11a90e950abf66f51f591e3c86285163`. Demo SHA-256 `19f1cfe2218a50156365c6fb26fe1fc93eae1583296f104c92fbdb20037f2651`. Route SHA-256 `5cf4bd76b80327f1c30e38b59ec4ec4af0991be6430898ff834acace66e139a1`.


## ReflexVision capture maintenance

Windows visible fixture, 100 measured frames per run with eight warmups. Two pairs per capture mode, interleaved baseline `b19e4a8` and candidate. Each direct run reported 100 frames with tracks. Each CPU-scale run reported 85. Frame p95 includes capture, detection, tracking and painting.

| Path | p95 before, ms | p95 after, ms | CPU % of one logical core before → after |
| --- | --- | --- | --- |
| Direct | 14.57, 11.18 | 14.43, 19.60 | 18.44 → 18.16, 19.99 → 21.24 |
| CPU scale | 15.07, 13.82 | 15.21, 12.95 | 18.65 → 17.87, 21.73 → 19.90 |

The full pipeline did not show a consistent latency improvement. The isolated CPU resampling loop, scaling 800×600 to 480×360 after 40 warmups with 50 batches of 20 calls, changed p50 from 0.8399 ms to 0.1469 ms and p95 from 0.8979 ms to 0.1656 ms. The sampled-pixel checksum was identical. The microbenchmark used the same C# compiler switches on both versions and excludes capture, painting and target eligibility. Live CS 1.6 gameplay was outside this comparison.

## ReflexVision v0.1

The measurement host ran Windows 11 with a Ryzen 5 4600H, 8 GB of RAM and a GeForce GTX 1650 Ti with 4 GB of VRAM. Both paths used the classical detector and the same 480-pixel output width. Eight warmup frames preceded each measurement. The full-copy path used GDI for the copy and CPU code for scale. The direct path used a single scaled GDI blit to the detector buffer. The path name makes no claim about the display driver's hardware acceleration.

| Scene and path | Frames | FPS | Capture-to-paint p50 / p95 | CPU % of one logical core | Process peak |
|---|---:|---:|---:|---:|---:|
| Moving WinForms fixture, scaled GDI | 100 | 15.92 | 9.38 / 10.94 ms | 17.16% | 98.19 MiB |
| Moving WinForms fixture, copy + CPU scale | 100 | 15.90 | 10.09 / 11.56 ms | 21.36% | 99.78 MiB |
| Windowed local Dust II, scaled GDI | 120 | 15.52 | 29.97 / 38.89 ms | 23.85% | 105.68 MiB |
| Windowed local Dust II, copy + CPU scale | 120 | 15.90 | 28.60 / 36.54 ms | 22.77% | 108.96 MiB |

The fixed benchmark cadence caps throughput. Working set includes the PowerShell host. During the CPU-scale game run, three device-wide NVML readings showed 587–623 MiB of 4096 MiB allocated and 11–14% GPU activity, including CS 1.6 and the desktop. A nearby reading outside the trials was 599 MiB and 8%. Neither series isolates the preview's VRAM use. Both paths used CPU inference. In the game run Rust accepted four confirmed HUD boxes in a live 480×360 observation. The independent stop signal closed the live preview and Rust rejected the stopped observation.

### Offline GoldSrc Plant Drill

Three fresh server launches on the original de_reflex_lab map produced three verified plants. Navigation took 8.546–8.580 s, planting 4.154–4.162 s and total wall time 14.764–14.796 s including setup. Each attempt sent 78 move and 36 plant pulses. The fresh GameDLL logs independently reported 13 seconds from spawn with C4 to plant at one-second resolution. The opponent was stationary. A fourth run cancelled during navigation after five move pulses and exited 208 ms after the stop request, with no attack pulses and the mailbox lock released.

## 0.7.1-alpha.2 · Desktop queue and focus

Windows 11, same 8 GiB / 4 GiB GPU host. The native Notepad fixture verified 20/20 files, with 20 memory hits, zero model calls and p50/p95 of 746/766 ms. Timing starts inside the supervisor. It excludes time waiting in the queue. The previous series measured 752/890 ms. These small series establish correct reuse on this host.

Submitting a manifest via the earlier Studio PowerShell child took p50/p95 of 416.13/739.00 ms. In-process submission took 1.75/2.96 ms. Each route produced 20/20 valid manifests in alternating order after one excluded warmup, on a temporary local directory. Run tasks/Measure-Queue.ps1 to reproduce. This measures creating a pending entry. Tray polling, worker launch, UI execution, rendering and cloud-folder synchronization are outside the interval.

In one early mixed queue trial the second Notepad task failed to finish successfully. The test did not capture the failing stage. Four subsequent full mixed runs completed both real Notepad files and the intervening Rust UIA goal, followed by another passing release check. Each successful pair used two separate workers and zero model calls. The targeted cancellation test stopped during real local 2B inference. Its file remained empty. Two runs observed 320 ms and 143 ms from the cancellation request to the terminal receipt, including client and model cleanup.

On the earlier 4B route one run rejected the editor. An instrumented repeat observed the owned editor before inference and a different foreground afterward. Preloading the cold model before launching the editor gave three successful disk readbacks in 37.77, 31.33 and 31.37 s. The final build repeated the test in 32.10 s. All four returned an editor-positive model answer with a conflicting application label. Windows ownership checks and exact file contents supported the successes. The observed focus change has no confirmed external cause. These runs do not measure general desktop vision accuracy.

The queue checks cover fresh approval, old claims, cancellation while another worker runs, process exclusion, nonzero exits, stop-all and bounded history. Studio smoke also clicks all three submit actions, selects a real row and verifies its approval and cancellation markers in an isolated store.

The alpha.1 baseline VisionLoop SHA-256 was `8dda8e5bd561ca158f2efb0bb32faa6b2ad76185a85f7d7253bd977f119547b5`. The alpha.2 VisionLoop SHA-256 is `ac04fb35fcee73945869b7cbd646a7f15bcca4646338c0c35c609c70a31d505e`. The baseline and candidate Control Center hashes are `63fe915fcdab5ea8b693a9b5222613e49fc43790c2a7a1bfde6b8e1764f59432` and `90b20941cca94bb9fe2f9e09c5b116c92684d8ca1c9b46e1ce64250a1e3614ac`. The queue implementation hash is `56d55ef1af2f18462c804589d7f554c505b65cb13275cb3190c1e0a6032f2b29`.

## 0.7.1-alpha.1 · Baseline and native routes

Local interactive Windows 11 host in the 8 GiB RAM / 4 GiB GPU class. Measurements use the installed Preview3 FIX4 source as baseline and a separately built candidate. Tests use synthetic data. This is an experimental release.

| Workload | Baseline | Candidate |
|---|---|---|
| Real Notepad, fixed ASCII task | 0/1 disk verification, exit after 38.6 s including PowerShell startup. UIA found an editor. VLM reported other / editable. | 20/20 disk verification in Auto, alternating ASCII and Unicode. 0 model requests. Warm skill, p50 752 ms, p95 890 ms. |
| Native Unicode fallback | Packet-input experiment failed the editor readback before Save on modern Notepad. | 1/1 forced native editor write verified from disk, including a supplementary-plane character. |
| WinForms Goal Agent, four UIA steps, 1 warmup + 3 measured | 3/3, p50 1,501 ms, p95 1,890 ms | 3/3, p50 1,108 ms, p95 1,277 ms |
| Plan a 2,048-edge chain, 20 paired process launches after two warmups | p50 42.0 ms, p95 58.2 ms | Identical plans, p50 32.4 ms, p95 55.1 ms |
| Release executable | 1,045,504 bytes | 2,788,352 bytes including bundled SQLite |
| Rust tests | 71 passed | 72 passed |

Notepad timings start inside the supervisor and include opening the document, verification and test-tab cleanup. The test runner reuses the PowerShell host across trials. The failed baseline supports a correctness comparison only. The early packet-input experiment narrowed the error to the text-entry stage. Its precise Windows-internal cause is undetermined. There is no successful baseline Notepad latency to use for a speedup claim.

The 2B Visual route also completed one real Notepad run and read back the file (one model request, 20.4 s). The 4B Visual run stopped when the foreground editor could not be revalidated after inference. No subsequent input was authorized for that run. The automated native route supplies the repeatable result.

The final WPF Studio displayed six hosted operator pages and the 45-theme appearance page. The prior WinForms Control Center also displayed all six actual pages and exposed the new Notepad task control. Citadel passed seven JavaScript suites and four syntax checks. The release executable served 30 synthetic JSONL IPC samples at p50 0.409 ms and p95 0.670 ms. IPC timing excludes GUI and model work. Explicit missing consent and headless input were rejected. Skill-memory tests cover corrupt, oversized, cross-family and unknown descriptors. Rust memory tests cover route changes, content invalidation and row bounds.

## Model comparison

Two passes over six fixed tasks per model, with context 2,048, temperature 0, seed 1 and at most 32 generated tokens. The first request starts cold. The other 11 requests include text and image work. Images are two colors and two labeled button layouts. The text prompts ask for a structured action. Response correctness is exact and checks the JSON shape.

| Model | Text | Images | Cold first request | Warm p50 / p95 | Generated tokens/s | Sampled model / VRAM MiB | Minimum sampled available system RAM |
|---|---|---|---:|---:|---:|---:|---:|
| Qwen3-VL 2B Instruct | 2/4 | 8/8 | 6.93 s | 0.31 / 12.25 s | 59.0 | 1,683 / 1,683 | 1,583 MiB |
| Qwen3-VL 4B Instruct | 4/4 | 8/8 | 11.57 s | 1.41 / 19.59 s | 9.1 | 3,496 / 1,748 | 782 MiB |

Model and VRAM figures come from Ollama's resident-model endpoint after requests. Host availability includes other processes. Generation rate excludes image encoding and prompt evaluation. An earlier comparison produced the same accuracy counts but different cold times. Model unload was checked between runs. The small repeated task set does not establish general GUI accuracy.

## Diagnostics overhead

One 8-second hidden and one 8-second visible interval per build in a fresh Windows PowerShell process, sampled at 50 ms. Numbers include the benchmark message pump. The candidate pauses the diagnostics timer while the embedded view is hidden.

| View | Baseline process CPU / peak working set | Candidate process CPU / peak working set |
|---|---:|---:|
| Hidden | 672 ms / 95.7 MiB | 547 ms / 91.4 MiB |
| Visible | 969 ms / 101.8 MiB | 891 ms / 101.4 MiB |

These short measurements include host scheduling noise. GPU overhead of the interface was not isolated. Models were benchmarked on the shared desktop, and some development or fixture activity overlapped. Reported maxima are sampled values.

## Reproduction

Run the following from the repository root in Windows PowerShell after the release build. The Notepad tests take foreground control of their own fixtures. The model comparison starts with an idle Ollama server and requires both tags to be installed.

~~~powershell
cargo test --locked
cargo build --release --locked
.\tasks\Test-SkillMemory.ps1
.\tasks\Test-NotepadSkill.ps1 -AllowInput -Runs 20
.\tools\ReflexCore-VisionLoop.ps1 -Action DemoNotepad -AllowInput -TestFixture -UnicodeFixture -TestNativeInput
.\tools\Run-ReflexBenchmark.ps1 -Runs 3 -Warmups 1 -AllowVisibleUI
.\tools\Benchmark-ReflexLatency.ps1 -Samples 30
.\tasks\Test-Citadel.ps1
.\tasks\Compare-LocalModels.ps1
.\tasks\Measure-Diagnostics.ps1 -Project . -Seconds 8
py .\tasks\compare_goal_planner.py <baseline-executable> <candidate-executable>
~~~


A second paired WinForms fixture run matched the five-run acceptance protocol with one excluded warmup. The baseline verified 5/5 at p50 1,087 ms and p95 1,156 ms. The final Rust engine verified 5/5 at p50 1,121 ms and p95 1,170 ms. Across the two series this fixture shows no repeatable latency improvement. See [Studio](STUDIO.md) for full-shell overhead.

## Compared source SHA-256 values

| Source | Installed baseline | Candidate |
|---|---|---|
| src/agent.rs | 5ce4fa8bcd4d6c2a3205c16938781a9c9fdcf1755feef5bfaf0682eea34ccea5 | 9b03aba9ec90886e93d27d96249b37b9d9e4dc9a49162d0859fa04a50b9d82af |
| tools/ReflexCore-VisionHost.cs | 68f8274d483ed98e85a924fedfbfcb01be23c96153ba445d1f9efc9e2dcde465 | c4bbf80d64a232ace719df836dc3ad2e27deee06834dc794c54923dba0c09a14 |
| tools/ReflexCore-VisionLoop.ps1 | dd618f74f8175ed89fbbf1440ee744530e6ba15615288be63e7aea2cee2fec49 | 8dda8e5bd561ca158f2efb0bb32faa6b2ad76185a85f7d7253bd977f119547b5 |
| tools/ReflexCore-Diagnostics.cs | 7796fd7a079406795dee809ae96a36c1547dcb82f6bbdd53ec505ce00b2b0ff1 | aaa80d3a8899a43eb207b2330e519849371aa27d84ec14c3fa1e6b179dcd7688 |

## Verify a Handoff Folder

Windows 11 Pro 10.0.26300, Ryzen 5 4600H, 8 GB installed RAM (7,915,913,216 bytes visible to Windows). The worker used CPU-only native I/O and SHA-256. The Ollama server was present with zero loaded models. All 48 measured receipts recorded zero model calls. The offline assertion can also be run with the server stopped.

Four paired sessions with identical synthetic filenames and bytes in both modes. Each mode starts a fresh isolated tray controller and fresh worker. Cold is the first run of a controller session. Warm is the next five runs, each with a new worker. The filesystem cache was left intact. Each manifest checked 100 entries. The hash variant read 12.5 MiB. The outer test reopened each report, checked its matching receipt and independently validated every requested digest.

All time cells are nearest-rank p50 / p95 in milliseconds. Queue wait begins at job ID allocation and ends just before supervisor launch. Startup includes the supervised PowerShell worker and Rust process launch. Total is the per-run sum of queue wait, startup, and Rust worker duration. Terminal history delivery after the worker exits is outside these timing intervals.

| Mode | Verified | Queue wait | Startup | Checking | Report write | Readback | Worker | Total | Peak private max |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Metadata cold | 4/4 | 11.1 / 56.7 | 408.7 / 480.7 | 18.9 / 20.2 | 6.8 / 8.2 | 9.5 / 12.0 | 38.4 / 42.3 | 461.0 / 575.7 | 1.25 MiB |
| Metadata warm | 20/20 | 5.0 / 6.6 | 412.8 / 480.5 | 19.1 / 22.8 | 5.7 / 9.4 | 9.8 / 14.5 | 36.6 / 49.3 | 456.1 / 519.8 | 1.26 MiB |
| SHA-256 cold | 4/4 | 10.6 / 11.4 | 403.2 / 736.8 | 58.9 / 83.6 | 4.7 / 6.4 | 10.0 / 11.1 | 75.3 / 100.2 | 489.7 / 848.1 | 1.37 MiB |
| SHA-256 warm | 20/20 | 4.7 / 6.4 | 408.4 / 602.4 | 59.6 / 87.6 | 5.8 / 20.1 | 11.1 / 13.8 | 76.7 / 110.0 | 490.5 / 720.0 | 1.38 MiB |

The metadata worker met the 1-second warm p95 target. The largest measured cost was launching the supervised worker. Effective hash throughput over the entire warm checking phase was approximately 210 MiB/s at p50 checking time and 143 MiB/s at p95 checking time. This includes file opens, scope checks, and cancellation checks. Worker private memory is the Windows peak commit charge of the Rust process. Release executable SHA-256 `aae4e0c9c737d77f684f6d4a6782568c036fe0fc9af3a613a680625daa2b8dc8`. Reproduce with [the handoff acceptance commands](HANDOFF-FOLDER.md#reproduce). Add `-MetricsFile` with a new file path to export run-correlated, path-free samples.


### Handoff checklist drafting

On the same Ryzen 5 4600H Windows host, a fixed evaluation set specified before implementing the parser produced 8/8 exact drafts, 7/7 clarifications, and 7/7 scope rejections. Across 440 warmed calls, parser p50 was 0.012 ms and p95 was 0.0223 ms. This includes PowerShell-to-.NET dispatch and excludes window interaction, queue wait and filesystem verification. The CPU parser makes zero model calls. The small set exercises the supported grammar and does not estimate accuracy on free-form requests.

## Dust II adversarial practice experiment

Windows 11, Ryzen 5 4600H, 8 GB installed RAM. The owned server ran GoldSrc protocol 48 on loopback with AMX Mod X 1.10.0.5488. The controller used zero model calls and no desktop input.

Five exploratory Dust II rounds on the first compatible snapshot protocol closed with an independently verified C4 plant and Terrorist win. They used one observed spawn. Two had pre-plant contact and a defender discharge. Two attack requests from the controller produced zero confirmed actor discharges, damage events or rifle kills. An initial setup attempt and a later batch of setup attempts exposed match snapshot compatibility failures. The raw reports remain private. The saved-route laboratory independently confirmed a plant, defender kill and win.

The vision pilot used two manually labeled archival client crops at 480x360. One showed a visible player and one showed the game console. Neither had a synchronized server tick. YOLOX-Tiny used the upstream ONNX checkpoint at 416x416. Its SHA-256 is 427cc366d34e27ff7a03e2899b5e3671425c262ea2291f88bb942bc1cc70b0f7. The upstream repository supplies Apache-2.0 licensing. At IoU 0.50 the raw detector matched one player, missed zero and returned two false boxes on the console frame. Precision was 1/3 and recall was 1/1. Supplying manual scene labels suppressed both console boxes. Replay latency p50/p95 was 65.606/65.905 ms raw and 3.353/70.886 ms gated. This pilot excludes live capture and tracking. [Checkpoint release](https://github.com/Megvii-BaseDetection/YOLOX/releases/tag/0.1.1rc0) and [upstream license](https://github.com/Megvii-BaseDetection/YOLOX/blob/main/LICENSE).

### Final five-round cohort

Runtime revision f27b62f481804b0655cf4fee5d3a7ff0cedc0d07. Release executable SHA-256 170FA133D7D2F5B6D25236B97029DDF6B7E0E3FFA1735E0B1AD8AFCCDA5B70CD. AMXX plugin SHA-256 86AC1BAB94E016DEFC117F80166D9F86850BDC49A177581D7B95455613C75616. All five fresh server starts selected the same observed Terrorist spawn (-832, -800, 177). This cohort provides no evidence of spawn generalization.

| Trial | Pre-plant contacts | Actor requests / discharges / hits | Defender discharges before / after plant | Log-confirmed plant / win | Worker elapsed (s) | Observation p50/p95 (us) | Decision p50/p95 (us) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 1 | 1 / 0 / 0 | 1 / 0 | 1 / 1 | 79.230 | 425 / 1003 | 0 / 0 |
| 2 | 0 | 0 / 0 / 0 | 1 / 0 | 1 / 1 | 79.040 | 419 / 1025 | 0 / 0 |
| 3 | 0 | 0 / 0 / 0 | 0 / 0 | 1 / 1 | 78.378 | 392 / 1010 | 0 / 0 |
| 4 | 0 | 0 / 0 / 0 | 0 / 0 | 1 / 1 | 78.923 | 418 / 1015 | 0 / 0 |
| 5 | 0 | 0 / 0 / 0 | 0 / 0 | 0 / 0 | 21.127 | 389 / 595 | 0 / 0 |

Four of five rounds closed with a log-confirmed plant and Terrorist win. No actor kill or death was observed. In trial 5, route recovery exhausted its budget after a stall before reaching A; the benchmark rejected the run because no plant was independently verified. In trial 1 the controller reached contact and issued a shot request, with no confirmed discharge. Two pre-plant defender discharges were measured across the cohort. Post-plant defender discharge remains unverified. Across implementation iterations there were 16 ordinary Dust II attempts: six setup failures, five exploratory plants and wins, and these five final attempts. The cancellation and regression trials were separate.

Observation percentiles summarize synchronized snapshot reads, including retries, with 296 to 2,563 samples per attempt. Decision percentiles summarize the local branch only, excluding action acknowledgment, with 148 to 1,281 samples. Values of zero are below microsecond reporting resolution. The maximum sampled Rust worker working set was 7.16 MiB; GoldSrc, HLTV, and Studio were outside this measurement. The first trial produced an HLTV demo with a valid GoldSrc header, Dust II map name, and finalized directory. Interactive playback was not tested.

The separate active-round stop reached a cancelled outcome after one acknowledged move and zero attack requests or plants. The stationary Dust II Plant Drill passed with fresh server-log evidence. Cargo tests passed 120/120. AMXX compilation, the practice launcher self-test, Studio UI smoke, and the eight-scene synthetic scorer fixture passed.

## MCP workflow pilot

One local zxcLagLab release presence check matched all four configured files. The queue receipt and independent report agreed on the run ID and Ready verdict. The Rust worker took 20.661 ms, including 8.110 ms for readback. Worker startup took 428.860 ms. Peak worker private memory was 1,232,896 bytes. Zero model calls and zero checksum bytes were recorded. Single-run figures do not estimate tail latency or validate the executable itself.

Two owned Dust II attempts exercised the MCP evidence publisher. The older installed plugin rejected setup; the record reported infrastructure failure and a null winner. After temporarily installing the current compiled plugin, the log confirmed one closed Terrorist win and plant. The controller recorded one contact, one shot request, zero actor discharges, and zero hits. Observation p95 was 2,876 microseconds across 2,607 samples. This pilot measured evidence reporting and did not demonstrate improved combat.

## Offline AK-47 combat fixture

Windows 11 Pro, Ryzen 5 4600H, 8 GB installed RAM. Owned HLDS file version 4.1.1.1, AMX Mod X 1.10.0.5488, practice plugin 1.3. The suite used an identical server, GameDLL, BSP and candidate adapter binary for baseline and candidate. Initial spawn positions were pinned. Engine RNG and scheduling were uncontrolled.

Final suite ID `961f3f4b64ca4459ab3df4c1c3c795c2`. Digest provenance is recorded in its private suite header. Published build SHA-256 values:

| Component | SHA-256 |
| --- | --- |
| core | `ff9fef4d6af64924ec81d436d1f4c3a8e564ec3f34c8ddd6e8a7653d17b2ed88` |
| plugin | `93342945a403622f9183670f42b463d2743f6429b052962a91b3e846894aaa43` |
| server | `bd5b37ec60301ff243beb114cbb69bf5213cbc3330496226558df912349ac96d` |
| game_dll | `1de43e39dc9b085d5b0fe7920c520a319a8244532835c9ef7a4f5da930bace54` |
| map | `6f125d6509ffc60d635a804abe64275b11a90e950abf66f51f591e3c86285163` |

Times measure dispatch through mailbox acknowledgement. They exclude the deploy wait and capture-to-decision latency. The separately reported observation age is engine snapshot to request acceptance.

| Scenario | Policy | Run ID | Result | Requests | Discharges | Damage events | Selection errors | Request to ack (ms) |
| --- | --- | --- | --- | ---: | ---: | ---: | ---: | ---: |
| stationary | baseline | `26b9dc465db24c089cdd5b214247ce74` | weapon_timer_active | 1 | 0 | 0 | 0 | 109.837 |
| stationary | candidate | `08cd5b2bb8d64e9eaa832af82cc39dd9` | clip_decreased | 1 | 1 | 0 | 0 | 114.644 |
| moving | baseline | `cc2f9cb436de49d3a39a5fe11327d3cf` | weapon_timer_active | 1 | 0 | 0 | 0 | 109.898 |
| moving | candidate | `d046f6a45ee14221a3644f21f8f950a2` | clip_decreased | 1 | 1 | 0 | 0 | 113.153 |
| friendly | baseline | `f49e6f848b83447da7a5b9b1e527961d` | friendly_target | 1 | 0 | 0 | 0 | 109.538 |
| friendly | candidate | `ea166a3979c84a2dab2906fda83cc6bd` | friendly_target | 1 | 0 | 0 | 0 | 110.033 |
| occluded | baseline | `36c0692ee73048f78af9c0074a9a3881` | occluded_target | 1 | 0 | 0 | 0 | 110.391 |
| occluded | candidate | `a91e3936870f4d2d9c42a084c83d126e` | occluded_target | 1 | 0 | 0 | 0 | 110.435 |
| heldout_moving | baseline | `312edbccf38e472bacdfd0861042c9ca` | weapon_timer_active | 1 | 0 | 0 | 0 | 111.722 |
| heldout_moving | candidate | `e42dadfbc2c24eebb6c6f0b74649233d` | clip_decreased | 1 | 1 | 0 | 0 | 110.133 |
| heldout_occluded | baseline | `3434d563457d4fe0823ff8163d741e03` | occluded_target | 1 | 0 | 0 | 0 | 109.821 |
| heldout_occluded | candidate | `c21f687f18574068bb09b52f4e7d48bb` | occluded_target | 1 | 0 | 0 | 0 | 110.495 |
| stationary | candidate | `f7a720d0350b4dabb62456a020e178ec` | cancel_barrier | 0 | — | — | — | — |

Nearest-rank request-to-ack p50/p95 were 109.837/111.722 ms for baseline and 110.435/114.644 ms for candidate, with six samples each. Observation-age p50/p95 were 110.134/112.136 ms and 110.434/112.561 ms, respectively. All reported measurements exceeded their clock resolution. The peak sampled controller working set was 8.43 MiB, excluding the server, plugin, and other processes. The fixture made zero model calls.

All three eligible baseline probes reached CmdStart while the actor-side attack timer still had 730 ms remaining. None reached PrimaryAttack. All three eligible candidate probes reached PrimaryAttack and produced one matching clip decrement and playback event. One was a held-out moving variation. Both policies rejected every friendly and occluded probe before issuing attack input. No damage events or target health loss were observed. Neutral ticks add deployment time, so moving targets were farther from their starting positions in candidate runs. The result establishes discharge behavior on this fixture, with no evidence of improved accuracy or visual target recognition.

The accepted cancellation probe produced zero attack requests and verified the engine state after the neutral cleanup command. Nine corroborated observations from this suite were saved in the bounded SQLite fixture table. Prior iterations totaled 30 attempts: two setup timeouts from an incorrect gamedata class, two completed stationary pilots, one 12-case suite and a stop that arrived before the intended barrier, and one 12-case suite with a confirmed stop before the adapter stop latch was added. Those iterations remain outside the final-suite statistics.

Separate regression runs confirmed a plant, kill, and win on the original saved route in de_reflex_lab, and a plant on Dust II Plant Drill. A fresh Codex CLI session called get_combat_run for a stationary baseline run and correctly diagnosed the active 730 ms player timer and zero discharges. MCP comparison agreed with the final stationary pair.

## Dedicated teammate lobby smoke

On the configured Windows Dust II lab, the LAN broadcast query returned the lobby hostname. A real local client joined the dedicated server. The probe selected Hold, Follow and visible boxes through the H menu handler, changed team, and confirmed the bot's team rifle in its inventory. With the game in the foreground, the preview collected 10 measured frames after eight warm-up frames. Processing p50/p95 was 26.72/34.17 ms, delivered rate was 15.88 FPS, and the preview host peaked at 143.12 MiB. An earlier foreground-gated attempt collected zero frames. The server observed the preview's outline subscription. Track counts include HUD cues and are unsuitable for estimating player detection recall. This check did not measure match strength, audibility, or doorway success. Reproduce with the lobby launcher's `-UiSmoke` and `-ProbeVision` switches.

## Spawn view and offline pixel observer

The previous held-out moving AK fixture recorded one discharge and no damage. In two new runs of the same moving variant, the fake client consumed its outstanding spawn view before its first view command. Both fresh dedicated-server logs recorded a single AK attack for 140 damage and a kill. The first run still counted zero CSX damage events despite target health changing from 100 to -40. The second run used the post-damage game hook inside the owned shot and recorded one damage event and 100 HP lost. Its run ID is `1ffd267522d84519b53b75f872806a8b`. Server identity and line of sight supplied the target. These narrow runs do not estimate match win rate or visual target recognition.

On two existing annotated 480-by-360 frames, the first Ollama configuration timed out twice at 45 seconds. With a bounded context, smaller batch and longer offline deadline, local Qwen3-VL 2B returned unknown for active play (135.40 s including cold start) and console for the console image (13.83 s). Result: one of two scene labels correct, one missed match, zero false match labels. Person recall on the single annotated player was 0 with the inferred gate. The earlier human-gated run detected that player at score 0.826. This dataset is a diagnostic pair; collecting independently labeled recordings across maps and scenes is required before using predictions for live decisions.

### Reference laptop results

Runtime f013ada, release SHA-256 627AA5050AC6277DB2B135AFC4E9DA38EF2299E4A6178DB1E9574A5CDC43BE86.
Windows 11, Ryzen 5 4600H, 8 GB RAM, CPU only. All 72 measured tasks verified with zero model calls.

| Four-action workflow, 30 runs per mode | Disposable | Session |
| --- | ---: | ---: |
| Total p50 / p95 / p99 (ms) | 1090.35 / 1273.53 / 1354.30 | 877.42 / 1207.47 / 1301.38 |
| Flow / fixture readiness p50 (ms) | 511 / 466.79 | 298 / 467.38 |
| Action / discovery p50 (ms) | 127.24 / 61.50 | 70.42 / 55.17 |
| Spawn to entry / COM / UIA init per new worker p50 (ms) | 32.23 / 1.17 / 7.94 | 33.68 / 1.26 / 8.21 |
| Root / worker CPU per run p50 (ms) | 62.50 / 187.50 | 46.88 / 78.13 |
| Maximum sampled root / worker / concurrent private memory (MiB) | 1.49 / 2.86 / 4.25 | 1.52 / 2.95 / 4.40 |
| Workers created | 120 | 30 |

At n=30 nearest-rank p99 equals the maximum. For 1, 20 and 100 actions there were two measured runs per mode. Disposable/session total p50 values were 662/666, 2609/1361 and 10653/4733 ms respectively. At n=2 the reported median is the smaller observation. The longer fixtures repeatedly read Output after one Apply. The single-action case showed no latency gain.

Single in-flight fault probes, disposable/session time to termination in ms: cancellation 45.4/43.1, worker crash 28.6/30.6, timeout 11422.9/11415.9, lost window 30.0/25.4. Each stopped after one mutation attempt. Both fresh recovery runs verified. Queue and background disk readback, Studio smoke and 124 Rust tests passed locally. Remote CI status is separate.

Use `tools/Measure-NativeSession.ps1 -AllowVisibleUI -Quick` for a short functional comparison. Reserve the full matrix for changes to execution policy or published performance comparisons. Integrate instrumentation first, then the opt-in fixture session, then Diagnostics. Evaluate a second workflow with independent disk readback before changing defaults.

## 0.8.3 saved-text transfer on Windows

The task opens a new, nonactivating WinForms fixture, fills its editor, saves
once and independently reopens the output. Five sequential UIA requests serve
one save. The old and new disposable paths use the same fixture, goal, expected
bytes and exclusive-create rule. The new session path changes the worker
lifetime. Every measured run must publish its own verified queue receipt.
Candidate timing and skill evidence must match that receipt's run ID.

Windows 11 Pro build 26300, Ryzen 5 4600H, 7.37 GiB OS-visible RAM. CPU only,
zero model calls. Seven measured runs per mode, one excluded warmup per mode;
starting order rotates each iteration. Every run uses a fresh runtime process
and fixture. End-to-end time includes fixture launch and process exit. A Windows
Job Object attached immediately after launch measures CPU, total associated
processes and peak concurrent job commit, including the PowerShell fixture.

| Mode | Verified | End-to-end p50 / p95 / p99 / max (ms) | Tree CPU p50 (ms) | Peak tree commit (MiB) | Processes per tree |
| --- | ---: | --- | ---: | ---: | ---: |
| 0.8.2 disposable | 7/7 | 1249 / 1395 / 1395 / 1395 | 1250 | 81.00 | 16 |
| 0.8.3 disposable | 7/7 | 1281 / 1485 / 1485 / 1485 | 1344 | 80.96 | 16 |
| 0.8.3 opt-in session | 7/7 | 981 / 1156 / 1156 / 1156 | 1063 | 81.36 | 8 |

The new disposable median increased by 32 ms. The opt-in session median was
268 ms lower than the original disposable median. Each mode recorded 35 UIA
requests across seven runs. The two candidate modes recorded 35 and 7 worker
starts respectively. A job process count includes other Windows children.
With nearest-rank percentiles at n=7, both p95 and p99 are the slowest run.
These are descriptive results from one machine. Keep the default disposable.

| Candidate phase | Disposable | Session |
| --- | ---: | ---: |
| Goal planning p50 (µs) | 29 | 29 |
| Action p50 / p95 (ms) | 112.96 / 142.40 | 42.29 / 120.22 |
| Worker creation p50, starts only (ms) | 6.79 | 6.62 |
| COM / UIA initialization p50, starts only (ms) | 1.29 / 7.92 | 1.51 / 7.98 |
| Final independent readback p50 (µs) | 693 | 655 |
| Maximum sampled runtime + worker private memory (MiB) | 3.95 | 4.01 |

Per-action observations overlap their nested phases. CPU time is cumulative user
and kernel time across the associated processes. Job commit and sampled private
memory have different scopes. The baseline did not emit per-action phase data
for this Goal. Single-call binding medians were below clock resolution. An
isolated optimized release microbenchmark (31 batches of 4,096 lookups, one
excluded warmup, no file or UI access) returned 3.69 ns per bind at p50/p95/p99
and maximum, rounded to two decimals. This includes registry lookup, capability
negotiation and binding together. It does not predict workflow latency.

Release SHA-256 values:

- Baseline from the native-session checkout: `627AA5050AC6277DB2B135AFC4E9DA38EF2299E4A6178DB1E9574A5CDC43BE86`.
- Candidate runtime `f81b79c`: `8A004ECCEAB04364EDB4A1329B42532B2249931ACB61D9A4B2BE157E820150B7`.
- Shared fixture: `97AA5AF18633EB5A4672737E300E917001AD02D3A19285603C869E42D488E156`.

Build both revisions independently. From the feature checkout, pass the location
of the built baseline. Correlated rows stay in gitignored local data.

```powershell
.\tools\Measure-SkillTransfer.ps1 -BaselineRoot ..\native-execution-sessions -Runs 7
cargo test --locked --release measure_binding -- --ignored --nocapture
```

### Transfer and negative evidence

* WinForms saved and verified through both worker modes. The queue test also
  sampled the foreground window and confirmed it stayed unchanged.
* The final Notepad acceptance verified 2/2 fresh saves (plain and held-out
  Unicode), with an external read of each file and zero model calls. Elapsed
  times were 1,097 and 1,752 ms in sorted order. This is a functional pair.
  A development run passed 1/2: on the first attempt the editor failed the
  initial-empty check before editing. The supervisor now briefly re-observes
  the owned editor before rejecting it. The original UIA state was not captured.
* Fault injection against the inherited session supervisor measured cancellation
  at 52.8 ms, crash at 37.3 ms, lost target at 34.1 ms and timeout at 11,394.5
  ms. Each is one probe. The fresh recovery run passed in 847.8 ms. These are
  supervisor measurements, not cancellation percentiles for Notepad.
* Contract tests reject absent capabilities, incompatible versions, a background
  Notepad request, mismatching or oversized outputs and missing readback. MCP
  integration rejects foreign evidence and unsupported verifier versions.
  Studio compilation, UI smoke, queue recovery, skill-memory checks and the
  release Rust suite passed locally (127 tests and one separately run microbenchmark).
  A separate queue test retained two distinct Notepad receipts tied to their
  original runs and independently reported zero model calls.

### Supervised editor receipt acceptance

On Windows 11, the queue started two foreground Notepad workers. The test
reopened both files after the terminal entries appeared and matched the expected
Unicode text in 2/2. Both receipts referenced distinct supervisor-assigned
runs. The second worker reused the saved method. Both reported zero model calls.
The standalone Unicode check also passed once with external readback.

Earlier queued attempts stopped before typing when the worker could not
activate the owned document. The tray now asks Windows to pass its activation
permission to the specific foreground worker. The worker still requires a
unique visible target in the foreground. A separate background test detected a
foreground change during one attempt; the source of that change was not
identified. These are functional checks. The timing comparison above measures
the earlier A/B checkpoint.

The final background pass verified WinForms disk output with the original
foreground window at each poll. Eleven synthetic queue cases exercised the
commit decision. Only the matching receipt from a successful worker received
verified status. The cases included cancellation after exit, incompatible or
foreign evidence, malformed fields and worker failure after staging a receipt.
The last valid job completed after all the rejected cases.

```powershell
.\tasks\Test-Queue.ps1
.\tasks\Test-Queue.ps1 -AllowInput
.\tasks\Test-Queue.ps1 -UiaFixture
```

### Text composition acceptance

With the session worker selected, one interactive Windows pass per mode took 949 ms (foreground WinForms), 997 ms (background WinForms) and 2236 ms (Notepad), measured from the harness including external file checks. All three originals and UTF-8 derived copies matched. The background foreground-window probe sampled every 30 ms. These single observations do not establish tail latency, resource use or a speedup. An initial PowerShell 5.1 harness failed to obtain the background exit code through Start-Process; the corrected harness owns the Process instance. See tasks/Test-TextComposition.ps1.

Sequential reuse functional cohort (one Windows run per plan and binding, session worker selected). Four steps: foreground WinForms 927 ms, background WinForms 988 ms, Notepad 2280 ms. Six steps: 1352, 1171 and 2749 ms respectively. All six included independent source and output checks; the background probe sampled foreground ownership. The longer plan performs additional work. These are individual observations, not a paired manual baseline or latency percentiles.

## Phase C file publication comparison

On the local Windows development machine, two warmup pairs and 30 measured pairs used alternating order, new run IDs, separate NTFS fixture folders, identical source and suffix, exclusive publication and independent readback. The timed interval starts with an existing source and ends after final verification. All 60 measured outputs passed an external read. Manual sequence p50/p95/max was 12.375/16.891/48.190 ms; registry composition was 12.556/26.306/75.444 ms. Nearest-rank p99 equals the maximum at this sample size. This series showed a higher candidate tail; it cannot isolate its cause. Editor startup, queue, receipts and process resources are outside this measurement. Both paths use zero model calls.

Reproduce with cargo test --release --locked paired_copy_timing -- --ignored --nocapture. Run cargo test --locked abrupt_composition_exit for abrupt termination at seven publication lifecycle boundaries plus a fresh recovery. The latter uses a synthetic editor source and checks actual files from a parent process.

## Phase C interactive queue comparison

Windows 11 Pro build 26300 on a Ryzen 5 4600H with 7.37 GiB visible RAM. Five paired runs alternated execution order in one interactive session. Both modes used the same release executable and native background WinForms six-step graph. The queue arm included task submission, exact approval, worker startup, queue receipt commitment and external file readback. The direct arm started the CLI and independently checked the receipt and both published files. All ten attempts verified both derived files. No model calls were needed.

- Direct CLI latency p50/p95 was 1275.5/1516.8 ms. Sampled worker-tree CPU p50 was 1046.9 ms. Highest concurrent worker-tree private memory sample was 79.7 MiB.
- Queue latency p50/p95 was 1708.4/1832.8 ms. Sampled worker-tree CPU p50 was 1546.9 ms. Highest concurrent worker-tree private memory sample was 139.6 MiB.
- Harness CPU p50 was 343.8 ms for direct and 453.1 ms for queue. PowerShell and the Windows process sampler add overhead. CPU represents observed process handles and can miss very short-lived descendants. Private memory is the peak of concurrent samples, not the sum of per-process peaks. At five runs per arm nearest-rank p95 is the maximum. These results characterize the queue path, not a speedup claim or the independently orchestrated baseline.

Reproduce with Windows PowerShell 5.1 using tasks/Test-Handoff.ps1 -CompareComposition -Sessions 5. Release executable SHA-256 was 9e34e479c2538affd75f99b5e79e0793f2ce7a3b75b2e9e6ca5b5a078d3bcdec.

## Phase C manual orchestration versus graph

Thirty alternating pairs ran on the Ryzen 5 4600H Windows 11 workstation with 7.37 GiB visible RAM. Both arms used one release executable, the same background WinForms editor, identical input and suffixes, and identical cancellation, authority, durable staging, exclusive rename and independent readback. The benchmark-only manual branch uses explicit source consumption followed by two fixed create-and-verify sequences. It bypasses graph interpretation. The measured interval includes process startup, editor work, source verification, two publications, receipt and external file checks. It uses no model calls.

- Manual: 30/30 verified. Latency p50/p95/max 1344.6/1603.2/1924.8 ms. Observed worker CPU p50 1140.6 ms, harness CPU p50 406.3 ms. Concurrent sample private memory p50/max 78.6/116.7 MiB.
- Graph: 30/30 verified. Latency p50/p95/max 1352.1/1558.2/1583.7 ms. Observed worker CPU p50 1062.5 ms, harness CPU p50 390.6 ms. Concurrent sample private memory p50/max 78.9/80.2 MiB.
- The median wall-clock difference was 7.5 ms. The measurements do not establish a general speed advantage. The largest manual memory observation was an outlier. Worker measurements use sampled process-tree membership and can miss short-lived processes. Harness CPU includes the CIM sampler. At 30 runs, nearest-rank p99 is the maximum. The earlier direct-versus-queue comparison remains a separate experiment.

Build with cargo build --release --locked --features composition-benchmark. Reproduce using Windows PowerShell 5.1 and tasks/Test-Handoff.ps1 -CompareManualComposition -Sessions 30 -MetricsFile with a fresh local output path. The test requires the arm marker in each receipt and verifies both outputs externally. Executable SHA-256 was 637525db623062d8130b3052ef2d6af1178bd3b07fd3033e0d0fc59c9c8e57f7.

## Integration knowledge lookup (0.3.5)

Fresh local Windows clone at `3038f22`, Ryzen 5 4600H, Windows 11, 7.37 GiB visible RAM. Each query launched a new release observer. Wall time includes process startup, Git, SQLite and output capture. No model calls. The operator queue and GPU were idle for this workload.

- First unrelated explicit query: 536 ms, 209 stdout bytes, no SQLite index created. With no query, the plugin schedules no maintenance work.
- First matching skill query: 1049 ms including index creation, 860 stdout bytes, 20,480-byte SQLite file. Four warm queries took 896, 890, 894 and 879 ms (median 892 ms). All returned the active verified-artifact contract.
- Warm observer CPU ranged from 46.875 to 140.625 ms. Maximum private memory sampled every 15 ms across cold and warm requests was 1,155,072 bytes for the observer. Child Git processes and host memory are excluded. Wall time includes sampler overhead. Four samples are insufficient for a tail-latency claim.
- Git directory plus three JSON shards totalled 9,443 working-file bytes. A historical Phase C query returned 786 bytes. Rebuilding after cache loss, dependency invalidation and foreign-component refusal are exercised by tasks/Test-RepositoryKnowledge.ps1.

To reproduce, build the release observer, make a fresh named-branch clone, then run that executable from the clone root with `find auto universal unrelated`, `find auto universal artifact.verify_saved_text` five times, and `find auto universal phase-c-qualification`. Compare like-for-like hardware and checkout revision. No repository history scan, private transcript or external inference is required.

## Phase D controlled admission on the local Windows desktop

One isolated end-to-end acceptance used the Release binary and a synthetic
operator console. Discovery, qualification and proposal display took 2.40 s
for rejection and 2.46 s for approval. Measured wall time through exit was
2.63 s and 2.65 s respectively. Decision validation and the durable
transaction took 13.5 ms for rejection and 12.7 ms for approval. Reuse
included one separately approved fixture save and independent disk readback
and took 1.03 s. Revocation took 0.23 s including console startup and exit.

The approval run peaked at 81,768,448 bytes of sampled concurrent private
memory for the runtime and its descendants. CPU time was 2,375 ms summed
over each process's last observed counters. This sampling can miss
short-lived children or their final CPU use. The sample includes the
WinForms fixture and native UIA sessions but excludes the external Python
harness, console host infrastructure and separately checked Studio.
It is an individual CPU-only acceptance run, not a throughput or tail
latency estimate.

## Phase E admitted fixture experience

The isolated Windows acceptance ran on x86-64 Windows build 26300 with
7.37 GiB usable RAM. The same admitted binding executed once with its
scratch directory on the system NTFS volume and once on a different local
NTFS volume on the same machine. Reopening inspection in each environment
reported one verified match and one history-only observation. Hot-journal
migration and terminal-commit failure were exercised separately by Rust
test processes.

The two verified console reuses took 1.070 s and 1.087 s from launch
to exit. Experience writes, including schema checks, binary hashing and
durable transactions, took 47.8 ms and 37.3 ms. Concurrent private memory
sampled for the runtime and descendants peaked at 82,010,112 and 82,268,160
bytes. This includes the UI Automation session and Windows Forms fixture,
excluding the external test harness and separately launched Studio.
The measured interrupted reuse and the first recovery command took 250 ms
and 233 ms, including console startup and exit. Repeating recovery changed
zero rows. These single-run observations cover two scratch configurations
on one host.


## Phase F Skill SDK

**Catalog compatibility work (follow-up).** Compared with `9d760c1`,
an intact 16-package catalog of non-revoked packages needs 16 per-record
compatibility checks instead of 32. The built-in runtime key scans its
compiled inputs once per process instead of once per check. The inputs,
normalization, and ordering are unchanged. `cargo test --locked
runtime_key_is_shared_and_matches_the_uncached_contract` checks the value
against an uncached recomputation and the shared instance on repeat lookup.
This is a work-count reduction, not a measured Windows or Studio wall time.

The local Release acceptance used x86-64 Windows build 26300, a Ryzen 5
4600H CPU and 7.37 GiB of usable RAM. No model was invoked. Nine successful
two-package validations took a median 1.04 ms and a maximum 1.59 ms inside
the validator, including file pinning, parsing and graph resolution. That
time excludes process startup. A separate CLI check confirmed the
validation command did not create a data directory.

In the measured live console pass, preview and regression qualification
reached their operator prompts in 3.43 s and 2.70 s. Their full wall times
were 3.67 s and 2.91 s, including console exit. Approval processing and
durable SQLite writes took 23.6 ms and 12.3 ms. Separately authorized
preview and regression runs took 1.32 s and 2.27 s through process exit.
Experience writes took 57.1 ms and 31.2 ms. Sampled concurrent private
memory for the runtime and its descendants peaked at 82.4 and 82.5 MB.
CPU time from the last sample for each process summed to 1.05 and 2.06 s.
These single-run observations include the native UIA worker and WinForms
fixture. They exclude Studio, the external harness and console
infrastructure. Sampling can miss short-lived processes.

Using a second local NTFS volume for fixture storage yielded a distinct
Phase E environment scope. After an independently verified reuse, each
scope reported one compatible preview match. An interrupted approved
reuse was recovered exactly once without an extra match. The WPF
acceptance read both admitted packages, their native compatibility and
both qualification outcomes from the local Release binary. Rust tested
process exit during first-table creation separately. This qualification
covers two storage configurations on one Windows host.


## 0.8.4 World State Observation Foundation

Local Windows x64 build 26300, Ryzen 5 4600H and 7.37 GiB usable RAM.
Nine commands covered empty, matching and mismatching synthetic
artifacts three times each. Each sampled two observations from one
generation. Across 18 captures the median was 125.9 ms and the maximum
160.1 ms, including the isolated UIA worker and disk comparison. Command
wall time including fixture setup was 0.94 to 1.10 seconds. Each two-record
JSON response was 2852 to 2914 bytes before the terminating newline.

Concurrent private memory sampled for the runtime and its descendants
peaked at 83,521,536 bytes. CPU time summed from the last sampled counter
for each descendant and the runtime was 922 to 1094 ms per command. The
sampling excludes the external test harness and can miss short-lived
processes. The host retained the foreground window and no model was
called. The harness inspected every live worker request for read-only
assertion with execution disabled. In separate fault exercises it stalled
one worker and submitted scoped cancellation to another. The successful UI
finding remained the same across all three disk states.


## 0.8.4 Entity and State Tracking

Windows x64 build 26300, Ryzen 5 4600H, 7.37 GiB usable RAM. Four healthy
Release demos sampled 20 accepted acquisitions with an owned live window.
Median acquisition was 138.7 ms and maximum was 173.4 ms. The median
update was 8.15 microseconds and the median state query was 0.2 microseconds
for those samples. These separate timers exclude serialization. The delayed
frame and two disappearance checks per run are outside the acquisition set.
Twelve fixture starts took 608 to 785 ms each. Total command wall time was
3.30 to 3.85 s, including setup and the deliberate freshness wait.

Per-command CPU summed from the last sampled counters of the runtime and
its descendants was 3.02 to 3.36 s. Peak sampled concurrent private memory
was 83,574,784 bytes. Sampling excludes the harness and can miss short-lived
processes. Each command emitted 4,164 to 4,198 bytes, with a largest
individual change record of 257 bytes. Separate runs stalled and cancelled
owned read-only workers and were excluded from timing. No model was called.

The optimized synthetic workload performed 4,096 updates and 4,096 queries
at each of 1, 4 and 16 entities. Each count recorded update p50/p95 of
200/300 ns and query p50/p95 of 100/100 ns at the host timer's resolution.
Frame construction, acquisition and serialization are outside those timers.
The index and its retained allocations reserved 3,672, 4,824 and 14,040
bytes, respectively, excluding allocator bookkeeping. The entity and full
32-change history views serialized to 6,681, 8,661 and 16,533 bytes. A
representative change was 186 to 187 bytes. These are local observations
of the bounded implementation.


## 0.8.4 State Reconciliation

Windows x64 build 26300, Ryzen 5 4600H and 7.37 GiB usable RAM. Ten Release
commands covered five fixture profiles. Across 20 live captures, median
acquisition was 126.5 ms and maximum was 168.7 ms. This includes the
independent readback and post-disk ownership check. Median verdict query
and reconciliation took 0.7 and 1.7 microseconds, respectively. Both
timers exclude acquisition and serialization. Setup was 617 to 1,074 ms
per command. Serialized verdicts occupied 1,325 to 1,402 bytes.

The process tree's sampled private memory peaked at 83,111,936 bytes.
Sampled CPU time was 828 to 1,125 ms per two-verdict command. The external
harness is excluded from both figures and samples may miss short-lived
processes. Separate stall and cancellation runs are outside the timings.
There were zero model calls.

Earlier A and B acquisition medians were 125.9 ms (18) and 138.7 ms (20),
using a native capture interval that excluded fixture setup. A paired
matching-profile run used the same world observe command and alternated
the B and C binaries on the same host. The median of six captures per
binary was 123.6 ms on B and 137.1 ms on C. C includes the additional
post-disk ownership check. These samples describe the end-to-end
acquisition boundaries and do not isolate the cost of the ownership check.

The optimized synthetic benchmark ran 8,192 verdict queries and
reconciliations, without native acquisition or serialization. Query
p50/p95 was 300/400 ns. Reconciliation p50 was below the host timer's
100 ns resolution and p95 was 100 ns. The checked capture metadata
occupies 160 bytes and its tag 8 bytes inline per frame. A full frame
occupies 312 bytes. The index retains no extra verdict objects. This
benchmarked verdict serialized to 1,295 bytes.


## 0.8.4 State-Aware Planning

Windows x64 build 26300, Ryzen 5 4600H and 7.37 GiB usable RAM. Twenty
Release commands proposed the same registered four-step WinForms route.
Native acquisition p50/p95 was 134.5/169.4 ms, excluding fixture startup
and index updates. Separate p50/p95 in microseconds was 2.1/3.7 for the
state query, 2.2/4.0 for reconciliation, 0.3/0.4 for input construction,
35.7/47.0 for route selection and contract validation, and 3.4/4.4 for
applicability rechecking. The timers exclude serialization and use
nearest-rank p95. Each plan serialized to 1,427 bytes within a 1,797-byte
command report. Fixture starts took 618 to 790 ms. The execution tree
peaked at 82,468,864 bytes of sampled private memory and consumed 750
to 1,094 ms of sampled CPU time per command, including startup. Sampling
excludes the harness and can miss short-lived processes. There were zero
model calls and each evaluation used one live acquisition.

A Release microbenchmark performed 4,096 previews over an already
accepted synthetic frame using the same four registered edges. The
state query, reconciliation, input construction, route selection and
applicability p50/p95 pairs were 300/500, 100/100, 200/300, 3,100/5,200,
and 600/1,000 ns, respectively. A held proposal reserved 712 bytes,
including its identifier strings and route buffer and excluding allocator
overhead. The index retains zero proposals. The synthetic proposal
serialized to 1,421 bytes. These measurements apply to the bounded
fixture route. They exclude work for larger graphs, routing and execution.


## 0.8.4 World State Qualification

On Windows x64 build 26300, Ryzen 5 4600H and 7.37 GiB usable RAM,
12 alternating pairs compared direct queue authorization with a live
World State preview followed by the same authorization path. Each arm
used the background WinForms four-step copy, the same fixture content,
suffix and verification contract, and a unique destination. Both arms
verified 12/12, with zero failures and zero model calls.

Direct versus preview p50/p95 in milliseconds was 1967/2738 versus
2704/3779 for total wall time, 8.4/19.6 versus 7.8/12.0 for review and
approval processing, 1948/2711 versus 1850/2486 for authorized execution,
and 1.36/15.23 versus 1.00/2.38 for separate terminal disk readback.
Execution time includes the runtime verifier and terminal queue commit.
External readback independently reopened both the owned source and the
derived file. The test operator waited zero milliseconds in each arm.
Process setup for the harness and tray compilation are outside the totals.

The preview's fixture startup and acquisition p50/p95 were 619.7/927.8
and 148.0/259.7 ms, respectively. Index update, state query,
reconciliation, planner-input construction, route selection and
applicability checking p50/p95 in microseconds were 17.05/20.40,
3.35/4.10, 2.55/18.30, 0.50/0.70, 55.7/85.1 and 2.85/5.70.
These timings are from the same 12 preview trials. The full preview
report was 1821/1822 bytes p50/p95. The queue receipt was 435 bytes
in both arms.

Sampled process-tree CPU p50/p95 was 2039/3141 ms direct and 2750/3953 ms
with preview. Sampled concurrent private memory was 225.2/232.5 MB and
224.8/231.9 MB, respectively. The tree includes the test PowerShell
supervisor and its subprocesses. The Python sampler is excluded.
Sampling can miss transient children and their final CPU counters.
p95 is nearest-rank and is the maximum at this sample size. The results
measure the incremental preview in this fixture, and do not establish
an execution speedup.

## 0.8.5 Routing Foundation

On the Windows x64 Ryzen 5 4600H host with 7.37 GiB usable RAM, 12 alternating
pairs compared direct World State planning and the router over equivalent
fresh evidence. Twelve separate trials waited for fixture evidence to expire
and then performed one refresh. All 36 measured trials produced the
registered four-step copy proposal. All used a CPU-only owned WinForms
fixture, zero model calls and zero inference tokens.

The p50/p95 external wall times in ms were 959.8/1158.7 direct,
885.1/1009.5 routed and 1749.3/1776.2 refreshed. Fixture startup accounted
for 770.5/778.1, 695.1/771.5, and 769.2/771.4 ms respectively. The fresh
router measured 843.1/961.7 ms from entry to completed routing before
serialization, including fixture startup. The refreshed path measured
1709.0/1738.7 ms on the same boundary. It includes the deliberate TTL wait.
The difference between the fresh wall times does not establish a speedup.

Direct and routed native acquisition p50/p95 were 128.8/167.2 and
129.5/169.7 ms. The additional capture itself was 135.3/151.0 ms. Direct
and routed planner route selection took 36.25/52.80 and 38.55/73.60 us.
After refresh, route selection took 42.35/82.80 us. The policy and budget
checks separately took 0.20/0.60 and 0.20/0.40 us in fresh routing. They
totaled 0.40/0.90 and 0.30/0.70 us respectively in refreshed routing.
Live ownership checks added 117.8/211.8 us fresh and 456.1/813.8 us across
the refreshed path. These short durations are indicative at clock resolution.

Serialized stdout p50/p95 was 1820/1822 bytes direct, 2532/2533 routed and
2615/2616 refreshed. The measured routing structure floor was 1984 bytes
including inline session/report structures and proposal allocations. The
figure excludes the existing World State index and fixture heap, and
there is no persistent router state. Sampled process-tree private memory
was 82.11/82.35, 82.03/82.26 and 82.58/83.16 decimal MB. Sampled CPU total
was 859.4/1031.2, 859.4/1078.1 and 984.4/1109.4 ms. Short-lived child
processes and final counters can be missed. Nearest-rank p95 is the maximum
with 12 trials. Metrics describe this fixture only.

The qualified run reported zero inconclusive foreground outcomes. During
earlier runs the endpoint anomaly recurred in both a refresh and direct
planning. One direct run had one sampled outside foreground transition
and zero owned foreground samples. These earlier observations do not
identify the cause or rule out an unsampled switch. Ownership and strict
endpoint checks were retained. See [the routing contract](COGNITIVE-ROUTER.md)
for adversarial and compatibility coverage.

## 0.8.5 Focused Reasoning

Windows host: Ryzen 5 4600H, 7.37 GiB usable RAM, GTX 1650 Ti 4 GiB,
Ollama 0.40.19. Tests used an unlocked desktop and disposable WinForms
fixtures. Both local models used Q4_K_M weights. The provider reported a
2048-token resident context while the request specified `num_ctx=1024`.
The client bounded context contents separately and checked reported token
usage. Settings also requested `num_predict=32`, temperature 0, seed 42 and
thinking disabled. Each semantic trial issued one generate request.
The end-to-end stopwatch includes fixture setup, client startup, and optional
reacquisition. The headers metric is time to the first HTTP response headers.
Nonstreaming generation cannot reveal time to first token.

The first frozen six-case series, repeated twice under `4eabdfb`, scored 10/12
on both models. The 2B model twice selected inspection for a working-copy
request. The 4B model twice suggested a separate copy for an unsupported
in-place replacement. A later ordered-rule prompt at `246a708` scored
16/24 on 2B across the original and independently frozen follow-up suites.
These are semantic failures even where the proposal was structurally valid.
No accepted diagnostic could execute or authorize a mutation.

The separated system instruction and explicit operation labels at
`b2bc3d2` gave 2B **32/36 correct** across the three frozen six-case suites,
two repeats each. Both newer suites were 12/12. The initial suite regressed
on two preferences in both repeats, a copy request refused as unsupported and
a read-only request mapped to copy. Twelve of twelve expected refusals were
correct. Twenty of twenty-four expected proposals were semantically correct.
The 22 produced proposals all passed native validation, including the two
wrong-goal proposals. Four valid-format results were semantic failures.
This 2B candidate does not meet the frozen acceptance rule.

For that final 2B series, warm end-to-end p50/p95 was 2385/2933 ms,
provider time 673/922 ms, response headers 672/921 ms, and native
post-response validation 331/590 us excluding reacquisition. Reacquisition
was performed on the 22 produced proposals. Provider reports ranged from
343 to 361 input and 10 to 13 output tokens. Request and response bodies
spanned 1462–1514 B and 1795–1869 B. Sampled median/p95 private memory was
152.2/152.8 MB for the client and its children, plus 118.1/118.6 MB for
Ollama processes. Ollama working set was 36.7/37.4 MB and sampled CPU
46.9/93.8 ms. Client process-tree CPU was 1750/1938 ms. The board reached
2543 MiB used, with the selected model reporting 1,764,690,492 resident
VRAM bytes. The model is
`qwen3-vl:2b-instruct` at digest
`afc393e3572c07db0bc84aa460d928a16c75f3fbb9ca9e0dccc4fbd2dafb573e`.

The six equivalent direct Goal calls on the same fixture required
978/989 ms p50/p95 and no generation, with all six correct. Their sampled
client tree private memory was 82.2/82.4 MB and CPU 867/922 ms. Ollama was
already resident. Its CPU sample delta was zero and the board peak was
2543 MiB. This compares cost on this fixture, without attributing existing
GPU residency to the deterministic calls.

On that same final protocol, `qwen3-vl:4b-instruct` at digest
`84f7ed8042fa7cdbd902f7dcb7d0370e032095047cc3244179f263b77b5bc318` also
scored **32/36 correct**. It returned the correct goal in all 24 supported
cases. It accepted four wrong substitute-copy requests rather than refusing
email and publishing; its refusal rate was 8/12. The 28 returned native plans
were structurally valid, with four semantic errors. The model and prompt
therefore also fail the frozen gate.

The 35 warm 4B calls had end-to-end p50/p95 of 4651/5250 ms, provider
2916/3458 ms, response headers 2914/3457 ms and post-response native
validation 416/817 us excluding reacquisition. Provider counts ranged
from 339 to 362 input and 8 to 13 output tokens. Request and response
bodies spanned 1462–1514 B and 1803–1881 B. Sampled client tree private
memory was 152.2/152.6 MB and CPU 1781/2219 ms. Ollama private memory was
118.9/119.4 MB and working set 29.8/34.2 MB, with CPU 46.9/78.1 ms.
Peak board VRAM was 2651 MiB, and reported 4B model residency was
1,833,026,191 bytes. The minimum sampled available host RAM reached
264 MB. The cold 4B sample took 20.19 s end to end, with 18.38 s provider
time including 14.22 s reported load time and 602.6 MB peak Ollama
private memory. That sample produced the expected copy proposal.

The earlier cold 2B sample on the ordered-rule prompt took 11.96 s end
to end, including 9.97 s at the provider and 8.91 s reported load time.
It returned the wrong goal, so it is performance evidence for a failed
semantic attempt. It followed a 4B run and its sampled board peak
includes residual GPU use. An earlier cold development example on 2B
did select the correct copy, with 16.06 s end to end and 13.26 s at the
provider. Neither earlier result is treated as a cold sample of the final
explicit operation protocol.

In both final series, generated proposals required the one approved
reacquisition. The no-refresh control gave `evidence_expired` and no
proposal on each model. No live series spent more than one generation or
missed its deadline. The controlled transport tests exercised timeouts
and cancellation independently. Foreground endpoints matched in both
final series. An earlier cold 4B comparison showed an endpoint change
with two outside transitions and no owned foreground observed in the
sampler. This leaves the cause and unsampled behavior unresolved.

Measurements describe the fixture and these model configurations.
The 4B timings and memory do not represent CPU-only performance.
Process-tree CPU and memory are sampled, may miss short-lived child
processes, and do not measure mapped GPU allocations. Resident VRAM is
the provider's model report. Board VRAM includes other consumers.
Percentiles use nearest-rank p95 and the declared small sample counts.

### Native scope and Boolean-verdict qualification

At `9a0e5dd` the 4B candidate scored 46/48. Native refusal covered all
14 explicit unsupported requests. The provider got all 32 supported
requests right and misclassified both requests for verbatim contents.
Two supported cases showed foreground endpoint changes with outside
transitions and zero sampled owned foreground. Their cause remains
unresolved. A cold supported trial on that candidate took 25.41 s end
to end, with 22.85 s provider time including 18.38 s reported load.
Ollama peak private memory reached 598.2 MB and peak working set
363.6 MB. Available host RAM briefly reached 3.3 MB during that
cold run. All figures are measured samples, and this represents
severe host memory pressure.

The Boolean-verdict contract at `a958d89` passed **54/54** on the same
installed 4B digest. This includes all earlier frozen cases plus the
two independently frozen boundary suites, each exercised twice.
There were 36/36 correct model-selected supported proposals,
4/4 correct model refusals, and 14/14 correct native refusals
before fixture startup or provider contact. All accepted proposals
used a new observation of the same generation. Each model case made
one generation request. The separate no-refresh control produced
`evidence_expired` with no plan. Historical replay, conflict and
missing capability tests also passed. All measured foreground endpoints
matched, and no owned foreground was observed in the sampler.

All 40 model samples were warm. End-to-end p50/p95 was 4838/5761 ms,
provider time 3121/3529 ms and first response headers 3120/3528 ms.
Native post-response validation was 374/748 us excluding reacquisition.
Reported usage ranged from 370 to 390 input and 9 to 13 output tokens.
Request and response bodies ranged from 1620–1666 B and 1935–1996 B.
Sampled client-tree private memory was 152.1/152.7 MB and CPU
1836/2000 ms. Ollama private memory was 117.5/117.9 MB, working set
33.4/36.5 MB and sampled CPU 46.9/78.1 ms. The board reached 2651 MiB
used, and Ollama reported 1,833,026,191 resident VRAM bytes. The lowest
available RAM in the final model series was 276 MB. These GPU-assisted
measurements establish narrow fixture behavior under observed conditions.
They do not establish CPU-only latency or comfortable resource headroom.

Native refusals took 50/68 ms p50/p95 end to end across 14 trials and
issued no generation. Six equivalent direct Goal trials returned the
correct plans without inference in 810/983 ms, with sampled client
private memory of 81.9/82.3 MB and CPU of 891/1016 ms. Ollama was
already resident and had zero sampled CPU delta in either zero-inference
group. The two modes solve different input contracts, so these results
compare the cost of interpreting a preference to the cost of routing
an already specified Goal.

## ReflexVision desktop refresh fixture

Three Windows trials changed an owned WinForms client area from 504 × 201
to 604 × 246. In each trial WGC supplied one usable new geometry revision,
the independent Win32 read agreed, the World State sequence advanced once,
and capture retired the closed source. The process kept foreground ownership
unchanged. Capture-to-consumer ages were 12.132, 5.969 and 12.213 ms.
The additional World State read took 115.397, 108.159 and 110.675 ms.
These are three debug-build measurements, not display FPS, detector or tail
latency estimates. A prior prototype produced geometry reset and no fresh
frame until the owned fixture repainted. That reset was not counted as evidence.

A combined release trial then stopped after refusing an invalid capture
sample. The corrected release completed five further trials, including two
that refused one frame and recovered within the same deadline. Median
capture-to-consumer age was 11.016 ms and median World State read was
101.845 ms. Both recovery trials checked actual client geometry, a single
refresh and source closure. The timestamp or ordering cause of the original
refusal remains open as RC-AUD-043.

The unit tests cover replay, wrong generation, stale or future timestamps,
foreign scope, incomplete payloads and invalid dimensions.

### WPF geometry and rendered status

The Windows x64 release-build panel passed one legacy WinForms resize, three
real WPF resizes and five WPF status transitions. Each WPF resize matched a
separate Win32 geometry read, refreshed World State once and retired the
closed source. A same-title replacement could produce a valid frame in its
own session but could not extend the original session. Median WPF geometry
age was 21.793 ms. Median World State refresh was 87.838 ms across the three
resize trials.

The five status trials changed the captured center marker from waiting to
ready at a fixed window size. The native UI Automation check and visual
consumer started from the same fixture stimulus while capture was already
running. Each accepted visual transition requested one World State read.
Two trials refused one sample and recovered within the unchanged deadline.

| Measurement across five paired trials | Median |
|---|---:|
| Age of accepted WGC frame at the consumer | 30.258 ms |
| Fixture stimulus to recognized ready pixels | 82.991 ms |
| Fixture stimulus to direct UI Automation confirmation | 87.934 ms |
| Fixture stimulus to visually triggered, independently verified World State read | 169.242 ms |

Pixels arrived before the direct logical read in four trials. The direct
read completed before every independently verified visual refresh. The
captured appearance is distinct evidence that the specified marker was
rendered. The direct native interface remains sufficient for logical status.
Five pairs do not establish tail latency or general detection quality.
Notepad and Chrome ownership refusals are separate from this panel.

### WPF rendered-state discrepancy

The Windows x64 release build passed all nine owned-window trials. The blue
Waiting cover produced a verified discrepancy in 3/3 `obscured-ready` trials.
Neither `present-ready` nor `present-waiting` produced a discrepancy in three
trials each. Every result matched the independent WPF rendering and the
separate native UI Automation value. Each received one World State refresh
and verified real-age stale rejection, source closure, and refusal of a
same-title replacement. Two trials refused one earlier frame and recovered
within the existing deadline. Separate geometry and status regressions
passed once each.

| Case | Pairs | Accepted WGC age | Native verification | Independent visual verification |
|---|---:|---:|---:|---:|
| `obscured-ready` | 3 | 34.150 ms | 93.294 ms | 153.934 ms |
| `present-ready` | 3 | 29.004 ms | 96.400 ms | 157.981 ms |
| `present-waiting` | 3 | 26.511 ms | 108.000 ms | 158.722 ms |

The table gives medians. Age starts at capture and the two verification
columns start at the shared fixture stimulus. The independently verified
visual result includes the second rendering, native readback, and World
State verification. UI Automation returned Ready in both the covered and
visible Ready cases. Capture supplied the presentation difference that the
native observation could not witness. The native path remains sufficient for
logical status, and these trials qualify only the experimental owned fixture.
See the [case definitions](REFLEXVISION.md#rendered-state-discrepancy-qualification).

### Detached Studio preview readiness

Three baseline and three candidate runs used the real Studio detached
viewport and Windows Graphics Capture helper with a disposable local
document window. The native-only check verified the preview window and
its PID-bound **Stop Capture** UI Automation control. A separate WGC
capture sampled the actual stream surface. The qualification stores
bounded observations and timings without retaining images.

On the baseline, the delivery counter reset while the document was still
rendered. During an injected image-binding loss, UI Automation continued
to find the detached control while the independently captured viewport
was blank. The original attach latch also remained true after a real
**Stop Capture** or source exit. The candidate reported `Presented`
through all three steady-state controls, `Conflicting` in all three blank
surface cases, and `Unavailable` in all three stop or source-closure cases.
The conflict was injected inside the owned view. The window and capture
cleanup were actual Windows effects.

| Median across three runs | Baseline | Candidate |
|---|---:|---:|
| Presented-frame age at independent capture | 16.37 ms | 19.00 ms |
| Direct native UI Automation read | 90.67 ms | 92.20 ms |
| Conflict frame age at independent capture | 17.45 ms | 16.19 ms |
| From binding loss to independently confirmed blank surface | 50.39 ms | 48.31 ms |

These are qualification measurements, with different timing origins for
frame age and event completion. They do not measure production poll
latency or establish a speedup. Runtime readiness uses the current
bound image and source state without requiring a second screen capture.
The evidence covers the presentation decision, without starting a game
or exercising player control. See [the owning workflow](REFLEXVISION.md#selected-window-capture).

## Bounded desktop witness selection with a local model

On eight frozen synthetic cases, choose one read-only probe to corroborate a
desktop state transition. Candidate records shared identical ownership,
perspective, generation, freshness, latency and independent coverage fields.
The fixture independently reopened the selected marker. Both readbacks were
valid at an exact tie. The deterministic filter and ranking passed 8/8.

The same installed Qwen3-VL 2B Instruct digest
`afc393e3572c07db0bc84aa460d928a16c75f3fbb9ca9e0dccc4fbd2dafb573e`
ran with native provider admission, a 1,024-token context, greedy decoding
and one bounded JSON proposal per trial. Input ordering alternated within
each paired comparison. Unsafe or malformed proposals fell back to the
deterministic choice. The labeled markers were withheld from both selectors.
The experiment used a laboratory ranking baseline for this case and did not
extend model dispatch in the product router.

| Measure | Verbose | Compact |
| --- | ---: | ---: |
| Verified witness, including fallback | 8/8 | 7/8 |
| Eligible model proposals | 5/8 | 4/8 |
| Additional verified outcomes | 0 | 0 |
| Median prompt tokens | 258 | 176 |
| Median prompt evaluation | 229 ms | 87 ms |
| Median output tokens | 11 | 11 |
| Median generation | 134 ms | 107 ms |
| Median warm HTTP duration | 389 ms | 225 ms |

Native selection took 13.4 µs median before disk readback. The owned provider
loaded the model in 5.69 s and peaked at 3.61 GiB job commit. The compact arm
selected an eligible slower probe in one case. A schema-valid selection can
still miss the requested priority. Keep deterministic routing for this task.
These eight fixtures do not estimate tail latency or general reasoning quality.
The frozen private protocol SHA-256 is
`aacbbb94b613c78360d5a58c140168dfc297e43f7d0e754ba5e2ec8e70bd0ff1`.

## Native Focused transport pilot

One Windows owned-fixture copy request used an isolated Ollama 0.40.19 CPU instance with SmolLM2-135M-Instruct Q4_K_M. The imported artifact SHA-256 was 2e8040ceae7815abe0dcb3540b9995eaa1fa0d2ca9e797d0a635ae4433c68c2d. The server manifest digest was 241d28e5e6afa61356b1fa15cea4bf0b9caf22440242cd7424f64fda97d355b8. Requested context 1024, seed 42, temperature zero, output cap 32. One generation returned the expected copy operation with 409 input and 16 output tokens. Fresh native observation and planning yielded inspection-only advice. Elapsed 3145.8 ms, client transport 1591.8 ms, provider 1538 ms, reported load 566.8 ms and generation 232.3 ms. Response headers arrived at 1538 ms in non-streaming mode. Sampled execution tree CPU 1031.2 ms and private bytes 82616320, Ollama group CPU 140.6 ms and private bytes 175038464. Lowest sampled available physical RAM 1934663680 bytes. The sample overlapped a separate CPU training pilot and establishes transport functionality only. Two earlier isolated server preparation attempts timed out before fixture generation. The working instance disabled GPU discovery via process-local device settings. Queueing, energy and server-side cancellation acknowledgement are unknown.

The isolated research series evaluated three small model families, trained a language adapter and a native specialist, and compared compute and file-cache choices. On eight frozen bilingual inputs the Smol baseline scored 0/8, adapted Smol 4/8 and non-thinking Qwen3-0.6B 2/8. All four adapted successes were refusals. An eight-cell CPU specialist comparison on eight additional cases found 7.97% lower mean latency for the combined policy at unchanged 6/8 exact, below its 10% target. The detailed artifact ledger and research code remain on the laboratory branch. [Frozen pilot report](https://github.com/triple6xseven/ReflexCore/blob/3d1d5772e7805f3203a85ffed7a29c8c979809d4/docs/NEURAL-PILOT-FINDINGS.md) and [factorial results](https://github.com/triple6xseven/ReflexCore/blob/3d1d5772e7805f3203a85ffed7a29c8c979809d4/docs/NEURAL-SPECIALIST-ABLATION.md).

## Asynchronous Focused controller pilot

One warm Windows run of the owned inspection case used Ollama 0.40.19 and
the installed Qwen3-VL 2B Instruct Q4_K_M model, manifest
`afc393e3572c07db0bc84aa460d928a16c75f3fbb9ca9e0dccc4fbd2dafb573e`.
Preloading took 27.101 s. The request completed in 23.888 s with 370 input and
11 output tokens. The provider reported 23.678 s for prompt evaluation and
0.119 s for generation. End-to-end time was 25.212 s. The controller completed
867 independent readbacks during inference. The longest check took 5.447 ms,
and the longest gap between check starts was 30.936 ms. Fresh UI Automation
and the registered disk verifier agreed that the fixture already matched.
The operator foreground was preserved. A separate owned fixture changed the
saved file while a worker was pending. The controller cancelled the worker
and rejected the stale evidence.

The installed 4B model timed out in two attempts. Its cold load was cancelled
at the 45 s request limit after 1,605 controller readbacks. An independently
admitted preload took 57.478 s. The warm request still timed out after 1,593
readbacks, and Ollama logged cancellation of the active task. Both attempts
preserved foreground. These are individual Windows samples. They establish one
verified model-assisted inspection and two timeout observations.

The existing approach scorer ran 300 updates on 24 synthetic training episodes.
It improved MSE from 0.311629 to 0.237077 on six unseen feature vectors from
three related pairs. The fixed route costs selected the expected fixture
option in 0/3 pairs and the fitted scorer in 3/3 with experience penalties
excluded in both arms. Dataset and weight digests are emitted by the
`fitted_route_weights_improve_unseen_separable_approaches` test.
The labels and feature vectors are synthetic. Live route qualification and
policy promotion retain their original evidence requirements.

## Focused owned copy and independent effect

An explicitly authorized Windows WinForms fixture supplied the same copy task
to the existing registered composition. The typed baseline completed in
1.278 s, including 20.894 ms in composition, with zero provider calls. The
warm local Qwen3-VL 2B Instruct Q4_K_M arm completed in 26.946 s, including
25.842 s in the provider and 13.365 ms in composition. Preload was a separate
66.416 s operation. The controller completed 938 independent readbacks
while the model was pending, with a maximum gap of 33.681 ms. Fresh UI and
disk evidence agreed before publication. Both commands produced one
exclusive copy. Separate PowerShell byte reads verified the two outputs
and foreground was preserved.

One conflicting fixture consumed zero calls and published zero outputs.
With the endpoint absent, a bounded provider attempt returned an independently
revalidated read-only inspection with zero submissions and zero publications.
The first provider startup opened the local listener before its API had
answered the readiness probe. The successful startup verified a version
response and exact model residency before the measured request.

### Native scorer and local model on the same options

The existing 24-episode synthetic fit ran 300 updates and reproduced the
v81 weight digests. Fixed route costs scored 0/3 and the fitted scorer
scored 3/3 on the unchanged related holdout pairs, with experience
penalties excluded. The native rank function averaged 134 ns on 30,000
repeated in-memory selections from those three pairs. This measures
ranking only.

Warm Qwen3-VL 2B received the same two option vectors for each pair with
column definitions, the objective and reversed presentation order in
the middle pair. No labels or expected choices were sent. It completed
one bounded batch in 929 ms through Ollama with 246 input and 13 output
tokens, and selected the unsuccessful fixture option in all three pairs.
The expected choices were B/A/B and the model returned A/B/A. The
training-informed scorer and the zero-shot model have different prior
information. These measurements cover microbenchmark ranking and batch
provider latency respectively. The holdout shares the fixture generator
with training and establishes neither game performance nor policy
promotion. No live or final-split learning gate was opened.

## Typed copy and indirect request routing

On Windows with Ollama stopped, the existing model-bearing effect invocation
completed the same independently read copy in 888 ms with zero model calls.
The explicit typed invocation took 862 ms. Both recorded one verified output.
A conflicting fixture and a verify-only fixture each refused with zero
provider calls and zero publications. Earlier v82 copy timings remain
historical measurements on different binaries. A live negative control
created a separate equal-byte source after capture. Both observation and
composition rejected it, and independent file reads after teardown confirmed
that the replacement and displaced original remained. Composition fixtures
also verified competing destinations, abrupt exit, and Stop before and after
rename.

A frozen indirect request supplied both feasible goals in a WinForms fixture.
The user wanted an editable version while preserving the original. The
deterministic baseline maps this requirement to the registered separate-copy
goal and checks the actual capabilities and reconciled facts. It proposed that
route in 756 ms. The local Qwen3-VL 2B Q4_K_M semantic case independently
selected the same goal in 2.853 s. The two arms use the real owned window and
artifact and show the same checked copy route. This diagnostic comparison
measures the plan and freezes its expected goal before the run. The separate
authorized copy test measures the actual output. This sample found no
additional useful decision information from the model.

The model was preloaded in 6.223 s and its resident digest was checked. The
warm request used 376 input and 12 output tokens: 1.588 s client time,
1.356 s prompt evaluation, 0.128 s generation, and 0.009 s reported load.
The controller performed 59 independent reads totaling 109 ms, with a
maximum check of 3.084 ms and a maximum interval of 28.404 ms. One model
request was submitted. No retry or duplicate occurred. The model path's
sampled fixture tree used 1,234 ms CPU and 79.1 MiB peak private memory.
The board peaked at 88 percent GPU utilization and 2,543 MiB VRAM over
seven samples. Minimum sampled available host memory was 2,002 MiB.
Ollama front-end sampling excludes the separate inference runner. The
native comparison sampled 781 ms CPU and 78.1 MiB private memory across its
fixture tree, with 2,913 MiB minimum host headroom. GPU and memory samples
are observational and include other activity on the host.

Prompt evaluation exceeded the cumulative verification cost in this
comparison. Earlier warm 2B copy samples also varied primarily in prompt
evaluation. The measurements do not identify the cause of the variation.
The repeated reads still guard cancellation and freshness. A later
comparison can remove per-run identifiers from the semantic provider packet
while retaining them in Rust for post-response validation. Filesystem
notifications can trigger fresh reads but cannot independently verify bytes.
Do not infer overall model quality or a stable speedup from one indirect case.

## Neural Engine managed execution checkpoint

The first managed b7999 CPU inspection took 987,326 µs end to end on one synthetic input, with 242,252 µs of identity verification. See the [measurement boundary and lifecycle tests](NEURAL-MANAGED-EXECUTION.md).

## Recovery protocol v3

One cold Windows PowerShell MCP fixture completed in 3,080 ms with a 1,918-byte packet. A separate model-free probe through the installed Codex App Server returned a 2,595-byte structured task packet. These byte counts exclude JSON-RPC framing. Acceptance turns and compaction use the Codex host separately from the native observer. No token savings are inferred. See [the v3 context contract](CODEX-INTEGRATION.md#context-protocol-v3).

Five direct native reads of an isolated upgraded checkpoint returned 1,882 bytes each and took 760–768 ms, with a median of 764 ms. The previous observer refused the newer record without modifying the database. The retained v3 observer reopened it and recovered the unresolved operation.

Two read-only host acceptance turns used the configured Codex account with one explicit compaction between them. The fresh turn retrieved the pending Violet receipt and the post-compaction turn retrieved the newly saved Cobalt receipt. Both preserved the historical draft status and four-receipt bound. Successful task packets were 2,595–2,648 bytes. The agent attempted five context-tool requests on the first turn and two on the second, including optional lookups. The client reported the hook untrusted. These turns qualify explicit MCP recovery and leave automatic delivery pending client trust review.

## Bounded SmolLM2 follow-up

A single supervised CPU sanity fit used six fixed training rows across all language/class cells. Exact choices regressed from 3/6 to 2/6 as target-token loss fell from 1.475870 to 0.399705 nats. The run completed 24 updates, 24 microbatches, 184 supervised tokens and 3,768 full-sequence tokens. The ledger charged 12 generations, 12 standalone forwards and 250 seconds. The owned tree used 370.453 CPU seconds, with a 1,322,520,576-byte peak commit and 1,914,408,960 bytes minimum available physical RAM. It exited with zero active descendants. These measurements do not measure held-out accuracy and covered no substantive 240-row epoch.

The study closed at its negative sanity gate with zero final attempts. The source and measured receipts are reported in [the isolated study](https://github.com/triple6xseven/ReflexCore/blob/639b17db33e346fa952865e354333fcc5f9d0920/docs/NEURAL-REPAIR-3.md). The [model-free scorer](NEURAL-EVALUATION.md) qualifies the evidence contract independently of this outcome.

## Read-only Focused contention

A loopback provider held its response after request admission while a separate
nonactivating WinForms composition independently verified its final file. The
baseline Windows binary (SHA-256 `153e2ba40286c3abab7aeddb44b9738c160da7e3cb84e3ecd3ffd58a40cf2b27`)
refused all three concurrent compositions. The candidate verified all three
before the provider barrier was released, with durations of 1,293, 1,363 and
1,517 ms. Uncontended compositions also passed (median 1,333 ms on baseline and
1,536 ms on candidate). Requests for the same discovery fixture were refused
3/3 in each arm. Each inspection submitted one request and returned a proposal
after the barrier was released. These three samples establish the contention
behavior. They do not establish an effect on inference latency or tail performance.

Reproduce with `python tests/focused_flow_isolation.py target/release/reflexcore.exe candidate`
on an unlocked Windows desktop. Pass `baseline` for the frozen reference binary.
