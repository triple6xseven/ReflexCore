#Requires -Version 5.1
param(
    [Parameter(Mandatory)][string]$Launcher,
    [Parameter(Mandatory)][string]$Worktree,
    [Parameter(Mandatory)][ValidatePattern('^[A-Za-z0-9][A-Za-z0-9._/-]{0,120}$')][string]$Branch
)
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'ReflexCore-DevGuard.ps1')
$launcherRoot=Get-DevDirectory $Launcher
$root=Get-DevDirectory $Worktree
if($root -eq $launcherRoot -or $Branch.Contains('..')){throw 'An explicit linked worktree and branch are required'}
$launcherGit=Get-DevGit $launcherRoot @('rev-parse','--absolute-git-dir')
$common=Get-DevDirectory (Get-DevGit $launcherRoot @('rev-parse','--path-format=absolute','--git-common-dir'))
$meta=@(Get-DevGit $root @('rev-parse','--path-format=absolute','--show-toplevel','--absolute-git-dir','--git-common-dir'))
if($meta.Count -ne 3 -or (Get-DevDirectory $meta[0]) -ne $root -or (Get-DevDirectory $meta[2]) -ne $common){
    throw 'Only the root of a linked worktree of the launcher repository may be enrolled'
}
$private=Get-DevDirectory $meta[1]
if($private -eq $common -or (Get-DevGit $root @('branch','--show-current')) -cne $Branch){
    throw 'Enrollment requires the exact checked-out linked branch'
}
$policyPath=Join-Path $launcherGit 'reflex-development-roots-v1.json'
$lease=[IO.File]::Open($policyPath+'.lock','OpenOrCreate','ReadWrite','None')
try {
    $rows=@()
    if([IO.File]::Exists($policyPath)){
        if((Get-Item -LiteralPath $policyPath).Length -gt 8192){throw 'Development root configuration exceeds its budget'}
        $existing=Get-Content -Raw -LiteralPath $policyPath|ConvertFrom-Json
        if($existing.version -ne 1 -or @($existing.worktrees).Count -gt 16){throw 'Invalid development root configuration'}
        $rows=@($existing.worktrees | Where-Object { [IO.Path]::GetFullPath($_.root).TrimEnd('\') -ne $root })
    }
    $rows+=@([ordered]@{root=$root; branch=$Branch; worktree_key=(Get-DevHash $private)})
    if($rows.Count -gt 16){throw 'The approved worktree limit is 16'}
    $json=@{version=1;worktrees=$rows}|ConvertTo-Json -Compress -Depth 6
    $encoding=[Text.UTF8Encoding]::new($false)
    if($encoding.GetByteCount($json) -gt 8192){throw 'Development root configuration exceeds its byte budget'}
    if((Get-DevGit $root @('branch','--show-current')) -cne $Branch -or
       (Get-DevDirectory (Get-DevGit $root @('rev-parse','--absolute-git-dir'))) -ne $private){throw 'Worktree changed during enrollment'}
    $temporary=$policyPath+'.'+[guid]::NewGuid().ToString('N')
    $backup=$null
    try {
        [IO.File]::WriteAllText($temporary,$json,$encoding)
        if([IO.File]::Exists($policyPath)){
            $backup=$temporary+'.previous'
            [IO.File]::Replace($temporary,$policyPath,$backup)
        }else{[IO.File]::Move($temporary,$policyPath)}
    }finally{if([IO.File]::Exists($temporary)){[IO.File]::Delete($temporary)}}
    @{branch=$Branch; worktree_key=(Get-DevHash $private); backup=$backup}|ConvertTo-Json -Compress
}finally{$lease.Dispose()}
