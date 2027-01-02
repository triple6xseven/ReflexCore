# Try one demonstrated Export in two Windows apps

See the [Windows results](RESULTS.md) for the button swap, timing counterexample, independently checked exports, failed transfer criterion and run identities.

The interactive host now opens [Tasks](../../docs/REFLEXREPLAY.md#tasks-preview) with an empty library. Choose **Record & check** before demonstrating Export. A disposable preset library only isolates the recordings. Task confirmations act on the selected real folders. Use dedicated scratch folders for tests.

To check the file task path on a Windows build, run `./tests/replay_export/Test-FileTasks.ps1 -Assembly ./ui/bin/Release/net48/ReflexCore.Studio.dll -ScratchParent (Join-Path $env:LOCALAPPDATA 'Temp')` with Windows PowerShell. It creates its own fixtures. It uses synthetic Openverse metadata and a process-local Temp directory. It does not make network requests, post anything, or remove personal files.

This source-only exercise loads the real [ReflexReplay panel](../../docs/REFLEXREPLAY.md) with a disposable preset library. The normal recorder still follows gestures. The separate lab command re-identifies one specific Export action on report 042. A new layout needs a new result reference. The second app does **not** need another demonstration of the click.

The lab now keeps watching for 5.5 seconds after dispatch, even if a success message appears early. It checks which file revision the selected app announced on its own window. Try the external writer case in **Qualify**. Matching bytes alone should leave the file result unconfirmed. This convention requires a cooperating fixture and does not apply to ordinary playback.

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

## Try a choice in a fresh process

Use the isolated lab to [learn a choice](../../docs/REFLEXREPLAY.md#learn-from-your-choices). From the same PowerShell session, build the host once. Each call to `Start-ChoiceExample` below creates a fresh session. Close the first panel before opening the second.

```powershell
./tests/replay_export/Build-Lab.ps1 -OutputDirectory "$scratch/bin"
function Start-ChoiceExample {
    $session = Join-Path $scratch ([guid]::NewGuid().ToString("N"))
    Write-Output $session
    & "$scratch/bin/ReplayLab.exe" --interactive-choices $dll $repo $session
}
Start-ChoiceExample
```

In the first panel, enable **Learn from my choices**. Preview copying three synthetic IPA files with different modification times. Make the oldest file the largest. Uncheck just that file and confirm the two copies. In the next panel, preview copying five different APK files to another empty directory. Make the newest two the smallest. Check that the suggestion selects those two and offers an undo before copying. The files need only have the specified extension. Compare output names and SHA-256 digests with the expected two sources.

To test learning without copying, enable learning in a fresh session and find three different CSV files. Make one the newest and largest. Choose **Teach selection…**, click its row and press **Teach 1**. Search a second set where the largest is older. Check that the panel asks which file to keep. Teach it the newest one. In a new process, find five TSV files with the newest file smallest. **Use newest file** should select just that file. Check that neither original folder changed and no additional lesson was recorded for accepting the suggestion.

With an accepted search suggestion, change **From** to an empty folder. Preview again and try `Copy them to Desktop` or `Скопируй их на рабочий стол`. Expect a request for a new search and no previously selected files. Do not confirm a copy.

For a second lesson, keep the same test memory. After teaching the two-column price check below, teach four-column reports with rows such as `Studio,0,0,8.33`, varying only the last number. Verify another report and teach a normal file selection. Restart the test panel. **Reuse check…** should choose the two-column rule for a city and order count, and the four-column rule for a build job. Review the roles in each case. Try an unknown width and a word in the numeric column. Neither case should admit an unchecked copy. Compare with [the Windows exercise](RESULTS.md#keeping-a-second-report-check).

For the reverse report transfer, in **Tasks** teach three price lists with fixed product codes and changing numeric prices. Verify a copy of a fourth list. Restart the test panel with the same isolated memory. Open **Record & check → Compare exports → Reuse column check…**, supply one TSV with two cities and numeric order counts, then review and approve the roles. Check three CSV exports with the new headers. One should pass, one should fail on a replaced city and one on a word in the numeric column. In **Tasks**, use **Forget choices**. Recheck the good file alone. The comparison must still pass and the saved check count must stay at zero. Repeat the clearing test with a freshly taught three-file comparison still open.

The `--interactive-choices` host shares only the optional choice memory in the sibling `choices` directory under the same scratch parent. Preset stores stay separate. Use a fresh scratch parent to repeat the experiment independently. The original `--interactive` mode keeps both stores inside the individual session.

## Check real exports without granting input

For the optional [batch timing check](RESULTS.md#batch-comparison), run `./tests/replay_export/Measure-FileBatch.ps1 -Assembly $dll -ScratchParent $scratch`. Use a fresh Windows PowerShell process for each assembly. The script creates nine disposable reports, checks each verdict and explanation, and prints timings and SHA-256 digests. It needs no windows or input.

Start the manual exercise below. In **Compare exports**, select a rule before choosing **Use example…**. You can compare your own local reports without choosing a target window. For a small synthetic migration check, create these three files in the new scratch directory.

```powershell
Set-Content -LiteralPath "$scratch/expected.csv" -Value "id,total`r`n001,23" -Encoding UTF8
Set-Content -LiteralPath "$scratch/converted.tsv" -Value "id`ttotal`r`n001`t23" -Encoding UTF8
Set-Content -LiteralPath "$scratch/changed.tsv" -Value "id`ttotal`r`n1`t23" -Encoding UTF8
```

In **CSV / TSV columns**, both TSV reports match the example. In **CSV / TSV data**, only `converted.tsv` matches. The other tool dropped leading zeros. Switching rules clears the reference, so select `expected.csv` again. **Exact file** rejects both conversions because the separators changed. These are deterministic read-only comparisons. They never supply training labels.

## Check a price update

This exercise uses only generated files. Use the same `$scratch` folder from the build steps. Run this block once and keep the printed directory open.

```powershell
$prices = Join-Path $scratch ('prices-' + [guid]::NewGuid().ToString('N'))
$examples = [ordered]@{
    '01-price-list.csv' = "sku,name,price`n001,`"Tea, green`",7`n002,Coffee,3`n"
    '02-price-list.tsv' = "$([char]0xfeff)sku`tname`tprice`r`n`"001`"`tTea, green`t9`r`n002`tCoffee`t4`r`n"
    '03-price-list.csv' = "sku,name,price`n001,`"Tea, green`",8`n002,Coffee,5`n"
    '04-new-prices.tsv' = "sku`tname`tprice`n001`tTea, green`t11`n002`tCoffee`t2"
    '05-lost-zero.csv' = "sku,name,price`n01,`"Tea, green`",11`n002,Coffee,2"
    '06-renamed.csv' = "sku,name,price`n001,`"Tea, green`",11`n002,Tea,2"
    '07-no-price.csv' = "sku,name,price`n001,`"Tea, green`",11`n002,Coffee,"
    '08-reordered.tsv' = "sku`tname`tprice`n002`tCoffee`t2`n001`tTea, green`t11"
    '09-fewer.csv' = "sku,name,price`n001,`"Tea, green`",11"
    '10-same.csv' = "sku,name,price`n001,`"Tea, green`",7`n002,Coffee,3`n"
    '11-damaged.csv' = "sku,name,price`n001,`"Tea, green`",11`n002,Coffee"
    '12-extra-column.csv' = "sku,name,price,tax`n001,`"Tea, green`",11,1`n002,Coffee,2,1"
    '13-new-prices.csv' = "sku,name,price`n001,`"Tea, green`",9.75`n002,Coffee,0"
    '14-text.csv' = "sku,name,price`n001,`"Tea, green`",unknown`n002,Coffee,3"
    '15-separator.tsv' = "sku`tname`tprice`n001`tTea, green`t10,25`n002`tCoffee`t3"
}
$prices
$encoding = New-Object Text.UTF8Encoding($false)
[void](New-Item -ItemType Directory -Path $prices)
foreach ($name in $examples.Keys) {
    [IO.File]::WriteAllText((Join-Path $prices $name), $examples[$name], $encoding)
}
```

1. In the manual panel, open **Compare exports**. Select **Stable columns** and use **Choose 3 files…** for 01, 02 and 03 together.
2. Expect two fixed columns, one numeric column and two data rows. **Check exports…** should be unavailable until you select **Use rule**.
3. Choose 04 through 15 together. Expect **3 matched · 9 different · 0 unresolved**. Only 04, 10 and 13 pass. File 05 loses a leading zero in record 2, column 1. File 07 loses a value in record 3, column 3. File 11 loses a whole field, and 14 and 15 violate the demonstrated number format.
4. Choose three examples again. Cancelling the picker should preserve the current rule. Submitting a new selection and pressing **Stop check** during the read should leave no rule. Close the panel and discard the generated directory when finished.

These synthetic cases exercise one reviewed rule. They are separate from the desktop training and evaluation runs. See [the comparison with single-example checks](RESULTS.md#price-list-check).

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

In each group, compare `complete_windows` with `windows_with_screen_sample_in_last_650ms`. A full window with an old final frame should remain unresolved. Check `other_writers` against `withheld_other_writer_matches` and look for `unexpected_overlap`. A completed time window can contain a mismatch, a missing file or an unresolved export.

Only the full, precommitted **Panel** supports a single offline fit. Confirm the acquisition hash against the original bytes and retain the prior, recipe, report and marker. Do not edit the manifest or rerun a loss.

```powershell
$digest = (Get-FileHash -LiteralPath "$run/replay/acquisition.json" -Algorithm SHA256).Hash.ToLowerInvariant()
if ($digest -cne $review.inspection.acquisition_sha256) { throw 'Acquisition changed.' }
./tests/replay_export/Measure-Panel.ps1 @measure -ExpectedAcquisition $digest -FitOnce
```

The [wire format](desktop_wire.md) defines the projection and assessor rules. The shipping CLI only inspects the receipt. Only the opt-in Rust test consumes the study, writes `plan/desktop-study.started.json` before fitting and emits `report.json`. These local pins detect changes against retained originals. They cannot authenticate a person or third-party dataset. No fitted table is installed.

For the independent capture lifetime test, run `./tests/replay_export/Test-LiveCaptureCancellation.ps1 @exercise` with the lab closed. It cancels during a borrowed frame on 100 real opens and checks retirement. Its Stop durations measure the call itself. They exclude later worker cleanup.
