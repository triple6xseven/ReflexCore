# Project Oracle

Project Oracle studies a practical question for software testing. Can a local agent watch a changing screen, choose a useful action and show the evidence for its result? The read-only viewer is part of the Beta source. The separate [Strategy Games](#strategy-games) experiment requires a private profile.

## From one scan to a verified result

On current source, **Share buttons…** offers an independent, optional [Codex control session](MCP.md#control-one-window). Choose a main window and review the buttons before sharing. Only the chosen captions and short IDs are exposed. A requested invocation uses the Windows accessibility provider. Capture and button sharing are mutually exclusive. Observation by itself grants no input.

**How much strategy can a PC evaluate before the screen changes?** In three recorded Game X practice observations, the local Rust planner evaluated **721, 981 and 1,175 candidate entry combinations**. Each pass took **under 120 ms** after reading its frame. These are three individual measurements across different builds. Each count describes alternative ways to approach one field. No full battle was simulated for each candidate.

| Private lab observation | Candidates | Native time | What happened next |
|---|---:|---:|---|
| Air, repeat from a result screen | 721 | 31.943 ms | Three groups selected. 59 of 59 deployment changes observed. Three stars, 100%. |
| Ground, installed Studio | 981 | 16.724 ms | One group selected. 26 of 26 deployment changes observed. Three stars, 100%. |
| Air, earlier local model experiment | 1,175 | 117.036 ms | Two fronts selected. 59 changes observed. The result protocol reported three stars, 100%. |

### One decision in detail

In the ground run, the agent compared one, two and three groups. Their costs were **338**, **386** and **449**. The first route won by 48 cost units. The score reflects spacing, coverage and approach distance. It cannot predict a win percentage.

1. **Observe.** Read the field boundary, visible landmarks and available lineup. An incomplete view can stop the attempt.
2. **Choose.** Rust ranks candidate groups locally. The ground run used Rust alone. The earlier air run also asked one local model to choose a high-level option.
3. **Check the effects.** Compare expected deployment changes with fresh observations. Keep the final score separate from the last in-battle reading.
4. **Account for the whole run.** The installed ground attempt took **207.594 seconds**. Its native ranking pass took **16.724 milliseconds**. The earlier air model request alone took **12.12 seconds**, including model loading.

The QA use case is visible in the failures. One earlier attempt showed a winning result but the automatic final reader missed it. Another stopped when the screen changed. A dashboard that counts only wins would hide both defects. [Timings and failed attempts](BENCHMARKS.md#private-solo-study) · [Measurements in JSON](benchmarks/game-x-strategy-windows.json) · [Unfamiliar fields](BENCHMARKS.md#field-observations-without-an-exercise-label)

**Scope.** These selected runs cover two calibrated exercises on a supervised Windows lab PC. The study also compared proposals on two unfamiliar recordings without acting. There is no measured win rate on random layouts, cross-game transfer claim or neural weight update. Public code includes [geometry and timing tests](../games/strategy/tests.rs) and a [stream boundary check](../tests/strategy_observer.rs). The private adapter, game assets, credentials and recordings are excluded.

**Independent research.** Game X is an alias for an operator-selected laboratory task. Results describe the observed session only. The project makes no claim of publisher endorsement or permission to automate a third-party service.

## Observe a window

Open **Studio → Project Oracle** in Beta 1 on a Windows desktop with Windows Graphics Capture and Direct3D. The page is separate from the optional game add-on. Preview 6 predates it.

**Window capture style (unreleased).** In **Appearance → Window capture**, turn on **Sun** for a soft indigo-to-gold glow without a solid outline in Oracle, ReflexVision and Strategy Games. All four edges follow window moves together. The light stays on a stationary window while the capture session is healthy. Expired images still clear. Minimizing the source or stopping observation removes the light.

- **Advanced glow** adds slowly drifting violet, pink and gold light around the observed display. It stays above a pinned Live strategy panel, even when the panel has focus. Turn off **Theme animations** for steady light. New profiles start with Sun, Advanced glow and Cursor glow enabled.
- **Cursor glow** lights the area around the real pointer over the exposed window. The pointer tip stays clear. A press produces a brief glow with no trail. Turn off **Theme animations** for steady light.
- While Sun is on, changing a lighting switch shows a four-second preview on Studio without starting a capture. Use **Preview 4s** to replay it. Stop it early with **Stop preview**, by switching pages, or by leaving Studio.

Sun draws separate pools of light around the window, including during **Background mode** and **Keep playing**. Advanced glow also lights the display edges. Neither effect draws a rectangular stroke. Turn off **Sun** to use Classic. Classic and high contrast add no Studio overlay. Windows controls its [own capture indicator](https://learn.microsoft.com/uwp/api/windows.graphics.capture.graphicscapturesession.isborderrequired). If you see a solid line even after **Stop**, check for another active capture session. Studio's lights are click-through and separate from the captured image.

1. Restore the application you are authorized to observe. Choose **Refresh windows** if it opened after Oracle.
2. Select its process, window handle and client size. Different windows can belong to the same process. Leave observation off if the source is ambiguous.
3. Choose **Start observation**. Watch the preview, frame age, generation, sequence and client-to-frame scale. The resource line measures the capture worker. The Studio footer reports system usage.
4. Turn on **Read text** to outline possible words in the current picture. Try **Light on dark** for bright lettering on a textured background. These controls affect only observation. Text and boxes may disappear when a region changes or expires.
5. Choose **World State** to compare readings. A repeat needs matching spelling and location. A movement hint requires at least two distinct, visible rows to move vertically together. Repeated buttons and changing counters cannot establish a scroll. The hint describes content direction, which can differ from wheel direction. An interruption clears continuity.
6. For tiny bright labels such as **x27** or **82%**, try **Small counters**. It reads only marked quantities and percentages. Compare the boxes with the original picture. Turn the option off to see ordinary words and interruption hints again. Leave **Light on dark** off for normal dialog text.
7. Choose **Stop observation** to clear the picture and release capture. Leaving the page, minimizing or closing Studio stops it too. Reselect a replaced window explicitly.

Oracle uses the [ReflexVision preview](REFLEXVISION.md#selected-window-capture). If capture ends during a resize or graphics reset, restore the window, refresh the list and start again. A new session cannot receive frames or queued recognition callbacks from the previous one. Selecting a window here grants no control over it.

Text recognition is optional. It uses the local Windows OCR language pack and the matching native runtime. A missing pack, unavailable worker or timeout leaves observation usable. Turn **Read text** off and on to retry. Check the source size and language if labels are missing. A label is an unverified reading. It never makes a button clickable or confirms a resource quantity. The worker timeout starts when the reading is submitted, not when a pool thread starts running it. Queued work cannot begin after that deadline or publish a late result. Owner polling enforces the same timeout even if both the worker and watchdog callbacks are delayed. A frame already older than the ordinary 650 ms limit at worker entry is discarded without a pipe request. Stopping observation retires the queued request and releases the queued image and reader’s pixel-buffer references; an in-flight call keeps only its own borrowed image until it exits.

A hidden or minimized source can pause observation. A frame older than 650 ms clears the view even when the capture worker still responds. A completely static window can therefore produce an empty preview until it repaints. Window identity establishes the source of pixels. It says nothing about who operates the service behind that window.

## Find a field

Use Beta 1 with an installed local Ollama model. Try a window that repaints regularly and shows English labels next to numbers, such as **Countdown 19** and **Complete 64%**.

1. Enable **Read text** and **World State**. Leave **Small counters** off.
2. Expand **Find a field**, choose a goal such as **Time remaining**, then choose **Review fields**. Check the detected labels, units and model. This step runs locally without inference.
3. Choose **Ask local model** for one suggestion. Ollama sees the goal, labels and units. It can name a reviewed label or decline. The numbers and screen positions stay in Studio. Look for its choice, elapsed time and token counts. A thicker outline marks the corresponding number only after a newer matching observation.
4. Choose **Cancel proposal** during a request or close the section to withdraw it. An already submitted generation may finish in the background. Changing the goal requires a new review.

If no fields appear, bring the labels and values closer together on one line and wait for two consistent readings. If the scene changes, review the new reading. You can keep observing without a model. A suggestion cannot confirm the value, click the source or change the selected application.

## Scope of the experiment

This workspace is read-only. It uses [ReflexVision](REFLEXVISION.md#selected-window-capture) and the existing [dispatcher](../ui/VisionFrameDispatch.cs). The picker omits window titles. The viewer keeps pixels in memory and sends no input. Passive observation never calls a model. Only **Ask local model** submits a reviewed field list. Optional [operational logging](../ui/OperationalLog.cs) records bounded lifecycle events without screen content or the selected process name.

Oracle investigates automation in explicitly authorized environments. The separate private study below requires a verified session, fresh observations, scoped capabilities, physical override, Stop and independent effect readback. The research excludes public-game botting, farming, competitive advantage and unattended account progression. Private adapters, service details, proprietary assets, screenshots and raw evaluation data stay outside the public worktree and release packages.

## Strategy Games

### Try the field reader

1. Open **Strategy Games**. If the private controls are present, expand **Field lab**. Choose **Try sample** for a generated field or **Open screenshot** for a local image of the whole 16:9 field.
2. To inspect your own private simulation, keep the full field and card bar visible. Choose **Wide line** or **Focused push**, select **Watch window…**, pick the intended window and select **Watch window…** again. The window list shows process, size and PID. No installation of a game or remote connection is part of this step.
3. Use **Pop out** to pin the numeric map. Toggle the boundary, targets and entries independently. The ring marks the proposed start, squares trace the shortlist and the strip shows detected card positions. A projected edge is a hypothesis. A diamond marks a possible target cell. On current source, gold dotted lines connect entries to nearby textured areas. Hide **Targets** or **Entries** to clear the links. The reader cannot identify the building type from texture.
4. Choose **Stop** in the floating view or **Stop watching** in Studio. Esc in either view, changing pages, minimizing Studio and global stop also end capture. Closing only the floating map returns to the main view.

The [reader](../ui/FieldWatch.cs) requests up to three frames per second, keeps one read in flight and shares the numeric reply with both views. The count resets with each frame. The viewer drops an expired result, stores no screenshots, issues no commands and writes no score history. [Measurements and limitations](BENCHMARKS.md#field-lab-on-windows).

**Wide line** first preserves the number of reachable positions. It then gives extra weight to pairs near different target areas. Two positions can be far apart yet lead toward the same patch. **Focused push** keeps the original close pairing. If no nearby patch stands out, the reader still ranks positions by geometry and leaves the links blank.

### Changing the window size

**Source updates after Build 34.** Field lab reads the client area inside the window. It accepts a 16:9 field from 480 × 270, including centered fields with matching black bars above and below or on both sides. The caption shows the window size, the cropped field size when padding is present and the 960 × 540 analysis grid. A distorted image or a minimized source clears the map. Restore the source to resume automatically. If you see **Home village**, open the field to see an army and entry points.

The [controller source](../games/strategy/lab/controller.ps1.in) uses the same [viewport](../ui/StrategyViewport.cs) for the sensor, text boxes and client points. With a compatible touch controller, press **Random village** directly at the current size. [Studio](../ui/GameXBackground.cs) keeps foreground takeover enabled by default and sends taps in simulator coordinates. The [older menu reader](../ui/StrategyMenuContrast.cs) can recover faint captions on repeated frames. Larger windows can still help with small counts. A size change during an attempt invalidates the plan. **Controller update needed** is a version check that runs before sizing.

In one Windows check, the watcher followed a generated field through 900 × 600 (paused), 1765 × 993 (167 openings), 882 × 496 (177) and 960 × 540 (183). Four cards stayed visible at each supported size. Resampling can change the number of openings. A separate check read both buttons at 38 capture widths from 640 to 960 on one home screen. That check covered one layout and language. Neither check measured a battle outcome.

### Comparing the two opening plans

[Offline replay](diagrams/field-lab.html) · On GitHub, choose **Download raw file**, open the saved HTML file, then choose a point on the map. The page shows the top choice from that start and its rank among all the options for that mode.

The sample gives Rust 20 possible starting points. **Wide line** compares 182 ordered pairs and one isolated start. **Focused push** uses a smaller search area, leaving 98 pairs and that same isolated start. A pair counts again in reverse order. Both plans start at the upper right. One spreads across seven positions. The other keeps three together and marks one alternate outside the group. The coarse map can show multiple nearby starts as one dot.

![The wider search includes a longer line along the upper right boundary.](diagrams/field-lab-openings.svg)

### What is a controller profile?

A Game X profile links one reviewed controller to a private test environment. Your Codex credentials and game login stay separate.

| Part | What it contains |
| --- | --- |
| Signed update | The optional `Update-03.gx` file contains a revision number, the controller digest and a signature. The [profile loader](../ui/GameXProfile.cs) verifies them. Without an update, Studio checks the built-in digest of the base controller. |
| Controller and environment | The [controller](../games/strategy/lab/controller.ps1.in) identifies the intended application and tools, the approved test connection, supported actions, calibration and expected versions of the runtime and capture binaries. |
| Local history | [Recent attempts](../ui/VillageRecord.cs) are stored separately. Restoring those records does not enable input. |

On a new PC, first try the included sample. For control, use a separately enrolled controller that matches the installed build and test environment. Copying an old update file alone cannot authorize a different build.

| What Studio shows | What you can do |
| --- | --- |
| Field lab with no private controls | Use **Try sample**, **Open screenshot** or **Watch window…**. No account, private profile or model is needed for the sample. |
| The controller expects a different runtime | Continue observing in **Field lab**. Ask the lab operator for a profile qualified for this exact build. Compatibility is checked before any army is scanned. |
| Controls are available, but the army differs | A compatible **Experimental** controller can read 2–26 visible slots, work left to right and use an observed boundary. Unknown quantities get a single attempt. An active hero or an empty slot can be skipped. |
| GX-30 or red entries | The current controller source tries a wider view before deployment when the field is clipped. Check the zoom steps in **Live view**. If the emulator ignores the wheel, zoom out and use **Fight here**. [How Experimental handles a missed tap](../games/strategy/lab/README.md#experimental-attack). |

A controller can recover some missed deployments by checking a positive count on later frames. It cannot infer an unknown spell or ability from a slot number. An issued command, an observed change and a final score are separate events. See [the decision rules](../games/strategy/lab/README.md#experimental-attack).

#### Reproduce a mismatch without a game

From the extracted Build 34 folder, run the two commands below in Windows PowerShell. The first runs the Rust reader on the supplied scene. The second runs the [controller decisions](../tasks/Test-VillageObservations.ps1) with synthetic observations and replaces input with a recorder.

```powershell
powershell.exe -STA -NoProfile -File .\tasks\Test-StrategySnapshot.ps1 -Root . -Measure
powershell.exe -NoProfile -File .\tasks\Test-VillageObservations.ps1
```

In one test the saved stack says 17, while the bar shows four cards and the second slot is spent. The expected order is **1 → 3 → 4** in either mode. A second case starts with three units. One missed placement leaves one unit. Later reads confirm the remainder before a fourth command. A pass checks the decisions against those inputs. It cannot confirm deployment on another PC.

Build 34 ships the [public reference data](../games/strategy/lab/reference/), readers and controller source. Keep private calibration, target bindings, keys and signed updates with the lab operator. Moving a Git checkout to a different PC does not enroll that PC.

### Run a private attempt

**In the development source**, the local **Fight here** button uses the cards still on the field when the controller supports live cards. Leave the troop bar and the red battle button visible. Earlier guest controllers also use live cards for **Random village** if they lack training series support. Studio labels this path **Live cards**. It can miss orders. A joined battle is excluded from opening lessons.

A matching updated controller can report a complete result panel that contradicts a higher live estimate. Studio shows both readings after three matching observations. This report never authorizes a return action, a successful outcome or an opening lesson. Older controllers can still report an unavailable final.

On controller 0063, equipment icons can hide the middle of the troop bar after heroes deploy. The updated controller source checks the outer sections across two fresh frames. This requires a matching signed profile. The multi-scan timings below apply to the standard planner.

**Watch window** works independently of the signed control profile. The following actions require a separately enrolled private lab with the matching controller, capture binary and runtime. A missing or mismatched profile leaves the read-only lab available. Installing Studio alone does not enroll a game.

**Random village** requests one ordinary match in the private simulator. Studio times the search separately. With the updated private profile it can keep waiting while the loading screen remains visible. If the search times out and an untouched field opens later, use **Fight here** to check that field without starting another search. Move the pointer or press Esc to take over.

Before sending troops, **Random village** compares up to six recent scans. **Live view** shows how many agree on the approach. For the matched 17-unit air line, agreement includes both ends of the line. The review takes at least 6.4 seconds from the first usable plan and allows up to 9.6 seconds for a narrow edge or uncertain lineup. Other groups get 2.4 to 4.6 seconds. All extra waiting ends at 19 seconds on the field. A new scan must confirm the approach. On a timed field **Fight here** skips the extra wait. On an untimed field it can widen the view and compare fresh approaches for at least 2.7 seconds when the scan budget permits.

### Can it learn in the background?

With a matching private controller that supports training, select **Experimental → Default**, turn on **Keep playing** and choose **Train on villages**. The series covers 3, 5 or 8 ordinary searches. Each costs in-game gold. **Ctrl+F10** stops the series from another app. A changed window, missing troop evidence or uncertain final ends the run. **Random village** still plays once.

Open **Watch & review** to enable **Remember verified openings on this PC**. The selector compares damage and stars for wide and focused attacks. **Live view** shows their sample counts and next choice. [What counts as evidence](../games/strategy/lab/README.md#train-on-villages).

### How does an attempt qualify for comparison?

Studio separates the last visible meter from the result panel. If Windows misses a small green number, the [reader](../games/strategy/lab/controller.ps1.in) checks the centered digits and percent sign independently. A score needs consistent stars, a complete return button and three agreeing observations on the same connection. An uncertain result stays out of timing comparisons. [One loss and the optical replay](BENCHMARKS.md#when-the-total-disappears-from-text-recognition) illustrate this distinction.

If scaling obscures a word, the reader checks the return button on the source pixel grid of the same frame. A [narrow window replay](BENCHMARKS.md#a-narrow-window-with-an-18-result) shows how a missed score can persist even when the last meter reading was accurate.

If both edges of the percent sign appear twice, the reader checks the source dimensions and compares the duplicated columns byte for byte before checking the sign. This only affects the sign. The number still needs its own reading.

The **Selected** line lists confirmed card switches. In the compact single row, the reader supports visible `1 2 3`, `Q W E R` and `A S D F G H` labels, including reassigned keys. The card determines the role. The key alone never identifies a hero or spell. Unknown or conflicting keys leave the mouse path available before selection. If selection is uncertain after a press, the owner withholds placement.

**Confirmed** counts observed changes in supply. A selected card may still have its full supply. The key summary clears at the next attempt and stays out of saved history.

### What happens after the reserve lands?

The controller compares the damage meter and movement across fresh frames before deciding whether to reinforce, change direction or wait. Every observation checks for operator takeover. The stop check reads the session start time directly from script scope. A local damage reading cannot change that threshold.

A [supervised run and regression check](BENCHMARKS.md#stop-during-the-reserve-decision) explain why a run could stop after all primary units landed.

### Why keep a field with one clear approach?

A themed backdrop can interrupt three sides of the visible boundary. When only one outer edge has strong support, the reader looks for a continuous segment on all four sides at a compatible scale. Only the original well-supported side can supply a landing. The private controller gives a sparse view three observations and keeps a complete plan in view while it checks the troop count. The next frame must still support the route. An inconsistent count stops the attempt.

A [failed attempt and its replay](BENCHMARKS.md#recovering-one-approach) illustrate the difference between planning a route and completing a deployment.

### When does the hero join?

**Army first, then heroes** also applies to **Random goblins** on a recognized air formation. The private 17-unit air formation commits the entire stack without a reserve. Rust compares stretches of the visible edge and tries to separate units likely to converge on the same first target. **Live view** reports the number of landing points and possible targets. These targets are estimates from texture, so several can belong to one building. If only one landing is clear, the wave uses it. No points are filled in between observed sites.

**If a plan is missing**, check the last scan in **Recent private villages**. No exterior entry means the current edge has no clear landing. If entries and comparisons are present, keep the field still and the full leading card visible. The confirmed air line uses the same edge across three scans. It can finish without waiting for an unused reserve split. A final fresh observation must still confirm the center, both ends and the leading stack. **Fight here** retries the visible field without starting another search.

The leading card stays selected throughout the wave. The last unit lands at the measured center. Once the counter reaches zero, the fourth portrait follows first for this roster. The other three follow in the order 2, 1, 3. The supporting pair and spells wait for these turns. Live view places the boost before or after the supporting pair. Other supported formations keep their earlier order and can follow a reserve entry. The game controls movement after deployment.

**Live view** shows card selection, orders and health readings separately. Each card gets one placement attempt. A missing health bar leaves that order unconfirmed. In this formation the fourth portrait has a mode picker. ReflexCore uses its verified shortcut, or skips the card when the binding is unclear. In the air line, it selects the three other portraits directly. Each selection needs two new readings before placement. In screen order, **Held** means no placement, **Sent** means an order without a confirmed bar and **Health** means the bar appeared. A dash means no reading yet. If the first shortcut or portrait is unclear, the next hero can still get an independent check. If the group itself is ambiguous, placement stops. Ability checks use only the health of the corresponding hero. Skins can change a portrait. Continuity within one attempt does not establish a hero's name, equipment or attack type.

Earlier profiles can still show the following movement decisions.

- **Cover now** means the main wave is already moving inside the chosen entry as damage rises. The controller counts progress seen while the last troops deploy, then checks the meter again. A change of spell target can leave a protected entry open. The controller checks the first hero before healing, then confirms cover again after selection. If the quick scan finds a busy approach, it lets healing go first and checks the field again. A possible deployment, unclear identity or an attempted selection rules out a second attempt.
- **Waiting for fresh cover** means no hero key has been sent. If the approach stays busy after healing, Studio can watch for up to 12 seconds. It needs a new rise in damage and an advancing group with a quiet entry. An uncertain card ends the wait.
- **Support incomplete** can appear alongside a final score. If the camera reference weakens after the last reserve, Studio can stop all input and keep reading the same private battle. It never uses the incomplete support sequence to choose a future spell timing.
- **Entry 2 → 1** means the original route faded or became exposed during support. After a rise in damage, three matching frames can identify one clearer route. A planned flank stays on its original side. Selecting the card locks the route.
- **Waiting before selection.** A single burst of activity on the boundary can clear. If damage was rising, ReflexCore can wait for three new views of a group farther inside and a fresh damage reading. A second burst or a lost track keeps the hero in reserve. The wait fits inside the original 1.8 seconds.
- **Hero held** distinguishes a changed portrait, a possible short health bar and missing neighbors. If only a neighboring card disappears briefly, the controller waits for a fresh match before selecting. A quiet boundary needs sustained activity farther inside the same approach. A busy edge, weak movement, a retreat or a change of side can cancel the release even after selection.
- **Hero order** means the controller sent one placement. It looks for the health bar in three subsequent frames and separately checks whether the strongest activity moves deeper on the same side. A dimmed card with a health bar blocks further use. Unknown equipment stays unknown.
- **No confirmed health bar** ends the decision without retrying. A higher damage reading cannot substitute for the missing bar. Only the result screen supplies a final score.

With a compatible signed profile, **Watching hero health** compares the visible health bars of the heroes whose deployments were confirmed. Each bar has its own baseline. The watch can keep following a shorter strip on the same portrait. A newly seen short strip is insufficient to identify a deployed hero. If several shrink at once, the lowest remaining fraction takes priority. After one press, the watch waits for that card to dim while its health is still visible. When the deployed portrait differs from the roster, a recent view of that same portrait and its raised bar can confirm the visual change. An unclear result stops further presses. The entire group shares a 16-second window after the final pair.

The [fixture results](BENCHMARKS.md#one-hero-decision) cover the decision and the observations. Eleven [controller cases](../tasks/Test-VillageObservations.ps1) used simulated input. Three pressed once and eight held, including a brief drop and an expired session check. Two group cases checked priority, the action limit and exclusion of an unconfirmed card. These checks do not establish an ability effect or a better battle result. Pets and siege deployment remain outside this decision.

### Why did the archers change direction?

After the main stack is spent, watch **Current attempt**. Each archer needs two matching readings of the selected card, a stable damage reading and sustained movement inside a quiet boundary. ReflexCore compares the original entries again before the second drop. **Entries 2 → 1** means the two confirmed drops used different approaches.

If activity fell back after the hero joined, ReflexCore avoids that entry and nearby overlapping lanes. If the hero order went unconfirmed, it holds both archers. If only the first archer's count changed, the second stays unconfirmed. The [controlled cases](BENCHMARKS.md#redirecting-the-last-two-archers) show why a hold can be the right result.

### Next private lab work

1. Measure the decision on fresh authorized attempts. Use health, nearby threats, troop movement and remaining time to decide whether to activate a confirmed ability. Verify the effect before spending another action.
2. Identify equipped pets and their supported effects. Keep an unknown pet out of the forecast. Distinguish an equipped ability from one already spent.
3. Learn defensive range, attack intervals and projectile travel from timed observations at a known scale. Carry uncertainty across camera motion. Reject a range estimate when the map cannot be calibrated.
4. Predict where a group will be when a spell takes effect. Weigh coverage, duration, remaining charges and overlap against waiting. Compare each forecast with the next observations.
5. Extend the visible hold and outcome reasons to the remaining roles. Keep damage observed during play separate from the confirmed final score.

These are planned experiments. The current reader does not establish pet identity, ability timing or a general combat simulator.

### Reading Live view

In the private air formation experiment, Rust checks the available cards and compares activity along the selected approach. It can suggest support where nearby groups would share one area. When two measurements agree on the field scale, the diagram projects a five-tile radius. The boost lasts an estimated 18 seconds and healing 12 seconds, timed from the order. The display waits for inventory feedback before showing an estimate. Without a reliable scale it omits the outline.

A counter decrease indicates spent inventory. The estimate cannot establish which units benefited. Only a separate stable result panel can supply a final score. The timing comparison uses completed attempts with compatible rosters and approach counts. This experiment does not update model weights.

After the reserve, a rising meter and continued movement favor the active approach. If the meter holds steady, Rust can suggest a quieter flank from the original entries. The controller checks again after the healing decision. A new group on the opposite side cannot confirm the predicted advance. These observations require a separately enrolled profile. Their effect on win rate is unknown.

### Start one private attempt

Select the enrolled window in **Studio → Strategy Games**. Open **Live view** before starting to see entry groups, the field boundary and the latest counter.

- **Random village** starts one ordinary search from home, the Battle menu or My Army. This uses simulated gold. The controller does not choose ranked play or skip opponents.
- **Random goblins** opens Single Player from home or uses the visible campaign map. It picks one of the visible, unselected orange circles and looks for the Attack button under that marker. If no eligible marker is visible, move the map and try again. This requires the signed `Campaign/1` profile.
- **Fight here** uses the field you already opened. On a fresh solo map, leave **End Battle**, the **0%** damage meter and the troop bar visible. A timer is optional. This requires `OpenField/1`. Neither solo route starts an ordinary search.
- **Stop**, Esc or moving the pointer takes control back. Neither action starts another match.

Both actions use the local Rust planner. The **Rust only** switch belongs to **Practice**. The first stack is read again before orders are sent. A changed label can advance a bounded wave, but only a numeric observation updates the confirmed total. A missing confirmation can stop the attempt with `GX-33`. A final score requires a separate result screen. See the [private adapter](../games/strategy/lab/README.md) for limits.

### Observe without playing

Open the private practice window on the army screen. In **Strategy Games → Watch & review**, choose **Watch in Oracle**. If the window list is empty, the button checks once for a newly opened window. If several are available, select one yourself. Studio checks the selected window again before starting. An outdated selection requires **Refresh windows**.

Open the field in your simulator. In **Project Oracle**, the overlay marks an observed boundary with dashes, visible patches with dots and proposed approaches with rings. Hover over the estimate for the halfway comparison and the slowest case. Choose **Stop observation** to review the last three events after a reserve decision, including in compact windows. The image and current proposal clear immediately. Selecting another source or starting again clears the timeline. Scouting cannot start a match or deploy units.

**What to watch.** On English screens, Scout can pick up an army menu or search, then a preparation caption. It shows a local time estimate only after observing that transition and a field edge. It counts from the previous observation and leaves a 1.5-second margin. Attaching late supplies no new timer. A running caption, replay, result or interruption retires the opening. Start a new observation for a new session.

**Read the opening plan.** Start Scout on the army screen. If a timed opening follows, **If x27 alone** asks how to use 27 interchangeable units. Rust chooses the largest repeated count, breaking ties from the left. It rounds the reserve up, distributes the rest in whole units and excludes empty groups. It compares up to 12 placements using the same reserve and scores delays at each approach. Large rings show the entries for that split. The tooltip keeps the original percentage plan for comparison. Other stacks are excluded. If the count or time window is uncertain the ordinary percentage estimate may still be available.

An `xN` must repeat inside one measured slot. The bar alone cannot tell Scout the army size. These partial counts do not identify troop types. The tooltip describes the Rust comparison and whether a previous plan was used. Practice history distinguishes a final score with a matching request, action and recheck from an older result. That distinction does not imply a model update.

**Follow a running field.** Start **Watch in Oracle** on the army screen and keep it open through preparation. During play the route map disappears. When Scout can read the same English **Overall Damage** caption and a single percentage beneath it twice, it shows the HUD value. With **Light on dark** enabled, an empty area below the caption can get one closer read from the same frame. A fragment or conflicting reading prevents that retry. A late start can show a current reading without a time estimate.

After a witnessed opening and five seconds of reliable readings, Rust freezes two forecasts for the next five seconds. One holds the last value. The other extends the recent rate. The next check displays the selected prediction alongside the new reading. The closer method guides the following interval. Ties keep the previous choice. Hover over the comparison to see both estimates. A lost caption, interrupted tracking, a falling percentage or a missed check discards the comparison. The viewer keeps only the current interval and last comparison in memory. An on-screen 100% cannot settle a score or train a policy.

**While the field is running**, the lower strip can remain visible after the boundary disappears. A message such as **Bar change  x27 → x12** means one repeated count fell while a second count stayed in place. It fades after five seconds. Missing slots, multiple changes, a new window or a gap cancel the comparison. The viewer cannot tell what caused the change.

**After a count drops**, Scout compares the HUD at the change with the next confirmed reading under the same caption and stable strip. It keeps that first check visible while revising the suggestion. A single flat reading calls for waiting. After two flat seconds, Scout suggests reassessing with at most half the remaining count, capped at the previous drop. A new gain keeps the reserve. At 100% planning stops. A missing caption, conflicting counts, a falling meter or a tracking gap invalidates the follow-up. The display shows a sequence of observations. It cannot attribute the change to a particular unit and never deploys the suggested group.

**Follow the first change.** Start **Watch in Oracle** before opening a field. If the planned counter first drops as the preview closes, Scout checks the new amount twice against the same slots. It needs a second counter that stayed in place and an uninterrupted window at the same size. The label **Opening** means the first confirmed battle reading is the starting point. The earlier percentage is unknown. A later reading can change the suggested amount while protecting the planned reserve. The preview map is retired when play starts. Missing counters, a changed source or an ambiguous transition cancel this comparison.

**Same counter** marks a later drop in that slot. Scout starts a new check and keeps the original reserve even after the first suggestion leaves the screen. For example, with 9 protected and a drop from 12 to 9, the remaining suggestion is zero. Another slot cannot inherit this protection. The number alone cannot identify a unit or explain a change in damage.

**When a counter looks like text.** On a generated Windows practice panel, full-frame OCR returned `XIO` for `x10`. Scout lost the comparison after the drop from 12. During a continuous battle reading, Scout can now try a single close-up of a previously measured slot. It widens the blank space between the marker and the digits in memory. It accepts a separate marker and a complete number only when their positions and glyph widths fit. The usual second frame and companion counter are still required. Joined glyphs, ambiguous results and missing counts can still interrupt the comparison.

**Prior limit** shows what was still available immediately before the count fell. If Scout suggested up to six and the same count fell by four, at most two remain until the new five-second check. If the previous meter first rose after 3.25 seconds, Scout waits at least that long before reconsidering those two. A further drop during a hold cannot renew the limit. Hover over the estimate for the figures. A gap, changed companion counter or expired reading breaks the comparison.

**Compare waits.** In **Strategy Games → Watch & review → Watch in Oracle**, follow two successive drops in the same slot. Once the first drop has a confirmed later meter rise, **Meter timing** shows two predictions at the second drop. One uses 2,000 ms. The other repeats the previous wait. The first repeated increase above the new baseline settles both. Lower absolute error wins. A rise on the drop frame belongs to the baseline.

For example, if the previous wait was 800 ms and this rise took 1,400 ms, both errors are 600 ms. **Stop observation** keeps the last comparison and counts unfinished predictions as unavailable. A missing companion, scene change or gap over 1,300 ms can interrupt a pair. A flat meter without a later confirmed rise has no measured delay. A new observation clears the totals. Scout keeps these numbers in memory. The comparison does not change the reserve, identify the cause of progress or train a policy.

**Watch the reserve.** After a visible gain, the early estimate can shrink or fall to zero without declaring the five-second check complete. At the drop, Rust fixes the five-second target needed to reach 100% at a steady pace within the remaining local budget. The tooltip separates that target from a forecast based on the previous interval, when available. The first reading 5.00–5.65 seconds later settles the check. A late or missing reading gives no verdict. The local three-event timeline keeps the count change and first confirmed reading alongside that check, even when the live suggestion changes. In short windows hover over the frame details. A new observation or window selection clears the timeline.

For example, if the flat-time limit is six units and the meter gained two of the three points needed, the revised limit is two. On pace, Scout keeps the whole reserve. A fresh gain resets the two-second wait. The estimate expires ten seconds after the drop or sooner if the evidence breaks. No unit type or deployment is inferred.

**Watch the next two readings.** Keep **Watch in Oracle** running on the same field. At the five-second check Scout saves both the previous limit and the new limit. Hover over the estimate for the first confirmed reading after the decision. **2s recheck** uses another reading 2.00–2.65 seconds after the decision. The target uses the original clock and rounds once. A rising meter keeps the reserve. A flat meter below target can reopen a smaller proposal. If the meter rises again, **Progress resumed** withdraws that proposal. The timeline keeps the original comparison.

For example, after a drop from 27 to 12, the meter starts at 30% with 179 seconds left. At 5.1 seconds the meter reaches 32%, so Scout keeps all 12. At 7.1 seconds it still reads 32% against a 33% target. With a limit of six and one point of three still needed, Scout suggests at most two and keeps ten. The opening reserve remains protected. With a missed window, a new counter or a broken track there is no follow-up verdict. These readings cannot tell which group caused a gain.

**Even pace** is the percentage needed at the next check to reach 100% at a steady rate within the local time estimate. Compare it with the forecast, then watch **Expected** and **Read**. The game clock and the final score still come from the game.

**If a scan stops.** `GX-02` means Studio could not confirm the private session. Check the emulator connection. For a separate, read-only view choose **Watch in Oracle**. After a successful session check, if the private reader fails to start, **Scan only** can use Scout on the same window for up to six seconds and return a scene summary to Strategy Games. Stop or leave the page to cancel. No game input, score or model call follows from the summary. Battle, Bridge and failed session checks never trigger this recovery.

**Compare routes** is available under **Project Oracle → Read text** for a selected 16:9 view. The optional ROW2 request reuses the same frame and worker. It compares a one-group baseline, beam search and a rechecked split under delayed movement. The result is relative work over visible features. Nothing here identifies units, predicts stars or issues input. ROW1 and FS01 keep their existing formats.

**One group stalled** asks how much of the field the plan could still cover if one group made no progress. The deadline is the same one-group baseline for every proposal. Hover over the estimate to see the response for each group. A change must improve worst-case coverage and add at most 5% to both ordinary and delayed work. The observer never deploys the reserve.

**Plan only** and **Scan & Battle** compare the current plan with up to 16 recent results per exercise. A median needs at least three matching final screens with linked requests, attempts and scores. The live pace estimate uses recent damage changes after confirmed deployments. It expires on interruptions, a new wave or 12 seconds without a new damage reading. It assumes the observed pace continues. A full-clear estimate has no authority to mark a battle complete.

With **Rust only** off, Studio prefers the local model. It can select Rust before a run if the last three trials of each planner form three matched pairs for this profile and exercise. Rust must win every comparison on stars then damage, with at least one star advantage. Fallbacks and incomplete pairs cannot justify a switch. Auto requires support on both exercises. This selects a planner from past outcomes. The controller still scans the current field. No action sequence is replayed.

**GX-94** means the worker stopped without a specific error code. If Studio says it stopped before capture, no field reached the planner. Check the private session and choose **Scan only**. Never repeat a deployment on the strength of a missing result.

Only a PC with the enrolled Game X lab profile can run this experiment. The public installer and source checkout exclude private bindings and enrollment. The ordinary **Project Oracle** page remains read-only.

1. Restore the authorized solo window. Open **Studio → Runtime → Strategy Games**. You can also enter `strategy games` or `game x` in Overview or Agent. Opening the page sends no input.
2. Expand **Practice**. Leave **Auto-detect** selected to use an open practice field or the first supported practice. To choose a specific exercise, select it before starting.
3. Open **Live view** before starting. Adjust **Edge**, **Targets**, **Entries**, **Logic** and **Pin**. The panel follows the same request as Studio. The diagram shows the last scan. It cannot track individual moving units.
4. Choose **Scan & Battle** and release the mouse. Studio checks the private session and the visible screen. It can find an exercise, open it and play one attempt. A small window may temporarily expand to read the lineup. The controller checks a fresh field before deployment. **Stop**, mouse movement, Esc, minimizing Studio or leaving the page interrupts control.

**Reading a run.** The highlighted step follows accepted session events. In **Logic**, compare the chosen group count with the closest competing cost. Lower costs rank first. The model can choose a higher-cost alternative. The bar counts visible deployment changes. A planned wave adds nothing to it. An early ending can leave part of the bar empty even after a confirmed win. Only the final screen settles a score.

**Wheel behavior in the lab.** Before starting, scroll over the list in short steps and watch for different headings. Over a field the wheel can change zoom. Wait for a stable view with the outer boundary visible. During an automated zoom step Studio hides the previous outline and scan age until a new reading arrives. The separate World State hint does not drive the private controller.

**Try a saved attack with the game closed.** Open **Strategy Games → Study attacks**. Choose a dated entry. Studio sends the three saved costs and up to 15 earlier eligible observations to the [Rust reviewer](../src/world/route_study.rs). It withholds the recorded choice and score. Choose **Show outcome** to see what the original attack actually achieved. Only the group count is reconsidered. The original costs describe that scan, not new simulations. If the splits differ, the alternative result is unknown.

- A case needs a matching attempt and final screen within the recent history window. Older records without a request can be reviewed but never teach the selector.
- Earlier examples must have finished before the case started. Studio checks the request, applied change, source, profile, exercise, layout, recheck, mode, candidate count and costs. The most recent qualifying example fixes the remaining policy settings. The held choice is never used to find similar outcomes.
- The cheapest split wins ties by fewer groups. Another split must beat it in each of the latest three paired results on stars then damage, with at least one star advantage. Ambiguous challengers leave the default unchanged. The damage median needs three earlier results for the selected split. These are observational comparisons. Nothing changes the live policy, weights or scores.

**Review without control.** If the lab has a local observation excerpt, select **Review scans** instead. Pick a scan and playback speed (0.5× to 4×), pause or restart it. Toggle the edge, coarse texture features and proposed approaches. The circles and reserve split describe one geometric proposal. Features have no confirmed building types. Scans are separate from practice history, carry no image or game result and cannot start a run. Opening Live view or starting a request closes the recording.

**Inspect one change.** Choose **Scan 1** or **Scan 2**, then **Replan → Next change**. Playback pauses at a decision. **Previous** and **Selected** compare the two routes when Rust made the choice. **Next view** shows how switching and keeping that particular route compare one observation later. Lower estimated work is better. If either route disappears, the comparison is unavailable. Use **Next change** again to step forward or wrap to the first change. Switching recordings cancels a pending plan and starts the original recording.

**Should Rust switch now or wait?** Choose **Compare timing** on a saved scan. Studio pauses at the first deferred switch, if any. **Show immediate** and **Show wait** keep the frame fixed. **Next decision** steps through switches and deferrals. **Stored plan** returns to the original recording.

The trial waits only when a competitive route still fits the field and the alternative costs more delayed work but covers more patches if a group stalls. Rust must independently choose the same alternative again, including order, shares and reserve. A gap or a missing match clears the pending option. The comparison scores both incoming plans on later views. A lower work estimate and better stall coverage can favor different choices. This option stays in replay.

### Auto-adjust

**To try it without a game**, open **Strategy Games → Field scan → Try Auto-adjust**. Studio pauses at the earliest switch with both plans available on the following view, regardless of which one scored better. If none qualifies, it can still show a change without a verdict. Read the group sizes on the rings. Drag **Recorded frame** to inspect nearby views. **Next change** skips to a different decision. **Stored plan** returns to the saved observations.

The original recordings contain geometry only. **x27** supplies a hypothetical count. Press **x2**, **x12**, **x27** or **x60** to recalculate without leaving the selected frame. **Review scans → Auto-adjust** opens the same experiment. Both entry points require a saved scan. They cannot reconstruct a live progress check.

**To test an unfamiliar field**, open the field in your authorized simulator. Choose **Strategy Games → Watch & review → Check six frames**. Keep the edge and bottom bar visible until capture stops. If the window list is empty, the button checks once for a single matching window. The same test is available for a selected source under **Project Oracle → Test this field**.

If a counter keeps its identity and quantity across all six views, Studio automatically checks the largest such stack. It opens the earliest switch with both options still observable one view later. If the proposal stays the same, look for **Kept** and a later check on view five. Choose **Next change** to step through switches. **Auto-adjust** toggles the independent per-view estimates. **As observed** restores the original proposals.

Without a stable count, Studio keeps the percentage plans. The **Opening scenario** menu also offers **What if x2**, **x12**, **x27** and **x60**. These calculate a split for a hypothetical number of interchangeable units on the six views you just captured. Simulated values cannot grant control or stand in for observed counters.

**Reading the result.** Rust keeps the initial reserve and tests up to 12 whole-group proposals per view. The previous groups and a one-entry alternative must match their own original positions on the new diagram. A bearing can change as the center shifts. Changing a displayed direction alone does not count as a new decision. An unavailable route contributes no win or loss.

Lower delayed work is better. Early coverage counts patches reached by halfway through the ordinary one-group workload on this view, taking the least favorable movement and delayed-start cases. Rust switches only for at least 5% less delayed work or better coverage. Neither delayed work nor coverage may worsen, and ordinary work may rise by at most 5%. If an entry disappears, the planner proposes a fresh route and marks the gap. A broken observation sequence resets the comparison.

**Next view** compares the adjusted split with the split Rust could have kept. When Rust kept its plan, the comparison uses a single group. Lower work and higher early coverage are better.

**Next work vs single** covers proposals that have a following view. **Switch vs keep** appears when the plan changed. It counts only those changes, including the final one. Each change needs both original routes on the next view to count as lower, tied or higher work. Missing pairs and changes on the last view are **unrated**.

If only one route can still be checked, Studio names it and shows its work and coverage. For example, **Adjusted route unavailable** followed by **Kept** means the estimate belongs to the old split. The new view may suggest a different plan, but that plan cannot replace either side of the check. A missing observation, a new sequence and a final view have separate messages. None of these estimates establishes battle damage or trains a policy. The existing Rust observer owns the calculation. Stopped reviews omit stored proposals and never enter the practice input path.

The test stops after six consecutive proposals or 20 seconds. Pick a view to inspect its map, distribution and reserve. The first outline is partial. A missing edge is unknown space. Closing the review clears the sample. No inputs or pictures are saved.

**Try another opening.** Once capture stops, use the second menu to choose **Replan now** or **Wait one view**. Keep the same view selected to compare the routes. **As observed** restores the original proposal. If the same counter was visible with the same quantity in all six views, choose **Only xN** to see whole groups and reserve for that quantity. Two equal counters give one option. Counts are never added together. Unit roles remain unknown.

**Why a visible map could stay at 0/6.** A stopped reader used to clear route comparison during startup. The trial and Scout now enable the same controls in order. A separate dense-field case with 47 possible entries exhausted all 2,048 split evaluations before the last search layer finished. The planner now reuses travel estimates across allocations and narrows its beam on busy fields to leave room for all three group counts. It still rejects partial comparisons, including a missed time budget. A complete bounded search can miss a stronger route outside the beam.

**Does replanning help?** On each later view Rust compares two plans chosen earlier. One keeps the initial split and entries. The other carries the last proposal. Both must match the new geometry. Lower delayed work is better. The first comparison checks that identical plans agree. The totals exclude this check and report missing entries separately. A gap or a limited search resets the comparison. The displayed route for the current view cannot score its own prediction. The result describes estimated workload, with no battle verdict or weight updates.

**Replan a scan.** Press **Replan** in the recording window. The [local Rust reviewer](../src/world/visual/field_review.rs) works forward through the clip without the stored choices, timings of the original planner, scores or future frames in a decision. A ring shows a current proposal. When the previous plan still fits, both delayed work estimates use the same new view. A smaller value means less estimated work. The planner can also keep more coverage in a stalled group scenario. A gap, scale change or missing edge can break continuity. **Stored plan** restores the original recording. Live Scout reports the same recheck for its percentage plan.

The offline input consists of the recorded 30 × 16 edge, feature and approach masks, relative time, tracking count and bar spacing. Cells can merge distinct patches. Each dot counts as one patch of uniform width. Terrain is unknown. The [replay](../games/strategy/review.rs) shares ranking and delay calculations with Scout. It cannot reproduce the original pixels, authorize a move, infer stars or add an example to attack history.

The [field study](BENCHMARKS.md#field-observations-without-an-exercise-label) evaluates unfamiliar layouts offline. Live scouting also accepts layouts without an exercise label. Only two calibrated exercises support control under the existing private profile. An unknown screen can still stop a live request before a plan.

**Find practice** stops at the exercise so you can open it yourself. **Open practice** and **Play again** can fit the camera but stop before deployment. Replay requires a matching result. Nothing schedules a rematch.

**Scan only** and **Plan only** never reconnect, resize or send input. For a preview, use a visible 16:9 window and zoom out until the boundary fits. A width of 960 pixels or more gives clearer labels. On an identified inactivity prompt, **Find practice**, **Open practice** and **Scan & Battle** can try one reload. A new private connection and fresh observations are required before continuing. Unrecognized dialogs, ambiguous windows and missing authorization stop the request.

**Rust only** skips inference and uses the lowest current route cost. With the switch off, the local model can choose among three alternatives. If it is unavailable or its proposal is late or invalid, the controller can fall back to local ranking. Cancellation takes precedence. Live view identifies the chosen source. Lower route costs rank first under the planner's heuristics. Scores are not win probabilities.

**Reading the numbers.** The native timer starts after the frame is read. It includes field interpretation and ranking. Capture, process launch, model calls and execution have separate costs. Session updates can be sparse during a battle. The diagram keeps the last scan. Only a compatible profile that recognizes an explicit defeat can report a zero-star final.

**Start from a local client.** With MCP on, choose **Allow Bridge once**. This grants one Rust-only request for the selected exercise and window for 90 seconds. Use [submit_practice](MCP.md#one-private-practice). If you copied the request or switched windows, return and choose **Start request**. You can close the requesting client after acceptance. Keep Strategy Games open. **Stop** revokes a pending permission or stops the running worker.

Both entry points use [one Studio owner](../ui/PracticeOwner.cs). It reserves a request before taking control. The last 96 request IDs, intent digests, timing observations and settlement checks are kept in `practice-requests.v1` beside the existing history. A final requires a matching attempt. Missing or inconsistent settlement remains unresolved. Studio never restarts it automatically. A repeated request can return the original result. It cannot grant another attempt. The [inert Bridge check](../tasks/Test-PracticeBridge.ps1) covers client loss and interruption separately from the live study.

**Attempt history.** Each completed **Scan & Battle** request can save one local receipt in %LOCALAPPDATA%\ReflexCore\practice-attempts.v1. The latest 96 requests include failed starts and interruptions. **Scan only** never increments this count. Change the selected exercise to filter the summary. Studio shows final-screen counts by decision source, stars and damage, and reports attempts without a final separately. Averages use confirmed finals only. A matching exercise, profile digest and initial map fingerprint can show a previous best. This is a match of coarse visible masks. It does not identify a village or replay an old plan.

Receipts store elapsed time, signed profile fingerprint, numeric exercise and run identity, compact plan and costs, observed deployment changes, fit and reload counts, result and stop stage. They contain no window title, screenshot, account, prompt or raw pointer trace. The summary describes this PC's recent requests, with no neural weight updates or automatic retraining. A mismatched or damaged history is left untouched. The separate score file remains readable by the previous build.

**Profile compatibility.** The third profile revision binds a SHA-256 base and a P-256 verifier to the GX1 protocol. Optional updates must have a signed revision and digest. Studio chooses the filename, verifies the file and keeps it locked through execution. An invalid selector fails closed. The lab publisher and all private controller files stay off GitHub. [Protocol tests](../tasks/Test-StrategyGames.ps1) exercise signature rejection and one-time recovery. These checks do not establish an in-game result.

The diagram is a coarse reading of a 960 × 540 capture. A red mark represents an observed edge. Dots show candidate exterior entries and rings indicate the selected fronts. Missing marks do not imply free space. A changed roster, zoom, uncertain boundary, interrupted capture or unconfirmed expenditure can stop the attempt. The adapter uses the shared Windows capture and model provider, a local Rust planner and an English-language calibration. The model chooses among bounded options. It cannot supply coordinates or commands. Python is unnecessary during play.

**Practice history on this PC** keeps the latest 16 observations and the best final per exercise. A stable in-battle percentage can survive an interrupted attempt. Only a separate, repeated final screen can set a best score. An operator report stays labeled. Observations do not establish game-side stars, unlocks or a count of distinct wins. The local file `%LOCALAPPDATA%\ReflexCore\practice-results.v1` contains opaque request IDs, timestamps, exercise numbers, scores and evidence types. The Studio profile writes no frames or prompts to history. Repeated checks can observe the same result.

The [source contract](../ui/GameXProfile.cs) holds the enrolled profile open, binds each request to a window, process creation time and nonce, and owns its child process tree. A partial outline can show visible edges but cannot supply entries or authorize planning. Each diagram requires all 16 rows. A score stays provisional until the exact worker finishes successfully. See the [private study](BENCHMARKS.md#private-solo-study), [live panel](../ui/GameXLive.cs) and [receipt fixture](../tasks/Test-StrategyGames.ps1).

## Milestones and evidence

| Question | Evidence required |
| --- | --- |
| M0–M1 · Can we see the selected surface? | Verify the window, process creation time, physical geometry, changing pixels, frame age, resize, source loss and Stop. Verify private session identity separately before input. |
| M2–M3 · What is visible? | Measure recognition and localization on held-out layouts. Reconcile observations in [World State](COGNITIVE-RUNTIME.md). Keep uncertain, inferred and predicted values distinct. |
| M4 · Does a local model change a decision? | Compare typed proposals on changed observations and objectives against deterministic decisions. A proposal grants no authority. |
| M5–M7 · Did an action have the intended effect? | Start with inert fixtures, then verify one supervised authorized interaction before any longer trial. Preserve interrupted and unconfirmed effects. |
| M8–M10 · Does planning or experience help? | Evaluate replanning, alternative predictions and compatible retrieval against independent outcomes. Report prediction error. Track neural updates separately. |

Compare Classic (deterministic), Neural (local proposals) and Hybrid (validated proposals with counterfactual evaluation) on equivalent authorized initial states. Separate visual observations from structured simulator data. Freeze the conditions and criteria before evaluating held-out layouts. Report completion, errors, interventions, latency and resource use including failures. No autonomous encounter, trained policy or transferable skill is established by a working preview.

## Research update 001 — Fresh observation

**Question and hypothesis.** Can the existing selected-window pipeline support a bounded observation view without another capture loop? A modest increase in acquisition rate may reduce the age of delivered frames.

**Implementation and method.** Studio borrows the latest frame through the existing session and coalesces dispatcher work. [The qualification script](../tasks/Test-OracleObservation.ps1) drives the WPF controls against a separate, generated window. An independent capture test used a changing, authorized window at two frame rates.

**Evidence and limitations.** [The measurement record](BENCHMARKS.md#oracle-selected-window-observation) separates helper latency from WPF presentation. Recognition quality, other display scales and permission to interact require separate evidence.

**Next experiment.** Measure local recognition of labels and counters with validated geometry. Preserve missed text and contradictory readings. Do not send clicks on the strength of a proposed coordinate.

## Research update 002 — Recognizing text on a constrained PC

**Question.** How much work can local visual preprocessing remove from the model's critical path?

**Hypothesis.** Resolving small high-contrast labels locally may reduce model input cost. A useful answer must still match the visible state before its evidence expires.

**Implementation.** Studio can submit one bounded frame at a time to the [Rust reader](../src/world/visual/labels.rs). Windows OCR supplies possible words. Rust handles grayscale preprocessing, coordinate inversion, text bounds and observation validity. Studio clears old boxes and checks pixels before drawing them. No model or action is attached to these readings.

**Method.** The [Game X measurements](BENCHMARKS.md#game-x-private-laboratory-test) compare image and compact inputs on a private laboratory screen. They include the installed observation view, an earlier calibration experiment and the procedure for a separate generated-window check. All experiments are read-only toward the observed application.

**Evidence.** On this one example, ten selected words and the instructions used 126 prompt tokens. The reduced image request used 1,122. Model prompt processing fell from 137.54 s to 0.58 s. Model load still dominated the text run.

**Negative results.** Every completed scene classification was incorrect and uncertain. Adding coarse spatial bins changed the answer without correcting it. The model failed on a full-size image and a warm request was refused under memory pressure.

**Limits and next test.** These experiments cannot estimate classification accuracy, establish readiness for input or justify training. Test independently authored layouts and compare reconciled observations against one-frame decisions. Require a fresh readback when validating any delayed proposal.

## Research update 003 — Which labels persisted?

**Question.** Can we follow text in changing frames without confusing a stale overlay or a reconnect screen with the original scene?

**Method.** The [paired Game X run](BENCHMARKS.md#game-x-private-laboratory-test) held the pixels constant within each comparison. The Rust worker now accounts for the estimated text angle and [matches nearby boxes](../src/world/visual/spatial.rs). The Studio inspector groups current candidates by screen region. It shows repeated observations, tentative numbers, neighboring labels and continuity resets. It retains no screenshot history.

**Finding.** Agreement on 21 pairs did not catch a real blank-overlay failure. The generated Studio test exposed it. An independent bitmap probe identified an angle the earlier reader rejected. The revised test measures actual coverage of generated lettering, checks a changing counter and invalidates a link on interruption.

**Limits.** Text may be missed or misread. Sparse image sampling can miss transitions. A repeated label does not prove that the underlying object stayed the same. No interruption screen authorizes a reconnect. The next comparison needs held-out observations and distinct model proposals under a fixed decision budget.

## Research update 004 — Reading a number behind a dialog

The same two small counters stayed visible after the selected application showed an inactivity dialog. [Ordinary text](../src/world/visual/spatial.rs) could read the prompt, while the high-contrast filter missed part of it. The [counter reader](../src/world/visual/counters.rs) found both numbers in 21 paired observations. Those numbers alone tell us nothing about whether the session is active.

The [held-out font test](BENCHMARKS.md#small-counters) was much harder. Only 28 of 192 marked values matched numerically. A narrow digit could be lost or confused with another. Small counters are experimental and excluded from action decisions. The next question is whether a local model can select a relevant, independently reviewed field when the operator changes the objective. See the [OpenCode design review](COMPETITOR-RESEARCH.md#opencode-and-oracle) for the separation between proposals, permission and evidence.
