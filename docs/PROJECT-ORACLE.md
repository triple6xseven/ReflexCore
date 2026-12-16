# Project Oracle

Project Oracle is ReflexCore's experimental research initiative for embodied artificial intelligence, multimodal perception, spatial reasoning, counterfactual planning, verified interaction and continual learning in controlled, authorized digital environments.

The first question is practical. Can a modest Windows PC show an operator what an agent is actually seeing, indicate when that view stops being current and release the source on Stop?

## Observe a window

Use the development build of **Studio → Project Oracle** on a Windows desktop with Windows Graphics Capture and Direct3D. The page is separate from the optional game add-on. Preview 6 predates it.

1. Restore the application you are authorized to observe. Choose **Refresh windows** if it opened after Oracle.
2. Select its process, window handle and client size. Different windows can belong to the same process. Leave observation off if the source is ambiguous.
3. Choose **Start observation**. Watch the preview, frame age, generation, sequence and client-to-frame scale. The resource line measures the capture worker. The Studio footer reports system usage.
4. Turn on **Read text** to outline possible words in the current picture. Try **Light on dark** for bright lettering on a textured background. These controls affect only observation. Text and boxes may disappear when a region changes or expires.
5. Choose **World State** beside the text controls to inspect the position of each current word. A repeat means the spelling and location matched unambiguously on consecutive readings. A possible interruption clears continuity. Reconnect manually if appropriate.
6. For tiny bright labels such as **x27** or **82%**, try **Small counters**. It reads only marked quantities and percentages. Compare the boxes with the original picture. Turn the option off to see ordinary words and interruption hints again. Leave **Light on dark** off for normal dialog text.
7. Choose **Stop observation** to clear the picture and release capture. Leaving the page, minimizing or closing Studio stops it too. Reselect a replaced window explicitly.

Text recognition is optional. It uses the local Windows OCR language pack and the matching native runtime. A missing pack, unavailable worker or timeout leaves observation usable. Turn **Read text** off and on to retry. Check the source size and language if labels are missing. A label is an unverified reading. It never makes a button clickable or confirms a resource quantity.

A hidden or minimized source can pause observation. A frame older than 650 ms clears the view even when the capture worker still responds. A completely static window can therefore produce an empty preview until it repaints. Window identity establishes the source of pixels. It says nothing about who operates the service behind that window.

## Find a field

Use the development build with an installed local Ollama model. Try a window that repaints regularly and shows English labels next to numbers, such as **Countdown 19** and **Complete 64%**.

1. Enable **Read text** and **World State**. Leave **Small counters** off.
2. Expand **Find a field**, choose a goal such as **Time remaining**, then choose **Review fields**. Check the detected labels, units and model. This step runs locally without inference.
3. Choose **Ask local model** for one suggestion. Only the goal, numbered labels and units go to local Ollama. The model can select a row or decline. Look for its choice, elapsed time and token counts. A thicker outline marks the corresponding number in the preview only after a newer matching observation.
4. Choose **Cancel proposal** during a request or close the section to withdraw it. An already submitted generation may finish in the background. Changing the goal requires a new review.

If no fields appear, bring the labels and values closer together on one line and wait for two consistent readings. If the scene changes, review the new reading. You can keep observing without a model. A suggestion cannot confirm the value, click the source or change the selected application.

## Scope of the experiment

This workspace is read-only. It uses [ReflexVision](REFLEXVISION.md#selected-window-capture) and the existing [dispatcher](../ui/VisionFrameDispatch.cs). The picker omits window titles. The viewer keeps pixels in memory and sends no input. Passive observation never calls a model. Only **Ask local model** submits a reviewed field list. Optional [operational logging](../ui/OperationalLog.cs) records bounded lifecycle events without screen content or the selected process name.

Oracle investigates automation in explicitly authorized environments. The separate private study below requires a verified session, fresh observations, scoped capabilities, physical override, Stop and independent effect readback. The research excludes public-game botting, farming, competitive advantage and unattended account progression. Private adapters, service details, proprietary assets, screenshots and raw evaluation data stay outside the public worktree and release packages.

## Strategy Games

Only a PC with the enrolled Game X lab profile can run this experiment. Preview 6 and the public checkout do not include the adapter. The ordinary **Project Oracle** page remains read-only.

1. Restore the authorized solo window. Open **Studio → Runtime → Strategy Games**. You can also enter `strategy games` or `game x` in Overview or Agent. Opening the page sends no input.
2. Leave **Auto-detect** selected to use an open field or the first supported practice. To choose a specific exercise, select it before starting.
3. Open **Live view** before starting. Adjust **Edge**, **Targets**, **Entries**, **Logic** and **Pin**. The panel follows the same request as Studio. The diagram shows the last scan. It cannot track individual moving units.
4. Choose **Scan & Battle** and release the mouse. Studio checks the private session and the visible screen. It can find an exercise, open it and play one attempt. A small window may temporarily expand to read the lineup. The controller checks a fresh field before deployment. **Stop**, mouse movement, Esc, minimizing Studio or leaving the page interrupts control.

**Reading a run.** The highlighted step follows accepted session events. In **Logic**, compare the chosen group count with the closest competing cost. Lower costs rank first. The model can choose a higher-cost alternative. The bar counts visible deployment changes. A planned wave adds nothing to it. An early ending can leave part of the bar empty even after a confirmed win. Only the final screen settles a score.

**Review without control.** If the lab has a local observation excerpt, select **Review scans** instead. Pick a scan and playback speed (0.5× to 4×), pause or restart it. Toggle the edge, coarse texture features and proposed approaches. The circles and reserve split describe one geometric proposal. Features have no confirmed building types. Scans are separate from practice history, carry no image or game result and cannot start a run. Opening Live view or starting a request closes the recording.

The [field study](BENCHMARKS.md#field-observations-without-an-exercise-label) evaluates unfamiliar layouts offline. Only the two supported exercises can run under the existing private profile. An unknown screen can still stop a live request before a plan.

**Find practice** stops at the exercise so you can open it yourself. **Open practice** and **Play again** can fit the camera but stop before deployment. Replay requires a matching result. Nothing schedules a rematch.

**Scan only** and **Plan only** never reconnect, resize or send input. For a preview, use a visible 16:9 window at least 960 pixels wide and zoom out until the boundary fits. On an identified inactivity prompt, **Find practice**, **Open practice** and **Scan & Battle** can try one reload. A new private connection and fresh observations are required before continuing. Unrecognized dialogs, ambiguous windows and missing authorization stop the request.

**Rust only** skips inference and uses the lowest current route cost. With the switch off, the local model can choose among three alternatives. If it is unavailable or its proposal is late or invalid, the controller can fall back to local ranking. Cancellation takes precedence. Live view identifies the chosen source. Lower route costs rank first under the planner's heuristics. Scores are not win probabilities.

**Reading a run.** The combination count is the number of candidate entry groups ranked against one scan. Native time includes field interpretation and ranking after the frame is read. It excludes capture, process launch, model calls and execution. The last event timer reflects Studio updates, which can be sparse during a battle. The field diagram remains the last complete observation. A missing final screen, manual interruption or incomplete deployment is visible separately. Only a compatible profile that recognizes an explicit defeat can report a zero-star final.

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
