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
    # A fresh checkout may have none of the historical integration branches.
    Invoke-FixtureGit update-ref refs/remotes/origin/main $left
    Invoke-FixtureGit update-ref refs/remotes/origin/included $common
    Invoke-FixtureGit update-ref refs/remotes/origin/open $right
    $before=@(Invoke-FixtureGit show-ref)
    $current=& $copy -Json | ConvertFrom-Json
    $stack=& $copy -Stacks -Json | ConvertFrom-Json
    if($current.base -cne 'origin/main' -or $current.total -ne 3 -or $current.included -ne 2 -or
       $current.outside -ne 1 -or $current.branches[0].branch -cne 'origin/open' -or
       $stack.stacks.Count -ne 1 -or $stack.stacks[0].revision -cne $right){throw 'Default review must follow the current origin inventory.'}
    $all=& $copy -Remote sample -Json | ConvertFrom-Json
    $grouped=& $copy -Remote sample -Stacks -Json | ConvertFrom-Json
    $none=& $copy -Remote empty -Stacks -Json | ConvertFrom-Json
    $a,$b=$grouped.stacks
    if($all.total -ne 6 -or $all.branches.Count -ne 5 -or $grouped.outside -ne 5 -or
       $grouped.stacks.Count -ne 2 -or $a.revision -cne $right -or $b.revision -cne $top -or
       ($a.contains -join ',') -cne 'sample/common' -or ($b.aliases -join ',') -cne 'sample/top-copy' -or
       ($b.contains -join ',') -cne 'sample/left,sample/common' -or $null -eq $none.stacks -or $none.stacks.Count -or
       (Compare-Object $before @(Invoke-FixtureGit show-ref))){throw 'Unexpected branch grouping or mutated refs.'}
    # In a depth-1 clone the two tips are present, but the proven ancestry is hidden.
    # All source/clone refs here are synthetic; no credentials or network fetch.
    Invoke-FixtureGit update-ref refs/heads/main $top
    Invoke-FixtureGit update-ref refs/heads/integrated-old $common
    Invoke-FixtureGit merge-base --is-ancestor $common $top
    $named=& $copy -Base main -Branches integrated-old -Json | ConvertFrom-Json
    if($named.branches.Count -ne 1 -or $named.branches[0].included -ne $true -or
       $named.branches[0].ahead -ne 0){throw 'Full comparison lost a proved ancestor.'}
    $shallow=Join-Path $root 'shallow'
    Invoke-FixtureGit clone -q --no-local --no-checkout --depth 1 --no-single-branch --origin sample -- $root $shallow
    $shallowTools=New-Item -ItemType Directory -Path (Join-Path $shallow 'tools')
    $shallowCopy=Join-Path $shallowTools.FullName 'Compare-IntegrationBranches.ps1'
    Copy-Item -LiteralPath $copy -Destination $shallowCopy
    $depth=git -C $shallow rev-parse --is-shallow-repository
    if($LASTEXITCODE -or $depth -cne 'true'){throw 'Fixture clone is not shallow.'}
    git -C $shallow merge-base --is-ancestor $common $top
    if($LASTEXITCODE -ne 1){throw 'Fixture did not actually hide the known ancestor.'}
    $prior=@(git -C $shallow show-ref)
    if($LASTEXITCODE){throw 'Could not capture shallow fixture refs.'}
    foreach($options in @(@{Base='sample/main';Branches=@('sample/integrated-old')},
                          @{Remote='sample'},@{Remote='sample';Stacks=$true})){
        try {
            $result=& $shallowCopy @options -Json
            throw "Unproved branch classifications returned for shallow history: $result"
        } catch {
            if(!$_.Exception.Message.StartsWith('Complete Git history is required')){throw}
        }
    }
    $after=@(git -C $shallow show-ref)
    if($LASTEXITCODE -or (Compare-Object $prior $after)){throw 'Shallow comparison must not change refs.'}
    'PASS - full-history stacks and three shallow comparisons that refuse hidden ancestry.'
}finally{
    if($owned.FullName -cne $root -or (Resolve-Path -LiteralPath $root).ProviderPath -cne $root -or
       (Get-Item -LiteralPath $root -Force).Attributes -band [IO.FileAttributes]::ReparsePoint -or
       @(Get-ChildItem -LiteralPath $root -Recurse -Force -Attributes ReparsePoint).Count -or
       @(Get-ChildItem -LiteralPath $root -Force | Where-Object Name -notin '.git','tools','shallow').Count){throw 'Inspect fixture before cleanup.'}
    Remove-Item -LiteralPath $root -Recurse -Force
}
