# Try one demonstrated Export in two Windows apps

See the [Windows results](RESULTS.md) for the button swap, timing counterexample, independently checked exports, failed transfer criterion and run identities.

This source-only exercise loads the real [ReflexReplay panel](../../docs/REFLEXREPLAY.md) with a disposable preset library. The normal recorder still follows gestures. The separate lab command re-identifies one specific Export action on report 042. A new layout needs a new result reference. The second app does **not** need another demonstration of the click.

## Build and isolate the test

Use Windows PowerShell 5.1 on an unlocked interactive Windows desktop. The two test executables use the .NET Framework 4.8 developer pack and the .NET SDK 8.0.427 compiler. The [binding](../../ui/ReplayExportBinding.cs) checks the exact fixture binaries. A different compiler or manifest can produce a refusal. Keep the executable checks intact.

From the repository root, using the default Cargo output directory, run

```powershell
cargo build --release --locked
dotnet build ui/ReflexCore.Studio.csproj -c Release
$repo = (Get-Location).ProviderPath
$scratch = Join-Path $env:LOCALAPPDATA ("ReplayLab-" + [guid]::NewGuid().ToString("N"))
[void][IO.Directory]::CreateDirectory($scratch)
$dll = Join-Path $repo 'ui/bin/Release/net48/ReflexCore.Studio.dll'
$exercise = @{ StudioRoot=$repo; Assembly=$dll; ScratchParent=$scratch; Interactive=$true }
./tasks/Test-ReflexReplay.ps1 -Assembly $dll
./tests/replay_export/Test-Checks.ps1 -Assembly $dll -ScratchParent $scratch
```

These last two checks use reflection and ordinary test files. They need no interactive permission. The following exercises use an actual desktop. Use an isolated test session. Leave the test window uncovered during capture. **Esc** stops an attempt. Do not mix in real data or a second controller. The launcher prints a new directory and free space for each run. Keep receipts private. Close the lab and its fixtures before retiring disposable output.

## Check real exports without granting input

For the optional [batch timing check](RESULTS.md#batch-comparison), run `./tests/replay_export/Measure-FileBatch.ps1 -Assembly $dll -ScratchParent $scratch`. Use a fresh Windows PowerShell process for each assembly. The script creates nine disposable reports, checks each verdict and explanation, and prints timings and SHA-256 digests. It needs no windows or input.

Start the manual exercise below. In **Compare exports**, select a rule before choosing **Use example…**. You can compare your own local reports without choosing a target window. For a small synthetic migration check, create these three files in the new scratch directory.

```powershell
Set-Content -LiteralPath "$scratch/expected.csv" -Value "id,total`r`n001,23" -Encoding UTF8
Set-Content -LiteralPath "$scratch/converted.tsv" -Value "id`ttotal`r`n001`t23" -Encoding UTF8
Set-Content -LiteralPath "$scratch/changed.tsv" -Value "id`ttotal`r`n1`t23" -Encoding UTF8
```

In **CSV / TSV columns**, both TSV reports match the example. In **CSV / TSV data**, only `converted.tsv` matches. The other tool dropped leading zeros. Switching rules clears the reference, so select `expected.csv` again. **Exact file** rejects both conversions because the separators changed. These are deterministic read-only comparisons. They never supply training labels.

## Manually check the changed layout

```powershell
./tasks/Test-InteractiveReplayExport.ps1 @exercise
$run = (Get-ChildItem -LiteralPath $scratch -Filter 'interactive-*' -Directory | Sort-Object CreationTimeUtc -Descending | Select-Object -First 1).FullName
$form = Join-Path $run 'fixture'
$tool = Join-Path $repo 'tests/replay_export/fixtures/Fixture.ps1'
```

1. In ReflexReplay select **ReplayFormsFixture**. Open **Teach and transfer Export**. Choose **Teach Export**, switch to the form, wait for **Ready**, then click **Export** once. Check for **Export learned**.
2. Run the following two commands. They move the button and supply the correct result without a second demonstration.

```powershell
& $tool -Root $form -Sequence 1 -Command 'reset swapped both 53'
& $tool -Root $form -Sequence 2 -Command 'reference'
```

3. Choose **Bind result…** and select `report.txt` inside the fixture directory. Return to the form and wait for **Result bound**. Reset it with the next command.

```powershell
& $tool -Root $form -Sequence 3 -Command 'reset swapped both 53'
```

4. Choose **Preview target**, return to the form, then check the side, position and map in Replay. Preview sends nothing. Choose **Export once**, switch back to the form and leave it alone for the full check. Inspect the independent app journal and file with the first command below. Expect Export 1, Preview 0, the correct final view and matching bytes.
5. Run the remaining commands one at a time. Sequence 4 sets up a short-lived banner followed by a late file. Preview and run again. A byte match cannot rescue the changed screen. Sequence 5 sets up two plausible targets. Preview should report **Ambiguous** with zero actions in that trial.

```powershell
& $tool -Root $form -Evaluate
& $tool -Root $form -Sequence 4 -Command 'reset swapped non-overlap 0'
# After preview and one dispatch, inspect the outcome before resetting again.
& $tool -Root $form -Evaluate
& $tool -Root $form -Sequence 5 -Command 'reset duplicate both 54'
```

Keep Replay open. Start the second app from the same directory.

```powershell
$wpf = Join-Path $run 'wpf'
Start-Process -FilePath "$run/bin/ReplayWpfFixture.exe" -WorkingDirectory $run -WindowStyle Normal -ArgumentList @('--root',('"' + $wpf + '"'),'--layout','stacked','--seed','121')
```

Once the WPF window is ready, run `& $tool -Root $wpf -Sequence 1 -Command 'reference'`. Choose **Refresh**, select **ReplayWpfFixture** and bind its own `report.txt` while the correct result is visible. Run `& $tool -Root $wpf -Sequence 2 -Command 'reset stacked both 121'`. Repeat the preview, one dispatch and independent check on `$wpf`. The WPF implementation schedules publication differently. Each app has its own output path, command sequence and journal.

For a separate baseline, start a fresh manual session, select the Forms fixture and use **Record** for one click on the original Export. Return to save. Choose **Remember view**, switch to the form, then select **Check file…** and its report. Reset to the swapped layout, inspect the ordinary **Preview** timeline and run **Play + check**. Use **Evaluate** to see which button received the old gesture. Reset to the original layout for a positive control or to `original non-overlap 0` for the timing counterexample. Always advance the command sequence. The baseline uses only disposable output.

## Measure a separate session

For the 42 diagnostic cases use `-Run Qualify`. For the 160-case frozen study use `-Run Panel`. Choose **one** per session. Do not pool diagnostic rows with study data. Run the launcher and keep a separate copy of the input receipt **before** teaching or collecting.

```powershell
./tasks/Test-InteractiveReplayExport.ps1 @exercise -Run Panel
$run = (Get-ChildItem -LiteralPath $scratch -Filter 'interactive-*' -Directory | Sort-Object CreationTimeUtc -Descending | Select-Object -First 1).FullName
$pin = Join-Path $scratch ((Split-Path $run -Leaf) + '.inputs.json')
[IO.File]::Copy((Join-Path $run 'session.json'), $pin, $false)
```

Teach one Export in the original Forms window. The top button authorizes **one group** at a time. Each group uses a fresh process. The harness selects that exact window, supplies the app-specific correct view and file reference, runs preview and uses the same one-shot transport as the manual exercise. It never clicks through system file dialogs. A separate assessor reopens the bytes and reads the fixture journal. A manual interruption can leave **Continue at case** available. Only the next case can start. Keep a failed or incomplete session out of fitting.

After all groups finish, close the two windows. Inspect the session locally. New lab sessions require a single accepted teaching action in the separate Forms journal. Each later attempt must refer to the same demonstration, even after switching app or layout. The link stays in local attempt receipts. The Rust policies never see it. Previously captured sessions without this field report `one_shared_demonstration_checked = false` and cannot retrospectively establish that link.

```powershell
$measure = @{
    SessionDirectory = $run
    SessionReceipt   = $pin
    StudioAssembly   = $dll
    Capture          = Join-Path $repo 'target/release/reflex-vision-capture.exe'
    Inspector        = Join-Path $repo 'target/release/reflexcore.exe'
}
$review = ./tests/replay_export/Measure-Panel.ps1 @measure | ConvertFrom-Json
$review.inspection
$review.one_shared_demonstration_checked
$review.groups
```

Only the full, precommitted **Panel** supports a single offline fit. Confirm the acquisition hash against the original bytes and retain the prior, recipe, report and marker. Do not edit the manifest or rerun a loss.

```powershell
$digest = (Get-FileHash -LiteralPath "$run/replay/acquisition.json" -Algorithm SHA256).Hash.ToLowerInvariant()
if ($digest -cne $review.inspection.acquisition_sha256) { throw 'Acquisition changed.' }
./tests/replay_export/Measure-Panel.ps1 @measure -ExpectedAcquisition $digest -FitOnce
```

The [wire format](desktop_wire.md) defines the projection and assessor rules. The shipping CLI only inspects the receipt. Only the opt-in Rust test consumes the study, writes `plan/desktop-study.started.json` before fitting and emits `report.json`. These local pins detect changes against retained originals. They cannot authenticate a person or third-party dataset. No fitted table is installed.

For the independent capture lifetime test, run `./tests/replay_export/Test-LiveCaptureCancellation.ps1 @exercise` with the lab closed. It cancels during a borrowed frame on 100 real opens and checks retirement. Its Stop durations measure the call itself. They exclude later worker cleanup.
