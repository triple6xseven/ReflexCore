# Diagnostic cases are never members of the 160-case research panel.
[CmdletBinding()]
param([Parameter(Mandatory)][string]$OutputDirectory)
$ErrorActionPreference = 'Stop'
if (Test-Path -LiteralPath $OutputDirectory) { throw 'Use an unused directory.' }
$cases = New-Object 'Collections.Generic.List[object]'
foreach ($group in 'source_train','target_train') {
    foreach ($case in @(
        'original both observe', 'swapped both observe', 'decoy both observe',
        'original both swap-after', 'duplicate both observe', 'absent both observe',
        'stale both observe', 'disabled both observe', 'original both already',
        'original both blocked', 'swapped screen-only observe', 'stacked file-only observe',
        'moved neither observe', 'swapped non-overlap observe', 'moved overwrite observe',
        'original early-banner observe', 'original missing observe', 'stacked locked observe',
        'original both cancel-before', 'original both cancel-during', 'original missing foreign-writer')) {
        $items = $case.Split(' ')
        $cases.Add([ordered]@{
            id = ('qualification-{0:d2}' -f ($cases.Count + 1)); group = $group
            layout = $items[0]; effect = $items[1]; scenario = $items[2]; seed = 100 + $cases.Count
        })
    }
}
$manifest = [ordered]@{ schema='reflexcore.desktop-export.manifest.v1'; cases=$cases.ToArray() }
[void][IO.Directory]::CreateDirectory($OutputDirectory)
$file = Join-Path $OutputDirectory 'manifest.json'
$raw = [Text.Encoding]::UTF8.GetBytes((ConvertTo-Json -InputObject $manifest -Compress -Depth 6))
$stream = [IO.File]::Open($file,'CreateNew','Write','None')
try { $stream.Write($raw,0,$raw.Length) } finally { $stream.Dispose() }
[pscustomobject]@{
    Manifest=$file; ManifestSha256=(Get-FileHash -LiteralPath $file).Hash.ToLowerInvariant()
    FreezeSha256=$null
}
