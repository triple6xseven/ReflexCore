#Requires -Version 5.1
# Owned checkout/cache/source fixtures only. No Codex configuration, session or runtime is opened.
param([switch]$ReproduceBaseline)
$ErrorActionPreference='Stop'
$base=Join-Path ([IO.Path]::GetTempPath()) ('Reflex-dev-provenance-'+[guid]::NewGuid().ToString('N'))
if(Test-Path -LiteralPath $base){throw 'Use a fresh scratch directory'}
[void][IO.Directory]::CreateDirectory($base)
$tag=[guid]::NewGuid().ToString('N')
$marker=Join-Path $base 'fixture.owned'
[IO.File]::WriteAllText($marker,$tag)
$oldCodex=$env:CODEX_HOME
$checks=0
function Check($Condition,[string]$Label){
    $script:checks++
    if(!$Condition){throw $Label}
}
function Put([string]$Path,[string]$Value){
    [void][IO.Directory]::CreateDirectory((Split-Path $Path -Parent))
    [IO.File]::WriteAllText($Path,$Value,[Text.UTF8Encoding]::new($false))
}
function Copy-Skill([string]$Name,[string]$Text){
    Put (Join-Path $source "skills/$Name/SKILL.md") $Text
    Put (Join-Path $cache "skills/$Name/SKILL.md") $Text
}
function Expect-Cache([string]$State,$Version,[string]$Label,[string]$UserDir=$env:CODEX_HOME){
    $actual=Get-DevPluginCacheState $launcher $UserDir
    Check ($actual.state -ceq $State) "$Label : cache state '$($actual.state)'"
    Check ($actual.version -ceq $Version) "$Label : source version '$($actual.version)'"
    Check ((($actual.Keys | Sort-Object) -join ',') -ceq 'state,version') "$Label : unexpected cache/load claim"
}
function Remove-OwnedSkill([string]$PluginRoot,[string]$Name){
    $dir=Join-Path $PluginRoot "skills/$Name"
    [IO.File]::Delete((Join-Path $dir 'SKILL.md'))
    [IO.Directory]::Delete($dir,$false)
}
function With-LinkedCacheSkill([scriptblock]$Action){
    $path=Join-Path $cache 'skills/test-skill'
    $destination=Join-Path $base 'owned-link-target'
    if(Test-Path -LiteralPath $destination){throw 'Link fixture target exists'}
    # Only an owned regular skill is moved. The link never points outside scratch.
    [IO.Directory]::Move($path,$destination)
    try{
        $kind=if($env:OS -ceq 'Windows_NT'){'Junction'}else{'SymbolicLink'}
        [void](New-Item -ItemType $kind -Path $path -Target $destination -ErrorAction Stop)
        $link=Get-Item -LiteralPath $path -Force
        Check (($link.Attributes -band [IO.FileAttributes]::ReparsePoint) -or $link.LinkType) 'Fixture did not create a linked directory'
        & $Action
    }finally{
        $link=Get-Item -LiteralPath $path -Force -ErrorAction SilentlyContinue
        if($link){
            if(!($link.Attributes -band [IO.FileAttributes]::ReparsePoint) -and !$link.LinkType){throw 'Refuse cleanup of non-link fixture'}
            # Non-recursive deletion of this exact owned directory link.
            [IO.Directory]::Delete($path,$false)
        }
        [IO.Directory]::Move($destination,$path)
    }
}
function Expect-StaleSource([string]$Directory,[string]$Expected,[string]$Label){
    Check ((Get-ReflexMcpSourceState $Directory $Expected) -ceq 'stale_or_unavailable') $Label
}
function Git-Checked([string[]]$Arguments){
    $value=& git -C $launcher @Arguments 2>$null
    if($LASTEXITCODE){throw 'Inert fixture Git failed'}
    $value
}
try{
    $launcher=Join-Path $base 'launcher'
    $env:CODEX_HOME=Join-Path $base 'owned-codex-home'
    [void][IO.Directory]::CreateDirectory($launcher)
    [void](Git-Checked @('init','-q'))
    [void](Git-Checked @('-c','user.name=Owned Fixture','-c','user.email=fixture@example.invalid','commit','-q','--allow-empty','-m','inert fixture'))
    $private=Git-Checked @('rev-parse','--absolute-git-dir')
    $branch=Git-Checked @('rev-parse','--abbrev-ref','HEAD')
    $head=Git-Checked @('rev-parse','HEAD')
    $target=[pscustomobject]@{root=$launcher;cwd=$launcher;private=$private;common=$private;branch=$branch;head=$head;historical=$true}
    Put (Join-Path $private 'reflex-observer/active-v2') ('a'*64)
    $source=Join-Path $launcher 'plugins/reflexcore'
    $cache=Join-Path $env:CODEX_HOME 'plugins/cache/reflexcore-local/reflexcore/9.9.9'
    $manifest='{"name":"reflexcore","version":"9.9.9","skills":"./skills/"}'
    $sourceManifest=Join-Path $source '.codex-plugin/plugin.json'
    $cacheManifest=Join-Path $cache '.codex-plugin/plugin.json'
    Put $sourceManifest $manifest
    Put $cacheManifest $manifest
    Copy-Skill 'test-skill' "---`nname: test-skill`n---`nOwned fixture"
    $mcpSource=Join-Path $launcher 'tools/ReflexCore-Mcp.cs'
    $queueSource=Join-Path $launcher 'tools/ReflexCore-Queue.cs'
    $labSource=Join-Path $launcher 'tools/ReflexCore-McpLab.cs'
    $observationSource=Join-Path $launcher 'tools/ReflexCore-OracleObservationProtocol.cs'
    $namespace='ReflexOwned_'+[guid]::NewGuid().ToString('N')
    $oldCode="namespace $namespace { public static class LoadedMcp { public static string Revision() { return `"old`"; } } }"
    Put $mcpSource $oldCode
    Put $queueSource "namespace $namespace { public static class LoadedQueue {} }"
    Put $labSource "namespace $namespace { public static class LoadedLab {} }"
    Put $observationSource "namespace $namespace { public static class LoadedObservation {} }"
    . (Join-Path $PSScriptRoot '../tools/ReflexCore-DevGuard.ps1')
    if($ReproduceBaseline){
        $loaded=Add-Type -Path $mcpSource -PassThru
        $startupHash=(Get-FileHash -LiteralPath $mcpSource).Hash.ToLowerInvariant()
        Put $mcpSource ($oldCode.Replace('"old"','"new"'))
        Put (Join-Path $cache 'skills/stale-extra/SKILL.md') "---`nname: stale-extra`n---`nCached only"
        $snapshot=Get-DevPreflight -Target $target -Launcher $launcher -Runtime $launcher
        Check ($snapshot.plugin_state -ceq 'matching_cache') 'Baseline did not reproduce extra stale skill false matching'
        Check ($loaded.GetMethod('Revision').Invoke($null,@()) -ceq 'old') 'Baseline loaded reader not old'
        Check ($snapshot.mcp_implementation -ceq (Get-FileHash -LiteralPath $mcpSource).Hash.ToLowerInvariant() -and $snapshot.mcp_implementation -cne $startupHash) 'Baseline did not relabel old loaded reader with newer disk hash'
        Remove-OwnedSkill $cache 'stale-extra'
        With-LinkedCacheSkill {
            $linked=Get-DevPreflight -Target $target -Launcher $launcher -Runtime $launcher
            Check ($linked.plugin_state -ceq 'matching_cache') 'Baseline did not reproduce linked skill false matching'
        }
        'RED: baseline reports matching cache despite an extra or linked skill; loaded old Add-Type code is labelled with newer disk hash.'
        return
    }
    # Disk cache checks: exact bytes/sets, fail closed for absent, linked or
    # oversized objects; this is not evidence of a running Codex's loaded skills.
    $ok='matching_cache';$stale='stale_or_unavailable';$version='9.9.9'
    $skillText="---`nname: test-skill`n---`nOwned fixture"
    Expect-Cache $ok $version 'initial exact set'
    Put (Join-Path $cache 'skills/stale-extra/SKILL.md') "---`nname: stale-extra`n---`nCached only"
    Expect-Cache $stale $version 'extra cached skill'
    Remove-OwnedSkill $cache 'stale-extra'
    [IO.File]::Delete((Join-Path $cache 'skills/test-skill/SKILL.md'))
    Expect-Cache $stale $version 'missing cached skill file'
    Put (Join-Path $cache 'skills/test-skill/SKILL.md') ($skillText+' changed')
    Expect-Cache $stale $version 'changed cached skill bytes'
    Copy-Skill 'test-skill' $skillText
    Put $cacheManifest ($manifest+' ')
    Expect-Cache $stale $version 'different manifest bytes'
    Put $cacheManifest $manifest
    [IO.File]::Delete($cacheManifest)
    Expect-Cache $stale $version 'cache manifest missing'
    Put $cacheManifest $manifest
    Expect-Cache $stale $version 'cache unavailable' (Join-Path $base 'no-cache')
    Put $sourceManifest ($manifest.Replace('./skills/','./other/'))
    Expect-Cache $stale $version 'bad skills setting'
    Put $sourceManifest ($manifest.Replace('9.9.9','../foreign'))
    Expect-Cache $stale $null 'invalid version'
    Put $sourceManifest $manifest
    Put (Join-Path $cache 'skills/test-skill/extra.md') 'unexpected file'
    Expect-Cache $stale $version 'extra skill file'
    [IO.File]::Delete((Join-Path $cache 'skills/test-skill/extra.md'))
    Put (Join-Path $cache 'skills/unexpected.txt') 'unexpected root file'
    Expect-Cache $stale $version 'non-skill in skills root'
    [IO.File]::Delete((Join-Path $cache 'skills/unexpected.txt'))
    With-LinkedCacheSkill { Expect-Cache $stale $version 'linked skill directory' }
    Expect-Cache $ok $version 'restored exact set'

    $maxSkill='x'*2097152
    Copy-Skill 'test-skill' $maxSkill
    Expect-Cache $ok $version 'skill exactly at bounded length'
    Copy-Skill 'test-skill' ($maxSkill+'x')
    Expect-Cache $stale $version 'oversized same-content skill'
    Copy-Skill 'test-skill' $skillText
    $maxManifest=$manifest.PadRight(65536,' ')
    Put $sourceManifest $maxManifest
    Put $cacheManifest $maxManifest
    Expect-Cache $ok $version 'manifest exactly at bounded length'
    Put $sourceManifest ($maxManifest+' ')
    Put $cacheManifest ($maxManifest+' ')
    Expect-Cache $stale $null 'oversized manifest'
    Put $sourceManifest $manifest
    Put $cacheManifest $manifest
    for($i=1;$i -le 63;$i++){Copy-Skill ('skill-{0:d2}' -f $i) "Owned skill $i"}
    Expect-Cache $ok $version '64 exact skills'
    Copy-Skill 'skill-64' 'over count'
    Expect-Cache $stale $version '65 same-set skills'
    for($i=1;$i -le 64;$i++){
        $name='skill-{0:d2}' -f $i
        Remove-OwnedSkill $source $name
        Remove-OwnedSkill $cache $name
    }
    Expect-Cache $ok $version 'restored bounded exact set'

    # Only import the four exact source-pin helper definitions from the launcher
    # AST. Do not start its stdio server, real observer or Codex on this fixture.
    $tokens=$null;$errors=$null
    $ast=[System.Management.Automation.Language.Parser]::ParseFile(
        (Join-Path $PSScriptRoot '../tools/ReflexCore-Mcp.ps1'),[ref]$tokens,[ref]$errors)
    Check (!$errors.Count) 'MCP launcher parser errors'
    foreach($name in 'Open-ReflexMcpSources','Close-ReflexMcpSources','Get-ReflexMcpSourceSet','Get-ReflexMcpSourceState'){
        $defs=@($ast.FindAll({param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -ceq $name},$true))
        Check ($defs.Count -eq 1) "Missing or ambiguous source helper $name"
        . ([scriptblock]::Create($defs[0].Extent.Text))
    }
    $sourceDirectory=Split-Path $mcpSource -Parent
    $names=@('ReflexCore-Queue.cs','ReflexCore-Mcp.cs','ReflexCore-McpLab.cs','ReflexCore-OracleObservationProtocol.cs')
    $startupHash=(Get-FileHash -LiteralPath $mcpSource).Hash.ToLowerInvariant()
    $identity=($names | ForEach-Object {"${_}:$((Get-FileHash -LiteralPath (Join-Path $sourceDirectory $_)).Hash.ToLowerInvariant())"}) -join "`n"
    $expected=Get-DevHash $identity
    $pin=Open-ReflexMcpSources $sourceDirectory
    try{
        Check ($pin.paths.Count -eq $names.Count -and $pin.streams.Count -eq $names.Count -and $pin.hashes.Count -eq $names.Count) 'Incomplete source snapshot'
        Check ($pin.source_set -ceq $expected -and $pin.hashes['ReflexCore-Mcp.cs'] -ceq $startupHash) 'Incorrect source-set digest'
        # Windows FileShare.Read must deny a concurrent writer until Add-Type
        # has compiled. Report the actual portable .NET observation separately.
        # No bytes are actually written by this test.
        $denied=$false;$writer=$null
        try{$writer=[IO.File]::Open($mcpSource,[IO.FileMode]::Open,[IO.FileAccess]::Write,[IO.FileShare]::ReadWrite)}
        catch [IO.IOException]{$denied=$true}
        finally{if($writer){$writer.Dispose()}}
        if($env:OS -ceq 'Windows_NT'){Check $denied 'Windows pin permitted write access during compilation'}
        else{"Portable FileShare.Read writer denied=$denied (Windows semantics require native test)."}
        $loaded=@(Add-Type -Path $pin.paths -PassThru | Where-Object Name -ceq 'LoadedMcp')
        Check ($loaded.Count -eq 1 -and $loaded[0].GetMethod('Revision').Invoke($null,@()) -ceq 'old') 'Pinned inert compilation returned wrong code'
        Check ((Get-ReflexMcpSourceSet $sourceDirectory) -ceq $expected) 'Pinned compile path identity changed'
    }finally{Close-ReflexMcpSources $pin}
    Check ((Get-ReflexMcpSourceState $sourceDirectory $expected) -ceq 'matching_loaded_source') 'Initial loaded source set did not match'
    Put $mcpSource ($oldCode.Replace('"old"','"new"'))
    Expect-StaleSource $sourceDirectory $expected 'MCP source edit silently matched loaded bytes'
    $preflight=Get-DevPreflight -Target $target -Launcher $launcher -Runtime $launcher -LoadedMcpImplementation $startupHash
    Check ($preflight.mcp_implementation -ceq $startupHash -and $preflight.mcp_implementation -cne (Get-FileHash -LiteralPath $mcpSource).Hash.ToLowerInvariant()) 'Preflight relabelled old code with disk hash'
    Check ($loaded[0].GetMethod('Revision').Invoke($null,@()) -ceq 'old') 'Loaded source test changed old assembly'
    Check ($preflight.plugin_state -ceq $ok -and $preflight.plugin_version -ceq $version) 'Preflight lost exact disk-cache result'
    # Run the real launcher preflight branch and packet-trimming loop as AST
    # snippets with owned variables, without constructing its live reader/server.
    $preflightBranches=@($ast.FindAll({param($n)
        $n -is [System.Management.Automation.Language.IfStatementAst] -and
        $n.Clauses[0].Item1.Extent.Text -ceq '$request[''preflight''] -ceq ''yes''' -and
        $n.Extent.Text.Contains('Get-DevPreflight -Target')
    },$true))
    Check ($preflightBranches.Count -eq 1) 'Ambiguous preflight branch'
    $request=@{preflight='yes'}
    $root=$launcher;$RuntimeRoot=$launcher;$mcpSourceDirectory=$sourceDirectory
    $mcpLoadedImplementation=$startupHash;$mcpLoadedSourceSet=$expected;$scopeInfo=@{}
    . ([scriptblock]::Create($preflightBranches[0].Extent.Text))
    Check ($scopeInfo.preflight.mcp_implementation -ceq $startupHash -and
        $scopeInfo.preflight.mcp_source_set -ceq $expected -and
        $scopeInfo.preflight.mcp_source_state -ceq 'stale_or_unavailable' -and
        $scopeInfo.mcp_source_state -ceq 'stale_or_unavailable') 'Live reader preflight fields disagreed with captured source'
    $trimLoops=@($ast.FindAll({param($n)
        $n -is [System.Management.Automation.Language.ForEachStatementAst] -and
        $n.Variable.VariablePath.UserPath -ceq 'optional' -and
        $n.Extent.Text.Contains('$packet.binding.Remove(''preflight'')')
    },$true))
    Check ($trimLoops.Count -eq 1) 'Ambiguous packet budget trimming loop'
    $scopeInfo.preflight['oversized_fixture']='x'*5000
    $packet=[pscustomobject]@{binding=$scopeInfo}
    $serialized=$packet|ConvertTo-Json -Depth 12 -Compress
    . ([scriptblock]::Create($trimLoops[0].Extent.Text))
    Check (!$packet.binding.ContainsKey('preflight') -and $packet.binding.mcp_source_state -ceq 'stale_or_unavailable' -and
        $packet.details_omitted -ccontains 'preflight' -and [Text.Encoding]::UTF8.GetByteCount($serialized) -le 3990) 'Trimming omitted compact freshness evidence'
    [IO.File]::Delete($mcpSource)
    $preflight=Get-DevPreflight -Target $target -Launcher $launcher -Runtime $launcher -LoadedMcpImplementation $startupHash
    Check ($preflight.mcp_implementation -ceq $startupHash) 'Missing source erased loaded implementation'
    Expect-StaleSource $sourceDirectory $expected 'Missing MCP source silently matched'
    Put $mcpSource $oldCode
    $preflight=Get-DevPreflight -Target $target -Launcher $launcher -Runtime $launcher -LoadedMcpImplementation 'invalid'
    Check ($null -eq $preflight.mcp_implementation) 'Invalid loaded identity was replaced with disk hash'
    $queueCode=[IO.File]::ReadAllText($queueSource)
    Put $queueSource ($queueCode+' // changed dependency')
    Expect-StaleSource $sourceDirectory $expected 'Queue dependency changed while MCP bytes unchanged'
    Put $queueSource $queueCode
    $codec=[IO.File]::ReadAllText($observationSource)
    Put $observationSource ($codec+' // changed dependency')
    Expect-StaleSource $sourceDirectory $expected 'Observation codec changed while MCP bytes unchanged'
    Put $observationSource $codec
    $labCode=[IO.File]::ReadAllText($labSource)
    Put $labSource ($labCode+' // changed dependency')
    Expect-StaleSource $sourceDirectory $expected 'Lab dependency changed while MCP bytes unchanged'
    Put $labSource $labCode
    [IO.File]::Delete($labSource)
    Expect-StaleSource $sourceDirectory $expected 'Missing dependency silently matched'
    $failed=$false;$failedPin=$null
    try{$failedPin=Open-ReflexMcpSources $sourceDirectory}
    catch{$failed=$true}
    finally{if($failedPin){Close-ReflexMcpSources $failedPin}}
    Check $failed 'Missing dependency opened incomplete startup pin'
    # A failed open must release previously held source handles.
    Put $queueSource $queueCode
    Put $labSource $labCode
    Put $labSource ''
    Expect-StaleSource $sourceDirectory $expected 'Empty source accepted'
    Put $labSource ('x'*2097153)
    Expect-StaleSource $sourceDirectory $expected 'Oversized source accepted'
    [IO.File]::Delete($labSource)
    [void][IO.Directory]::CreateDirectory($labSource)
    Expect-StaleSource $sourceDirectory $expected 'Directory in place of source accepted'
    [IO.Directory]::Delete($labSource,$false)
    Put $labSource $labCode
    if($env:OS -cne 'Windows_NT'){
        # Portable symbolic file link creation needs no elevation. Native
        # Windows junction rejection is covered by the cache fixture above.
        $linkTarget=Join-Path $base 'owned-source-link-target.cs'
        Put $linkTarget $labCode
        [IO.File]::Delete($labSource)
        try{
            [void](New-Item -ItemType SymbolicLink -Path $labSource -Target $linkTarget -ErrorAction Stop)
            Expect-StaleSource $sourceDirectory $expected 'Linked source file was accepted'
        }finally{
            [IO.File]::Delete($labSource)
            Put $labSource $labCode
        }
    }
    Check ((Get-ReflexMcpSourceState $sourceDirectory $expected) -ceq 'matching_loaded_source') 'Restored exact loaded source set failed'
    "PASS: $checks exact disk-cache/source-provenance assertions. No live Codex, Studio or user files opened."
}finally{
    $env:CODEX_HOME=$oldCodex
    $actual=(Resolve-Path -LiteralPath $base).ProviderPath
    if($actual -cne $base -or [IO.File]::ReadAllText($marker) -cne $tag -or
       ((Get-Item -LiteralPath $base).Attributes -band [IO.FileAttributes]::ReparsePoint) -or
       @(Get-ChildItem -LiteralPath $base -Recurse -Force -Attributes ReparsePoint).Count){throw 'Review fixture identity before cleanup'}
    Remove-Item -LiteralPath $actual -Recurse -Force
}
