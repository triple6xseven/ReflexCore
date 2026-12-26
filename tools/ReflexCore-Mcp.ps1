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
# Pin the ordered set of regular compilation inputs through Add-Type. FileShare.Read
# denies writes and deletes to the open Windows files, including concurrent edits.
# The second path-based snapshot rejects a changed/unavailable source path before
# serving requests. This is source provenance, not installed Studio or Codex cache evidence.
function Open-ReflexMcpSources([string]$Directory) {
    $names=@('ReflexCore-Queue.cs','ReflexCore-Mcp.cs','ReflexCore-McpLab.cs','ReflexCore-OracleObservationProtocol.cs')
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
    # Catalogue pages are exclusive committed-record discovery, not resume or evidence.
    $catalogueLookup=@($request.Keys | Where-Object {$_ -in 'memory_catalogue_prefix','memory_catalogue_key','memory_catalogue_after','memory_catalogue_head'}).Count -ne 0
    if($catalogueLookup){
        $catalogueAllowed=@('component','session','cwd','branch','recovery_mode','memory_catalogue_prefix','memory_catalogue_key','memory_catalogue_after','memory_catalogue_head')
        if(!$DeveloperTools.IsPresent -or $name -cne 'get_development_context' -or $session -cne 'auto' -or
           @($request.Keys | Where-Object {$_ -cnotin $catalogueAllowed}).Count -ne 0 -or
           !$request.ContainsKey('component') -or !$request.ContainsKey('cwd') -or !$request.ContainsKey('branch') -or
           ($request.ContainsKey('memory_catalogue_prefix') -eq $request.ContainsKey('memory_catalogue_key')) -or !$request.ContainsKey('recovery_mode') -or
           ($request.ContainsKey('memory_catalogue_after') -ne $request.ContainsKey('memory_catalogue_head'))){
            throw [ArgumentException]::new('Invalid engineering catalogue lookup.')
        }
        $catalogueByKey=$request.ContainsKey('memory_catalogue_key')
        $cataloguePrefix=$null
        $catalogueKey=$null
        if($catalogueByKey){
            $catalogueKey=$request['memory_catalogue_key']
            if($catalogueKey -isnot [string] -or $catalogueKey -cnotmatch '\A[A-Za-z0-9._/ -]{1,128}\z' -or
               [string]::IsNullOrWhiteSpace($catalogueKey)){
                throw [ArgumentException]::new('Invalid engineering catalogue lookup.')
            }
        }else{
            $cataloguePrefix=$request['memory_catalogue_prefix']
            if($cataloguePrefix -isnot [string] -or $cataloguePrefix -cnotmatch '\A[A-Za-z0-9_-]{1,64}\z'){
                throw [ArgumentException]::new('Invalid engineering catalogue lookup.')
            }
        }
        if($scope -cnotin 'bridge','mcp','universal' -or $request['component'] -isnot [string] -or $request['component'] -cne $scope -or
           ($request.ContainsKey('session') -and ($request['session'] -isnot [string] -or $request['session'] -cne 'auto')) -or
           $request['cwd'] -isnot [string] -or [string]::IsNullOrWhiteSpace($request['cwd']) -or
           $request['branch'] -isnot [string] -or [string]::IsNullOrWhiteSpace($request['branch']) -or
           $request['recovery_mode'] -isnot [string] -or $request['recovery_mode'] -cne 'lookup'){
            throw [ArgumentException]::new('Invalid engineering catalogue lookup.')
        }
        $catalogueAfter=$null
        $catalogueHead=$null
        if($request.ContainsKey('memory_catalogue_after')){
            $catalogueAfter=$request['memory_catalogue_after']
            $catalogueHead=$request['memory_catalogue_head']
            if($catalogueAfter -isnot [string] -or $catalogueAfter -cnotmatch '\A[A-Za-z0-9_-]{1,64}\z' -or
               $catalogueHead -isnot [string] -or $catalogueHead -cnotmatch '\A[a-f0-9]{40}\z'){
                throw [ArgumentException]::new('Invalid engineering catalogue lookup.')
            }
        }
    }
    # Literal evidence is an isolated developer lookup, not optional resume context.
    $literalEvidence=$request.ContainsKey('memory_evidence_id') -or $request.ContainsKey('memory_evidence_field') -or $request.ContainsKey('memory_evidence_sha256')
    if($literalEvidence){
        if(!$DeveloperTools.IsPresent -or $name -cne 'get_development_context' -or $session -cne 'auto' -or
           $scope -cnotin 'bridge','mcp','universal' -or !$request.ContainsKey('memory_evidence_id') -or
           !$request.ContainsKey('memory_evidence_field') -or !$request.ContainsKey('recovery_mode')){
            throw [ArgumentException]::new('Invalid engineering evidence lookup.')
        }
        foreach($key in 'memory_query','memory_topic','memory_history','since_commit','task_id','detail_cursor','preflight','known_revision','historical_head'){
            if($request.ContainsKey($key)){throw [ArgumentException]::new('Invalid engineering evidence lookup.')}
        }
        $literalId=$request['memory_evidence_id']
        $literalField=$request['memory_evidence_field']
        if($literalId -isnot [string] -or $literalId -cnotmatch '\A[A-Za-z0-9_-]{1,64}\z' -or
           $literalField -isnot [string] -or $literalField -cnotin 'statement','rationale' -or
           $request['recovery_mode'] -isnot [string] -or $request['recovery_mode'] -cne 'lookup'){
            throw [ArgumentException]::new('Invalid engineering evidence lookup.')
        }
        $literalHash=$null
        if($request.ContainsKey('memory_evidence_sha256')){
            $literalHash=$request['memory_evidence_sha256']
            if($literalHash -isnot [string] -or $literalHash -cnotmatch '\A[a-f0-9]{64}\z'){
                throw [ArgumentException]::new('Invalid engineering evidence lookup.')
            }
        }
    }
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
        # An installed server keeps all scripts and the task queue in its own package.
        # The optional Git checkout supplies history and the pinned observer only.
        $workspace=$root
        if($env:REFLEXCORE_DEVELOPMENT_ROOT){
            if($separateRuntime -or !(Test-Path -LiteralPath (Join-Path $root 'SOURCE-REVISION.txt') -PathType Leaf)){
                throw 'The packaged workspace requires the installed server'
            }
            $workspace=Get-DevDirectory $env:REFLEXCORE_DEVELOPMENT_ROOT
            $metadata=Get-DevDirectory (Get-DevGit $workspace @('rev-parse','--absolute-git-dir'))
            if((Get-DevHash $metadata) -cne $env:REFLEXCORE_DEVELOPMENT_KEY){throw 'Development workspace changed'}
        }
        $target=Resolve-DevTarget $workspace $request
        $launcherPin=Join-Path (Get-DevGit $workspace @('rev-parse','--absolute-git-dir')) 'reflex-observer/active-v2'
        $targetPin=Join-Path $target.private 'reflex-observer/active-v2'
        if([IO.File]::ReadAllText($launcherPin) -cne [IO.File]::ReadAllText($targetPin)){throw 'Installed observer differs from the launcher observer'}
        if($catalogueLookup){
            if($target.historical){throw 'Historical HEAD catalogue lookup requires a named worktree'}
            if($null -ne $catalogueHead -and $catalogueHead -cne $target.head){throw 'Worktree changed during catalogue lookup'}
            $expectedObserver=[IO.File]::ReadAllText($launcherPin)
            if([IO.File]::ReadAllText($targetPin) -cne $expectedObserver){throw 'Installed observer changed before catalogue lookup'}
            $catalogueArguments=if($catalogueByKey){@('catalogue-key','auto',$scope,$catalogueKey)}else{@('catalogue','auto',$scope,$cataloguePrefix)}
            if($null -ne $catalogueAfter){$catalogueArguments+=@($catalogueAfter,$catalogueHead)}
            $invoke=Join-Path $root 'tools/Invoke-DevObserver.ps1'
            $raw=@(& $invoke -Worktree $target.root -RequireGuard -ObserverArgs $catalogueArguments)
            if($raw.Count -ne 1 -or $raw[0] -isnot [string] -or !$raw[0].StartsWith('{') -or
               !$raw[0].EndsWith('}') -or [Text.Encoding]::UTF8.GetByteCount($raw[0]) -gt 16384){
                throw 'Observer returned an invalid catalogue packet'
            }
            $packet=$raw[0] | ConvertFrom-Json
            $expectedTree=Get-DevHash ('\\?\'+$target.private)
            $packetKeys=@('schema','tree','scope','branch','head','catalogue')
            if($packet -isnot [pscustomobject] -or @($packet.PSObject.Properties).Count -ne $packetKeys.Count -or
               @($packet.PSObject.Properties.Name | Where-Object {$_ -cnotin $packetKeys}).Count -ne 0 -or
               ($packet.schema -isnot [int] -and $packet.schema -isnot [long]) -or $packet.schema -ne 1 -or
               $packet.tree -isnot [string] -or $packet.tree -cne $expectedTree -or
               $packet.head -isnot [string] -or $packet.head -cne $target.head -or
               $packet.branch -isnot [string] -or $packet.branch -cne $target.branch -or
               $packet.scope -isnot [string] -or $packet.scope -cne $scope -or
               $packet.catalogue -isnot [pscustomobject]){
                throw 'Observer returned a foreign or incomplete catalogue binding'
            }
            $page=$packet.catalogue
            # The observer validates exact case-insensitive alias membership.
            # Preserve the caller's raw key byte-for-byte; never apply topic
            # prefix matching to alias results or normalize the echoed key.
            $pageSelector=if($catalogueByKey){'key'}else{'prefix'}
            $expectedSelector=if($catalogueByKey){$catalogueKey}else{$cataloguePrefix}
            $pageKeys=@('catalogue_blob',$pageSelector,'records','next_after')
            if(@($page.PSObject.Properties).Count -ne $pageKeys.Count -or
               @($page.PSObject.Properties.Name | Where-Object {$_ -cnotin $pageKeys}).Count -ne 0 -or
               $page.$pageSelector -isnot [string] -or ![string]::Equals($page.$pageSelector,$expectedSelector,[StringComparison]::Ordinal) -or
               $page.records -isnot [array] -or $page.records.Count -gt 8 -or
               ($null -ne $page.catalogue_blob -and ($page.catalogue_blob -isnot [string] -or $page.catalogue_blob -cnotmatch '\A[a-f0-9]{40}\z')) -or
               ($null -eq $page.catalogue_blob -and ($page.records.Count -ne 0 -or $null -ne $page.next_after)) -or
               ($null -ne $catalogueAfter -and ($null -eq $page.catalogue_blob -or $page.records.Count -eq 0))){
                throw 'Observer returned an invalid catalogue page'
            }
            $rowKeys=@('record_id','topic','kind','statement_sha256','rationale_sha256')
            $ids=[Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
            $previousTopic=$null
            $previousId=$null
            foreach($row in $page.records){
                if($row -isnot [pscustomobject] -or @($row.PSObject.Properties).Count -ne $rowKeys.Count -or
                   @($row.PSObject.Properties.Name | Where-Object {$_ -cnotin $rowKeys}).Count -ne 0 -or
                   $row.record_id -isnot [string] -or $row.record_id -cnotmatch '\A[A-Za-z0-9_-]{1,64}\z' -or
                   $row.topic -isnot [string] -or $row.topic -cnotmatch '\A[A-Za-z0-9_-]{1,64}\z' -or
                   $row.kind -isnot [string] -or $row.kind -cnotin 'decision','alternative','defect','regression','experiment','performance','constraint','contract','compatibility','milestone','research','unresolved','invalidation' -or
                   $row.statement_sha256 -isnot [string] -or $row.statement_sha256 -cnotmatch '\A[a-f0-9]{64}\z' -or
                   $row.rationale_sha256 -isnot [string] -or $row.rationale_sha256 -cnotmatch '\A[a-f0-9]{64}\z' -or
                   (!$catalogueByKey -and $cataloguePrefix -cne '-' -and !$row.topic.StartsWith($cataloguePrefix,[StringComparison]::Ordinal)) -or
                   ($null -ne $catalogueAfter -and $row.record_id -ceq $catalogueAfter) -or !$ids.Add($row.record_id)){
                    throw 'Observer returned an invalid catalogue record'
                }
                if($null -ne $previousTopic){
                    $order=[string]::CompareOrdinal($previousTopic,$row.topic)
                    if($order -gt 0 -or ($order -eq 0 -and [string]::CompareOrdinal($previousId,$row.record_id) -ge 0)){
                        throw 'Observer returned an unordered catalogue page'
                    }
                }
                $previousTopic=$row.topic
                $previousId=$row.record_id
            }
            if($null -ne $page.next_after -and ($page.next_after -isnot [string] -or
               $page.next_after -cnotmatch '\A[A-Za-z0-9_-]{1,64}\z' -or $page.records.Count -ne 8 -or
               $page.next_after -cne $previousId)){
                throw 'Observer returned an invalid catalogue continuation'
            }
            $packet | Add-Member -NotePropertyName binding -NotePropertyValue @{tree=$expectedTree;head=$target.head;branch=$target.branch;historical=$target.historical}
            $current=Resolve-DevTarget $workspace $request
            if($current.private -cne $target.private -or $current.common -cne $target.common -or
               $current.root -cne $target.root -or $current.head -cne $target.head -or
               $current.branch -cne $target.branch -or $current.historical -ne $target.historical){
                throw 'Worktree changed during catalogue lookup'
            }
            if([IO.File]::ReadAllText($launcherPin) -cne $expectedObserver -or [IO.File]::ReadAllText($targetPin) -cne $expectedObserver){
                throw 'Installed observer changed during catalogue lookup'
            }
            $serialized=$packet | ConvertTo-Json -Depth 12 -Compress
            if([Text.Encoding]::UTF8.GetByteCount($serialized) -gt 3990){throw 'Observer returned an oversized catalogue packet'}
            return $serialized
        }
        if($literalEvidence){
            if($target.historical){throw 'Historical HEAD evidence lookup requires a named worktree'}
            $expectedObserver=[IO.File]::ReadAllText($launcherPin)
            if([IO.File]::ReadAllText($targetPin) -cne $expectedObserver){throw 'Installed observer changed before evidence lookup'}
            $evidenceArguments=@('evidence','auto',$scope,$literalId,$literalField)
            if($null -ne $literalHash){$evidenceArguments+=@($literalHash)}
            $invoke=Join-Path $root 'tools/Invoke-DevObserver.ps1'
            $raw=@(& $invoke -Worktree $target.root -RequireGuard -ObserverArgs $evidenceArguments)
            if($raw.Count -ne 1 -or $raw[0] -isnot [string] -or !$raw[0].StartsWith('{') -or
               !$raw[0].EndsWith('}') -or [Text.Encoding]::UTF8.GetByteCount($raw[0]) -gt 16384){
                throw 'Observer returned an invalid evidence packet'
            }
            $packet=$raw[0] | ConvertFrom-Json
            $expectedTree=Get-DevHash ('\\?\'+$target.private)
            $packetKeys=@('schema','tree','scope','branch','head','evidence')
            if($packet -isnot [pscustomobject] -or @($packet.PSObject.Properties).Count -ne $packetKeys.Count -or
               @($packet.PSObject.Properties.Name | Where-Object {$_ -cnotin $packetKeys}).Count -ne 0 -or
               ($packet.schema -isnot [int] -and $packet.schema -isnot [long]) -or $packet.schema -ne 1 -or
               $packet.tree -isnot [string] -or $packet.tree -cne $expectedTree -or
               $packet.head -isnot [string] -or $packet.head -cne $target.head -or
               $packet.branch -isnot [string] -or $packet.branch -cne $target.branch -or
               $packet.scope -isnot [string] -or $packet.scope -cne $scope -or
               $null -eq $packet.PSObject.Properties['evidence']){
                throw 'Observer returned a foreign or incomplete evidence binding'
            }
            $span=$packet.evidence
            if($null -ne $span){
                $required=@('scope','record_id','field','offset','length','text','sha256','source_revision',
                            'topic','record_commit','source','status','catalogue_blob','record_blob')
                if($span -isnot [pscustomobject]){throw 'Observer returned an invalid evidence span'}
                $keys=@($span.PSObject.Properties.Name)
                if(@($required | Where-Object {$_ -cnotin $keys}).Count -ne 0 -or
                   @($keys | Where-Object {$_ -cnotin ($required+@('tested_commit'))}).Count -ne 0 -or
                   $span.scope -isnot [string] -or $span.scope -cne $scope -or
                   $span.record_id -isnot [string] -or $span.record_id -cne $literalId -or
                   $span.field -isnot [string] -or $span.field -cne $literalField -or
                   $span.source_revision -isnot [string] -or $span.source_revision -cne $target.head -or
                   ($span.offset -isnot [int] -and $span.offset -isnot [long]) -or $span.offset -ne 0 -or
                   ($span.length -isnot [int] -and $span.length -isnot [long]) -or $span.length -lt 1 -or $span.length -gt 300 -or
                   $span.text -isnot [string] -or $span.sha256 -isnot [string] -or $span.sha256 -cnotmatch '\A[a-f0-9]{64}\z' -or
                   ($null -ne $literalHash -and $span.sha256 -cne $literalHash)){
                    throw 'Observer returned an invalid evidence span'
                }
                foreach($key in 'record_commit','catalogue_blob','record_blob'){
                    if($span.$key -isnot [string] -or $span.$key -cnotmatch '\A[a-f0-9]{40}\z'){throw 'Observer returned invalid evidence provenance'}
                }
                if($span.topic -isnot [string] -or $span.topic -cnotmatch '\A[A-Za-z0-9_-]{1,64}\z' -or
                   $span.source -isnot [string] -or !$span.source -or $span.source.Length -gt 96 -or
                   $span.status -isnot [string] -or $span.status -cnotin 'active','stale','uncertain','historical','superseded','invalidated' -or
                   ('tested_commit' -cin $keys -and ($span.tested_commit -isnot [string] -or $span.tested_commit -cnotmatch '\A[a-f0-9]{40}\z'))){
                    throw 'Observer returned invalid evidence provenance'
                }
                $utf8=[Text.UTF8Encoding]::new($false,$true)
                if($utf8.GetByteCount($span.text) -ne $span.length -or (Get-DevHash $span.text) -cne $span.sha256){
                    throw 'Observer returned evidence with altered text or digest'
                }
            }
            $packet | Add-Member -NotePropertyName binding -NotePropertyValue @{tree=$expectedTree;head=$target.head;branch=$target.branch;historical=$target.historical}
            $current=Resolve-DevTarget $workspace $request
            if($current.private -cne $target.private -or $current.common -cne $target.common -or
               $current.root -cne $target.root -or $current.head -cne $target.head -or
               $current.branch -cne $target.branch -or $current.historical -ne $target.historical){
                throw 'Worktree changed during recovery'
            }
            if([IO.File]::ReadAllText($launcherPin) -cne $expectedObserver -or [IO.File]::ReadAllText($targetPin) -cne $expectedObserver){
                throw 'Installed observer changed during evidence lookup'
            }
            $serialized=$packet | ConvertTo-Json -Depth 12 -Compress
            if([Text.Encoding]::UTF8.GetByteCount($serialized) -gt 3990){throw 'Observer returned an oversized evidence packet'}
            return $serialized
        }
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
            if($query -isnot [string] -or $query -cnotmatch '\A[A-Za-z0-9._/ -]{1,128}\z' -or $request.ContainsKey('memory_topic') -or $request.ContainsKey('memory_history') -or $request.ContainsKey('since_commit')){throw 'Invalid knowledge query'}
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
        $current=Resolve-DevTarget $workspace $request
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
