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

Source success freezes the demonstrated operation, revision, compatibility and evidence references in a content-addressed capsule. The target must use it, then a different source document must still work. Replay checks both receipts before trying the capsule on a fresh target. After that result and a clean exit, one SQLite write links the session, capsule, target, retention and final effect. The preview registry shows this entry only if admission was requested. A stop before that write can leave verified examples and a retained source with an empty registry. The entry grants no input authority. The installed skill list and the operator's Replay profile stay unchanged.

The private `study/experience.sqlite3` stores exercise policy, package identity, decisions, application counters, capsules and any preview entry. The generated windows also write their own counters in `study/apps`. Only opted-in source training and target adaptation include feature vectors and outcomes. The shared transfer contract validates those examples inside the settlement transaction. Demonstrations, controls, retention and final target checks never produce samples. Disabling collection still records verification facts. No weights change. Retain the evidence privately and discard the generated package after review.

## Inspect an interrupted exercise

After the exercise has exited, use the same developer build and the original study directory.

```powershell
$history = & .\target\debug\reflexcore.exe learning replay inspect "$scratch\study" | ConvertFrom-Json
$history.steps | Format-Table generation,app,phase,recorded,witness,matches
```

The reader opens the journal read-only, checks the session and decision hashes and compares each settled step with the original application's file identity and counters. The two match counts appear only when that evidence agrees. A copied file may have a different identity. A pending or unknown step stays unconfirmed even if a later file looks correct. This command never opens the test windows or issues another action.

`completion_recorded` describes the original close. It is null for older journals that lack a completion record. Check `unresolved` and `changed_or_missing` separately. A matching witness can also confirm that the application reversed a change. The report checks local consistency only. It cannot authenticate the writer, add a skill or grant training credit.

`reviewed_preview` identifies the demonstrated search option and its revision only when the original run admitted it and all application records still agree. Inspection rebuilds its digest from the first lesson and the source result, then checks the target, controls, source retention and final target in order. A missing application file hides this preview. A contradictory receipt, including the target result substituted for source retention, invalidates the report. Earlier runs remain readable without acquiring a new preview.

Each matching step reports `receipt_to_readback_us` on the owner's monotonic clock. It includes the durable write before dispatch, UI work and settling, the adapter's wait and the independent read. It also includes operator time on demonstrations. Compare like phases only. Unconfirmed or missing results have no timing.

## Observed results

Two runs used real Windows controls and an operator click supplied through Computer Use. All documents and application counters came from the project fixtures. These numbers count matching lines before and after the choice.

| Setting | Source | Target | Fresh source | Fresh target | Examples |
| --- | --- | --- | --- | --- | --- |
| Whole words only | 70 → 40 | 77 → 33 | 48 → 32 | 45 → 18 | 2 with opt-in |
| Match case | 70 → 30 | 77 → 55 | 48 → 24 | 45 → 36 | 0 by default |

Both runs passed the six interruption and conflict controls. A separate readback compared all 24 records with the fixtures. Earlier runs exposed a missing font catalog, an incorrect WPF viewport reading from recycled list items and a missed demonstration deadline. The missed demonstration received no credit.

The history reader also matched all 48 steps in four saved runs, including their negative controls. Only one run used the newer completion record. Closing the source window during a separate demonstration left one unconfirmed step, zero examples and no preview. Reading that session again left its database unchanged.

A separate attempt timed out during handoff. The exercise now announces when the recording hook is ready. A new Match case run after that signal reproduced the four counts above with sample collection off. The signal does not extend the deadline.

This tests two known operations in two instrumented applications. The limited choice set and generated effects cannot establish performance in an unrelated application or game. See [the acquisition experiment](TRANSFER-ACQUISITION.md) for the separate synthetic comparison and [Oracle's evidence boundary](TRANSFER-ORACLE-BOUNDARY.md) for unresolved field requirements.
