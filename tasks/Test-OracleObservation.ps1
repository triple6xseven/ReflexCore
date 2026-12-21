# Windows PowerShell 5.1. Uses only a generated visible surface on the interactive desktop.
[CmdletBinding()]
param([Parameter(Mandatory)][string]$RuntimeRoot, [string]$Studio, [switch]$AllowVisibleFixture,
      [switch]$CheckLabels, [switch]$CheckLocalModel, [switch]$MeasureFieldWindow)
$ErrorActionPreference='Stop'
if (!$AllowVisibleFixture) { throw 'Use -AllowVisibleFixture on an unlocked desktop.' }
$fieldStudy = $CheckLocalModel -or $MeasureFieldWindow
if (($fieldStudy -and $CheckLabels) -or ($CheckLocalModel -and $MeasureFieldWindow)) {
    throw 'Choose one of the offline label, continuity or local model checks.'
}
$root = (Resolve-Path -LiteralPath $RuntimeRoot).ProviderPath
if (!$Studio) { $Studio = Join-Path $root 'ui\bin\Release\net48\ReflexCore.Studio.dll' }
$studio = (Resolve-Path -LiteralPath $studio).ProviderPath
$helper = Join-Path $root 'target\release\reflex-vision-capture.exe'
$source = Join-Path $PSScriptRoot 'OracleObservationFixture.cs'
$fields = Join-Path $PSScriptRoot 'OracleFieldSample.cs'
$artifacts = @($studio, $helper, $source, $fields)
if ($CheckLabels -or $fieldStudy) { $artifacts += Join-Path $root 'target\release\reflexcore.exe' }
$hashes = @(foreach ($path in $artifacts) { (Get-FileHash -LiteralPath $path).Hash })
$compiler = (Get-ChildItem (Join-Path $env:ProgramFiles 'dotnet/sdk/*/Roslyn/bincore/csc.dll') |
    Sort-Object { [version]($_.Directory.Parent.Parent.Name -replace '-.*$') } -Descending |
    Select-Object -First 1).FullName
if (!$compiler) { throw 'The .NET SDK C# compiler is unavailable.' }
$references = foreach ($assembly in 'System','System.Core','System.Web.Extensions','System.Drawing','PresentationCore',
                                    'PresentationFramework','WindowsBase','System.Xaml','System.Windows.Forms') {
    [Reflection.Assembly]::LoadWithPartialName($assembly).Location
}

function Assert-OrdinaryDirectory([string]$Path) {
    $directory = [IO.DirectoryInfo]::new($Path)
    while ($directory) {
        if (!$directory.Exists -or ($directory.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw 'The qualification directory is redirected.'
        }
        $directory = $directory.Parent
    }
}

$base = [Environment]::GetFolderPath('LocalApplicationData')
if ($CheckLocalModel -and ($env:LOCALAPPDATA -cne $base -or $env:REFLEXCORE_QUEUE_MANIFEST)) {
    throw 'The local study needs the interactive provider lease and campaign ledger.'
}
foreach ($segment in 'ReflexCore','testing') {
    Assert-OrdinaryDirectory $base
    $base = Join-Path $base $segment
    if (!(Test-Path -LiteralPath $base)) { [void](New-Item -ItemType Directory -Path $base) }
}
Assert-OrdinaryDirectory $base
$free = [IO.DriveInfo]::new([IO.Path]::GetPathRoot($base))
$before = $free.AvailableFreeSpace
$token = [Guid]::NewGuid().ToString('N')
$scratch = Join-Path $base ('oracle-window-' + $token)
$marker = Join-Path $scratch '.owner'
$exe = Join-Path $scratch 'OracleObservationFixture.exe'
$profile = Join-Path $scratch 'profile'
$companion = Join-Path $profile 'companion'
Write-Host "Observation scratch: $scratch"
[void](New-Item -ItemType Directory -Path $scratch)
[IO.File]::WriteAllText($marker, $token, [Text.Encoding]::ASCII)
$child = $null
try {
    [void](New-Item -ItemType Directory -Path $profile)
    [void](New-Item -ItemType Directory -Path $companion)
    # Keep Companion on the generated configuration, including its legacy fallback.
    [IO.File]::WriteAllText("$companion\settings.json", '{"classic_clickthrough":true}')
    $options = @('/nologo','/target:exe','/nostdlib','/utf8output',"/out:$exe") +
        (@([object].Assembly.Location,$studio) + $references | ForEach-Object { "/reference:$_" }) + @($source,$fields)
    & dotnet $compiler @options
    if ($LASTEXITCODE) { throw 'Could not compile the Oracle fixture.' }
    $start = [Diagnostics.ProcessStartInfo]::new($exe, ('"{0}" "{1}" "{2}"' -f $studio,$root,$token))
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.WorkingDirectory = $scratch
    $start.RedirectStandardOutput = $true
    $start.StandardOutputEncoding = [Text.Encoding]::UTF8
    $start.RedirectStandardError = $true
    foreach ($key in 'APPDATA','TEMP','TMP') { $start.EnvironmentVariables[$key] = $profile }
    # Real inference must contend for the same provider as the operator's other sessions.
    if (!$CheckLocalModel) { $start.EnvironmentVariables['LOCALAPPDATA'] = $profile }
    $start.EnvironmentVariables['RC_ORACLE_FIXTURE_MODEL'] = if ($CheckLocalModel) { '1' } else { '0' }
    $start.EnvironmentVariables['RC_ORACLE_FIXTURE_HOLD'] = if ($MeasureFieldWindow) { '1' } else { '0' }
    $start.EnvironmentVariables['REFLEXCORE_COMPANION_DIRECTORY'] = $companion
    [void]$start.EnvironmentVariables.Remove('REFLEXCORE_QUEUE_MANIFEST')
    $start.EnvironmentVariables['REFLEXCORE_FILE_INTELLIGENCE_DISABLED'] = '1'
    $start.EnvironmentVariables['RC_ORACLE_FIXTURE_OCR'] = if ($CheckLabels) { '1' } else { '0' }
    $child = [Diagnostics.Process]::Start($start)
    $response = $child.StandardOutput.ReadToEndAsync()
    $errors = $child.StandardError.ReadToEndAsync()
    if (!$child.WaitForExit($(if ($CheckLocalModel) { 310000 } else { 90000 }))) { throw 'The Oracle fixture did not retire.' }
    if ($child.ExitCode -ne 0) { throw $errors.GetAwaiter().GetResult() }
    $witness = $response.GetAwaiter().GetResult() | ConvertFrom-Json
    if ($CheckLabels -and (!$witness.recognize -or $witness.firstOcrMs -lt 0 -or $witness.trackedMs -lt $witness.firstOcrMs -or
        $witness.coverage -lt 90 -or !$witness.heldPrompt -or !$witness.verifiedCounters -or !$witness.fieldReview -or !$witness.compared -or
        !$witness.phaseAware -or !$witness.trialChecked -or !$witness.capacityChecked -or !$witness.changeChecked -or !$witness.forecastChecked -or
        !$witness.timingChecked -or $witness.priorWait -le 0 -or $witness.laterWait -le 2000 -or
        $witness.earlyWait -le 0 -or $witness.earlyWait -ge 2000 -or
        !$witness.continuedChecked -or !$witness.responseChecked -or $witness.reopenedLimit -notin 1,2 -or $witness.frozenPercent -notin 39,40)) {
        throw 'Missing recognition, spatial readback, prompt recovery, counter readback, field review or forecast comparison'
    }
    if ($fieldStudy) {
        if ($witness.modelTrial -ne $CheckLocalModel.IsPresent -or !$witness.stopped -or !$witness.rows) {
            throw 'Missing field study evidence.'
        }
        # A terminated request or an incorrect choice is still worth measuring.
        # Record the full negative result before returning a failing exit status.
        $passed = $witness.rows.Count -eq 1 -and $witness.rows[0].held -eq $true
        if ($CheckLocalModel) {
            $passed = ($witness.rows.key -join ',') -ceq 'A,B,C,F' -and
                ($witness.rows.choice -join ',') -ceq '3,2,1,0' -and
                @($witness.rows | Where-Object { !$_.display }).Count -eq 0
        }
    } elseif (!$witness.start -or !$witness.paint -or !$witness.resized -or !$witness.hidden -or
        !$witness.restored -or !$witness.sourceLost -or !$witness.navigation -or !$witness.headerStop) {
        throw 'Observation qualification is incomplete.'
    }
    for ($i=0; $i -lt $artifacts.Count; $i++) {
        if ((Get-FileHash -LiteralPath $artifacts[$i]).Hash -cne $hashes[$i]) { throw 'Artifact changed.' }
    }
} finally {
    if ($child) {
        if (!$child.HasExited) { $child.Kill(); $child.WaitForExit() }
        $child.Dispose()
    }
    $directories = @($companion,$profile,$scratch)
    foreach ($dir in $directories) {
        if (Test-Path -LiteralPath $dir) { Assert-OrdinaryDirectory $dir }
    }
    if ([IO.File]::ReadAllText($marker) -cne $token) { throw 'Fixture ownership changed. Retaining scratch.' }
    $files = @($exe,"$companion\settings.json","$companion\studio-appearance.json",$marker)
    foreach ($path in $files) {
        if ((Test-Path -LiteralPath $path) -and
            ((Get-Item -LiteralPath $path -Force).Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw 'Fixture file was redirected. Retaining scratch.'
        }
    }
    foreach ($path in $files) {
        if (Test-Path -LiteralPath $path -PathType Leaf) { Remove-Item -LiteralPath $path -Force }
    }
    foreach ($dir in $directories) {
        if (Test-Path -LiteralPath $dir) { [IO.Directory]::Delete($dir, $false) }
    }
}
[ordered]@{
    studio_sha256=$hashes[0]; helper_sha256=$hashes[1]; witness_sha256=$hashes[2]; field_sample_sha256=$hashes[3]
    native_sha256=if($CheckLabels -or $fieldStudy){$hashes[4]}else{$null}; ui=$witness
    field_study_passed=if ($fieldStudy) { $passed } else { $null }
    scratch_removed=!(Test-Path -LiteralPath $scratch); free_before=$before; free_after=$free.AvailableFreeSpace
} | ConvertTo-Json -Depth 7
if ($fieldStudy -and !$passed) { exit 2 }
