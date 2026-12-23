#Requires -Version 5.1
param(
    [ValidateSet('Snapshot','Save','Check','Discover')][string]$Action='Snapshot',
    [ValidatePattern('^[a-z0-9][a-z0-9-]{0,63}$')][string]$TaskId,
    [ValidatePattern('^[a-z0-9][a-z0-9-]{0,31}$')][string]$Component='bridge',
    [string]$Worktree=(Split-Path $PSScriptRoot -Parent),
    [ValidateCount(0,6)][int[]]$PullRequests=@(),
    [ValidateCount(0,8)][string[]]$EvidenceFiles=@(),
    [string]$ExpectedFingerprint,
    [string]$PromptFile,
    [switch]$Offline,
    [switch]$Compact
)
$ErrorActionPreference='Stop'
$root=(Resolve-Path -LiteralPath $Worktree).ProviderPath
$observer=Join-Path $PSScriptRoot 'Invoke-DevObserver.ps1'
$ciHelper=Join-Path $PSScriptRoot 'ReflexCore-DevCi.ps1'
. $ciHelper
$utf8=[Text.UTF8Encoding]::new($false,$true)
$privateRoot=Join-Path $env:LOCALAPPDATA 'ReflexCore'
$maxPrompt=24576
if($Compact -and $Action -ne 'Discover'){throw 'Compact is for Discover only'}

function Get-Digest([byte[]]$Bytes) {
    $sha=[Security.Cryptography.SHA256]::Create()
    try { [BitConverter]::ToString($sha.ComputeHash($Bytes)).Replace('-','').ToLowerInvariant() }
    finally { $sha.Dispose() }
}
function Read-Bounded([string]$Path,[int]$Limit) {
    $stream=[IO.File]::Open($Path,'Open','Read','Read')
    try {
        if($stream.Length -gt $Limit){throw 'Continuation input exceeds its byte limit'}
        $bytes=[byte[]]::new([int]$stream.Length)
        $offset=0
        while($offset -lt $bytes.Length){
            $read=$stream.Read($bytes,$offset,$bytes.Length-$offset)
            if(!$read){throw 'Continuation input changed during read'}
            $offset+=$read
        }
        return ,$bytes
    } finally { $stream.Dispose() }
}
function Get-EvidenceIdentity([string]$Relative) {
    if($Relative -cnotmatch '^[a-zA-Z0-9_][a-zA-Z0-9_./-]{0,199}$'){throw 'Invalid evidence reference'}
    $path=$privateRoot
    foreach($part in (@('evidence')+$Relative.Split('/'))){
        if($part -in @('','.','..')){throw 'Invalid evidence path segment'}
        $path=Join-Path $path $part
        if(Test-Path -LiteralPath $path){
            if((Get-Item -Force -LiteralPath $path).Attributes -band [IO.FileAttributes]::ReparsePoint){
                throw 'Continuation evidence cannot traverse a reparse point'
            }
        }
    }
    Get-FileIdentity $path
}
function Get-FileIdentity([string]$Path,[int]$Limit=8388608) {
    if(!(Test-Path -LiteralPath $Path -PathType Leaf)){return @{state='missing'}}
    if((Get-Item -LiteralPath $Path).Length -gt $Limit){return @{state='too_large'}}
    try {
        [ordered]@{state='present'; sha256=(Get-Digest (Read-Bounded $Path $Limit))}
    } catch { @{state='unreadable'} }
}
function Get-ExecutableIdentity([string]$Path) {
    if($Path -notmatch '^[A-Za-z]:[\\/]'){return @{state='unavailable'}}
    try {
        $file=Get-Item -LiteralPath $Path
        if($file.PSIsContainer -or $file.Length -gt 134217728){return @{state='unavailable'}}
        [ordered]@{state='present'; sha256=(Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant()}
    } catch { @{state='unavailable'} }
}
function Get-InstallState {
    $pointer=Join-Path $privateRoot 'studio/current.json'
    if(!(Test-Path -LiteralPath $pointer -PathType Leaf)){return @{state='missing'}}
    try {
        $bytes=Read-Bounded $pointer 32768
        $install=$utf8.GetString($bytes).TrimStart([char]0xfeff)|ConvertFrom-Json
        if ($install.Revision -cnotmatch '^[a-f0-9]{40}$') { throw 'Invalid installed revision' }
        $studio=Join-Path $privateRoot ('studio/'+$install.Revision+'/ui/bin/Release/net48/ReflexCore.StudioHost.exe')
        if(!$studio -or $install.RuntimeRoot -notmatch '^[A-Za-z]:[\\/]'){throw 'Incomplete installation pointer'}
        $executables=[ordered]@{
            studio=Get-ExecutableIdentity $studio
            runtime=Get-ExecutableIdentity (Join-Path $install.RuntimeRoot 'target/release/reflexcore.exe')
            root_runtime=Get-ExecutableIdentity (Join-Path $install.RuntimeRoot 'reflexcore.exe')
        }
        $module=@{state='unavailable'}
        $ledger=[ordered]@{}
        try {
            $settings=Join-Path $install.RuntimeRoot 'data/settings/cs16-practice.json'
            $game=$utf8.GetString((Read-Bounded $settings 32768)).TrimStart([char]0xfeff)|ConvertFrom-Json
            if($game.server_exe -match '^[A-Za-z]:[\\/]' -and [IO.Path]::GetFileName($game.server_exe) -ieq 'hlds.exe'){
                $server=[IO.Path]::GetDirectoryName($game.server_exe)
                $plugin=Join-Path $server 'cstrike/addons/amxmodx/plugins/reflexcore_lobby.amxx'
                $module=Get-FileIdentity $plugin
                $learning=Join-Path $server 'cstrike/addons/reflex-lobby/learning'
                foreach($name in 'approach-v1.sqlite','approach-v1.sqlite-wal','approach-v1.sqlite-journal'){
                    $ledger[$name]=Get-FileIdentity (Join-Path $learning $name)
                }
            }
        } catch { }
        [ordered]@{
            state='pointer_read'; revision=$install.Revision; pointer=(Get-Digest $bytes)
            executables=$executables; server_module_on_disk=$module; cs16_ledger_files=$ledger
        }
    } catch {
        [ordered]@{state='unavailable'; pointer=(Get-FileIdentity $pointer 32768)}
    }
}
function Get-Remote([string]$Path) {
    if($Offline -or !$github){return $null}
    try {
        Invoke-RestMethod -Uri "https://api.github.com/repos/triple6xseven/ReflexCore/$Path" -Headers @{'User-Agent'='ReflexCore continuation';Accept='application/vnd.github+json'} -TimeoutSec 5
    } catch { $null }
}
function Get-Packet([string]$Cursor,[string]$Scope=$Component,[string]$Id=$TaskId) {
    $arguments=@('resume','auto',$Scope)
    if($Id){$arguments+=$Id}
    if($Cursor){$arguments+=@($Cursor)}
    (& $observer -Worktree $root -RequireGuard -ObserverArgs $arguments | Out-String)|ConvertFrom-Json
}
function Get-Context {
    $packet=Get-Packet
    if($packet.v -ne 3 -or $packet.task.id -cne $TaskId -or !$packet.snapshot -or !$packet.task_cursor){
        throw 'A single exact structured task checkpoint is required'
    }
    if($packet.detail_batch_cursor){
        if($packet.detail_batch_cursor -cne ($packet.snapshot+'.10')){throw 'Invalid continuation detail batch cursor'}
        $details=Get-Packet $packet.detail_batch_cursor
        if($details.snapshot -cne $packet.snapshot -or $details.state -cne 'detail_batch' -or
           !$details.task_detail -or $details.evidence -isnot [array] -or $details.evidence.Count -gt 9){
            throw 'Task or evidence changed during batched continuation recovery'
        }
        $evidence=@($details.evidence)
    }else{
        $details=Get-Packet $packet.task_cursor
        if($details.snapshot -cne $packet.snapshot -or !$details.task_detail){
            throw 'Task checkpoint changed during continuation recovery'
        }
        $evidence=@()
        $cursor=$packet.evidence_cursor
        for($page=0;$cursor -and $page -lt 9;$page++){
            $result=Get-Packet $cursor
            if($result.snapshot -cne $packet.snapshot -or $result.state -cne 'detail'){
                throw 'Evidence checkpoint changed during continuation recovery'
            }
            $evidence+=@($result.evidence)
            $cursor=$result.next_cursor
        }
        if($cursor){throw 'Continuation evidence exceeded the existing page budget'}
    }
    $files=[ordered]@{}
    foreach($reference in ($EvidenceFiles | Sort-Object -Unique)){
        $files[$reference]=Get-EvidenceIdentity $reference
    }
    $main=Get-Remote 'git/ref/heads/main'
    $prs=@(foreach($pr in ($PullRequests | Sort-Object -Unique)){
        if($pr -lt 1){throw 'Invalid pull request number'}
        $data=Get-Remote "pulls/$pr"
        [ordered]@{number=$pr; state=$data.state; draft=$data.draft; merged=$data.merged; head=$data.head.sha; merge=$data.merge_commit_sha}
    })
    $ci=$null
    if($packet.task.ci -or $packet.pending_ci.run_id){
        $identity=Get-ReflexCiIdentity $packet
        $entry=$null
        $source='unavailable'
        if($identity){
            $run=$null
            if($packet.task.ci){
                $run=Get-Remote "actions/runs/$($identity.id)/attempts/$($identity.attempt)"
            }
            if($null -ne $run){
                # A foreign or malformed live response is not local proof.
                $entry=ConvertFrom-ReflexCiResponse $identity $run
                $source='remote'
            }else{
                $entry=Find-ReflexCiObservation $gitDir $identity
                $source='local_receipt'
            }
        }
        $ci=Get-ReflexCiEvidence $identity $entry $source
        $ci['declared']=if($packet.task.ci){$packet.task.ci}else{
            [ordered]@{commit=$packet.pending_ci.commit;run=$packet.pending_ci.run_id;attempt=$identity.attempt}
        }
        if($packet.pending_ci){
            $packet.pending_ci.outcome=$ci.outcome
            $packet.pending_ci | Add-Member -Force -NotePropertyName source -NotePropertyValue $ci.source
            if($entry){$packet.pending_ci | Add-Member -Force -NotePropertyName attempt -NotePropertyValue $ci.actual_attempt}
        }
    }
    $installed=Get-InstallState
    if((Get-Packet).snapshot -cne $packet.snapshot){throw 'Task or source changed while collecting continuation identities'}
    [ordered]@{
        repository=$packet.repository_key; worktree=$root; branch=$packet.branch; head=$packet.head
        source=$packet.snapshot; tree=$packet.tree; coverage=$packet.coverage
        recovery=$packet.checkpoint; completeness=$packet.completeness; pending_ci=$packet.pending_ci
        task=$packet.task; detail=$details.task_detail; evidence=$evidence; files=$files
        main=[ordered]@{verified_ref=$main.object.sha; local_ref=$originMain; status=$(if($main){'remote'}else{'unavailable'})}
        pull_requests=$prs; ci=$ci; installed=$installed
    }
}
function Write-Atomic([string]$Path,[byte[]]$Bytes) {
    $temporary=$Path+'.'+[guid]::NewGuid().ToString('N')
    try {
        [IO.File]::WriteAllBytes($temporary,$Bytes)
        if([IO.File]::Exists($Path)){[IO.File]::Replace($temporary,$Path,[NullString]::Value)}
        else{[IO.File]::Move($temporary,$Path)}
    } finally { if([IO.File]::Exists($temporary)){[IO.File]::Delete($temporary)} }
}

$gitDir=& git -C $root rev-parse --absolute-git-dir
if($LASTEXITCODE -or !$gitDir){throw 'Continuation requires a Git worktree'}
$originMain=& git -C $root for-each-ref --format='%(objectname)' refs/remotes/origin/main
if($LASTEXITCODE){throw 'Local remote tracking refs could not be inspected'}
$origin=& git -C $root config --get remote.origin.url
$github=$origin -cmatch '^https://github\.com/triple6xseven/ReflexCore(?:\.git)?$|^git@github\.com:triple6xseven/ReflexCore(?:\.git)?$'
if(!$TaskId -and $Action -ne 'Discover'){throw 'TaskId is required for Snapshot, Save and Check'}
if($Action -eq 'Discover' -and !$TaskId){
    $scopes=if($PSBoundParameters.ContainsKey('Component')){@($Component)}else{@('bridge','mcp','universal')}
    $ambiguousScope=$false
    $candidates=@(foreach($scope in $scopes){
        $packet=Get-Packet -Scope $scope -Id ''
        if($packet.task_selection -eq 'ambiguous'){
            $ambiguousScope=$true
            break
        }
        if($packet.task.id -and $packet.task.status -in @('active','blocked')){
            [pscustomobject]@{task=$packet.task.id;component=$scope}
        }
    })
    if($ambiguousScope -or $candidates.Count -ne 1){
        @{status=$(if($ambiguousScope -or $candidates.Count){'ambiguous'}else{'no_active_task'})}|ConvertTo-Json -Compress
        return
    }
    $TaskId=$candidates[0].task
    $Component=$candidates[0].component
}
$folder=Join-Path $gitDir "reflex-continuation/$Component/$TaskId"
$manifestPath=Join-Path $folder 'manifest.json'
$document=Join-Path $folder 'NEXT-DEVELOPMENT-PROMPT.md'
function Read-Manifest {
    $saved=$utf8.GetString((Read-Bounded $manifestPath 24576))|ConvertFrom-Json
    if($saved.task -isnot [string] -or $saved.task -cne $TaskId -or
       ($saved.schema -isnot [int] -and $saved.schema -isnot [long])){
        throw 'Invalid continuation manifest'
    }
    if($saved.schema -eq 1){return $saved}
    $a=$saved.arguments
    if($saved.schema -ne 2 -or $a.component -isnot [string] -or $a.component -cne $Component -or
        $a.offline -isnot [bool] -or $a.pull_requests -isnot [array] -or $a.evidence_files -isnot [array] -or
        $a.pull_requests.Count -gt 6 -or $a.evidence_files.Count -gt 8){
        throw 'Invalid stored continuation arguments'
    }
    foreach($pr in $a.pull_requests){
        if(($pr -isnot [int] -and $pr -isnot [long]) -or $pr -lt 1 -or $pr -gt [int]::MaxValue){
            throw 'Invalid stored pull request'
        }
    }
    foreach($reference in $a.evidence_files){
        if($reference -isnot [string] -or $reference -cnotmatch '^[a-zA-Z0-9_][a-zA-Z0-9_./-]{0,199}$' -or
            @($reference.Split('/') -match '^\.{0,2}$').Count){
            throw 'Invalid stored evidence reference'
        }
    }
    $saved
}
function Get-Readiness($Observation) {
    if(@($Observation.files.Values|Where-Object state -ne 'present').Count -or
       @($Observation.task.required_evidence.unavailable|Where-Object {$_}).Count){return 'evidence_unavailable'}
    if($Observation.task.pending){return 'pending_reconciliation'}
    if($Observation.task.status -notin @('active','blocked')){return 'inactive_task'}
    'verified'
}
function Test-Arguments($Saved) {
    $a=$Saved.arguments
    $a.offline -eq [bool]$Offline -and
        ($a.pull_requests -join ',') -ceq ($PullRequests -join ',') -and
        ($a.evidence_files -join ',') -ceq ($EvidenceFiles -join ',')
}
if($Action -in 'Discover','Check' -and [IO.File]::Exists($manifestPath)){
    try {
        $saved=Read-Manifest
        if($saved.schema -eq 2){
            if($Action -eq 'Discover'){
                # Bare discovery inherits the saved inputs. Explicit caller constraints take precedence:
                # compare before collecting context, especially before any remote observation.
                if(!$PSBoundParameters.ContainsKey('PullRequests')){$PullRequests=[int[]]$saved.arguments.pull_requests}
                if(!$PSBoundParameters.ContainsKey('EvidenceFiles')){$EvidenceFiles=[string[]]$saved.arguments.evidence_files}
                if(!$PSBoundParameters.ContainsKey('Offline')){$Offline=$saved.arguments.offline}
            }
            if(!(Test-Arguments $saved)){
                @{status='stale';task=$TaskId;component=$Component}|ConvertTo-Json -Compress
                return
            }
        }
    }catch{
        @{status='invalid_manifest';task=$TaskId;component=$Component}|ConvertTo-Json -Compress
        return
    }
}
$context=Get-Context
$context['continuation_helper']=(Get-FileIdentity $PSCommandPath 65536)
$context['ci_evidence_helper']=(Get-FileIdentity $ciHelper 65536)
$context['arguments']=[ordered]@{
    component=$Component;pull_requests=@($PullRequests);evidence_files=@($EvidenceFiles);offline=[bool]$Offline
}
$readiness=Get-Readiness $context
$json=$context|ConvertTo-Json -Depth 40 -Compress
if($utf8.GetByteCount($json) -gt 98304){throw 'Combined continuation context exceeds its byte budget'}
$fingerprint=Get-Digest ($utf8.GetBytes($json))
if($Action -eq 'Snapshot'){
    [ordered]@{fingerprint=$fingerprint; context=$context}|ConvertTo-Json -Depth 43 -Compress
    return
}
if($Action -eq 'Save'){
    if($ExpectedFingerprint -cne $fingerprint){throw 'Continuation snapshot is stale. Recover current evidence before generating'}
    $bytes=Read-Bounded $PromptFile $maxPrompt
    if(!$bytes.Length -or [string]::IsNullOrWhiteSpace($utf8.GetString($bytes))){throw 'Continuation prompt is empty'}
    [void][IO.Directory]::CreateDirectory($folder)
}
if(!(Test-Path -LiteralPath $folder -PathType Container)){
    @{status='missing'; task=$TaskId; component=$Component; checkpoint=$context.task}|ConvertTo-Json -Depth 12 -Compress
    return
}
$lease=[IO.File]::Open((Join-Path $folder '.write-lock'),'OpenOrCreate','ReadWrite','None')
try {
    if($Action -eq 'Save'){
        if((Get-Packet).snapshot -cne $context.source){throw 'Continuation checkpoint changed before publication'}
        $manifest=[ordered]@{
            schema=2; task=$TaskId; version=$context.task.version; fingerprint=$fingerprint
            repository=$context.repository; tree=$context.tree; branch=$context.branch
            head=$context.head; source=$context.source
            evidence=$context.task.required_evidence; file_identities=$context.files
            arguments=$context.arguments
            prompt_sha256=(Get-Digest $bytes); generated_utc=[DateTime]::UtcNow.ToString('o')
            status=$(if($readiness -eq 'verified'){'verified_at_generation'}else{$readiness})
        }
        Write-Atomic $document $bytes
        Write-Atomic $manifestPath ($utf8.GetBytes(($manifest|ConvertTo-Json -Depth 15 -Compress)))
    }
    $status='stale'
    try {
        $manifest=Read-Manifest
        $storedPrompt=Read-Bounded $document $maxPrompt
        if($manifest.schema -eq 1){$status='legacy_manifest'}
        elseif((Test-Arguments $manifest) -and
           $manifest.repository -ceq $context.repository -and $manifest.tree -ceq $context.tree -and
           $manifest.branch -ceq $context.branch -and $manifest.head -ceq $context.head -and
           $manifest.version -eq $context.task.version -and $manifest.source -ceq $context.source -and
           $manifest.fingerprint -ceq $fingerprint -and $manifest.prompt_sha256 -ceq (Get-Digest $storedPrompt)){
            $status=$readiness
        }
    } catch { $status='stale' }
    if($Action -eq 'Discover'){
        $result=[ordered]@{status=$status;task=$TaskId;component=$Component;checkpoint=$context.task;
            worktree=$root;head=$context.head;branch=$context.branch;fingerprint=$fingerprint
            arguments=[ordered]@{pull_requests=@($PullRequests);evidence_files=@($EvidenceFiles);offline=[bool]$Offline}}
        if($context.ci){$result['ci']=$context.ci}
        if($status -eq 'verified'){
            $result.prompt=$utf8.GetString($storedPrompt)
            if($Compact){
                $result=[ordered]@{
                    status=$status; task=$TaskId; component=$Component; worktree=$root
                    head=$context.head; branch=$context.branch; fingerprint=$fingerprint
                    checkpoint=[ordered]@{version=$context.task.version}
                    prompt=$result.prompt
                }
                if($context.ci){$result['ci']=$context.ci}
            }
        }
        $result|ConvertTo-Json -Depth 16 -Compress
        return
    }
    [ordered]@{status=$status; task=$TaskId; fingerprint=$fingerprint; prompt_path=$document; manifest_path=$manifestPath}|ConvertTo-Json -Compress
} finally { $lease.Dispose() }
