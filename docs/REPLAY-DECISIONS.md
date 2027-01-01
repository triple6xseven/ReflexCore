# Show Replay a search setting

This developer exercise asks a concrete question. After watching one choice in a WinForms search window, can Replay find that same setting in a Russian WPF window with different controls, then do it again on a different document in the original app?

## Try it on Windows

Use a trusted checkout, the Windows Studio build prerequisites and an interactive desktop. The exercise only opens its own temporary applications. It needs foreground access for about a minute. Close sensitive windows first.

```powershell
dotnet build ui/ReflexCore.Studio.csproj -c Release
$scratch = Join-Path $env:TEMP ('Replay-' + [guid]::NewGuid().ToString('N'))
.\tests\replay_apps\Test-Decision.ps1 -Scratch $scratch -AllowInput -AdmitPreview
```

1. Click **Run app checks**. Wait for **Ready**.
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

## Observed results

Two runs used real Windows controls and an operator click supplied through Computer Use. All documents and application counters came from the project fixtures. These numbers count matching lines before and after the choice.

| Setting | Source | Target | Fresh source | Fresh target | Examples |
| --- | --- | --- | --- | --- | --- |
| Whole words only | 70 → 40 | 77 → 33 | 48 → 32 | 45 → 18 | 2 with opt-in |
| Match case | 70 → 30 | 77 → 55 | 48 → 24 | 45 → 36 | 0 by default |

Both runs passed the six interruption and conflict controls. A separate readback compared all 24 records with the fixtures. Earlier runs exposed a missing font catalog, an incorrect WPF viewport reading from recycled list items and a missed demonstration deadline. The missed demonstration received no credit.

This tests two known operations in two instrumented applications. The limited choice set and generated effects cannot establish performance in an unrelated application or game. See [the acquisition experiment](TRANSFER-ACQUISITION.md) for the separate synthetic comparison and [Oracle's evidence boundary](TRANSFER-ORACLE-BOUNDARY.md) for unresolved field requirements.
