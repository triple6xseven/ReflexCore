# Skill transfer v1: resolving a pending effect

**Status: isolated research fixture, not a released autonomous executor.** This experiment extends the approach in the [Universal Skill Runtime](UNIVERSAL-SKILL-RUNTIME.md) and [local learning lab](LOCAL-SKILL-LEARNING.md) to a skill with the same observation and outcome semantics in independently implemented environments. It does not replace the Goal/Flow planner, Windows adapters, Game X controller, Skill SDK admission, or neural campaign evaluator. An existing approved skill and a trained research capsule remain different objects.

## Transferring a demonstrated Windows action

The [Apps panel in the Replay draft](REFLEXREPLAY.md#teach-an-action-in-one-app-and-use-it-in-another) implements a separate, supervised path for desktop work. A user demonstrates a change, approves a preview in another window and gets a check of the resulting state. The saved goal can survive layout and language differences. The approval is specific to one window and expires in a minute.

| Component | Responsibility |
| --- | --- |
| [Surface](../ui/ReplayAppSurface.cs) and [position](../ui/ReplayAppPosition.cs) | Read supported controls through Windows UI Automation or relative placement through Win32. Bind a fresh target before each change. |
| [Tab position](../ui/ReplayAppTabs.cs) | Transfer the leftmost or rightmost selection across different tab counts. Keep the destination’s row order and control identities in memory during the attempt. Save only the direction as the goal. |
| [Document plan](../ui/ReplayTextRequest.cs) and [editor adapter](../ui/ReplayDocument.cs) | Combine independent or paired literal search options. Reject conflicts. Bind a one-use preview to the lesson revisions, editor, selection and text digest. Check the exact visible selection and unchanged text twice after approval. |
| [Search input](../ui/ReplaySearchInput.cs) | Read a visible selection from a separate editor or the [result control](https://github.com/microsoft/calculator/blob/e6b8a4e94b5a3e8c29d82372366b72fbf4bfdb5c/src/CalculatorUITestFramework/CalculatorResults.cs) in the Windows Calculator package. Recheck the source before and after selection. A new value in the same control can trigger a read-only refresh. It cannot inherit approval. |
| [Match preference](../ui/ReplayMatchChoice.cs) | After an explicit lesson, compare the press and release with a stable changed selection in an unchanged editor. Infer first or last only when several matches distinguish them. Keep one direction in a separate encrypted file. Forgetting advances the revision and clears the choice. |
| [Reference transfer](../ui/ReplayReference.cs) | Bind a deliberate code selection to one supported field on that line. Save its enum, count and revision alongside the match direction. For a trace, read a separate lookup editor, use the learned search options and direction, then resolve one field on that exact line and search the destination for a delimited, case-sensitive code. Recheck the input, lookup tab, document digest and final selection. |
| [Check again](../ui/ReplaySearchInput.cs) | Keep a live-source plan, numeric summary and UI identities in memory for up to one minute. Discard values, codes, document text and the prior selection permission. Only preview in the same windows, controls and tabs with unchanged lessons. |
| [Windows frame](../ui/ReplayAppFrame.cs) | Identify a single visible CoreWindow under a Windows application frame. Tab position lessons bind the frame and the app separately. A replacement invalidates the preview. Mark a [standard dialog](https://learn.microsoft.com/en-us/windows/win32/winmsg/about-window-classes) in the picker without reading its title. |
| [Memory](../ui/ReplayAppMemory.cs) | Keep goals and choice counts for the current Windows user. Recent choices are grouped by which options, tab states and scroll edges were visible. No executable name or window title is part of the key. |
| [Plan](../ui/ReplayAppPlan.cs) and [run](../ui/ReplayAppRun.cs) | Resolve each goal once, skip satisfied steps, observe the outcome and stop on ambiguity. A failed second step leaves the first change in place without awarding the pair a success. |
| [Panel](../ui/ReplayAppPanel.cs) | Select the window, teach one or two steps, preview a suggestion, approve a single use or forget a lesson. |

The [composer](../ui/ReplayTasks.cs) recognizes a small set of exact requests for a suggestion. Each request clears any previous approval and window selection. Choosing a window starts the same read-only comparison as **Suggest**. The command carries no target, goal, approval or new vote. Tab position, opening a page to reach a setting and window placement still require explicit lesson selection.

In a [manual command check](../tests/replay_apps/README.md#ask-for-a-suggestion), one demonstration in the Russian notebook taught Match case. Cancelling the picker cleared the request. The next request in Tasks proposed Match case in Windows Find. The dialog still showed both options off. After **Apply once**, **Find Next** reported the changed flags to the sample host, which counted 3 of 8 matches instead of 7. A repeat request offered no action and the verified use count stayed at one.

After an inconclusive attempt, **Check result** can read one search option or a pair that was visible together at preview. Each option must still have a unique match in the original window, with the same identity and bounds across two stable readings. A pair reports both current values and how many match the reviewed goals. Losing either identity invalidates the whole comparison. The check cannot dispatch input, approve another attempt, extend a lesson or update its statistics. A late observation cannot establish who made a change.

**[Two familiar choices](../tests/replay_apps/README.md#combine-two-familiar-choices)** can form a single reviewed plan. For each of two exact control states Replay requires two or three unanimous recent votes for a visible search toggle. It predicts the second state by changing just the first option. An explicit pair in either order takes precedence over this inference. The plan binds both targets at preview and rechecks revisions, votes and the expected view before each action. Only a fully verified run credits both suggested uses. It creates no pair, vote or new storage format. The two choices can come from independent examples, so this is a proposed order, not a reconstruction of user activity.

In a manual run, one example of each choice produced no combined suggestion. After a second example of each in the Russian notebook, Replay proposed both in the English Windows dialog. One approval changed the sample host's count from 7 to 1 of 8. In a separate WinForms-to-WPF check, scrolling the destination list to the top after step one stopped step two. The count stayed at 30 instead of reaching 10, with neither use credited.

In another run an explicitly demonstrated pair was interrupted after Match case. **Check result** showed one of two settings, and Windows reported 3 of 8 matches instead of the initial 7. A new preview offered only Whole word. After that step, the host counted 1 of 8 and Replay credited one verified application. The automated checks also cover stopping after both changes and the appearance of a duplicate control.

[Agent Workflow Memory](https://github.com/zorazrw/agent-workflow-memory) describes extracting reusable routines from experience. For this Windows experiment we restricted reuse to two independently learned choices and an observable intermediate state. No model call or stored sequence of desktop events is needed.

In the [Windows Find exercise](../tests/replay_apps/README.md#try-windows-find), one manual run transferred Match case from an English system dialog to a Russian WPF notebook (70 → 30 matches) and Whole word back to Windows (3 → 1 of 8). Both controls held their new state. The sample host counted words from the flags [Windows sends on Find Next](https://learn.microsoft.com/en-us/windows/win32/dlgbox/find-and-replace-dialog-boxes). In an earlier run the host confirmed the change while Replay reported a generic failure. That run remains unverified. In a separate intentional interruption after switching Whole word off, **Check result** reported off, the host counted 3 of 8 and the corrected lesson kept zero verified uses. These are individual observations on sample text.

For search suggestions, an exact majority has priority. Replay can compare two layouts where a single difference predicts two distinct choices. To omit one additional control in the destination, both choices must repeat with that control in a second state and everything else fixed. Each of the four contexts needs its own majority. A visible value change cannot masquerade as an omission. If a relevant comparison has unresolved omissions or conflicts, popularity cannot settle it. The preview describes the evidence using known control names. No new fields are stored. [Reproduce the comparison](../tests/replay_apps/README.md#missing-controls).

[Suggest](../ui/ReplayAppRun.cs) waits for two equal observations of supported controls at least 180 ms apart. An empty initial view also gets another read during ordinary teaching or preview. These checks stop after five reads. They never resend input. The first click of a lesson and any second click must resolve to the intended control at the demonstrated point. [Try a correction in a second window](../tests/replay_apps/README.md#teach-a-preference-and-correct-it).

After a direct demonstration or an explicitly chosen search action or Settings switch, **Add a step** retains the original window and control states in memory for up to one minute. Starting the second lesson checks that the first change still holds. A fresh teaching timeout then applies. Saving requires the same first lesson revision. The ordered pair has its own history. Replaying a suggestion cannot create a new training example this way.

The two tab positions and four Settings sequences have a separate encrypted store (`replay-navigation-v1.bin`). They require explicit selection and never vote in suggestions. Earlier drafts can continue to read `replay-apps-v1.bin`. During a tab demonstration, Replay checks the click point against the header on readback. A button covering the click point can change the selection without qualifying as a demonstration.

An explicit search option preview can combine two independently taught actions in `replay-apps-v1.bin`. The route needs a saved Open Settings lesson, one unselected, enabled Settings tab and no visible match for the requested option. Replay checks both revisions before each dispatch. It binds the newly visible control to the selected page and verifies the setting before crediting that option. No pair is written, the route keeps its own count and the initial view gets no preference vote. An already satisfied option earns no credit. A suggestion or a rechecked suggestion cannot compose a route.

For [XAML Pivot](https://github.com/microsoft/microsoft-ui-xaml/blob/main/dxaml/phone/lib/Pivot_Automation_Partial.cpp), Windows can report horizontal scrolling whenever there are multiple pages. Replay cross-checks the reported page size against the visible header count and the offset against the current selection. The frame and its content must expose the same single tab group. A clipped header, incompatible provider or second group prevents a transfer. This support is limited to explicit tab position lessons. Ordinary recordings and named actions still require controls in the original window process.

Only the Settings sequence can resolve a hidden second step. It learns a newly exposed toggle for case, whole word, regular expression or wrap. After selecting Settings, Replay waits for repeated stable readings. A candidate must belong to the selected tab or its visible native pane in the same tab group. Replay checks that relationship again before toggling and on readback. When the option is already correct, Replay leaves it alone. A partial change earns no verification.

A destination with a directly visible search option and no recognized Settings tab can use the same lesson in one step. The preview identifies the actual change. Replay checks for a unique enabled option and the continued absence of a Settings tab before dispatch. It never credits a new demonstration or preference vote for taking this route. The stored sequence stays intact for other apps.

Foreground handoff requires the selected top-level window. During an Apps gesture, Windows may activate a native child pane. Replay accepts a descendant of the same root on the same thread and process. A sibling top-level window or owned dialog interrupts the run.

[Windows examples](../tests/replay_apps/README.md) include different layouts, two languages and destination-side counters. Suggestions use bounded local counts. They do not update model weights.

## What the skill transfers

`effect.resolve_pending@1` addresses a general problem: an effect has been requested, but the result is not yet known. For example, a delayed update in a simulation and a delayed file publication in an owned fixture can have the same logical state even when their observations differ. A policy chooses from four typed intents: **wait**, **reobserve**, **alternate check**, or **stop**. The state contains freshness, current effect state, elapsed pending time, remaining read budget and alternative availability. The policy cannot see the fixture's hidden truth, environment identity, game coordinates, account state or arbitrary commands. It cannot dispatch or repeat a mutation.

An adapter owns its state, selected effect identity, independent verifier and bounded execution. The observation contract refuses invalid intents. Only the adapter's fresh, scoped readback can establish a confirmed effect or a mismatch. A stale, missing or timed-out observation is not a mismatch. A verified mismatch resolves the uncertainty, not the user's original objective. Interventions are recorded separately. Each episode has an explicit terminal outcome: confirmed, mismatch, unknown, cancelled or unavailable. A verified result following intervention must not be counted as autonomous resolution.

The first source and target adapters are independently implemented synthetic fixtures. The target uses an owned temporary artifact and independent readback. Their defined scenario families and training/holdout splits are fixed for the benchmark; neither is a live game adapter. No external program, user file or selected desktop window is controlled by this CLI.

The [machine-readable wire schema](skill-transfer.schema.json) is a structural interchange guide for consumers outside Rust. The native validator remains authoritative for byte caps, sequential causality, intent eligibility, binding and training split, digests and lineage. A structurally valid JSON object is not proof of authenticity or permission.

## Offline fitting and capsules

The candidate is a bounded empirical imitation table, not a large neural model. It learns preferred observed intents by small fixed feature bins from selected demonstrations in validated training episodes with a confirming or mismatching terminal witness and no interventions. It does not infer a reward for each prior action or invent alternatives that were not observed. An independently witnessed mismatch is a demonstration of resolving uncertainty, not a successful original effect. Unknown, interrupted and intervened terminal episodes remain in the corpus but do not teach in v1. The fitting entry point refuses holdout and other incompatible adapter identities before learning. Unseen or weakly supported feature contexts use the deterministic reference policy. Policy results are proposals; eligibility remains with the adapter.

Training from scratch starts with an empty table. Adapting from a capsule carries at most eight prior votes per feature context and incorporates the new corpus. This approximates a source prior; it is not replay of the original source observations or a guarantee against forgetting. An immutable capsule binds the versioned semantic contract, backend and version, artifact digest and bytes, training corpus digest and optional parent capsule digest. The lineage also binds bounded eligible episode identities; repeating an eligible identity in its descendant is rejected, and an exhausted lineage requires a new curated experiment. Two separate consumers can load the same compatible artifact without importing the game adapter, window identity or state. Digests bind typed content; they are not signatures or authorization. Import from another instance must use a supported backend and exact compatible skill/observation/intent/outcome contract. Candidate replacement, live activation and runtime write permissions are absent from this API.

## Reproduction

Build the executable from the exact source revision with `cargo build --release --locked`. The [Windows runtime workflow](../.github/workflows/windows-runtime.yml) runs `cargo test --locked`. For a focused check on Windows or Linux, run `cargo test --locked --bin reflexcore skill_transfer::` and `cargo test --locked --test skill_transfer_cli`. The [cross-process test](../tests/skill_transfer_cli.rs) compares digests for the semantic contract, parent capsule and adapted capsule with the locked Linux measurements. This checks data identity across builds. Desktop and Game X control still require Windows.

No model payloads are added to Git. In PowerShell, redirect using `Set-Content -Encoding utf8` (PowerShell 7), or use binary-preserving shell redirection. The following example uses a shell with UTF-8 byte-preserving pipes and assumes `reflexcore` names the freshly built executable (`target/release/reflexcore.exe` on Windows). All result files below belong in an isolated private testing directory, **not** the repository. The CLI writes JSON to stdout; the operator chooses whether to retain a result.

```sh
reflexcore learning transfer contract
reflexcore learning transfer benchmark > benchmark.json
reflexcore learning transfer fixture-corpus source 48 > source.json
reflexcore learning transfer fixture-corpus target 16 > target.json
reflexcore learning transfer validate-corpus < source.json
```

The source fit request contains `schema: "reflexcore.transfer.fit.v1"`, `parent: null`, and `corpus`, the actual decoded object in `source.json` (not a filename). The adaptation request contains the complete returned source capsule under `parent` and the target corpus object. For example, with Python available:

```sh
python -c 'import json; print(json.dumps({"schema":"reflexcore.transfer.fit.v1","parent":None,"corpus":json.load(open("source.json",encoding="utf-8"))}))' | reflexcore learning transfer fit > parent.json
python -c 'import json; print(json.dumps({"schema":"reflexcore.transfer.fit.v1","parent":json.load(open("parent.json",encoding="utf-8")),"corpus":json.load(open("target.json",encoding="utf-8"))}))' | reflexcore learning transfer fit > adapted.json
reflexcore learning transfer inspect-capsule < adapted.json
reflexcore learning transfer run-fixture target holdout 0 < adapted.json
```

`fixture-corpus source|target COUNT` accepts 1 through 64 episodes from the training split and uses the frozen fixture teacher. `run-fixture source|target train|holdout CASE` evaluates a supplied compatible capsule on the named fixture, not an installed game. The JSON input and record limits, contract validation and artifact digest checks apply to every fit and load. A structurally valid episode is not proof of authenticity: imported records are research inputs, never permissions. The private adapter and independently acquired evidence would need their own provenance qualification before any future live training admission.

## Frozen benchmark

`benchmark` uses 48 source training episodes and 16 target training episodes, with 48 separate held-out starts in each environment. These are sample counts, not counts of eligible demonstrations. Before fitting it records a disjoint teacher-policy holdout corpus for each environment. The two target candidates see the same target corpus: one fitted from scratch, the other from the source capsule. The frozen parent, fixed policy, target-only policy, adapted policy and fixture teacher each run every held-out start. There is no selection of only successful starts and no retry of a bad result. The report binds source/target corpus and evaluated artifact identities, records every start's terminal outcome, interventions and decision count, and pairs candidates by the frozen deterministic case order. It reports confirmed effect counts separately from autonomous resolutions (confirmed or independently witnessed mismatch, without intervention).

The conservative, predeclared fixture gate requires a changed artifact, no individual autonomous resolution lost against the frozen source policy on source holdout, positive paired resolution gain over both target-only and frozen-parent policies on target holdout, no aggregate paired resolution regression versus the fixed policy on target holdout, and no interventions in the adapted arms. Decision-count differences among cases resolved autonomously by both policies are supplemental; fewer commands alone do not prove better outcomes. A matching negative witness is not a failure of uncertainty resolution. The result is `fixture_transfer_signal` only if all gates pass, otherwise `not_proven`; the report always says `auto_approved: false` and `active_in_core: false`. Neither result establishes generalization to real environments, causal benefit of every demonstration, a confidence interval over a population of games, or production performance. Do not select or retune evaluation cases to turn a failed gate into a pass.

The built-in fixtures permit controlled reproduction. The next research rung is a second authorized boundary with genuinely independent observation/action instrumentation, separate training/evaluation sessions, matched target sample budgets and identical safety checks. Retention and performance remain measured against an immutable source candidate, not an initial random model. Capture source-derived prior ablations only where the training signal can legitimately be varied; do not generate fictitious outcome labels for unchosen actions. A backend with a different feature or action schema requires an explicit reviewed translation and fresh qualification.

## Initial measured result (synthetic, native Linux CLI)

The [retained score summary](benchmarks/skill-transfer-fixtures-v1.json) binds the module tree, entry point, lockfile, corpus and capsule identities and full benchmark-report digest. The native locked build passed 68 tests (36 isolated transfer module tests and one cross-process CLI test, plus existing applicable tests). The held-out benchmark used 48 starts per domain and 48/16 source/target training episodes.

| Target holdout arm | Confirmed effects | Witnessed mismatches | Autonomous resolutions | Decisions |
|---|---:|---:|---:|---:|
| Fixed rule | 6 | 0 | 6/48 | 357 |
| Source frozen | 6 | 6 | 12/48 | 353 |
| Target-only | 6 | 6 | 12/48 | 363 |
| Adapted | 6 | 6 | 12/48 | 353 |

The adapted artifact changed, source retention matched its frozen parent (11/48 resolved, 5 confirmed and 6 witnessed mismatches), and no intervention occurred in either adapted arm. Adaptation used ten fewer decisions than target-only across the target holdout, but did not improve paired resolution compared to either target-only or the frozen parent. The verdict is **`not_proven`**, not a transfer-performance claim. Confirmed and mismatch are not interchangeable task outcomes. Keep this negative result rather than tuning the holdout; a later independently frozen comparison, including real qualified source records, is required.

## Game X evidence boundary

The [Project Oracle study](PROJECT-ORACLE.md) separates actions sent, observed effects and independently read final outcomes. Its selected calibrated results are not an aggregate win rate or a corpus of attributable decisions. The strongest evidence for training is a complete, source-bound sequence of decision-time observations, actual selected intents and independently verified subsequent effects. A whole final outcome cannot establish which individual decision helped; a missing final does not identify a failed action. Use `reflexcore learning transfer inspect-gamex` with the passive exporter record on stdin to inspect its structural evidence. This route does not dispatch, convert aggregate scores into training labels, import private credentials or enroll an adapter. See [Oracle's scope](PROJECT-ORACLE.md#scope-of-the-experiment). Existing private live capture and scoring, their permissions and the operator's current practice plan remain unchanged.

For additional **future** private-lab evidence, explicitly opt in when launching Studio from a developer shell (`$env:REFLEX_TRANSFER_OBSERVE = '1'`). The existing approved controller and Stop rules are unchanged. Studio only collects the already contract-validated generic event classes in memory, then publishes after the owner has settled the run. The separate `%LOCALAPPDATA%/ReflexCore/private-transfer-gamex-v1/` directory retains at most 64 immutable records of at most 64 KiB each; the collector refuses instead of deleting or overwriting records, and is off by default. No screenshots, coordinates, actual action details, scores, profile fingerprints or account identifiers are exported. The first four accepted local setup phases are required; receipt time is not capture or effect time. Inspect the chosen report with `inspect-gamex`; `trainable_decisions=0` is intentional until both decision identity and independent effect witnesses exist. This observer is not the denominator of every requested Game X attempt.

## Desktop result checks

[ReflexReplay](REFLEXREPLAY.md#check-a-result-after-playback) applies the three-reading rule used by the Game X result reader to desktop quality assurance. The adapter checks whether a previously requested effect has settled. It never imports a game recording, screen position, account identity or input permission.

The managed [observer](../ui/ReplayCheckpoint.cs) implements the unresolved subset of the Rust [fixed policy](../src/skill_transfer/policy.rs). It can wait, read again, reopen the same idle capture or stop. Only the replay transport can send a gesture. A fresh capture after the last gesture prevents pre-action frames from confirming it. Each phase has a 5.5 second deadline, at most 32 distinct frame reads and at most two capture restarts. A separate [file reader](../ui/ReplayOutput.cs) can compare a newly created file against an operator-selected example. An unchanged view, ambiguous match or missing file cannot cause a retry of the original action.

This transfers a deterministic verification rule. It does not activate a trained policy, promote a demonstration to the skill registry, or use live game observations as training labels.

## Transfer a report check between sessions

In the draft [Replay Tasks workflow](REFLEXREPLAY.md#reuse-a-report-check-with-one-new-example), three approved exports teach [ordered column roles](../ui/ReplayColumnRule.cs). A verified copy can save the roles with the [text task](../ui/ReplayTaskFile.cs). The receiving [task panel](../ui/ReplayReportTask.cs) requests one new local reference and explicit review. Headers, fixed values, selection and approval stay local. The [file plan](../ui/ReplayFilePlan.cs) checks the selected versions and rejects a copy without the required rule. A position-based role cannot detect a change of business meaning. [Windows results](../tests/replay_export/RESULTS.md#reusing-file-tasks-in-the-windows-preview).

## Learning from file choices

The Windows draft can [learn a selection](REFLEXREPLAY.md#learn-from-your-choices) from marked search results, a verified copy or a folder of matching copies. When several explanations fit, Replay uses a fresh batch to ask for a choice that distinguishes them. It can reuse a rule such as one file per folder even when the folder count changes. The [local store](../ui/ReplayChoiceMemory.cs) retains up to two examples per group. Checked reports have a separate history, even on the same files. If an excluded candidate changes during a copy, Replay keeps the verified copies and skips the selection lesson.

Three locally taught reports plus a successful independent check can supply column roles in either direction between **Tasks** and **Record & check**. Each new table needs one reference and user review. [Binding](../ui/ReplayFileLesson.cs) saved roles to that reference does not create teaching evidence. Clearing memory retires the open lesson as a teaching source while keeping its current checks in force. These are explicit rules, separate from the offline fitting experiment above. [Windows observations and limits](../tests/replay_export/RESULTS.md#learning-from-selections).

Replay can retain three checks of different widths. The reader chooses by the width of the same stable sample used for review. It rejects duplicate widths and incompatible values. Selecting files within a checked task is a separate preference keyed by the exact ordered roles. A choice attached to an imported check cannot make that check a new default. The local store reads v1 profiles and writes v2 when a second width or a scoped selection requires it. Older clients reject v2. Earlier checked selections that lack roles need a new example to qualify.

## Owned desktop study

The [Windows results and hashes](../tests/replay_export/RESULTS.md#second-windows-panel) separate action transfer from learning when to check the result. The first run confirmed 87 of 90 ordinary exports. Its observation policy resolved zero of 48 held-out WPF cases. A second run confirmed 89 of 90 ordinary exports. Sampling both the screen and file until the deadline resolved 32 of 48 WPF cases. A fixed schedule, target-only training and transfer all scored the same 32. The learned advantage remains **unproven**.

The [source-only exercise](../tests/replay_export/README.md) separates three questions.

| Question | Evidence |
| --- | --- |
| Can the UI find the right action in another layout? | One demonstrated Export in WinForms. A fresh, target-specific result binding and preview precede a single dispatch in WinForms or WPF. Each app journals accepted actions. |
| Did the result persist across samples? | A bounded [screen and file receipt](../ui/ReplayEvidence.cs) tracks generation, sequence, capture and delivery times. A [separate process](../tests/replay_export/ReplayAssessment.cs) compares the app journal with the actual output, including a different writer with identical bytes. |
| Does experience improve which observation to request? | The [test-only Rust study](../src/skill_transfer/desktop/fit.rs) fits the existing bounded table and replays observation choices on the same captured cases for every policy. A policy cannot press Export or set an outcome. |

The [manifest](../tests/replay_export/New-Panel.ps1) fixes 48 source and 16 target training starts, 48 source retention cases and 48 target holdout cases. Each split uses a fresh process. Training and evaluation use separate seeds and layouts. Evaluation introduces new fault mechanisms. The [wire contract](../tests/replay_export/desktop_wire.md) describes which deliveries each policy may see. The CLI command `reflexcore learning transfer inspect-desktop` reads one acquisition document on standard input and only reports structural inspection. Admission requires the independently pinned issuer, manifest, complete receipts and exact builds in the opt-in test.

The [second study](../tests/replay_export/desktop_wire.md#comparing-reading-orders) asks whether a learned reading order beats a simple schedule. It compares a frozen source table, a target-only table and source counts adapted on the **same** target rows. Each tries both channels through the end. The controls include both deterministic reading orders, the original fixed policy and the adapted table without scheduling. Each gets the same 22 slots. All starts, refusals and cancellations remain visible. These projections use recorded measurements and do not estimate live policy speed.

The predeclared gate requires at least two additional resolutions over **each** of the frozen and target-only tables, changed parameters and decisions, no paired losses to either deterministic order, no unsupported claims and preserved source performance. Confirmation and mismatch detection count separately. The recipe and prior stay local. Even a passing result would only support this panel. There is no automatic production activation.

## Integration path

1. Establish an effect-level record with bounded observation scope, source/build/version identity, selected intent and independent witness, preserving unknown and cancelled attempts and interventions. Keep private raw observations, paths, game assets and credentials outside Git; typed public evidence is separately allowlisted.
2. Qualify an adapter's observation and effect semantics before considering its evidence compatible with the research contract. Never translate a proposed action or its transport acknowledgement into a verified effect.
3. Freeze training and held-out environment families. Compare retained parent, target-only, adapted and deterministic policies under the same budgets. Keep original outcomes even after a later successful attempt.
4. Review a new content-addressed candidate and its compatibility explicitly. Any future production registry admission or rollout is a separate operator-authorized change; retain the immutable prior for rollback. The research capsule carries no executable code or effect permissions.
