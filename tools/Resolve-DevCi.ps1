#Requires -Version 5.1
param(
    [Parameter(Mandatory=$true)][ValidatePattern('^[1-9][0-9]{0,19}$')][string]$RunId,
    [Parameter(Mandatory=$true)][ValidatePattern('^[a-f0-9]{40}$')][string]$Commit,
    [ValidateRange(1,1000)][int]$Attempt=1
)
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'ReflexCore-DevCi.ps1')
$identity=New-ReflexCiIdentity $RunId $Commit $Attempt
if(!$identity){throw 'Invalid CI identity'}
$observed=Invoke-RestMethod "https://api.github.com/repos/$script:ReflexCiRepo/actions/runs/$RunId/attempts/$Attempt" -TimeoutSec 12
$entry=ConvertFrom-ReflexCiResponse $identity $observed
if(!$entry){
    throw 'The response does not match the requested repository, commit, run, and attempt or is not a valid CI observation.'
}
$root=Split-Path $PSScriptRoot -Parent
$private=& git -C $root rev-parse --absolute-git-dir
if($LASTEXITCODE){throw 'Development worktree unavailable'}
$entry.observed_utc=[datetime]::UtcNow.ToString('o')
Save-ReflexCiObservation $private $entry
$entry|ConvertTo-Json -Compress
