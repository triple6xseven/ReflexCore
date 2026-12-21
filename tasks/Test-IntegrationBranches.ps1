#Requires -Version 5.1
# A shared parent can belong to two independent reviews, even with aliases.
$ErrorActionPreference='Stop'
$parent=[IO.Path]::GetFullPath([IO.Path]::GetTempPath())
$root=Join-Path $parent ('reflex-branch-test-'+[guid]::NewGuid().ToString('N'))
if($env:GIT_DIR -or $env:GIT_WORK_TREE -or $env:GIT_COMMON_DIR -or $env:GIT_INDEX_FILE -or
   $env:GIT_OBJECT_DIRECTORY -or $env:GIT_NAMESPACE){throw 'Use an isolated Git environment.'}
function Invoke-FixtureGit {
    $reply=git -C $root -c user.name=Fixture -c user.email=fixture@example.invalid -c commit.gpgsign=false @args
    if($LASTEXITCODE){throw "Fixture Git failed at $($args[0])."}
    $reply
}
$owned=New-Item -ItemType Directory -Path $root
try {
    $tools=New-Item -ItemType Directory -Path (Join-Path $root 'tools')
    $copy=Join-Path $tools.FullName 'Compare-IntegrationBranches.ps1'
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot '../tools/Compare-IntegrationBranches.ps1') -Destination $copy
    Invoke-FixtureGit init -q --template= -b main
    $empty=Invoke-FixtureGit write-tree
    $base=Invoke-FixtureGit commit-tree $empty -m base
    $common=Invoke-FixtureGit commit-tree $empty -p $base -m common
    $left=Invoke-FixtureGit commit-tree $empty -p $common -m left
    $right=Invoke-FixtureGit commit-tree $empty -p $common -m right
    $top=Invoke-FixtureGit commit-tree $empty -p $left -p $base -m merge
    $refs=@{main=$base;common=$common;left=$left;right=$right;top=$top;'top-copy'=$top}
    foreach($name in $refs.Keys){Invoke-FixtureGit update-ref "refs/remotes/sample/$name" $refs[$name]}
    Invoke-FixtureGit symbolic-ref refs/remotes/sample/HEAD refs/remotes/sample/main
    Invoke-FixtureGit update-ref refs/remotes/empty/main $base
    $before=@(Invoke-FixtureGit show-ref)
    $all=& $copy -Remote sample -Json | ConvertFrom-Json
    $grouped=& $copy -Remote sample -Stacks -Json | ConvertFrom-Json
    $none=& $copy -Remote empty -Stacks -Json | ConvertFrom-Json
    $a,$b=$grouped.stacks
    if($all.total -ne 6 -or $all.branches.Count -ne 5 -or $grouped.outside -ne 5 -or
       $grouped.stacks.Count -ne 2 -or $a.revision -cne $right -or $b.revision -cne $top -or
       ($a.contains -join ',') -cne 'sample/common' -or ($b.aliases -join ',') -cne 'sample/top-copy' -or
       ($b.contains -join ',') -cne 'sample/left,sample/common' -or $null -eq $none.stacks -or $none.stacks.Count -or
       (Compare-Object $before @(Invoke-FixtureGit show-ref))){throw 'Unexpected branch grouping or mutated refs.'}
    'PASS - independent branches, aliases, shared parent, merge and empty queue.'
}finally{
    if($owned.FullName -cne $root -or (Resolve-Path -LiteralPath $root).ProviderPath -cne $root -or
       (Get-Item -LiteralPath $root -Force).Attributes -band [IO.FileAttributes]::ReparsePoint -or
       @(Get-ChildItem -LiteralPath $root -Recurse -Force -Attributes ReparsePoint).Count -or
       @(Get-ChildItem -LiteralPath $root -Force | Where-Object Name -notin '.git','tools').Count){throw 'Inspect fixture before cleanup.'}
    Remove-Item -LiteralPath $root -Recurse -Force
}
