#Requires -Version 5.1
# Exercise the tracking-ref path used by historical/local preflight. No remote service or Codex account.
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot '../tools/ReflexCore-DevGuard.ps1')
$base=Join-Path ([IO.Path]::GetTempPath()) ('reflex-shallow-'+[guid]::NewGuid().ToString('N'))
$origin=Join-Path $base 'source'
$clone=Join-Path $base 'worktree'
function Run-FixtureGit([string]$root,[string[]]$argv) {
    $out=& git -C $root -c user.name=Fixture -c user.email=fixture@example.invalid @argv
    if($LASTEXITCODE){throw 'Local history fixture failed'}
    $out
}
try {
    [void][IO.Directory]::CreateDirectory($origin)
    Run-FixtureGit $origin @('init','-q','-b','main')
    Run-FixtureGit $origin @('commit','--allow-empty','-qm','first')
    $first=Run-FixtureGit $origin @('rev-parse','HEAD')
    Run-FixtureGit $origin @('branch','old-tip')
    Run-FixtureGit $origin @('commit','--allow-empty','-qm','missing intermediate')
    Run-FixtureGit $origin @('commit','--allow-empty','-qm','latest')
    $latest=Run-FixtureGit $origin @('rev-parse','HEAD')
    Run-FixtureGit $base @('clone','-q','--no-local','--depth','1','--no-single-branch',$origin,$clone)
    if((Run-FixtureGit $clone @('rev-parse','--is-shallow-repository')) -cne 'true'){throw 'Expected shallow checkout'}

    $partial=Get-DevRemote $clone 'main' $first $false
    if($partial.status -cne 'unknown' -or !$partial.shallow -or $partial.revision -cne $latest -or
       $partial.source -cne 'tracking_ref' -or $partial.fetched -or $partial.ContainsKey('ahead') -or
       $partial.ContainsKey('behind') -or $partial.ContainsKey('introduced') -or $partial.ContainsKey('affected_components')){
        throw 'Incomplete ancestry must not be reported as divergence or exact counts'
    }
    if((Get-DevRemote $clone 'main' $latest $false).status -cne 'current'){throw 'Identical shallow tips were not current'}
    Run-FixtureGit $clone @('commit','--allow-empty','-qm','local child')
    $child=Run-FixtureGit $clone @('rev-parse','HEAD')
    Run-FixtureGit $clone @('update-ref','refs/remotes/origin/child',$child)
    if((Get-DevRemote $clone 'main' $child $false).status -cne 'ahead' -or
       (Get-DevRemote $clone 'child' $latest $false).status -cne 'behind'){
        throw 'A visible ancestry path is proof even in a shallow checkout'
    }

    # Only the fixture restores the complete local history. Recheck the original pair.
    Run-FixtureGit $clone @('fetch','-q','--unshallow','origin')
    $complete=Get-DevRemote $clone 'main' $first $false
    if($complete.status -cne 'behind' -or $complete.ahead -ne 0 -or $complete.behind -ne 2){
        throw 'Complete history must recover exact direction and counts'
    }
    'PASS: incomplete shallow history is unknown, visible ancestry is directional, complete history has exact counts.'
} finally { if([IO.Directory]::Exists($base)){Remove-Item -LiteralPath $base -Recurse -Force} }
