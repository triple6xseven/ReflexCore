#requires -Version 5.1
# One protected-main, explicitly requested Windows candidate. This task never
# creates a tag, modifies a release, or registers a host on a developer PC.
param(
    [Parameter(Mandatory)][ValidatePattern('^[0-9a-f]{40}$')][string]$Revision,
    [Parameter(Mandatory)][string]$Version
)
$ErrorActionPreference='Stop'
if($env:REFLEXCORE_RUNNER_KIND -ne 'github-hosted' -or $env:RUNNER_OS -ne 'Windows' -or
   $env:GITHUB_REF -cne 'refs/heads/main' -or $env:GITHUB_EVENT_NAME -cnotin 'workflow_dispatch','workflow_run' -or
   $env:GITHUB_SHA -cne $Revision -or (git rev-parse HEAD) -cne $Revision -or
   (git status --porcelain) -or !$env:RUNNER_TEMP){throw 'Use the exact protected main checkout on a fresh hosted Windows runner.'}
. (Join-Path $PSScriptRoot '../tools/ReflexCore-ReleaseInputs.ps1')
$Version=Get-ReflexSetupVersion $Version
$baselineVersion='0.7.1-beta.1-windows.1'
if($Version -ceq $baselineVersion){throw 'Use a distinct Windows package version, not the published Beta 1 version.'}
$work=Join-Path $env:RUNNER_TEMP ('preview-'+[Guid]::NewGuid().ToString('N'))
$inputs=Join-Path $work 'previous'
$dist=Join-Path $env:RUNNER_TEMP 'preview-output'
if((Test-Path $work) -or (Test-Path $dist)){throw 'Build paths must be unused.'}
$before=[IO.DriveInfo]::new([IO.Path]::GetPathRoot($work)).AvailableFreeSpace
if($before -lt 6GB){throw 'Insufficient space to build and check both packages.'}
Write-Output "Hosted build scratch $work. Available bytes $before."
[void][IO.Directory]::CreateDirectory($work)
$env:TEMP=$env:TMP=$work
$env:REFLEXCORE_FILE_INTELLIGENCE_DISABLED='1'
$old=Join-Path $work 'PreviousSetup.exe'
$baseline='12418796B364C1D40B31C6632B55C6F1432894A5F6EFDFFED2AD03C850865FC9'
$ProgressPreference='SilentlyContinue'
$base='https://github.com/triple6xseven/ReflexCore/releases/download/v'+$baselineVersion
Invoke-WebRequest -UseBasicParsing -Uri "$base/ReflexCore-Setup-win-x64.exe" -OutFile $old -TimeoutSec 300
if((Get-FileHash $old).Hash -cne $baseline){throw 'Published Beta 1 checksum mismatch.'}
# Recover the approved redistributables from the exact published assembly.
# Extract only named entries. No installed copy, account data or models.
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
$assembly=[Reflection.Assembly]::LoadFile($old)
$stream=$assembly.GetManifestResourceStream('ReflexCore.Payload.zip')
$archive=[IO.Compression.ZipArchive]::new($stream,[IO.Compression.ZipArchiveMode]::Read)
[void][IO.Directory]::CreateDirectory($inputs)
try {
    foreach($part in @('ReflexCore/runtime/Godot.exe','Prerequisites/net48.exe',
        'ReflexCore/runtime/LICENSE-GODOT.txt','ReflexCore/runtime/THIRD-PARTY.txt',
        'ReflexCore/data/companion3d/avatar.vrm','ReflexCore/data/companion3d/avatar-bare-legs.vrm',
        'ReflexCore/data/companion3d/avatar-zxc.vrm','ReflexCore/data/companion3d/avatar-zxc-stockings.vrm')){
        $entries=@($archive.Entries | Where-Object {$_.FullName.Replace('\','/') -ceq $part})
        if($entries.Count -ne 1){throw "Missing or duplicate Beta 1 input $part"}
        $path=Join-Path $inputs ([IO.Path]::GetFileName($part))
        [IO.Compression.ZipFileExtensions]::ExtractToFile($entries[0],$path)
    }
} finally {$archive.Dispose();$stream.Dispose()}
$build=@{Godot="$inputs\Godot.exe";Net48="$inputs\net48.exe";AvatarDirectory=$inputs
    GodotNoticeDirectory=$inputs;OutputDirectory=$dist;SetupOnly=$true;Version=$Version}
& "$PSScriptRoot\Build-WindowsRelease.ps1" @build
if($LASTEXITCODE -ne 0){throw 'Windows build failed.'}
$installer=Join-Path $dist 'ReflexCore-Setup-win-x64.exe'
$hash=(Get-FileHash $installer).Hash.ToLowerInvariant()
if((Get-ChildItem $dist -Force).Count -ne 2 -or
   [IO.File]::ReadAllText("$dist\SHA256SUMS.txt").Trim() -cne "$hash  ReflexCore-Setup-win-x64.exe"){
    throw 'Unexpected Setup output or checksum.'
}
& "$PSScriptRoot\..\tasks\Test-SetupUpgrade.ps1" -Baseline $assembly -Candidate $installer -Work $work -SourceRevision $Revision -BaselineVersion $baselineVersion -CandidateVersion $Version
if((git rev-parse HEAD) -cne $Revision -or (git status --porcelain) -or
   (Get-FileHash $installer).Hash -ine $hash){throw 'Source or Setup changed during verification.'}
Write-Output "Verified Setup SHA-256 $hash"
# Bind the independently tested installer (not the enclosing Actions archive)
# to both exact workflow attempts. Never upload an unsealed or stale pair.
$runtimeRun="$env:REFLEXCORE_RUNTIME_RUN_ID/$env:REFLEXCORE_RUNTIME_RUN_ATTEMPT"
$setupRun="$env:GITHUB_RUN_ID/$env:GITHUB_RUN_ATTEMPT"
$identity=@('--revision',$Revision,'--version',$Version,'--setup-run',$setupRun,'--runtime-run',$runtimeRun)
& python -B "$PSScriptRoot/setup_candidate.py" seal $dist @identity --baseline-version $baselineVersion --baseline-sha256 $baseline.ToLowerInvariant() --tested-sha256 $hash
if($LASTEXITCODE -ne 0){throw 'Failed to seal the tested Setup candidate.'}
& python -B "$PSScriptRoot/setup_candidate.py" verify $dist @identity --expected-sha256 $hash
if($LASTEXITCODE -ne 0){throw 'Sealed candidate failed independent readback.'}
