#Requires -Version 5.1
function Get-DevHash([string]$Text) {
    $sha=[Security.Cryptography.SHA256]::Create()
    try { ([BitConverter]::ToString($sha.ComputeHash([Text.Encoding]::UTF8.GetBytes($Text)))).Replace('-','').ToLowerInvariant() }
    finally { $sha.Dispose() }
}

function Get-DevDirectory([string]$Path) {
    if($Path -notmatch '^[a-zA-Z]:[\\/]'){throw 'Expected an absolute local worktree path'}
    $item=Get-Item -LiteralPath ([IO.Path]::GetFullPath($Path)) -Force -ErrorAction Stop
    if(!$item.PSIsContainer){throw 'Expected a directory'}
    $canonical=$item.FullName
    for($part=$item;$part;$part=$part.Parent){
        if($part.Attributes -band [IO.FileAttributes]::ReparsePoint){throw 'Redirected worktree paths are unsupported'}
    }
    $canonical
}

function Get-DevGit([string]$Root,[string[]]$Arguments) {
    $value=& git -C $Root @Arguments 2>$null
    if($LASTEXITCODE){throw 'Git worktree metadata unavailable'}
    $value
}

function Resolve-DevTarget([string]$Launcher,$Request) {
    $launcherPrivate=Get-DevGit $Launcher @('rev-parse','--absolute-git-dir')
    $requested=if($Request.ContainsKey('cwd')){[string]$Request['cwd']}else{$Launcher}
    $path=[IO.Path]::GetFullPath($requested)
    $approved=@()
    $file=Join-Path $launcherPrivate 'reflex-development-roots-v1.json'
    if([IO.File]::Exists($file)){
        if((Get-Item -LiteralPath $file).Length -gt 8192){throw 'Development root configuration exceeds its budget'}
        $policy=Get-Content -Raw -LiteralPath $file|ConvertFrom-Json
        if($policy.version -ne 1 -or @($policy.worktrees).Count -gt 16){throw 'Invalid development root configuration'}
        $approved+=@($policy.worktrees)
    }
    # A developer moving an enrolled checkout to the launcher position must
    # keep its branch and worktree pin. Never shadow it with the implicit root.
    if(!@($approved | Where-Object {
        [IO.Path]::GetFullPath($_.root).TrimEnd('\') -ieq [IO.Path]::GetFullPath($Launcher).TrimEnd('\')
    }).Count){
        $approved+=[pscustomobject]@{root=$Launcher;branch=$null}
    }
    # Lexically restrict the requested directory before touching candidate paths.
    $entry=@($approved | Where-Object {
        $r=[IO.Path]::GetFullPath($_.root).TrimEnd('\')
        $path -eq $r -or $path.StartsWith($r+'\',[StringComparison]::OrdinalIgnoreCase)
    } | Sort-Object {$_.root.Length} -Descending | Select-Object -First 1)
    if(!$entry.Count){throw 'Development worktree is outside the configured roots'}
    $cwd=Get-DevDirectory $path
    $root=Get-DevDirectory $entry[0].root
    $metadata=@(Get-DevGit $cwd @('rev-parse','--path-format=absolute','--show-toplevel','--absolute-git-dir','--git-common-dir','HEAD'))
    if($metadata.Count -ne 4 -or (Get-DevDirectory $metadata[0]) -ne $root){throw 'Session directory belongs to a different worktree'}
    $common=Get-DevDirectory $metadata[2]
    $launchCommon=Get-DevGit $Launcher @('rev-parse','--path-format=absolute','--git-common-dir')
    if($common -ne (Get-DevDirectory $launchCommon)){throw 'Configured directory belongs to a different repository'}
    $private=Get-DevDirectory $metadata[1]
    if($entry[0].worktree_key -and $entry[0].worktree_key -cne (Get-DevHash $private)){
        throw 'Configured directory belongs to a different enrolled worktree'
    }
    $branch=Get-DevGit $root @('rev-parse','--abbrev-ref','HEAD')
    $wanted=if($Request.ContainsKey('branch')){[string]$Request['branch']}else{$branch}
    if($wanted -notmatch '^[A-Za-z0-9][A-Za-z0-9._/-]{0,120}$' -or $wanted.Contains('..')){throw 'Invalid intended branch'}
    if($entry[0].branch -and $entry[0].branch -cne $wanted){throw 'Intended branch differs from the configured branch'}
    $historical=$Request.ContainsKey('historical_head')
    if($historical){
        if($branch -cne 'HEAD' -or $Request['historical_head'] -cne $metadata[3]){throw 'Historical HEAD does not match the detached worktree'}
    }elseif($branch -ceq 'HEAD' -or $branch -cne $wanted){throw 'Current branch differs from the intended development branch'}
    [pscustomobject]@{root=$root;cwd=$cwd;private=$private;common=$common;head=$metadata[3];branch=$wanted;historical=$historical}
}

function Invoke-DevRemoteGit([string]$Root,[string]$Arguments,[int]$TimeoutMs) {
    $start=New-Object Diagnostics.ProcessStartInfo
    $start.FileName=(Get-Command git.exe).Source
    $start.Arguments=$Arguments
    $start.WorkingDirectory=$Root
    $start.UseShellExecute=$false
    $start.CreateNoWindow=$true
    $start.RedirectStandardOutput=$true
    $start.RedirectStandardError=$true
    $start.EnvironmentVariables['GIT_TERMINAL_PROMPT']='0'
    $proc=[Diagnostics.Process]::Start($start)
    try{
        $out=$proc.StandardOutput.ReadToEndAsync()
        $err=$proc.StandardError.ReadToEndAsync()
        if(!$proc.WaitForExit($TimeoutMs)){
            $proc.Kill()
            return @{exit=-1;text=''}
        }
        if(!$out.Wait(500)){return @{exit=-1;text=''}}
        @{exit=$proc.ExitCode;text=$out.Result.Trim()}
    }finally{$proc.Dispose()}
}

function Get-DevAncestry([string]$Root,[string]$Branch,[string]$Head,[string]$Sha,[string]$FetchUrl) {
    $ErrorActionPreference='Continue' # Native Git failures are classified by exit code.
    $result=@{revision=$Sha;status='unknown';fetched=$false}
    if($Sha -ceq $Head){$result.status='current';return $result}
    if(!$Sha){return $result}
    & git -C $Root cat-file -e "$Sha^{commit}" 2>$null
    if($LASTEXITCODE -and $FetchUrl){
        $fetch=Invoke-DevRemoteGit $Root "fetch --no-tags --no-write-fetch-head --no-auto-maintenance --refmap= $FetchUrl refs/heads/$Branch" 8000
        if($fetch.exit){$result.status='offline';return $result}
        $result.fetched=$true
    }
    $shallow=& git -C $Root rev-parse --is-shallow-repository 2>$null
    if($LASTEXITCODE -or $shallow -cnotin 'true','false'){return $result}
    if($shallow -ceq 'true'){
        # A visible path proves ancestry; a missing path through a shallow
        # boundary does not prove divergence. Do not publish partial counts,
        # incoming commit IDs or affected components as exact history.
        $result.shallow=$true
        & git -C $Root merge-base --is-ancestor $Head $Sha 2>$null
        if($LASTEXITCODE -eq 0){$result.status='behind';return $result}
        if($LASTEXITCODE -ne 1){return $result}
        & git -C $Root merge-base --is-ancestor $Sha $Head 2>$null
        if($LASTEXITCODE -eq 0){$result.status='ahead'}
        return $result
    }
    $counts=& git -C $Root rev-list --left-right --count "$Head...$Sha" 2>$null
    if($LASTEXITCODE -or $counts -notmatch '^(\d+)\s+(\d+)$'){return $result}
    $result.ahead=[long]$Matches[1]
    $result.behind=[long]$Matches[2]
    $result.status=if(!$result.ahead){'behind'}elseif(!$result.behind){'ahead'}else{'diverged'}
    if($result.behind){
        $result.introduced=@(& git -C $Root log -6 --format=%H "$Head..$Sha" 2>$null)
        $base=& git -C $Root merge-base $Head $Sha 2>$null
        if(!$LASTEXITCODE){
            $groups=[ordered]@{
                execution=@('src/flow.rs','src/agent.rs','src/agent','src/task_integrity.rs','src/skill_registry','tasks/compose-text.ps1')
                queue=@('tools/ReflexCore-Queue.cs','tools/ReflexCore-Tray.cs','tools/ReflexCore-Supervisor.cs','tools/ReflexCore-ResourceCounters.cs','tools/ReflexCore-QueuedWorker.ps1')
                developer_bridge=@('src/dev_context.rs','src/engineering_memory.rs','src/repository_knowledge.rs','tools/ReflexCore-DevGuard.ps1','tools/ReflexCore-Mcp.ps1','tools/ReflexCore-Mcp.cs','tools/ReflexCore-McpLab.cs','tools/ReflexCore-OracleObservationProtocol.cs','tools/ReflexCore-DevCi.ps1','tools/Resolve-DevCi.ps1','tools/DevContinuation.ps1','plugins/reflexcore')
                contracts=@('Cargo.toml','Cargo.lock','AGENTS.md','docs')
            }
            $result.affected_components=@(foreach($group in $groups.Keys){
                $paths=$groups[$group]
                & git -C $Root diff --quiet $base $Sha -- @paths 2>$null
                if($LASTEXITCODE -eq 1){$group}
            })
        }
    }
    $result
}

function Get-DevRemote([string]$Root,[string]$Branch,[string]$Head,[bool]$Refresh) {
    $ErrorActionPreference='Continue'
    $sha=$null
    $url=$null
    if($Refresh){
        # The approved local checkout is required, its remote is not. A
        # tracking ref can outlive origin; never relabel it as fresh here.
        $origin=& git -C $Root remote get-url origin 2>$null
        if($LASTEXITCODE -ne 0 -or $origin -cnotmatch '^https://github\.com/triple6xseven/ReflexCore(?:\.git)?$'){
            return @{revision=$null;status='unknown'}
        }
        $url='https://github.com/triple6xseven/ReflexCore.git'
        $probe=Invoke-DevRemoteGit $Root "ls-remote --exit-code $url refs/heads/$Branch" 6000
        if($probe.exit -eq 2){return @{revision=$null;status='unknown'}}
        if($probe.exit){return @{revision=$null;status='offline'}}
        if($probe.text -cmatch '^([a-f0-9]{40})\s+refs/heads/[A-Za-z0-9._/-]+$'){$sha=$Matches[1]}
    }else{
        $candidate=& git -C $Root rev-parse --verify "refs/remotes/origin/$Branch" 2>$null
        if(!$LASTEXITCODE -and $candidate -cmatch '^[a-f0-9]{40}$'){$sha=$candidate}
    }
    $result=Get-DevAncestry $Root $Branch $Head $sha $url
    $result.source=if($Refresh){'remote'}else{'tracking_ref'}
    $result
}

# Disk-cache equivalence only: a running Codex process may still hold another
# skill catalogue. Keep this check private, read-only and bounded.
function Get-DevPluginChildDirectory([string]$Parent,[string]$Name) {
    $item=Get-Item -LiteralPath (Join-Path $Parent $Name) -Force -ErrorAction Stop
    if(!($item -is [IO.DirectoryInfo]) -or $item.Name -cne $Name -or
       ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
       ($item.PSObject.Properties['LinkType'] -and $item.LinkType)){
        throw 'Plugin directory unavailable'
    }
    $item.FullName
}

function Get-DevPluginRoot([string]$Path) {
    # This is a local disk observation, not worktree enrollment. Check each
    # component from the volume root before following a descendant.
    if(!$Path -or $Path.Length -gt 4096 -or ![IO.Path]::IsPathRooted($Path) -or
       ([IO.Path]::DirectorySeparatorChar -eq '\' -and $Path -notmatch '^[a-zA-Z]:[\\/]')){
        throw 'Expected an absolute local plugin path'
    }
    $full=[IO.Path]::GetFullPath($Path)
    $root=[IO.Path]::GetPathRoot($full)
    $item=Get-Item -LiteralPath $root -Force -ErrorAction Stop
    if(!($item -is [IO.DirectoryInfo]) -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
       ($item.PSObject.Properties['LinkType'] -and $item.LinkType)){throw 'Plugin volume unavailable'}
    $parent=$item.FullName
    $separator=if([IO.Path]::DirectorySeparatorChar -eq '\'){'[\\/]'}else{'/'}
    $parts=@($full.Substring($root.Length) -split $separator | Where-Object {$_})
    if($parts.Count -gt 64){throw 'Plugin path count exceeds its budget'}
    foreach($part in $parts){$parent=Get-DevPluginChildDirectory $parent $part}
    $parent
}

function Read-DevPluginFile($Item,[string]$Name,[long]$Limit,[switch]$Manifest) {
    if(!($Item -is [IO.FileInfo]) -or $Item.Name -cne $Name -or
       ($Item.Attributes -band ([IO.FileAttributes]::ReparsePoint -bor [IO.FileAttributes]::Device)) -or
       ($Item.PSObject.Properties['LinkType'] -and $Item.LinkType) -or
       $Item.Length -lt 1 -or $Item.Length -gt $Limit){throw 'Plugin file unavailable'}
    $stream=[IO.File]::Open($Item.FullName,[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::Read)
    try{
        # Enforce the budget on the open stream, not just the preceding stat.
        if($stream.Length -lt 1 -or $stream.Length -gt $Limit){throw 'Plugin file exceeds its budget'}
        $sha=[Security.Cryptography.SHA256]::Create()
        try{$hash=([BitConverter]::ToString($sha.ComputeHash($stream))).Replace('-','').ToLowerInvariant()}
        finally{$sha.Dispose()}
        $text=$null
        if($Manifest){
            $stream.Position=0
            $reader=[IO.StreamReader]::new($stream,[Text.UTF8Encoding]::new($false,$true),$true,1024,$true)
            try{$text=$reader.ReadToEnd()}finally{$reader.Dispose()}
        }
        @{hash=$hash;text=$text}
    }finally{$stream.Dispose()}
}

function Get-DevPluginSkillHashes([string]$PluginRoot) {
    $root=Get-DevPluginChildDirectory $PluginRoot 'skills'
    # The current plugin has one SKILL.md per direct skill directory. Refuse
    # unknown layout rather than recursively scanning arbitrary cached files.
    $directories=@(Get-ChildItem -LiteralPath $root -Force -ErrorAction Stop | Select-Object -First 65)
    if(!$directories.Count -or $directories.Count -gt 64){throw 'Plugin skill count unavailable'}
    $hashes=@{}
    foreach($entry in $directories){
        if($entry.Name -cnotmatch '^[a-z0-9][a-z0-9-]{0,63}$' -or $hashes.ContainsKey($entry.Name)){
            throw 'Invalid plugin skill name'
        }
        $directory=Get-DevPluginChildDirectory $root $entry.Name
        $files=@(Get-ChildItem -LiteralPath $directory -Force -ErrorAction Stop | Select-Object -First 2)
        if($files.Count -ne 1){throw 'Unexpected plugin skill files'}
        $hashes[$entry.Name]=(Read-DevPluginFile $files[0] 'SKILL.md' 2097152).hash
    }
    $hashes
}

function Get-DevPluginCacheState([string]$Launcher,[string]$UserDir) {
    $result=@{version=$null;state='stale_or_unavailable'}
    try{
        # Check each component before opening its descendants, including the
        # launcher and user-directory ancestors.
        $source=Get-DevPluginChildDirectory (Get-DevPluginRoot $Launcher) 'plugins'
        $source=Get-DevPluginChildDirectory $source 'reflexcore'
        $manifestDir=Get-DevPluginChildDirectory $source '.codex-plugin'
        $manifestFile=Get-Item -LiteralPath (Join-Path $manifestDir 'plugin.json') -Force -ErrorAction Stop
        $sourceManifest=Read-DevPluginFile $manifestFile 'plugin.json' 65536 -Manifest
        $manifest=$sourceManifest.text | ConvertFrom-Json -ErrorAction Stop
        if(!($manifest.version -is [string]) -or $manifest.version.Length -gt 32 -or
           $manifest.version -cnotmatch '^[0-9]+\.[0-9]+\.[0-9]+$'){return $result}
        $result.version=$manifest.version
        if($manifest.name -cne 'reflexcore' -or $manifest.skills -cne './skills/'){return $result}
        $cache=Get-DevPluginRoot $UserDir
        foreach($part in 'plugins','cache','reflexcore-local','reflexcore',$result.version){
            $cache=Get-DevPluginChildDirectory $cache $part
        }
        $cacheManifestDir=Get-DevPluginChildDirectory $cache '.codex-plugin'
        $cacheManifestFile=Get-Item -LiteralPath (Join-Path $cacheManifestDir 'plugin.json') -Force -ErrorAction Stop
        if((Read-DevPluginFile $cacheManifestFile 'plugin.json' 65536).hash -cne $sourceManifest.hash){return $result}
        $sourceSkills=Get-DevPluginSkillHashes $source
        $cacheSkills=Get-DevPluginSkillHashes $cache
        if($sourceSkills.Count -ne $cacheSkills.Count){return $result}
        foreach($skill in $sourceSkills.Keys){
            if(!$cacheSkills.ContainsKey($skill) -or $cacheSkills[$skill] -cne $sourceSkills[$skill]){return $result}
        }
        $result.state='matching_cache'
    }catch{
        # An absent, unreadable, invalid or redirected input cannot attest the
        # disk cache. Preserve the source version only if already validated.
    }
    $result
}

function Get-DevPreflight($Target,[string]$Launcher,[string]$Runtime,[string]$LoadedMcpImplementation) {
    $dirty=@(Get-DevGit $Target.root @('status','--porcelain=v1','--untracked-files=normal'))
    $instructions=[ordered]@{}
    $dir=Get-Item -LiteralPath $Target.cwd
    while($dir){
        $path=Join-Path $dir.FullName 'AGENTS.override.md'
        if(!(Test-Path -LiteralPath $path -PathType Leaf)){$path=Join-Path $dir.FullName 'AGENTS.md'}
        if(Test-Path -LiteralPath $path -PathType Leaf){
            $info=Get-Item -LiteralPath $path
            if(($info.Attributes -band [IO.FileAttributes]::ReparsePoint) -or $info.Length -gt 2097152){throw 'Instruction revision unavailable'}
            $name=$path.Substring($Target.root.Length).TrimStart('\').Replace('\','/')
            $instructions[$name]=(Get-FileHash -LiteralPath $path).Hash.ToLowerInvariant()
        }
        if($dir.FullName -eq $Target.root){break}
        $dir=$dir.Parent
    }
    $protocol='reflex.guard.1'
    $pin=Join-Path $Target.private 'reflex-observer/active-v2'
    $userDir=if($env:CODEX_HOME){$env:CODEX_HOME}else{Join-Path ([Environment]::GetFolderPath('UserProfile')) '.codex'}
    $plugin=Get-DevPluginCacheState $Launcher $userDir
    $globalInstruction=Join-Path $userDir 'AGENTS.override.md'
    if(![IO.File]::Exists($globalInstruction)){$globalInstruction=Join-Path $userDir 'AGENTS.md'}
    $runtimeExecutable=Join-Path $Runtime 'target/release/reflexcore.exe'
    # Installed packages carry a declared source revision, but have no Git
    # HEAD. Never inherit a parent checkout or discard the workspace evidence.
    $runtimeHead=$null
    if(Test-Path -LiteralPath (Join-Path $Runtime '.git')){
        try { $runtimeHead=Get-DevGit $Runtime @('rev-parse','--verify','HEAD') } catch {}
    }
    $mcpImplementation=$null
    if($PSBoundParameters.ContainsKey('LoadedMcpImplementation')){
        # The launcher pins this digest from the source actually compiled.
        # Do not silently substitute changed on-disk bytes for that identity.
        if($LoadedMcpImplementation -cmatch '^[a-f0-9]{64}$'){$mcpImplementation=$LoadedMcpImplementation}
    }else{
        # Legacy/direct callers have only a disk observation, not a loaded
        # process attestation. Missing or unreadable source stays unknown.
        try{$mcpImplementation=(Get-FileHash -LiteralPath (Join-Path $Launcher 'tools/ReflexCore-Mcp.cs') -ErrorAction Stop).Hash.ToLowerInvariant()}
        catch{}
    }
    @{
        repository='triple6xseven/ReflexCore'
        repository_key=(Get-DevHash $Target.common)
        cwd_key=(Get-DevHash $Target.cwd)
        dirty=($dirty.Count -gt 0)
        instructions=$instructions
        global_instructions=$(if([IO.File]::Exists($globalInstruction)){(Get-FileHash -LiteralPath $globalInstruction).Hash.ToLowerInvariant()})
        mcp_implementation=$mcpImplementation
        observer_protocol=$protocol
        observer_implementation=[IO.File]::ReadAllText($pin).ToLowerInvariant()
        plugin_version=$plugin.version
        plugin_state=$plugin.state
        runtime_key=(Get-DevHash $Runtime)
        runtime_head=$runtimeHead
        runtime_executable=$(if([IO.File]::Exists($runtimeExecutable)){(Get-FileHash -LiteralPath $runtimeExecutable).Hash.ToLowerInvariant()})
        remote=(Get-DevRemote -Root $Target.root -Branch $Target.branch -Head $Target.head -Refresh (!$Target.historical))
    }
}
