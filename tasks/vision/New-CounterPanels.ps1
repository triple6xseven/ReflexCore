param([Parameter(Mandatory)][string]$Scratch,[Parameter(Mandatory)][ValidateSet("development","held")][string]$Pass)
$ErrorActionPreference='Stop'
$base=Join-Path ([Environment]::GetFolderPath("LocalApplicationData")) 'ReflexCore\testing\oracle-counter-227'
if([IO.Path]::GetFullPath($Scratch) -ine $base -or !(Test-Path -LiteralPath $base -PathType Container)){throw 'Invalid target'}
for($d=[IO.DirectoryInfo]::new($base);$null -ne $d;$d=$d.Parent){if($d.Attributes -band [IO.FileAttributes]::ReparsePoint){throw 'Redirected directory'}}
$plan=Get-Content -LiteralPath "$PSScriptRoot\counter-contract.json" -Raw | ConvertFrom-Json
$all=@($plan.train)+@($plan.development)+@($plan.held)
if($all.Count -ne 16 -or ($all|Sort-Object -Unique).Count -ne 16){throw "The font split changed"}
Add-Type -AssemblyName System.Drawing
Add-Type -Path "$PSScriptRoot\CounterPanels.cs" -ReferencedAssemblies System.Drawing
$sets=if($Pass -eq "development"){@('train','development')}else{@('held')}
foreach($s in $sets){
    $path=Join-Path $base ($s+'.gcv')
    $names=@($plan.$s)
    [CounterPanels]::Generate($path,[string[]]$names,[int[]]$plan.target_sizes,[string[]]($plan.marked+$plan.negative),$s -eq 'train')
    [pscustomobject]@{part=$s;families=$names.Count;sha=(Get-FileHash $path).Hash;bytes=(Get-Item $path).Length}
}
