param([switch]$DeveloperTools,[string]$RuntimeRoot)
$ErrorActionPreference='Stop'
# Hosts may supply a PowerShell 7 module path to this Windows PowerShell process.
# Load the system utility module before registering delegates with the stdio server.
Import-Module (Join-Path $PSHOME 'Modules/Microsoft.PowerShell.Utility/Microsoft.PowerShell.Utility.psd1') -ErrorAction Stop

$root=(Resolve-Path -LiteralPath (Split-Path $PSScriptRoot -Parent)).ProviderPath
if($RuntimeRoot){
    $RuntimeRoot=(Resolve-Path -LiteralPath $RuntimeRoot).ProviderPath
    if(!(Test-Path -LiteralPath (Join-Path $RuntimeRoot 'tools/ReflexCore-Mcp.ps1') -PathType Leaf)){throw 'Runtime installation unavailable'}
}else{$RuntimeRoot=$root}
# Passing the same resolved root explicitly does not make its queue incompatible.
# Compare exact normalized paths, not case-folded names or aliases: an ambiguous
# identity must not grant access to text composition in another installation.
$launcherPath=[IO.Path]::GetFullPath($root).TrimEnd([char[]]@('\','/'))
$runtimePath=[IO.Path]::GetFullPath($RuntimeRoot).TrimEnd([char[]]@('\','/'))
$separateRuntime=![string]::Equals($launcherPath,$runtimePath,[StringComparison]::Ordinal)
[Console]::InputEncoding=[Text.UTF8Encoding]::new($false)
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
# Pin the exact three regular compilation inputs through Add-Type. FileShare.Read
# denies writes and deletes to the open Windows files, including concurrent edits.
# The second path-based snapshot rejects a changed/unavailable source path before
# serving requests. This is source provenance, not installed Studio or Codex cache evidence.
function Open-ReflexMcpSources([string]$Directory) {
    $names=@('ReflexCore-Queue.cs','ReflexCore-Mcp.cs','ReflexCore-McpLab.cs')
    $paths=@()
    $streams=@()
    $hashes=[ordered]@{}
    try {
        foreach($name in $names){
            $path=Join-Path $Directory $name
            $attributes=[IO.File]::GetAttributes($path)
            if($attributes -band ([IO.FileAttributes]::Directory -bor [IO.FileAttributes]::ReparsePoint)){
                throw 'MCP source must be a regular file.'
            }
            $stream=[IO.File]::Open($path,[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::Read)
            $streams+=,$stream
            $paths+=,$path
            if($stream.Length -lt 1 -or $stream.Length -gt 2097152 -or
               ([IO.File]::GetAttributes($path) -band ([IO.FileAttributes]::Directory -bor [IO.FileAttributes]::ReparsePoint))){
                throw 'MCP source is unavailable or exceeds the supported size.'
            }
        }
        $sha=[Security.Cryptography.SHA256]::Create()
        try {
            for($i=0;$i -lt $names.Count;$i++){
                $hashes[$names[$i]]=[BitConverter]::ToString($sha.ComputeHash($streams[$i])).Replace('-','').ToLowerInvariant()
                $streams[$i].Position=0
            }
            # Fixed order, filenames and lowercase hex make this set identity unambiguous.
            $identity=($names|ForEach-Object {"${_}:$($hashes[$_])"}) -join "`n"
            $sourceSet=[BitConverter]::ToString($sha.ComputeHash([Text.Encoding]::ASCII.GetBytes($identity))).Replace('-','').ToLowerInvariant()
        }finally{$sha.Dispose()}
        return @{paths=$paths;streams=$streams;hashes=$hashes;source_set=$sourceSet}
    }catch{
        foreach($stream in $streams){$stream.Dispose()}
        throw
    }
}
function Close-ReflexMcpSources($Snapshot) {
    if($null -ne $Snapshot){foreach($stream in $Snapshot.streams){$stream.Dispose()}}
}
function Get-ReflexMcpSourceSet([string]$Directory) {
    $snapshot=Open-ReflexMcpSources $Directory
    try{return $snapshot.source_set}finally{Close-ReflexMcpSources $snapshot}
}
function Get-ReflexMcpSourceState([string]$Directory,[string]$ExpectedSourceSet) {
    try{
        if((Get-ReflexMcpSourceSet $Directory) -ceq $ExpectedSourceSet){return 'matching_loaded_source'}
    }catch{}
    return 'stale_or_unavailable'
}
# Match the native knowledge-query boundary. Keep explicit code points (rather
# than Unicode letter categories or source-file encoding assumptions on PS5.1).
# This is one bounded text argument, not a command, expression or path selector.
function Test-ReflexMcpKnowledgeQuery($Query) {
    return ($Query -is [string] -and ![string]::IsNullOrWhiteSpace($Query) -and
        $Query -cmatch '\A[A-Za-z0-9._/ \u0410-\u042F\u0430-\u044F\u0401\u0451-]{1,128}\z' -and
        [Text.Encoding]::UTF8.GetByteCount($Query) -le 128)
}
if(('ReflexCore.Bridge.McpServer' -as [type]) -or ('ReflexCore.Bridge.QueueStore' -as [type])){
    throw 'MCP types are already loaded. Start a fresh launcher process.'
}
$mcpSourceDirectory=$PSScriptRoot
$mcpSnapshot=Open-ReflexMcpSources $mcpSourceDirectory
try {
    Add-Type -Path $mcpSnapshot.paths -ReferencedAssemblies 'System.Core.dll','System.Web.Extensions.dll'
    if((Get-ReflexMcpSourceSet $mcpSourceDirectory) -cne $mcpSnapshot.source_set){
        throw 'MCP sources changed during compilation. Start a fresh launcher process.'
    }
    $mcpLoadedImplementation=$mcpSnapshot.hashes['ReflexCore-Mcp.cs']
    $mcpLoadedSourceSet=$mcpSnapshot.source_set
}finally{Close-ReflexMcpSources $mcpSnapshot}
if($DeveloperTools){
    . (Join-Path $PSScriptRoot 'ReflexCore-DevGuard.ps1')
    . (Join-Path $PSScriptRoot 'ReflexCore-DevCi.ps1')
}
$check = [Func[string]]{
    $record = & (Join-Path $root 'tools/Measure-DevBuild.ps1') -Action Check
    return $record
}
$reader = [Func[string,string,string,System.Collections.Generic.Dictionary[string,object],string]]{
    param($name,$session,$scope,$request)
    if($name -eq 'get_usage_status'){
        $action=if($session -eq 'refresh'){'Usage'}else{'Cached'}
        return (& (Join-Path $root 'tools/Read-DevUsage.ps1') -Action $action)
    }
    if(!$request.ContainsKey('cwd') -or !$request.ContainsKey('branch')){
        throw [ArgumentException]::new('Provide the active session cwd and intended branch for development recovery.')
    }
    foreach($key in 'cwd','branch','preflight','historical_head'){
        if($request.ContainsKey($key) -and ($request[$key] -isnot [string] -or $request[$key].Length -gt 512)){
            throw [ArgumentException]::new('Invalid development binding.')
        }
    }
    if($request.ContainsKey('preflight') -and $request['preflight'] -cne 'yes'){
        throw [ArgumentException]::new('Use preflight=yes at a development boundary.')
    }
    try {
        $target=Resolve-DevTarget $root $request
        $launcherPin=Join-Path (Get-DevGit $root @('rev-parse','--absolute-git-dir')) 'reflex-observer/active-v2'
        $targetPin=Join-Path $target.private 'reflex-observer/active-v2'
        if([IO.File]::ReadAllText($launcherPin) -cne [IO.File]::ReadAllText($targetPin)){throw 'Installed observer differs from the launcher observer'}
        $resumeArguments=@('resume',$session,$scope)
        $task=$null
        if($request.ContainsKey('task_id')){
            $task=$request['task_id']
            if($task -isnot [string] -or $task -cnotmatch '^[A-Za-z0-9_-]{1,64}$'){throw 'Invalid task ID'}
            $resumeArguments+=@($task)
        }
        $observerArguments=$null
        if($request.ContainsKey('memory_query')){
            $query=$request['memory_query']
            if(!(Test-ReflexMcpKnowledgeQuery $query) -or $request.ContainsKey('memory_topic') -or $request.ContainsKey('memory_history') -or $request.ContainsKey('since_commit')){throw 'Invalid knowledge query'}
            $observerArguments=@('find','auto',$scope,$query)
        }elseif($request.ContainsKey('memory_topic')){
            $topic=$request['memory_topic']
            if($topic -isnot [string] -or $topic -cnotmatch '^[A-Za-z0-9-]{1,64}$'){throw 'Invalid engineering memory topic'}
            $operation='recall'
            if($request.ContainsKey('memory_history')){
                if($request['memory_history'] -cne 'yes'){throw 'Use memory_history=yes to request historical records'}
                $operation='recall-history'
            }
            $observerArguments=@($operation,$topic,$scope)
            if($request.ContainsKey('since_commit')){
                if($request['since_commit'] -isnot [string] -or $request['since_commit'] -cnotmatch '^[a-f0-9]{40}$'){throw 'Invalid comparison commit'}
                $observerArguments+=@($request['since_commit'])
            }
        }elseif($request.ContainsKey('since_commit') -or $request.ContainsKey('memory_history')){
            throw 'A comparison commit requires a memory topic'
        }
        $lookupOnly=$false
        if($request.ContainsKey('recovery_mode')){
            $mode=$request['recovery_mode']
            if($mode -cnotin 'context','lookup'){throw 'Invalid recovery_mode'}
            $lookupOnly=$mode -ceq 'lookup'
            if($lookupOnly -and (!$observerArguments -or $task)){throw 'Lookup mode requires an engineering-memory query without a task'}
        }
        if($request.ContainsKey('detail_cursor')){
            $cursor=$request['detail_cursor']
            if(!$task -or $observerArguments -or $cursor -isnot [string] -or $cursor -cnotmatch '^[a-f0-9]{64}\.[0-9]$'){
                throw 'Detail cursor requires a task_id and no optional query'
            }
            $resumeArguments+=@($cursor)
        }
        $invoke=Join-Path $root 'tools/Invoke-DevObserver.ps1'
        $primary=if($lookupOnly){$observerArguments}else{$resumeArguments}
        $packet = & $invoke -Worktree $target.root -RequireGuard -ObserverArgs $primary | ConvertFrom-Json
        $expectedTree=Get-DevHash ('\\?\'+$target.private)
        if($packet.tree -and $packet.tree -cne $expectedTree){throw 'Observer returned a foreign worktree identity'}
        if($observerArguments -and !$lookupOnly){
            $details=$null
            try { $details=& $invoke -Worktree $target.root -RequireGuard -ObserverArgs $observerArguments 2>$null | ConvertFrom-Json }
            catch { $packet | Add-Member -NotePropertyName knowledge_details -NotePropertyValue 'unavailable' }
            if($details){
                if($details.tree -cne $expectedTree){throw 'Observer returned foreign knowledge'}
                foreach($key in 'knowledge','records','changes','topic'){
                    if($details.PSObject.Properties[$key]){$packet | Add-Member -NotePropertyName $key -NotePropertyValue $details.$key}
                }
            }
        }
        $scopeInfo=@{tree=$expectedTree;head=$target.head;branch=$target.branch;historical=$target.historical}
        $packet | Add-Member -NotePropertyName binding -NotePropertyValue $scopeInfo
        if(!$request.ContainsKey('detail_cursor') -and !$lookupOnly -and $name -in 'get_development_context','get_validation_evidence'){
            $evidence=$null
            try { $evidence=& (Join-Path $root 'tools/Measure-DevBuild.ps1') -Action Check -Worktree $target.root | ConvertFrom-Json } catch {}
            if(!$evidence){$evidence=@{build='unknown';worktree_recovery_test='unknown'}}
            $packet | Add-Member -NotePropertyName release_build -NotePropertyValue $evidence.build
            $packet | Add-Member -NotePropertyName worktree_recovery_test -NotePropertyValue $evidence.worktree_recovery_test
        }
        if($request['preflight'] -ceq 'yes'){
            $preflight=Get-DevPreflight -Target $target -Launcher $root -Runtime $RuntimeRoot -LoadedMcpImplementation $mcpLoadedImplementation
            $preflight['mcp_source_set']=$mcpLoadedSourceSet
            $preflight['mcp_source_state']=Get-ReflexMcpSourceState $mcpSourceDirectory $mcpLoadedSourceSet
            # Preserve the sampled freshness signal if the packet budget later
            # omits full preflight, without presenting omitted hashes as known.
            $scopeInfo['mcp_source_state']=$preflight['mcp_source_state']
            $scopeInfo.preflight=$preflight
        }
        $current=Resolve-DevTarget $root $request
        if($current.private -ne $target.private -or $current.head -cne $target.head -or $current.branch -cne $target.branch){throw 'Worktree changed during recovery'}
    } catch {
        $message=$_.Exception.Message
        if($message -notmatch '^(Development worktree|Current branch|Historical HEAD|Intended branch|Configured directory|Session directory|Installed observer|Observer returned|Worktree changed)'){ $message='Development binding, observer or evidence unavailable.' }
        throw [ArgumentException]::new($message)
    }
    $private=$target.private
    if($packet.pending_ci.run_id -or $packet.session_key){
        if($private){
            if($packet.pending_ci.run_id){
                $identity=Get-ReflexCiIdentity $packet
                $entry=Find-ReflexCiObservation $private $identity
                $evidence=Get-ReflexCiEvidence $identity $entry 'local_receipt'
                $packet.pending_ci.outcome=$evidence.outcome
                $packet.pending_ci | Add-Member -Force -NotePropertyName source -NotePropertyValue $evidence.source
                if($entry){
                    $packet.pending_ci | Add-Member -Force -NotePropertyName attempt -NotePropertyValue $evidence.actual_attempt
                }
            }
            if($packet.session_key -cmatch '^[a-f0-9]{64}$'){
                $path=Join-Path $private ('reflex-managed-turns/'+$packet.session_key+'.json')
                try {
                    if((Get-Item -LiteralPath $path -ErrorAction Stop).Length -le 2048){
                        $receipt=Get-Content -Raw -LiteralPath $path | ConvertFrom-Json
                         . (Join-Path $PSScriptRoot 'ReflexCore-ManagedEvents.ps1')
                        if($receipt.v -eq 1 -and $receipt.thread -cmatch '^[a-zA-Z0-9-]{1,64}$' -and (Get-ReflexManagedKey $receipt.thread) -ceq $packet.session_key){
                            $packet | Add-Member -NotePropertyName managed_turn -NotePropertyValue $receipt
                        }
                    }
                } catch {}
            }
        }
    }
    $serialized=$packet|ConvertTo-Json -Depth 12 -Compress
    foreach($optional in 'managed_turn','references','native_hook_arrivals','recent_events_newest_first','changed_inputs_since_declaration','records','changes','knowledge','related_evidence','preflight'){
        if([Text.Encoding]::UTF8.GetByteCount($serialized) -le 3990){break}
        if($optional -eq 'preflight'){
            if(!$packet.binding.ContainsKey('preflight')){continue}
            $packet.binding.Remove('preflight')
        }else{
            if(!$packet.PSObject.Properties[$optional]){continue}
            $packet.PSObject.Properties.Remove($optional)
        }
        $omitted=@($packet.details_omitted | Where-Object {$_})
        $packet | Add-Member -Force -NotePropertyName details_omitted -NotePropertyValue @($omitted+$optional)
        $serialized=$packet|ConvertTo-Json -Depth 12 -Compress
    }
    return $serialized
}
$runtimeCheck=[Func[string]]{
    & (Join-Path $root 'tools/Measure-DevBuild.ps1') -Action Check -Worktree $RuntimeRoot
}
# Both tool catalogues can request a bounded comparison of the launcher's
# startup C# sources. The runtime root is not the launcher source directory.
# Supplying a delegate does not sample until the server explicitly calls it.
$sourceState=[Func[string]]{
    return (Get-ReflexMcpSourceState $mcpSourceDirectory $mcpLoadedSourceSet)
}
[ReflexCore.Bridge.McpServer]::Run($RuntimeRoot,$check,$DeveloperTools.IsPresent,$reader,$separateRuntime,$runtimeCheck,$sourceState)
