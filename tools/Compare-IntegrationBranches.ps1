#Requires -Version 5.1
[CmdletBinding(DefaultParameterSetName='Named')]
param(
    [string]$Base='origin/main',
    [Parameter(Mandatory,ParameterSetName='Remote')]
    [ValidatePattern('\A[A-Za-z0-9][A-Za-z0-9._-]{0,99}\z')]
    [string]$Remote,
    [Parameter(ParameterSetName='Remote')]
    [switch]$Stacks,
    [Parameter(ParameterSetName='Named')]
    [string[]]$Branches=@(
        'origin/feat/local-teammate-lobby',
        'origin/experiment/cs16-practice',
        'origin/feat/core-task-lifecycle',
        'origin/feat/repository-intelligence',
        'origin/feat/universal-skill-runtime',
        'origin/fix/p0-task-integrity',
        'origin/docs/reflexcore-1.0-blueprint'
    ),
    [switch]$Json
)
$ErrorActionPreference='Stop'
if($Branches.Count -lt 1 -or $Branches.Count -gt 32){throw 'Provide one to 32 branch names.'}
function Resolve-Revision([string]$Name) {
    if($Name -cnotmatch '\A[A-Za-z0-9][A-Za-z0-9._/-]{0,159}\z' -or $Name.Contains('..')){throw 'Invalid revision name.'}
    $value=git rev-parse --verify "${Name}^{commit}" 2>$null
    if($LASTEXITCODE -or $value -cnotmatch '\A[0-9a-f]{40}\z'){throw "Local revision unavailable: $Name"}
    $value
}
# Walk only commits outside the base, children before parents. Propagate every
# descendant head so a shared dependency appears under both independent tips.
function Get-ReviewStacks($Pending, [string]$BaseId) {
    if(!$Pending.Count){return}
    $names=@{}
    foreach($row in $Pending){$names[$row.revision]+= @($row.branch)}
    $groups=@{}
    $visiting=@{}
    $roots=@($names.Keys)+"^$BaseId"
    $roots | git rev-list --topo-order --parents --stdin | ForEach-Object {
        $id,$parents=$_ -split ' '
        $heads=$visiting[$id]
        $visiting.Remove($id)
        if(!$heads){
            if(!$names.ContainsKey($id)){throw 'Unexpected branch tip.'}
            $heads=@{$id=$true}
            $groups[$id]=[pscustomobject]@{
                branch=$names[$id][0]; revision=$id
                aliases=@($names[$id] | Select-Object -Skip 1); contains=@()
            }
        }elseif($names.ContainsKey($id)){
            foreach($tip in $heads.Keys){$groups[$tip].contains+=$names[$id]}
        }
        foreach($parent in $parents){
            if(!$visiting.ContainsKey($parent)){$visiting[$parent]=@{}}
            foreach($tip in $heads.Keys){$visiting[$parent][$tip]=$true}
        }
    }
    if($LASTEXITCODE -or !$groups.Count){throw 'Cannot determine branch ancestry.'}
    $groups.Values | Sort-Object branch
}

# Capture the names and hashes once. Only immutable IDs enter the history walk.
function Get-RemoteReview([string]$Name, [string]$Reference) {
    $refs=@(git for-each-ref '--format=%(objectname) %(refname:strip=2) %(symref)' "refs/remotes/$Name/")
    if($LASTEXITCODE){throw "Unable to enumerate remote-tracking refs for $Name."}
    $outside=[Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    $tips=@(foreach($line in $refs){
        $sha,$branch,$symbolic=$line -split ' ',3
        if($symbolic){continue}
        if($sha -cnotmatch '\A[0-9a-f]{40}\z' -or !$branch){throw 'Invalid remote-tracking ref.'}
        [void]$outside.Add($sha)
        [pscustomobject]@{branch=$branch;revision=$sha}
    })
    if(!$tips.Count){throw "No local refs for $Name. Check the remote name and fetch it first."}
    if($Reference){
        $baseSha=Resolve-Revision $Reference
    }else{
        $Reference="$Name/main"
        $baseSha=($tips | Where-Object branch -CEQ $Reference).revision
        if(!$baseSha){throw "Missing $Reference. Supply -Base explicitly."}
    }
    git rev-list $baseSha | ForEach-Object {[void]$outside.Remove($_)}
    if($LASTEXITCODE){throw "Unable to walk $Reference."}
    $pending=@($tips | Where-Object {$outside.Contains($_.revision)})
    [pscustomobject]@{
        base=$Reference; revision=$baseSha; remote=$Name; shallow=$false; total=$tips.Count
        included=$tips.Count-$pending.Count; outside=$pending.Count; branches=$pending
    }
}
Push-Location (Split-Path $PSScriptRoot -Parent)
try {
    # All three views promise complete counts or ancestry. A checkout
    # with a shallow boundary can make an already merged tip appear outside.
    $shallow=git rev-parse --is-shallow-repository
    if($LASTEXITCODE -or $shallow -cnotin 'true','false'){throw 'Cannot determine history depth.'}
    if($shallow -ceq 'true'){throw 'Complete Git history is required for branch comparisons. Use an unshallow checkout and retry.'}
    if($PSCmdlet.ParameterSetName -eq 'Remote'){
        $reference=if($PSBoundParameters.ContainsKey('Base')){$Base}else{$null}
        $inventory=Get-RemoteReview $Remote $reference
        if($Stacks){
            $groups=@(Get-ReviewStacks $inventory.branches $inventory.revision)
            $inventory=$inventory | Select-Object * -ExcludeProperty branches
            $inventory | Add-Member -NotePropertyName stacks -NotePropertyValue $groups
        }
        if($Json){$inventory | ConvertTo-Json -Depth 4}
        elseif($Stacks){
            $inventory | Select-Object base,revision,shallow,total,included,outside,@{n='independent';e={$groups.Count}} | Format-List
            $groups | Format-Table branch,aliases,contains -AutoSize -Wrap
        }else{
            $inventory | Select-Object base,revision,shallow,total,included,outside | Format-List
            $inventory.branches | Format-Table branch,revision -AutoSize
        }
        return
    }
    $baseSha=Resolve-Revision $Base
    $rows=@(foreach($name in $Branches){
        $sha=Resolve-Revision $name
        $pair="$baseSha...$sha"
        $counts=git rev-list --left-right --count $pair
        if($LASTEXITCODE -or $counts -notmatch '^([0-9]+)\s+([0-9]+)$'){throw "Unable to compare $name"}
        $behind=[int]$Matches[1]
        $ahead=[int]$Matches[2]
        $patches=@()
        if($ahead){
            $patches=@(git cherry $baseSha $sha)
            if($LASTEXITCODE -or $patches.Count -gt $ahead -or @($patches | Where-Object {$_ -cnotmatch '^[+-] [0-9a-f]{40}$'}).Count){
                throw "Unable to compare patches for $name"
            }
        }
        $changes=@($patches | Where-Object {$_ -match '^\+ [0-9a-f]{40}$'})
        [pscustomobject]@{
            branch=$name
            revision=$sha
            ahead=$ahead
            behind=$behind
            included=($ahead -eq 0)
            outside_patch_comparison=$ahead-$patches.Count
            equivalent_patches=@($patches | Where-Object {$_ -match '^- [0-9a-f]{40}$'}).Count
            patch_differences=$changes.Count
            source_only_commits=@($changes | Select-Object -First 24 | ForEach-Object {$_.Substring(2)})
        }
    })
    if($Json){ConvertTo-Json -InputObject @{base=$Base;revision=$baseSha;branches=$rows} -Depth 4}
    else{$rows | Select-Object branch,included,ahead,behind,equivalent_patches,patch_differences,outside_patch_comparison | Format-Table -AutoSize}
}finally{Pop-Location}
