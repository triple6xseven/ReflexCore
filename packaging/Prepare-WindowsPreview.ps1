#requires -Version 5.1
# One protected-main, manually requested Windows candidate. This task never
# creates a tag, modifies a release, or registers a host on a developer PC.
param([Parameter(Mandatory)][ValidatePattern('^[0-9a-f]{40}$')][string]$Revision)
$ErrorActionPreference='Stop'
if($env:REFLEXCORE_RUNNER_KIND -ne 'github-hosted' -or $env:RUNNER_OS -ne 'Windows' -or
   $env:GITHUB_REF -cne 'refs/heads/main' -or $env:GITHUB_EVENT_NAME -cne 'workflow_dispatch' -or
   $env:GITHUB_SHA -cne $Revision -or (git rev-parse HEAD) -cne $Revision -or
   (git status --porcelain) -or !$env:RUNNER_TEMP){throw 'Use the exact protected main checkout on a fresh hosted Windows runner.'}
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
$old=Join-Path $work 'Preview5.exe'
$baseline='774936EB4C0310D744CAFAB8E0B87EE745D6C7108073B412DD54E920B68101A8'
$ProgressPreference='SilentlyContinue'
$base='https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-alpha.2-windows.5'
Invoke-WebRequest -UseBasicParsing -Uri "$base/ReflexCore-Setup-win-x64.exe" -OutFile $old -TimeoutSec 300
if((Get-FileHash $old).Hash -cne $baseline){throw 'Preview 5 checksum mismatch.'}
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
        if($entries.Count -ne 1){throw "Missing or duplicate Preview 5 input $part"}
        $path=Join-Path $inputs ([IO.Path]::GetFileName($part))
        [IO.Compression.ZipFileExtensions]::ExtractToFile($entries[0],$path)
    }
} finally {$archive.Dispose();$stream.Dispose()}
$build=@{Godot="$inputs\Godot.exe";Net48="$inputs\net48.exe";AvatarDirectory=$inputs
    GodotNoticeDirectory=$inputs;OutputDirectory=$dist;Version='0.7.1-alpha.2-windows.6';SetupOnly=$true}
& "$PSScriptRoot\Build-WindowsRelease.ps1" @build
if($LASTEXITCODE -ne 0){throw 'Windows build failed.'}
$installer=Join-Path $dist 'ReflexCore-Setup-win-x64.exe'
$hash=(Get-FileHash $installer).Hash.ToLowerInvariant()
if((Get-ChildItem $dist -Force).Count -ne 2 -or
   [IO.File]::ReadAllText("$dist\SHA256SUMS.txt").Trim() -cne "$hash  ReflexCore-Setup-win-x64.exe"){
    throw 'Unexpected Setup output or checksum.'
}
& "$PSScriptRoot\..\tasks\Test-SetupUpgrade.ps1" -Baseline $assembly -Candidate $installer -Work $work -SourceRevision $Revision
if((git rev-parse HEAD) -cne $Revision -or (git status --porcelain) -or
   (Get-FileHash $installer).Hash -ine $hash){throw 'Source or Setup changed during verification.'}
Write-Output "Verified Setup SHA-256 $hash"
