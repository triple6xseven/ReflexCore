# Windows PowerShell 5.1. Use the exact protected-main or installed Studio and native runtime.
param([Parameter(Mandatory)][string]$RuntimeRoot)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath $RuntimeRoot).ProviderPath
$studio = Join-Path $root 'ui\bin\Release\net48\ReflexCore.Studio.dll'
$native = Join-Path $root 'target\release\reflexcore.exe'
$source = Join-Path $PSScriptRoot 'StudioDeltaFixture.cs'
$artifacts = @($studio, $native, $source)
$hashes = @(foreach ($path in $artifacts) { (Get-FileHash -LiteralPath $path).Hash })
$compiler = (Get-ChildItem (Join-Path $env:ProgramFiles 'dotnet/sdk/*/Roslyn/bincore/csc.dll') |
    Sort-Object { [version]($_.Directory.Parent.Parent.Name -replace '-.*$') } -Descending |
    Select-Object -First 1).FullName
if (!$compiler) { throw 'The .NET SDK C# compiler is unavailable.' }
$references = foreach ($assembly in 'System','System.Core','System.Web.Extensions','PresentationCore',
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
foreach ($segment in 'ReflexCore','testing') {
    Assert-OrdinaryDirectory $base
    $base = Join-Path $base $segment
    if (!(Test-Path -LiteralPath $base)) { [void](New-Item -ItemType Directory -Path $base) }
}
Assert-OrdinaryDirectory $base
$free = [IO.DriveInfo]::new([IO.Path]::GetPathRoot($base))
$before = $free.AvailableFreeSpace
$token = [Guid]::NewGuid().ToString('N')
$scratch = Join-Path $base ('studio-delta-' + $token)
$marker = Join-Path $scratch '.owner'
$exe = Join-Path $scratch 'StudioDeltaFixture.exe'
$profile = Join-Path $scratch 'profile'
$companion = Join-Path $profile 'companion'
$scope = Join-Path $scratch 'source'
$folder = Join-Path $scope 'build'
$profileHome = Join-Path $profile 'ReflexCore'
$store = Join-Path $profileHome 'file-intelligence'
$inventory = Join-Path $profileHome 'Shelf'
$database = Join-Path $store 'index.sqlite3'
Write-Host "Owned Delta fixture: $scratch"
[void](New-Item -ItemType Directory -Path $scratch)
[IO.File]::WriteAllText($marker, $token, [Text.Encoding]::ASCII)
$child = $null
try {
    foreach ($dir in $profile,$companion,$scope,$folder) {
        [void](New-Item -ItemType Directory -Path $dir)
    }
    # Keep Companion on the generated configuration, including its legacy fallback.
    [IO.File]::WriteAllText("$companion\settings.json", '{"classic_clickthrough":true}')
    $options = @('/nologo','/target:exe','/nostdlib','/utf8output',"/out:$exe") +
        (@([object].Assembly.Location,$studio) + $references | ForEach-Object { "/reference:$_" }) + @($source)
    & dotnet $compiler @options
    if ($LASTEXITCODE) { throw 'Could not compile the Studio Delta fixture.' }
    $start = [Diagnostics.ProcessStartInfo]::new($exe, ('"{0}" "{1}" "{2}"' -f $studio,$native,$token))
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.WorkingDirectory = $scratch
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    foreach ($key in 'LOCALAPPDATA','APPDATA','TEMP','TMP') { $start.EnvironmentVariables[$key] = $profile }
    $start.EnvironmentVariables['REFLEXCORE_COMPANION_DIRECTORY'] = $companion
    [void]$start.EnvironmentVariables.Remove('REFLEXCORE_QUEUE_MANIFEST')
    [void]$start.EnvironmentVariables.Remove('REFLEXCORE_FILE_INTELLIGENCE_DISABLED')
    $child = [Diagnostics.Process]::Start($start)
    $response = $child.StandardOutput.ReadToEndAsync()
    $errors = $child.StandardError.ReadToEndAsync()
    if (!$child.WaitForExit(90000)) { throw 'The Studio Delta fixture did not retire.' }
    if ($child.ExitCode -ne 0) { throw $errors.GetAwaiter().GetResult() }
    $witness = $response.GetAwaiter().GetResult() | ConvertFrom-Json
    if (!$witness.auto_compared -or !$witness.logs_verified -or !$witness.sources_preserved -or
        $witness.net_logical_bytes -ne 12 -or $witness.batch_matches -ne 1 -or $witness.unattributed -ne 2 -or
        !$witness.empty_list_checked -or !$witness.indexed_reference -or !(Test-Path -LiteralPath $database -PathType Leaf)) {
        throw 'Studio Delta receipt is incomplete.'
    }
    for ($i=0; $i -lt $artifacts.Count; $i++) {
        if ((Get-FileHash -LiteralPath $artifacts[$i]).Hash -cne $hashes[$i]) { throw 'Artifact changed.' }
    }
} finally {
    if ($child) {
        if (!$child.HasExited) { $child.Kill(); $child.WaitForExit() }
        $child.Dispose()
    }
    $directories = @($inventory,$store,$profileHome,$companion,$profile,$folder,$scope,$scratch)
    foreach ($dir in $directories) {
        if (Test-Path -LiteralPath $dir) { Assert-OrdinaryDirectory $dir }
    }
    if ([IO.File]::ReadAllText($marker) -cne $token) { throw 'Fixture ownership changed. Retaining scratch.' }
    $files = @($exe,"$folder\notes.log","$folder\new.log","$scope\stable.txt","$companion\settings.json",
               "$companion\batch-shelf-v1.json","$scope\delta.png","$scratch\delta.webp",
               "$profileHome\shelf-owner-v1.bin","$inventory\inventory.lock","$inventory\inventory-observe.lock","$inventory\inventory-0.bin","$inventory\inventory-1.bin",
               $database,"$database-wal","$database-shm","$database-journal",$marker)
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
    studio_sha256=$hashes[0]; native_sha256=$hashes[1]; witness_sha256=$hashes[2]; ui=$witness
    scratch_removed=!(Test-Path -LiteralPath $scratch); free_before=$before; free_after=$free.AvailableFreeSpace
} | ConvertTo-Json -Depth 4
