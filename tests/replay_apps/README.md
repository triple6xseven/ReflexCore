# Teach Replay in one app and try it in another

Use an unlocked Windows desktop with Windows PowerShell 5.1, the .NET 8 SDK and the .NET Framework 4.8 Developer Pack. From the repository root, run

```powershell
dotnet build ui/ReflexCore.Studio.csproj -c Release
$dll = (Resolve-Path ./ui/bin/Release/net48/ReflexCore.Studio.dll).Path
$scratch = Join-Path $env:TEMP ("ReplayApps-" + [guid]::NewGuid().ToString("N"))
./tests/replay_apps/Test-Apps.ps1 -Assembly $dll -Scratch $scratch -AllowInput -Manual
```

Use a new scratch path for each run. **Manual** opens the Apps panel and two sample notebooks in `showcase` mode. You supply the mouse input. Keep the selected window visible. **Esc** stops an attempt.

## Transfer a tab switch

1. In **Apps**, select **FindForms** and click **Teach one action**. Wait for **Ready**, then click **Preview** at the top of the English notebook. Wait for **Learned**.
2. Select **FindWpf** and the **Open Preview** lesson. Click **Preview in app**. The Russian notebook should still show **Главная**.
3. Click **Apply once** and leave the mouse still. **Предпросмотр** should open at the bottom right and show the Russian notebook's own selected note.

Replay checks the selected tab again about 2.6 seconds after applying the action. The notebook independently records its state in `$scratch/session/FindWpf.json`. On this first switch, expect `tab=1` and `tabChanges=1`. Inspect the note contents visually.

## Teach two steps

Return both notebooks to **Home** / **Главная**. Start with both search options off. Choose **FindForms** and **Teach two steps**. At **Ready**, enable **Match case**. Wait for **Ready · Step 2**, then enable **Whole words only**. A supported tab switch or scrolling to the top or bottom can also be the second step.

Preview the pair in **FindWpf** and apply it once. For the two search options, the count should fall from 70 to 10. Check that `caseChanges` and `wordsChanges` each equal 1. Close the Apps panel to end the manual session.

## Automated checks

Omit both switches to build only. Use `-AllowInput` alone for the full interactive checks, or add `-TabsOnly`, `-PairsOnly`, `-ChoicesOnly`, `-ScrollOnly` or `-PositionOnly` for one group. Click **Run app checks** and leave the desktop free. See `$scratch/session/checks.log` for results.

**ChoicesOnly** starts with an empty store. It demonstrates **Whole words only** twice with a list visible and **Match case** twice with only the options visible. Four Russian windows start at 70 matches. The two with an extra **Поиск по кругу** option run first. The destination checks for 40 matches with the list and 30 without it. The extra option must stay off. The full run also exercises earlier lessons and contested choices.

[AppChecks](AppChecks.cs) supplies gesture samples directly to Replay during teaching. It changes the example control using Windows UI Automation. Applying a lesson in either direction uses the normal Replay path. The checker reads the sample apps’ own records, including ambiguous controls, loss of focus and a delayed reversal. Only the manual exercise covers the mouse input hook.

## Checking the choice without a desktop

Run `./tests/replay_apps/Test-PreferenceTransfer.ps1 -Assembly $dll` in Windows PowerShell. It runs the built Studio suggestion code in memory. The JSON includes hashes of the test set, DLL, probe and serialized examples before and after the predictions. The same check runs with `tasks/Test-ReflexReplay.ps1`.

Two simulated users have opposite preferences. Each shows two choices with a list present and two without. Both options start unchecked in all cases. Add one previously unseen control to each view, either Preview, Settings, History or Wrap search. This yields 16 cases for the same two choices. The two histories share identical action counts and candidate order.

| Method | Correct on changed views | Incorrect | No suggestion |
| --- | ---: | ---: | ---: |
| No lessons | 0 | 0 | 16 |
| Counts alone, tied | 0 | 0 | 16 |
| Exact control states only | 0 | 0 | 16 |
| Always choose Match case | 8 | 8 | 0 |
| Compare demonstrated preferences | 16 | 0 | 0 |

All four unchanged views matched with either exact lookup or comparison. Replay withheld a suggestion for ten split votes and two conflicting comparisons. The serialized examples had the same digest before and after the run. The set covers a narrow change to known controls. It measures recommendations only. It cannot establish how often Windows exposes the right control or whether an action succeeded in another app.
