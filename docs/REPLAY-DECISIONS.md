# Show Replay a search setting

This developer exercise asks a concrete question. After watching one choice in a WinForms search window, can Replay find that same setting in a Russian WPF window with different controls, then do it again on a different document in the original app?

## Try it on Windows

Use a trusted checkout, the Windows Studio build prerequisites and an interactive desktop. The exercise only opens its own temporary applications. It needs foreground access for about a minute. Close sensitive windows first.

```powershell
dotnet build ui/ReflexCore.Studio.csproj -c Release
$scratch = Join-Path $env:TEMP ('Replay-' + [guid]::NewGuid().ToString('N'))
.\tests\replay_apps\Test-Decision.ps1 -Scratch $scratch -AllowInput -AdmitPreview
```

1. Click **Run app checks**. Wait for **Replay ready** in the console or **Ready · Click a search option** in Replay. **Ready to preview** appears before recording starts.
2. In **Find in notes** click **Match case** or **Whole words only** once. Leave the other box alone.
3. Let Replay complete the checks. Press Esc to interrupt. The console reports the outcome and the private exercise directory.

Omit `-AllowInput` and `-AdmitPreview` for a build only. Use a fresh directory for each run. Optional switches have independent meanings.

| Switch | Effect |
| --- | --- |
| `-Learn` | Allow two eligible verified actions to contribute numeric examples in this run. Off by default. |
| `-Controls` | Exercise stop, stale preview and an application that undoes a change, in both applications. |
| `-AdmitPreview` | Include controls and allow one local preview entry after source retention, a final WPF check and a clean exit. |
| `-Goal match-case` or `-Goal whole-word` | Supply the teaching gesture for repeatability. The report distinguishes this from the observed click. |

## What counts

The Rust owner binds the Studio assembly, font catalog and three example executables to the exercise build. Each window gets a new identity. Before action, the owner records the two available operations, run, session, generation, lesson revision, selection and pre-action observation in a pending database row. The initial demonstration reserves observation only. The first choice comes from the Replay hook and the resulting application state. A second, different lesson deliberately makes the intended choice older than the most recent action.

The UI actor rechecks the preview. Rust independently reads the target application's counters from the same file identity before and after the action. It checks which setting changed, the number of changes, the new result count and the visible rows. Neither the actor's return value alone nor a late observation settles a request. A stop after dispatch permits readback only. A changed target, stale preview or reversal earns no training credit. A crash can leave a pending decision. Never issue the action again from the journal.

Source success freezes the demonstrated operation, revision, compatibility and evidence references in a content-addressed capsule. The target must use it, then a different source document must still work. Replay checks both receipts before trying the capsule on a fresh target. After that result and a clean exit, one SQLite transaction links the session, capsule, target, retention and final effect. The preview registry shows this entry only if admission was requested. A stop before that write can leave verified examples and a retained source with an empty registry. The entry grants no input authority. The installed skill list and the operator's Replay profile stay unchanged.

The private `study/experience.sqlite3` stores exercise policy, package identity, decisions, application counters, capsules and any preview entry. The generated windows also write their own counters in `study/apps`. Only opted-in source training and target adaptation include feature vectors and outcomes. The shared transfer contract validates those examples inside the settlement transaction. Demonstrations, controls, retention and final target checks never produce samples. Disabling collection still records verification facts. No weights change. Keep the generated kit and evidence private for as long as you want to review or recall the lesson.

The start of each new observation must follow the previous independent read on the owner's monotonic clock. The 1.5 second freshness limit starts at observation and includes writing the selection. A late write cannot renew it. The history reader also checks the order of pending and settled observations.

## Inspect an interrupted exercise

When the exercise loses the reply for a pending step, it closes that decision as unknown and checks the application records once. A report with `interruption` identifies the affected step and the last earlier verified step whose record still matches. For example, a Windows Find checkbox can change before the new search starts. Replay reports the observed change, leaves the result unknown and exits with the original error. It sends nothing else.

The same check runs on explicit inspection, including after a crash. It can describe newer evidence without changing the saved decision. In Studio, **Check result** checks the settings only. It cannot verify the number of search matches.

After the exercise has exited, use the same developer build and the original study directory.

```powershell
$history = & .\target\debug\reflexcore.exe learning replay inspect "$scratch\study" | ConvertFrom-Json
$history.steps | Format-Table generation,app,phase,recorded,witness,matches,after_interruption
```

The reader opens the journal read-only, checks the session and decision hashes and compares each settled step with the original application's file identity and counters. The two match counts appear only when that evidence agrees. A copied file may have a different identity. A pending or unknown step stays unconfirmed even if a later file looks correct. This command never opens the test windows or issues another action.

For unconfirmed steps, `after_interruption` describes the last record in the same application file. Windows Find can report a filter notification before the next search (`toggle_without_search`). Older files may still show `last_record_unchanged` in this gap. This tells you only what was recorded. Even `matching_state` leaves the step unresolved. Other changes and missing evidence appear as `other_change` and `unavailable`. Neither the actor nor the reader retries the step.

`completion_recorded` describes the original close. It is null for older journals that lack a completion record. Check `unresolved` and `changed_or_missing` separately. A matching witness can also confirm that the application reversed a change. The report checks local consistency only. It cannot authenticate the writer, add a skill or grant training credit.

`reviewed_preview` identifies the demonstrated search option and its revision only when the original run admitted it and all application records still agree. Inspection rebuilds its digest from the first lesson and the source result, then checks the target, controls, source retention and final target in order. A missing application file hides this preview. A contradictory receipt, including the target result substituted for source retention, invalidates the report. Earlier runs remain readable without acquiring a new preview.

Each matching step reports `receipt_to_readback_us` on the owner's monotonic clock. It includes the durable write before dispatch, UI work and settling, the adapter's wait and the independent read. It also includes operator time on demonstrations. Compare like phases only. Unconfirmed or missing results have no timing.

`$history.experience` checks the optional numeric examples separately from the demonstrated setting. It compares both original candidates, the selected option, panel, package, decision and effect IDs, input features and measured outcomes. The reader reports two confirmed examples only for a complete opted-in run with matching independent records. It never imports an example or changes weights. A changed sample leaves the original UI outcome visible and the audit reports `conflict`. An interrupted run may still contain earlier rows, but it contributes no confirmed pair. Compare runs from different builds separately.

New sessions bind each candidate to the original observation before the UI actor receives its receipt. A demonstration has no preset selection. Replay derives another ID from the independent readback. A verified, opted-in training example carries both IDs, the selected candidate, run, session and generation in `reflexcore.replay.sample.v2`. `verified_bindings` counts independently matched, verified decisions with this provenance, including checks that are never eligible for training. Older histories remain inspectable without acquiring these IDs. Digests link records locally and cannot authenticate who wrote them.

## Pick a retained lesson by task

The owned Windows build can keep several demonstrations beside one kit. Use a short, fresh local directory. Build once. Keep the matching owner executable and kit together. A different owner build cannot apply these lessons. This example records the lesson with numeric sample collection off. See the [Windows results](BENCHMARKS.md#retained-search-lessons) for the two-lesson check.

```powershell
$owner = '.\target\debug\reflexcore.exe'
$library = Join-Path $env:TEMP ('Replay-' + [guid]::NewGuid().ToString('N'))
.\tests\replay_apps\Test-Decision.ps1 -Scratch $library
& $owner learning replay teach $library --allow-owned-input
& $owner learning registry replay $library
$out = Join-Path $library ('return-' + [guid]::NewGuid().ToString('N'))
& $owner learning replay apply $library $out match-case --allow-owned-input --windows-find
& $owner learning replay inspect $out
```

In the teaching window select **Run app checks**, wait for **Ready**, then click **Match case** once. Repeat the teaching command to show **Whole words only** and use `whole-word` to request it. Add `--learn` to a teaching command to collect its two eligible examples. Applying an existing lesson cannot train on itself. Confirm the named operation in Replay before each use.

The scoped Skill Registry checks at most 24 fixed slots (`study`, then `lesson-01` through `lesson-23`). It has no separate mutable index. Every lookup requires the current package, the operator demonstration, four independently verified decisions, six negative controls, the encrypted Apps store and a complete receipt. Missing source retention hides that entry. Multiple eligible demonstrations of one setting require `--expect-capsule <id>` after the other flags. A failed or interrupted attempt keeps its directory. No command installs a skill, grants input access to the default runtime or scans other folders.

### Check a retained demonstration independently

The registry reports experience separately for each lesson. `off` means collection was disabled. `conflict` withholds an altered or missing sample pair without erasing independently verified UI effects. Two retained lessons with a shared run or session ID both report `reused_identity` and contribute zero examples. A busy application file temporarily withholds its lesson. Read the registry again once that file is available.

The total counts examples from retained, independently matched pairs. `distinct_chosen_inputs_excluding_age` compares the selected features with the same observation age. Both filters currently produce one such input. Even a large collection of these examples could not teach a model to distinguish the filters from these features alone. The transfer uses the demonstrated intent and the new UI preview. There is no model update.

Use Node.js 24 on a trusted local study from the current exercise. The optional second argument is a return session for **that exact lesson**. For an example using the first library slot, run

```powershell
node .\tests\replay_apps\check-replay.mjs "$library\study" $out
```

The checker opens SQLite read-only and recomputes the receipt, candidate, witness and capsule IDs independently of Rust. It checks both offered feature vectors for opted-in examples, the ordered application counters and the matching return session. It rejects a return session for the other setting. It does not authenticate the author, replay inputs, check NTFS file identity or grant admission. Use `learning replay inspect` on the original files for the identity check.

To check the specific interruption between a filter notification and the second Windows search, append `--stopped-find` after the return directory. This requires one completed WPF step, one unknown Windows Find step, the original seven matches, one notification, no following steps, no completion and no samples. It rejects a completed return. The default check still requires the complete route.

### Can the examples distinguish the actions?

Demonstrate both settings in separate sessions with the same kit and `--learn`. Pass the two original studies in either order.

```powershell
node .\tests\replay_apps\check-replay.mjs "$library\study" "$library\lesson-01" --compare-intents
```

The checker verifies both complete routes. Only the opted-in source and adaptation steps enter the comparison. It groups the selected features without clock age, then separately considers the requested filter and the initial fraction of matching rows. The last two comparisons are diagnostic. They do not change the stored inputs. `distinct` counts input groups. `different_progress` counts groups in which the same input was followed by different fractions of matches removed.

An application can apply the correct filter every time even when that fraction is hard to predict. The [measured example](BENCHMARKS.md#can-the-inputs-explain-the-counts) illustrates why the number of matches removed should never choose the user's filter.

## Use the lesson in a new process

Start with a successful **operator click** and `-AdmitPreview` as shown above. Close the first exercise. Keep the same Windows account, executable and kit. Choose a new output directory each time.

```powershell
$owner = '.\target\debug\reflexcore.exe'
$study = Join-Path $scratch 'study'
$again = Join-Path $scratch ('return-' + [guid]::NewGuid().ToString('N'))
& $owner learning replay recall "$scratch\kit" $again $study --allow-owned-input
& $owner learning replay inspect $again
```

Check the filter named on **Use saved…** before clicking. Replay opens a new WPF document, a new WinForms document and the earlier WPF check in fresh windows. It loads a private copy of the exercise's encrypted Apps memory. The earlier lesson must match both the admitted revision and the intended setting even though the other filter was taught last. Each window requires a live selection and its own effect witness. Press Esc to interrupt.

### Include Windows Find

Add `--windows-find` to the recall command to include a fourth document. This path requires the same original, admitted demonstration. Use a fresh directory.

```powershell
$native = Join-Path $scratch ('find-' + [guid]::NewGuid().ToString('N'))
& $owner learning replay recall "$scratch\kit" $native $study --allow-owned-input --windows-find
(& $owner learning replay inspect $native | ConvertFrom-Json).steps | Format-Table app,phase,witness,matches
```

The additional window is the standard [Windows Find dialog](https://learn.microsoft.com/en-us/windows/win32/dlgbox/find-and-replace-dialog-boxes) in the exercise's own notebook. The notebook starts with eight words. The adapter requests **Find Next** once before Replay previews the setting and once after Replay applies it. Windows sends the active search options to the notebook, which computes the results. The owner checks both counts and the number of changes. Missing or extra searches, repeated toggles and a different filter all fail the check. The two search requests are part of the test. The learned operation is the filter choice.

For a quick dialog check with a supplied gesture, run `tests/replay_apps/Test-Apps.ps1 -Assembly <Studio DLL> -Scratch <new directory> -AllowInput -WindowsFindOnly`. This checks the adapter independently of the lesson archive.

One Windows run stopped after a single toggle when focus moved to the checkbox. The adapter now shares Studio's focus check. It accepts the selected dialog or a child with the same root window, process and UI thread. The owner window, unrelated windows and missing focus still stop the run. Both filters passed on a fresh dialog after this change. The interrupted run stays unconfirmed.

The original completion and the digest of its generated lesson file commit together. Inspection reports `lesson_store_matches` when the original application records and store still agree. Recall also checks package compatibility. Older sessions without that digest, supplied gestures and interrupted sessions cannot seed a recall. The new session cannot train, publish a second entry or teach itself another preference. The original store, installed Studio and operator files stay untouched.

### Choose between saved lessons

Keep the same kit and executable. Rebuilding can change their identity. To demonstrate a second filter, use the existing owner with a fresh directory. Pick a different setting when Replay is ready.

```powershell
$other = Join-Path $scratch ('other-' + [guid]::NewGuid().ToString('N'))
& $owner learning replay qualify "$scratch\kit" $other demonstrate --allow-owned-input --admit-preview
$inputs = @($other, $study)
$library = & $owner learning replay choices "$scratch\kit" @inputs | ConvertFrom-Json
$library.lessons | Format-Table input,goal,revision
```

`choices` checks up to 24 specified studies in the order given. It keeps the first compatible, independently confirmed demonstration of each filter. Repeated paths add no votes. An incompatible package, missing record, changed store or return run cannot displace an eligible lesson. The list contains one-based input positions and capsule IDs. It grants no input access and writes no index.

For example, select the whole-word lesson by intent, even if a different filter was demonstrated more recently. The owner checks the selected capsule again before it creates the new session. Confirm the named setting in Replay.

```powershell
$selected = $library.lessons | Where-Object goal -eq 'whole_word'
if (!$selected) { throw 'No compatible whole-word lesson' }
$original = $inputs[$selected.input - 1]
$output = Join-Path $scratch ('selected-' + [guid]::NewGuid().ToString('N'))
& $owner learning replay recall "$scratch\kit" $output $original --allow-owned-input --windows-find --expect-capsule $selected.id
```

## Observed results

Two runs used real Windows controls and an operator click supplied through Computer Use. All documents and application counters came from the project fixtures. These numbers count matching lines before and after the choice.

| Setting | Source | Target | Fresh source | Fresh target | Examples |
| --- | --- | --- | --- | --- | --- |
| Whole words only | 70 → 40 | 77 → 33 | 48 → 32 | 45 → 18 | 2 with opt-in |
| Match case | 70 → 30 | 77 → 55 | 48 → 24 | 45 → 36 | 0 by default |

Both runs passed the six interruption and conflict controls. A separate readback compared all 24 records with the fixtures. Earlier runs exposed a missing font catalog, an incorrect WPF viewport reading from recycled list items and a missed demonstration deadline. The missed demonstration received no credit.

The history reader also matched all 48 steps in four saved runs, including their negative controls. Only one run used the newer completion record. Closing the source window during a separate demonstration left one unconfirmed step, zero examples and no preview. Reading that session again left its database unchanged.

A separate attempt timed out during handoff. The exercise now announces when the recording hook is ready. A new Match case run after that signal reproduced the four counts above with sample collection off. The signal does not extend the deadline.

After each demonstration, a new process used the saved capsule on three documents.

| Saved choice | New WPF | New WinForms | WPF check | Extra samples |
| --- | --- | --- | --- | --- |
| Whole words only | 72 → 48 | 35 → 14 | 45 → 18 | 0 |
| Match case | 72 → 24 | 35 → 21 | 45 → 36 | 0 |

An independent comparison found one change per return document and the original lesson revision in each case. The first two documents were new. The last was a repeatability check.

Two new click demonstrations then tested the four-window route on one Windows PC. Both passed the original four applications and six controls. The return sessions used the original lesson revisions with no new samples or registry entries.

| Saved choice | New WPF | Windows Find | New WinForms | WPF check |
| --- | --- | --- | --- | --- |
| Whole words only | 72 → 48 | 7 → 4 | 35 → 14 | 45 → 18 |
| Match case | 72 → 24 | 7 → 3 | 35 → 21 | 45 → 36 |

An independent reader checked the 32 records against the applications. Each native run had exactly two searches and one checkbox change. Earlier attempts exposed a hidden dialog during initialization and an incorrect main-window check on the owned dialog. Neither attempt confirmed a native change.

The subsequent lesson picker check used two new demonstrations in one build. The picker kept both choices when given a repeated path, an incompatible study and an unfinished one. Swapping the expected IDs stopped both requests before creating a session. Two of three authorized four-window runs completed. One stopped before the second Windows search could be confirmed. Its first WPF result remained visible, the native result stayed unknown and neither became a demonstration. A fresh session later completed with the same original setting. No action was retried in the interrupted window.

This tests two known operations in instrumented applications, including a real Windows control. The limited choice set and generated effects cannot establish performance in an unrelated application or game. See [the acquisition experiment](TRANSFER-ACQUISITION.md) for the separate synthetic comparison and [Oracle's evidence boundary](TRANSFER-ORACLE-BOUNDARY.md) for unresolved field requirements.
