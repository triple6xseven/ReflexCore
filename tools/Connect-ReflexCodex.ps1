#Requires -Version 5.1
# Run only after an explicit request. No sign-in, project access or input grant.
param([ValidateSet('Check','Connect','Developer','Open')][string]$Action='Check',[switch]$Json)
$ErrorActionPreference='Stop'
if($Json){[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)}
$root=(Resolve-Path -LiteralPath (Split-Path $PSScriptRoot -Parent)).ProviderPath
. (Join-Path $PSScriptRoot 'ReflexCore-DevGuard.ps1')
$originalHome=$env:CODEX_HOME
$oldPrompt=$env:GIT_TERMINAL_PROMPT
$oldGcm=$env:GCM_INTERACTIVE
$profileRoot=if($originalHome){$originalHome}else{Join-Path ([Environment]::GetFolderPath('UserProfile')) '.codex'}
$failure='package'
$stage=$null
$lock=$null
$backup=$null
$workspace=$null
$previous=$null
$published=$null
$installed=$false
$ps=Join-Path ([Environment]::SystemDirectory) 'WindowsPowerShell\v1.0\powershell.exe'
$serverArgs=@('-NoLogo','-NoProfile','-ExecutionPolicy','Bypass','-File',(Join-Path $PSScriptRoot 'ReflexCore-Mcp.ps1'),'-DeveloperTools')
$marketplace='reflexcore-local'
$plugin='reflexcore@'+$marketplace
$origin='https://github.com/triple6xseven/ReflexCore.git'

function Invoke-CodexTool([string[]]$Arguments,[switch]$Read){
    # Native stderr can contain host configuration. Return only parsed data.
    $ErrorActionPreference='Continue'
    $raw=& $cli @Arguments 2>$null
    if($LASTEXITCODE){throw 'Codex CLI command failed'}
    if($Read){return (($raw -join [char]10) | ConvertFrom-Json -ErrorAction Stop)}
}
function Read-Connection {
    $markets=Invoke-CodexTool @('plugin','marketplace','list','--json') -Read
    # The unfiltered command also waits for unrelated remote catalogs, even on a local check.
    $extensions=Invoke-CodexTool @('plugin','list','--marketplace',$marketplace,'--json') -Read
    $servers=@(Invoke-CodexTool @('mcp','list','--json') -Read)
    if($null -eq $markets.marketplaces -or $null -eq $extensions.installed){throw 'Update the Codex CLI'}
    $market=@($markets.marketplaces|Where-Object { $_.name -eq $marketplace })
    $addon=@($extensions.installed|Where-Object { $_.pluginId -eq $plugin })
    $server=@($servers|Where-Object { $_.name -eq 'reflexcore' })
    $script:failure='conflict'
    if($market.Count -gt 1 -or $server.Count -gt 1 -or $addon.Count -gt 1 -or
       ($market.Count -and $market[0].root -ine $root) -or
       ($addon.Count -and (!$market.Count -or !$addon[0].enabled))){throw 'Keep existing plugin settings'}
    $dev=$null
    $t=$null
    if($server.Count){
        $t=$server[0].transport
        if(!$server[0].enabled -or $t.command -ine $ps -or $t.type -cne 'stdio' -or
           $t.cwd -or $t.env_vars -or ($t.args -join [char]0) -cne ($serverArgs -join [char]0)){
            throw 'Keep existing MCP registration'
        }
        if($t.env){
            $names=@($t.env.PSObject.Properties.Name)
            if($names.Count){
                $dev=$t.env.REFLEXCORE_DEVELOPMENT_ROOT
                if($names.Count -ne 2 -or !$dev -or $t.env.REFLEXCORE_DEVELOPMENT_KEY -cnotmatch '^[a-f0-9]{64}$'){
                    throw 'Keep custom environment'
                }
            }
        }
    }
    [pscustomobject]@{market=($market.Count -eq 1);active=($addon.Count -eq 1);server=($server.Count -eq 1);workspace=$dev;key=$t.env.REFLEXCORE_DEVELOPMENT_KEY}
}
function Get-HashOrEmpty([string]$Path) {
    if([IO.File]::Exists($Path)){return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash}
    if(Test-Path -LiteralPath $Path){throw 'Expected a settings file'}
    return ''
}
function New-Child([string]$Parent,[string]$Name){
    $path=Join-Path $Parent $Name
    if(!(Test-Path -LiteralPath $path)){[void][IO.Directory]::CreateDirectory($path)}
    Get-DevDirectory $path
}
function Confirm-Workspace([string]$Path,[string]$Key){
    $dir=Get-DevDirectory $Path
    $git=Get-DevDirectory (Get-DevGit $dir @('rev-parse','--absolute-git-dir'))
    if($dir -ine (Get-DevDirectory (Get-DevGit $dir @('rev-parse','--show-toplevel'))) -or
        $git -ine (Join-Path $dir '.git') -or
        (Get-DevGit $dir @('config','--get','remote.origin.url')) -cne $origin){throw 'Unexpected checkout'}
    if($Key -and (Get-DevHash $git) -cne $Key){throw 'Workspace identity changed'}
    $git
}
function Initialize-Workspace {
    $script:failure='git'
    $null=Get-Command git.exe -CommandType Application -ErrorAction Stop
    $source=New-Child (Get-DevDirectory $env:USERPROFILE) 'source'
    $short=$revision.Substring(0,10)
    $checkout=Join-Path $source "ReflexCore-$short"
    $branch="dev/desktop-$short"
    $script:failure='checkout'
    if(!(Test-Path -LiteralPath $checkout)){
        $env:GIT_TERMINAL_PROMPT='0'
        $env:GCM_INTERACTIVE='Never'
        & git.exe clone --no-checkout --quiet -c core.autocrlf=false -c core.longpaths=true -- $origin $checkout 2>$null
        if($LASTEXITCODE){throw 'Public repository unavailable'}
        $null=Confirm-Workspace $checkout $null
        & git.exe -C $checkout switch --quiet --no-track -c $branch $revision 2>$null
        if($LASTEXITCODE){throw 'Exact revision unavailable'}
    }
    $meta=Confirm-Workspace $checkout $null
    if((Get-DevGit $checkout @('rev-parse','HEAD')) -cne $revision -or
       (Get-DevGit $checkout @('branch','--show-current')) -cne $branch -or
       (Get-DevGit $checkout @('status','--porcelain'))){throw 'Keep existing work'}
    $script:failure='observer'
    $pin=Join-Path $meta 'reflex-observer\active-v2'
    $binary=Join-Path $root 'target\release\reflex-observer.exe'
    $hash=(Get-FileHash -LiteralPath $binary).Hash
    if(!(Test-Path -LiteralPath $pin)){
        & (Join-Path $PSScriptRoot 'Invoke-DevObserver.ps1') -Action Install -Packaged -Worktree $checkout
    }
    if([IO.File]::ReadAllText($pin) -cne $hash -or
       (& (Join-Path $PSScriptRoot 'Invoke-DevObserver.ps1') -Worktree $checkout -RequireGuard -ObserverArgs @('protocol')) -cne 'reflex.observer.2'){
        throw 'Observer does not match the release'
    }
    [pscustomobject]@{root=$checkout;key=(Get-DevHash $meta)}
}
function Install-Connection {
    $script:failure='profile'
    $config=Join-Path $profileRoot 'config.toml'
    if($Action -in 'Connect','Developer'){
        $script:lock=[IO.File]::Open((Join-Path $profileRoot 'reflexcore-connect.lock'),'OpenOrCreate','ReadWrite','None')
    }
    if((Test-Path -LiteralPath $config) -and ((Get-Item -LiteralPath $config -Force).Attributes -band [IO.FileAttributes]::ReparsePoint)){
        throw 'Redirected config'
    }
    $script:previous=Get-HashOrEmpty $config
    $script:failure='cli'
    $state=Read-Connection
    $cache=Get-DevPluginCacheState $root $profileRoot
    if(!$cache.version){throw 'Missing source plugin'}
    $script:workspace=$state.workspace
    if($workspace){
        $script:failure='checkout'
        $null=Confirm-Workspace $workspace $state.key
    }
    $ready=$state.market -and $state.active -and $state.server -and $cache.state -ceq 'matching_cache'
    if($Action -eq 'Open'){
        $script:failure='open'
        if(!$ready -or !$workspace){throw 'Developer checkout required'}
        Invoke-CodexTool @('app',$workspace)
        return 'opened'
    }
    if($ready -and ($Action -ne 'Developer' -or $workspace)){return 'ready'}
    $script:failure='missing'
    if($Action -eq 'Check'){throw 'Not yet connected'}
    $envArgs=@()
    if($Action -eq 'Developer' -and !$workspace){
        $dev=Initialize-Workspace
        $script:workspace=$dev.root
        $envArgs=@('--env',"REFLEXCORE_DEVELOPMENT_ROOT=$workspace",'--env',"REFLEXCORE_DEVELOPMENT_KEY=$($dev.key)")
    }

    # Let the Codex CLI make all edits in isolation. Keep unrelated registrations.
    $script:failure='profile'
    $script:stage=New-Child $profileRoot ('.reflexcore-'+[guid]::NewGuid().ToString('N'))
    $next=Join-Path $stage 'config.toml'
    if($previous){[IO.File]::Copy($config,$next,$false)}
    $env:CODEX_HOME=$stage
    $script:failure='cli'
    if(!$state.market){Invoke-CodexTool @('plugin','marketplace','add',$root)}
    Invoke-CodexTool @('plugin','add',$plugin)
    if(!$state.server -or $envArgs.Count){
        Invoke-CodexTool (@('mcp','add','reflexcore')+$envArgs+@('--',$ps)+$serverArgs)
    }
    $check=Read-Connection
    $script:failure='validation'
    if(!$check.server -or !$check.active -or !$check.market -or $check.workspace -ine $workspace -or
       (Get-DevPluginCacheState $root $stage).state -cne 'matching_cache'){
        throw 'Incomplete staging'
    }
    if($workspace){$null=Confirm-Workspace $check.workspace $check.key}
    $fresh=Get-HashOrEmpty $next
    if(!$fresh -or (Get-HashOrEmpty $config) -cne $previous){throw 'Settings changed during setup'}
    $env:CODEX_HOME=$profileRoot
    $script:failure='conflict'
    $destination=$profileRoot
    $from=$stage
    foreach($part in 'plugins','cache',$marketplace,'reflexcore'){
        $destination=New-Child $destination $part
        $from=Join-Path $from $part
    }
    $target=Join-Path $destination $cache.version
    if(!(Test-Path -LiteralPath $target)){
        [IO.Directory]::Move((Join-Path $from $cache.version),$target)
    }
    if((Get-DevPluginCacheState $root $profileRoot).state -cne 'matching_cache'){throw 'Keep custom skills'}
    $script:failure='profile'
    if((Get-HashOrEmpty $config) -cne $previous){throw 'Settings changed before publication'}
    if($previous){
        $restore=Join-Path $profileRoot ('config.before-reflexcore-'+[guid]::NewGuid().ToString('N')+'.toml')
        [IO.File]::Replace($next,$config,$restore)
        $script:backup=$restore
    }else{[IO.File]::Move($next,$config)}
    $script:published=$fresh
    $script:failure='validation'
    if($backup -and (Get-HashOrEmpty $backup) -cne $previous){throw 'Settings changed at publication'}
    $live=Read-Connection
    if(!$live.market -or !$live.active -or !$live.server -or $live.workspace -ine $workspace -or
       (Get-HashOrEmpty $config) -cne $fresh){throw 'Registration changed'}
    $script:installed=$true
    return 'connected'
}

try {
    $root=Get-DevDirectory $root
    $revision=[IO.File]::ReadAllText((Join-Path $root 'SOURCE-REVISION.txt')).Trim()
    $version=[IO.File]::ReadAllText((Join-Path $root 'VERSION.txt')).Trim()
    if($revision -cnotmatch '^[0-9a-f]{40}$' -or $version -cnotmatch '^\d+\.\d+\.\d+-(alpha|beta)\.\d+-windows\.[1-9]\d*$' -or
       !(Test-Path -LiteralPath (Join-Path $root 'target\release\reflexcore.exe') -PathType Leaf)){throw 'Use Windows Setup'}
    $failure='cli'
    $cli=(Get-Command codex.exe -CommandType Application -ErrorAction SilentlyContinue|Select-Object -First 1).Source
    if(!$cli){
        $app=Get-AppxPackage -Name 'OpenAI.Codex'|Select-Object -First 1
        $cli=Join-Path $app.InstallLocation 'app\resources\codex.exe'
        if(!(Test-Path -LiteralPath $cli -PathType Leaf)){throw 'Install Codex'}
    }
    $failure='profile'
    $profileRoot=Get-DevDirectory $profileRoot
    $env:CODEX_HOME=$profileRoot
    $status=Install-Connection
    $ok=$true
}catch{
    $ok=$false
    $status=$failure
    if($published -and !$installed){
        $status='restore'
        try{
            $config=Join-Path $profileRoot 'config.toml'
            if((Get-HashOrEmpty $config) -ceq $published){
                if($backup){[IO.File]::Replace($backup,$config,(Join-Path $stage 'failed.toml'));$backup=$null}
                else{[IO.File]::Move($config,(Join-Path $stage 'failed.toml'))}
                $status='validation'
            }
        }catch{}
    }
}finally{
    $env:CODEX_HOME=$originalHome
    $env:GIT_TERMINAL_PROMPT=$oldPrompt
    $env:GCM_INTERACTIVE=$oldGcm
    if($stage -and (Split-Path $stage -Parent) -ieq $profileRoot -and (Split-Path $stage -Leaf) -cmatch '^\.reflexcore-[a-f0-9]{32}$'){
        try{
            if((Get-DevDirectory $stage) -ieq $stage){Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction Stop}
        }catch{$status='cleanup';$ok=$false}
    }
    if($lock){$lock.Dispose()}
}
$result=[ordered]@{success=$ok;status=$status;workspace=$workspace;backup=$backup}
if($Json){$result | ConvertTo-Json -Compress}else{[pscustomobject]$result}
if(!$ok){exit 1}
