#Requires -Version 5.1
# Run in Windows PowerShell with a Windows Setup payload and the Codex CLI.
# WithSource additionally downloads the public repository. No sign-in or model use.
param([Parameter(Mandatory)][string]$Root,[Parameter(Mandatory)][string]$Scratch,[switch]$WithSource)
$ErrorActionPreference='Stop'
$Root=(Resolve-Path -LiteralPath $Root).ProviderPath
$Scratch=[IO.Path]::GetFullPath($Scratch)
if((Test-Path -LiteralPath $Scratch) -or $Scratch.StartsWith($Root+'\',[StringComparison]::OrdinalIgnoreCase)){
    throw 'Choose a new scratch folder outside the installation'
}
$null=Get-Command codex.exe -CommandType Application
$package=Join-Path $Scratch 'Installed copy'
$versions=@('VERSION.txt','SOURCE-REVISION.txt')
$inputs=$versions+@('target/release/reflexcore.exe','target/release/reflex-observer.exe',
    '.agents/plugins/marketplace.json','plugins/reflexcore','tools/Connect-ReflexCodex.ps1',
    'tools/Invoke-DevObserver.ps1','tools/ReflexCore-Mcp.ps1','tools/ReflexCore-DevGuard.ps1',
    'tools/ReflexCore-DevCi.ps1','tools/ReflexCore-Queue.cs','tools/ReflexCore-Mcp.cs',
    'tools/ReflexCore-McpLab.cs','tools/ReflexCore-OracleObservationProtocol.cs','tools/Measure-DevBuild.ps1')
$environment=@{}
foreach($key in 'CODEX_HOME','USERPROFILE','LOCALAPPDATA','REFLEXCORE_DEVELOPMENT_ROOT','REFLEXCORE_DEVELOPMENT_KEY','PSModuleAnalysisCachePath'){
    $environment[$key]=[Environment]::GetEnvironmentVariable($key)
}
$before=(Get-PSDrive -Name ([IO.Path]::GetPathRoot($Scratch)[0])).Free
"Scratch $Scratch. Free before $before bytes."
function Invoke-Check([string]$Action,[string]$Expected){
    $text=& powershell.exe -NoProfile -NonInteractive -File "$package/tools/Connect-ReflexCodex.ps1" -Action $Action -Json
    $code=$LASTEXITCODE
    $result=$text|ConvertFrom-Json
    if($result.status -cne $Expected -or ($code -eq 0) -ne $result.success){throw "$Action returned $($result.status)"}
    $result
}
$owned=New-Item -ItemType Directory -Path $Scratch -ErrorAction Stop
if($owned.FullName -ine $Scratch -or $owned.Attributes -band [IO.FileAttributes]::ReparsePoint){throw 'Unexpected scratch root'}
try {
    $env:PSModuleAnalysisCachePath=Join-Path $Scratch 'PowerShellModules'
    foreach($part in $inputs){
        $dest=Join-Path $package $part
        [void][IO.Directory]::CreateDirectory((Split-Path -Parent $dest))
        Copy-Item -LiteralPath (Join-Path $Root $part) -Destination $dest -Recurse
    }
    $env:USERPROFILE=[IO.Directory]::CreateDirectory((Join-Path $Scratch 'Fresh profile')).FullName
    $env:CODEX_HOME=[IO.Directory]::CreateDirectory((Join-Path $env:USERPROFILE '.codex')).FullName
    $env:LOCALAPPDATA=[IO.Directory]::CreateDirectory((Join-Path $env:USERPROFILE 'AppData\Local')).FullName
    $config=Join-Path $env:CODEX_HOME 'config.toml'
    $seed="[mcp_servers.other]"+[Environment]::NewLine+"command = 'other.exe'"
    [IO.File]::WriteAllText($config,$seed)
    $null=Invoke-Check Check missing
    $first=Invoke-Check Connect connected
    if([IO.File]::ReadAllText($first.backup) -cne $seed){throw 'Backup mismatch'}
    $saved=(Get-FileHash $config).Hash
    $null=Invoke-Check Connect ready
    if((Get-FileHash $config).Hash -cne $saved -or ![IO.File]::ReadAllText($config).Contains('[mcp_servers.other]')){
        throw 'Repeated connection changed the operator profile'
    }
    # This fixture has just one installed plugin. A scoped lookup must still see an explicit opt-out.
    $original=[IO.File]::ReadAllText($config)
    $off=[regex]::Replace($original,'(?m)^(enabled\s*=\s*)true(?=\s*$)','${1}false')
    if($off -ceq $original){throw 'Expected an enabled plugin in the isolated profile'}
    [IO.File]::WriteAllText($config,$off)
    $null=Invoke-Check Connect conflict
    if([IO.File]::ReadAllText($config) -cne $off){throw 'Setup enabled a disabled plugin'}
    [IO.File]::WriteAllText($config,$original)
    if($WithSource){
        $project=Invoke-Check Developer connected
        $entry=@((& codex.exe mcp list --json | Out-String | ConvertFrom-Json) | Where-Object name -eq 'reflexcore')
        if($entry.Count -ne 1){throw 'Expected one server'}
        $env:REFLEXCORE_DEVELOPMENT_ROOT=$entry[0].transport.env.REFLEXCORE_DEVELOPMENT_ROOT
        $env:REFLEXCORE_DEVELOPMENT_KEY=$entry[0].transport.env.REFLEXCORE_DEVELOPMENT_KEY
        $work=$project.workspace
        $revision=[IO.File]::ReadAllText("$package/SOURCE-REVISION.txt").Trim()
        if($work -ine $env:REFLEXCORE_DEVELOPMENT_ROOT -or (git -C $work rev-parse HEAD) -cne $revision){throw 'Wrong checkout'}
        $branch=git -C $work branch --show-current
        $settings=[IO.Directory]::CreateDirectory("$package/data/settings")
        [IO.File]::WriteAllText((Join-Path $settings.FullName 'mcp.enabled'),'on')
        $req=@(
            '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}'
            '{"jsonrpc":"2.0","method":"notifications/initialized"}'
            '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"get_connection_evidence","arguments":{}}}'
            foreach($cwd in $work,$Scratch){
                @{jsonrpc='2.0';id=3;method='tools/call';params=@{name='get_development_context';arguments=@{cwd=$cwd;branch=$branch;preflight='yes'}}}|ConvertTo-Json -Compress -Depth 6
            }
        )
        $messages=@($req|powershell.exe -NoProfile -File "$package/tools/ReflexCore-Mcp.ps1" -DeveloperTools|ForEach-Object {$_|ConvertFrom-Json})
        $live=$messages[1].result.structuredContent.packet
        $binding=$messages[2].result.structuredContent.packet.binding
        if($LASTEXITCODE -or $messages.Count -ne 4 -or $live.runtime_revision -cne $revision -or
           $live.runtime_composition -cne 'same_installation' -or !$live.developer_tools -or
           $binding.head -cne $revision -or !$messages[3].result.isError -or $binding.preflight.runtime_head -or
           $binding.preflight.plugin_state -cne 'matching_cache' -or
           $binding.preflight.mcp_source_state -cne 'matching_loaded_source'){
            throw 'Unexpected developer scope'
        }
    }
    $foreign=[IO.File]::ReadAllText($config).Replace('ReflexCore-Mcp.ps1','foreign.ps1')
    [IO.File]::WriteAllText($config,$foreign)
    $null=Invoke-Check Connect conflict
    if([IO.File]::ReadAllText($config) -cne $foreign){throw 'Changed a foreign server'}
    "PASS Codex CLI registration, repeat, rollback copy, disabled plugin and conflict. Developer test $WithSource."
    "Helper SHA-256 $((Get-FileHash -LiteralPath (Join-Path $package 'tools/Connect-ReflexCodex.ps1')).Hash)"
}finally{
    foreach($key in $environment.Keys){[Environment]::SetEnvironmentVariable($key,$environment[$key])}
    $end=Get-Item -LiteralPath $Scratch -Force
    if($end.FullName -ine $owned.FullName -or $end.Attributes -band [IO.FileAttributes]::ReparsePoint){throw 'Scratch root changed'}
    try {Remove-Item -LiteralPath $owned.FullName -Recurse -Force -ErrorAction Stop}
    catch {Write-Warning "Retained isolated test folder $Scratch. Remove it after closing the test process."}
    "Free after $((Get-PSDrive -Name ([IO.Path]::GetPathRoot($Scratch)[0])).Free) bytes."
}
