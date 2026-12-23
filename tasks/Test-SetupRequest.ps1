#Requires -Version 5.1
# Exercise the exact workflow step without a GitHub token, network or installer.
$ErrorActionPreference='Stop'
$workflow=Get-Content -LiteralPath (Join-Path $PSScriptRoot '../.github/workflows/windows-preview.yml')
$start=[array]::IndexOf($workflow,'        run: |')+1
if($start -le 0){throw 'Missing Setup qualification step.'}
$end=$start
while($end -lt $workflow.Count -and $workflow[$end].StartsWith('          ')){$end++}
if($start -eq $end){throw 'Missing Setup qualification body.'}
$gate=[scriptblock]::Create(($workflow[$start..($end-1)]|ForEach-Object {$_.Substring(10)}) -join "`n")
$path=Join-Path ([IO.Path]::GetTempPath()) ('reflex-setup-request-'+[Guid]::NewGuid().ToString('N')+'.env')
$names='GITHUB_REPOSITORY','GITHUB_SHA','GITHUB_ENV','GITHUB_EVENT_NAME','REQUESTED_SETUP_VERSION','TRIGGER_RUN_ID','TRIGGER_ATTEMPT'
$prior=@{}
foreach($name in $names){$prior[$name]=[Environment]::GetEnvironmentVariable($name,'Process')}
function Invoke-RestMethod($Uri,$Headers){
    if($Uri -like '*/branches/main'){return @{protected=$script:protected;commit=@{sha=$script:head}}}
    if($Uri -ceq "https://api.github.com/repos/$env:GITHUB_REPOSITORY/actions/workflows/windows-runtime.yml/runs?event=push&head_sha=$env:GITHUB_SHA&branch=main&per_page=1"){
        $row=@{id=42;run_attempt=2;head_sha=$env:GITHUB_SHA;head_branch='main';event='push';head_repository=@{full_name=$env:GITHUB_REPOSITORY}
            status='completed';path='.github/workflows/windows-runtime.yml';conclusion=$script:conclusion}
        foreach($key in $script:overrides.Keys){$row[$key]=$script:overrides[$key]}
        return @{workflow_runs=if($script:empty){@()}else{@($row)}}
    }
    if($Uri -like '*/commits/*'){return @{commit=@{message=$script:message}}}
    throw "Unexpected URI $Uri"
}
function Case($name,$event,$message,$version,$protected,$head,$conclusion,$allow){
    $env:GITHUB_EVENT_NAME=$event; $env:REQUESTED_SETUP_VERSION=$version
    $script:protected=$protected; $script:head=$head; $script:conclusion=$conclusion; $script:message=$message
    if(Test-Path -LiteralPath $path){Remove-Item -LiteralPath $path}
    $ok=$true
    try {& $gate} catch {$ok=$false}
    if($ok -ne $allow){throw "Wrong outcome for $name; got $ok"}
    if($allow){
        $vars=@(Get-Content -LiteralPath $path)
        $expected='REFLEXCORE_SETUP_VERSION=0.7.1-beta.1-windows.2','REFLEXCORE_RUNTIME_RUN_ID=42','REFLEXCORE_RUNTIME_RUN_ATTEMPT=2'
        if(($vars -join '|') -cne ($expected -join '|')){throw "Wrong build identity for $name"}
    }
    if(!$allow -and (Test-Path -LiteralPath $path)){throw "Refused case emitted a version: $name"}
    Write-Output "PASS $name"
}
try {
    $env:GITHUB_REPOSITORY='triple6xseven/ReflexCore'
    $env:GITHUB_SHA='a'*40
    $env:GITHUB_ENV=$path
    $env:TRIGGER_RUN_ID='42'; $env:TRIGGER_ATTEMPT='2'
    $script:overrides=@{}; $script:empty=$false
    $v='0.7.1-beta.1-windows.2'
    $sha=$env:GITHUB_SHA
    $tag="ReflexCore-Setup-Request: $v"
    Case 'manual good' 'workflow_dispatch' '' $v $true $sha success $true
    Case 'automatic good' 'workflow_run' "title`n`n$tag" '' $true $sha success $true
    Case 'duplicate' 'workflow_run' "$tag`n$tag" '' $true $sha success $false
    Case 'bad trailer' 'workflow_run' "ReflexCore-Setup-Request: $v ;bad" '' $true $sha success $false
    Case 'moved main' 'workflow_run' $tag '' $true ('b'*40) success $false
    Case 'unprotected' 'workflow_run' $tag '' $false $sha success $false
    Case 'failed runtime' 'workflow_run' $tag '' $true $sha failure $false
    Case 'bad manual' 'workflow_dispatch' '' "$v`nOTHER=value" $true $sha success $false
    $env:TRIGGER_RUN_ID='41'
    Case 'superseded trigger' 'workflow_run' $tag '' $true $sha success $false
    $env:TRIGGER_RUN_ID='42'; $env:TRIGGER_ATTEMPT='1'
    Case 'superseded attempt' 'workflow_run' $tag '' $true $sha success $false
    $env:TRIGGER_ATTEMPT='2'
    foreach($bad in @(@{event='pull_request'},@{head_sha=('b'*40)},@{head_branch='test'},@{status='in_progress'},
                      @{path='other.yml'},@{id='none'},@{run_attempt=0},@{head_repository=@{full_name='other/repo'}})){
        $script:overrides=$bad
        Case "wrong $($bad.Keys)" 'workflow_dispatch' '' $v $true $sha success $false
    }
    $script:overrides=@{}; $script:empty=$true
    Case 'no runtime' 'workflow_dispatch' '' $v $true $sha success $false
} finally {
    if(Test-Path -LiteralPath $path){Remove-Item -LiteralPath $path}
    foreach($name in $names){[Environment]::SetEnvironmentVariable($name,$prior[$name],'Process')}
}
