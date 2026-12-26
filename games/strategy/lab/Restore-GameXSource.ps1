# Rebuild the two laboratory sources without running, signing or installing them.
# Expected SHA-256 values are independent inputs from the enrolled release.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Bindings,
    [Parameter(Mandatory)][ValidatePattern('^[a-fA-F0-9]{64}$')][string]$ControllerSha256,
    [Parameter(Mandatory)][ValidatePattern('^[a-fA-F0-9]{64}$')][string]$SensorSha256,
    [string]$Destination
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$utf8 = [Text.UTF8Encoding]::new($false, $true)
function Read-LocalText([string]$Path, [int]$Limit = 262144) {
    $file = Get-Item -LiteralPath $Path -Force
    if ($file -isnot [IO.FileInfo] -or $file.Length -lt 1 -or $file.Length -gt $Limit -or
        ($file.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'Expected a bounded, ordinary source file.'
    }
    return [IO.File]::ReadAllText($file.FullName, $utf8)
}
function Get-SourceBytes([string]$Template, [string]$Expected) {
    $pattern = [regex]'@@([a-zA-Z]+)@@'
    $limit = if ($Template -ceq 'controller.ps1.in') { 327680 } else { 262144 }
    $source = (Read-LocalText (Join-Path $PSScriptRoot $Template) -Limit $limit).Replace([string][char]13 + [char]10, [string][char]10)
    # Inline the two checked arrays for standalone source recovery. Legacy
    # manifests still reproduce the original byte layout and digest.
    if ($Template -ceq 'contour.rs.in') {
        $source = $source.Replace('include!("reference/landmarks.in")', '@@gradients@@').Replace('include!("reference/counters.in")', '@@quantities@@')
        if ($data.values.PSObject.Properties['gradients']) {
            $source = $source.Replace("}`nconst ANCHORS:", '}const ANCHORS:')
        }
    }
    $expanded = $pattern.Replace($source, [Text.RegularExpressions.MatchEvaluator]{
        param($hit)
        $key = $hit.Groups[1].Value
        $value = $data.values.PSObject.Properties[$key]
        if (!$value -and $public.ContainsKey($key)) {
            $local = (Read-LocalText (Join-Path $PSScriptRoot ('reference/' + $public[$key])) -Limit 8192).Trim()
            if ($key -in 'gradients','quantities') {
                if ($local -cnotmatch '^\[[-\d,\s\[\]]+\]$') { throw 'Malformed numeric reference.' }
                return $local.Replace([string][char]13, '')
            }
            if ($local -cmatch "['`r`n]|@@") { throw 'Malformed reference label.' }
            return $local
        }
        if (!$value -or $value.Name -cne $key -or $value.Value -isnot [string] -or
            $value.Value.Length -lt 1 -or $value.Value.Length -gt 8192 -or $value.Value -cmatch '[\x00-\x1f]|@@') {
            throw "Missing or malformed local binding '$key'."
        }
        [void]$seen.Add($key)
        return $value.Value
    })
    if ($expanded.Contains('@@') -or $expanded.Contains([char]13)) { throw "Invalid template '$Template'." }
    # Studio reads the first line as ASCII with BOM detection disabled.
    if ($Template -ceq 'controller.ps1.in' -and ($expanded -cmatch '[^\x00-\x7F]' -or
        $expanded.Split([char]10)[0] -cnotmatch '^# GX1 [A-Za-z0-9._-]{1,48} [A-F0-9]{64} [A-Za-z0-9 -]{1,36}\|[A-Za-z0-9 -]{1,36}$')) {
        throw 'Invalid GX1 source header.'
    }
    [byte[]]$bytes = $utf8.GetBytes($expanded)
    $sha = [Security.Cryptography.SHA256]::Create()
    try { $actual = [BitConverter]::ToString($sha.ComputeHash($bytes)).Replace('-', '') }
    finally { $sha.Dispose() }
    if ($actual -ine $Expected) { throw "Source digest mismatch for '$Template'. Check the revision and the private inputs." }
    return ,$bytes
}

$public = @{ cues='menu.json'; panels='panels.json'; gradients='landmarks.in'; quantities='counters.in' }
$data = Read-LocalText $Bindings | ConvertFrom-Json
if ($data.schema -cne 'gx-source-v1' -or $data.values -isnot [pscustomobject]) { throw 'Unknown local binding schema.' }
$seen = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
$ps = Get-SourceBytes 'controller.ps1.in' $ControllerSha256
$rs = Get-SourceBytes 'contour.rs.in' $SensorSha256
if (@($data.values.PSObject.Properties).Count -ne $seen.Count) { throw 'Unconsumed local binding.' }

# Check both artifacts before creating anything. Never write into a checkout
# or an active installation. The parent must exist and the leaf must be new.
if ($Destination) {
    $full = [IO.Path]::GetFullPath($Destination).TrimEnd('\', '/')
    $parent = Get-Item -LiteralPath ([IO.Path]::GetDirectoryName($full)) -Force
    if ($parent -isnot [IO.DirectoryInfo] -or $full -notmatch '^[A-Za-z]:\\') { throw 'Use an existing local parent.' }
    $lab = [IO.Path]::GetFullPath($PSScriptRoot)
    $repo = $lab
    for ($dir = Get-Item -LiteralPath $lab; $dir; $dir = $dir.Parent) {
        if (Test-Path -LiteralPath (Join-Path $dir.FullName '.git')) { $repo = $dir.FullName; break }
    }
    foreach ($path in @($repo, (Join-Path $env:LOCALAPPDATA 'ReflexCore\studio'),
            (Join-Path $env:LOCALAPPDATA 'ReflexCore\labs'))) {
        if (($full+'\').StartsWith($path.TrimEnd('\')+'\', [StringComparison]::OrdinalIgnoreCase)) {
            throw 'Choose a new private scratch directory outside the repository and installation.'
        }
    }
    for ($dir = $parent; $dir; $dir = $dir.Parent) {
        if ($dir.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Destination must use ordinary directories.' }
    }
    if ([IO.Path]::GetFileName($full) -cnotmatch '^[A-Za-z0-9_-]{1,80}$') { throw 'Use a simple new directory name.' }
    $folder = New-Item -Path $full -ItemType Directory -ErrorAction Stop
    foreach ($entry in @(@('controller.ps1', $ps), @('contour.rs', $rs))) {
        $path = Join-Path $folder.FullName $entry[0]
        $out = [IO.File]::Open($path, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None)
        try { $out.Write($entry[1], 0, $entry[1].Length) } finally { $out.Dispose() }
    }
}
[pscustomobject]@{ Controller = $ControllerSha256; Sensor = $SensorSha256; Bindings = $seen.Count; Exported = [bool]$Destination }
