# Windows PowerShell 5.1. Loaded by the owned Studio lobby worker.
function Get-Cs16OwnerMatchPath([string]$Session) {
    $parent=[IO.Path]::GetFullPath((Join-Path $env:LOCALAPPDATA 'ReflexCore/runtime/cs16-lobby'))
    $sessionPath=[IO.Path]::GetFullPath($Session)
    Assert-LobbyClientPath $sessionPath
    if((Split-Path $sessionPath -Parent) -ine $parent -or
       (Split-Path $sessionPath -Leaf) -cnotmatch '^[a-f0-9]{32}$' -or
       ![IO.Directory]::Exists($sessionPath)){
        throw 'Invalid Studio owner-match session.'
    }
    $server=Join-Path $parent 'owner-match-profile-v1/server'
    Assert-LobbyClientPath $server
    $server
}

function Assert-Cs16OwnerMatchStopped([string]$Directory) {
    $image=Join-Path $Directory 'hlds.exe'
    foreach($process in @(Get-Process hlds -ErrorAction SilentlyContinue)){
        try {
            if(!$process.HasExited -and (!$process.Path -or $process.Path -ieq $image)){
                throw 'The private Reflex server is still running.'
            }
        }finally{$process.Dispose()}
    }
}

function Write-Cs16OwnerMatchFile([string]$Path,[string]$Text) {
    Assert-LobbyClientPath $Path
    $stream=[IO.File]::Open($Path,'CreateNew','Write','None')
    try{
        $bytes=[Text.UTF8Encoding]::new($false).GetBytes($Text)
        $stream.Write($bytes,0,$bytes.Length)
    }finally{$stream.Dispose()}
}

function Get-Cs16OwnerMatchSha256([byte[]]$Bytes) {
    $sha=[Security.Cryptography.SHA256]::Create()
    try { [BitConverter]::ToString($sha.ComputeHash($Bytes)).Replace('-','') }
    finally { $sha.Dispose() }
}

function Read-Cs16OwnerMatchOwnership([string]$Path,[string]$OwnershipSha,[string]$ManifestSha) {
    Assert-LobbyClientPath $Path
    $stream=[IO.File]::OpenRead($Path)
    try {
        if($stream.Length -gt 4194304){throw 'Invalid CS 1.6 integration ownership receipt.'}
        if((Get-FileHash -InputStream $stream).Hash -ine $OwnershipSha){
            throw 'Integration file changed: ownership.json. Open Setup to review repair.'
        }
        $stream.Position=0
        $reader=[IO.StreamReader]::new($stream,[Text.UTF8Encoding]::new($false,$true))
        try { $inventory=$reader.ReadToEnd() | ConvertFrom-Json -ErrorAction Stop }
        finally { $reader.Dispose() }
    }finally{$stream.Dispose()}
    [string[]]$names=@($inventory.PSObject.Properties | Select-Object -ExpandProperty Name)
    if($inventory -isnot [pscustomobject] -or $names -cnotcontains 'integration.json' -or
       $inventory.'integration.json' -isnot [string] -or $ManifestSha -cnotmatch '^[A-Fa-f0-9]{64}$' -or
       $inventory.'integration.json' -ine $ManifestSha){
        throw 'The ownership receipt does not identify the selected integration manifest.'
    }
    # Integration Setup can regenerate the manifest when the Studio revision changes.
    # All other receipt entries remain part of the private match source identity.
    [Array]::Sort($names,[StringComparer]::Ordinal)
    $entries=[ordered]@{}
    foreach($name in $names){
        if($name -ceq 'integration.json'){continue}
        $digest=$inventory.PSObject.Properties[$name].Value
        if($name -ieq 'integration.json' -or $digest -isnot [string] -or $digest -cnotmatch '^[A-Fa-f0-9]{64}$'){
            throw 'Invalid asset entry in the CS 1.6 integration ownership receipt.'
        }
        $entries.Add($name,$digest.ToUpperInvariant())
    }
    if(!$entries.Count){throw 'The CS 1.6 integration ownership receipt has no assets.'}
    $source=Get-Cs16OwnerMatchSha256 ([Text.Encoding]::UTF8.GetBytes(($entries | ConvertTo-Json -Compress)))
    [pscustomobject]@{Inventory=$inventory;SourceSha=$source}
}

function Get-Cs16OwnerMatchRecipes([string]$ScriptSha,$Pin) {
    # Only the reviewed script may reuse earlier, byte-equivalent asset layouts.
    if(!$Pin -or $ScriptSha -ine $Pin.script_sha256 -or $Pin.asset_recipe_sha256 -cnotmatch '^[A-Fa-f0-9]{64}$'){
        return $ScriptSha
    }
    $Pin.asset_recipe_sha256
    if($Pin.previous_recipe_sha256 -cmatch '^[A-Fa-f0-9]{64}$'){$Pin.previous_recipe_sha256}
}

function Test-Cs16OwnerMatchSeal($Seal,[string]$OwnershipSha,[string]$SourceSha,[string]$Package,[string[]]$Recipe,[string]$Assets) {
    if($Seal.schema -isnot [string] -or $Seal.integration -isnot [string] -or
       $Seal.package -isnot [string] -or $Seal.recipe -isnot [string] -or $Seal.assets -isnot [string] -or
       $Seal.package -ine $Package -or $Recipe -inotcontains $Seal.recipe -or $Seal.assets -ine $Assets){return $false}
    if($Seal.schema -ceq 'reflexcore.cs16.owner-match-profile.v1'){return $Seal.integration -ieq $OwnershipSha}
    $Seal.schema -ceq 'reflexcore.cs16.owner-match-profile.v2' -and
        $Seal.integration -cmatch '^[A-Fa-f0-9]{64}$' -and $Seal.source -is [string] -and $Seal.source -ceq $SourceSha
}

function Assert-Cs16OwnerMatchGeneratedFile([string]$Path,[string]$Text) {
    $expected=Get-Cs16OwnerMatchSha256 ([Text.UTF8Encoding]::new($false).GetBytes($Text))
    Assert-Cs16IntegrationHash $Path $expected
}

function Test-Cs16OwnerMatchAsset([string]$Relative) {
    # Only stock server assets and the pinned loaders are used in this profile.
    # Valve's sealed bootstrap executes command-line + commands via stuffcmds.
    if($Relative -ceq 'valve/valve.rc'){return $true}
    if($Relative -match '(^|/)(logs|downloads?|save)(/|$)' -or
       $Relative -match '(?i)\.(cfg|log|sav|dem|rc|bat|cmd|ps1|lnk|url)$'){
        return $false
    }
    if($Relative -notlike 'cstrike/addons/*'){return $true}
    if($Relative -cin 'cstrike/addons/amxmodx/configs/core.ini','cstrike/addons/amxmodx/configs/modules.ini',
                      'cstrike/addons/metamod/dlls/metamod.dll'){return $true}
    if($Relative -like 'cstrike/addons/amxmodx/plugins/*'){return $false}
    $Relative -match '^cstrike/addons/amxmodx/(dlls|modules|data)/'
}

function New-Cs16OwnerMatchConfig([string]$SessionId,[Alias('PerTeam')][int]$TCount,[int]$CTCount=$TCount) {
    if($SessionId -cnotmatch '^[a-f0-9]{32}$' -or $TCount -notin 1,2 -or $CTCount -notin 1,2){
        throw 'Invalid Reflex match preset.'
    }
    'hostname "ReflexCore | Private match"'
    'sv_lan 1'
    'mp_autoteambalance 0'
    'mp_limitteams 0'
    'allow_spectators 1'
    'log on'
    'meta list'
    'amxx plugins'
    "echo REFLEX_OWNER_CONFIG_$SessionId"
}

function New-Cs16OwnerMatchRosterCommand([string]$SessionId,[Alias('PerTeam')][int]$TCount,[int]$CTCount=$TCount) {
    if($SessionId -cnotmatch '^[a-f0-9]{32}$' -or $TCount -notin 1,2 -or $CTCount -notin 1,2){
        throw 'Invalid Reflex match preset.'
    }
    "echo REFLEX_OWNER_ADMISSION_$SessionId"
    'rc_reflex_owner_bots enable'
    for($i=0;$i -lt [Math]::Max($TCount,$CTCount);$i++){
        if($i -lt $TCount){'rc_reflex_owner_bots add_t'}
        if($i -lt $CTCount){'rc_reflex_owner_bots add_ct'}
    }
    'sv_restart 1'
    "echo REFLEX_OWNER_RESTART_$SessionId"
}

function New-Cs16OwnerMatchStatusCommand([string]$SessionId) {
    if($SessionId -cnotmatch '^[a-f0-9]{32}$'){throw 'Invalid Reflex match session.'}
    "echo REFLEX_OWNER_ROSTER_$SessionId"
    'rc_reflex_owner_bots status'
    "echo REFLEX_OWNER_STATUS_$SessionId"
}

function Read-Cs16OwnerMatchProgress([string]$Recent,[string]$SessionId,[Alias('PerTeam')][int]$TCount,[string]$Map='de_dust2',[int]$CTCount=$TCount) {
    $result=[pscustomobject]@{engine_ready=$false;round_ready=$false;roster=$null}
    if($SessionId -cnotmatch '^[a-f0-9]{32}$' -or $TCount -notin 1,2 -or $CTCount -notin 1,2 -or $Map -cnotin 'de_dust2','de_reflex_dust2'){return $result}
    $config=[regex]::Matches($Recent,"(?m)^REFLEX_OWNER_CONFIG_$SessionId[ \t]*\r?$")
    if($config.Count -ne 1){return $result}
    $boot=$Recent.Substring(0,$config[0].Index)
    if($Recent -notmatch '(?im)^\s*\[\s*\d+\]\s+\d+\s+ReflexCore Owner Bots\s+[^\r\n]+\s+running\s*$' -or
       $Recent -match '(?im)^\s*\[\s*\d+\]\s+\d+\s+ReflexCore Local Lobby\s+' -or
       $boot -notmatch "(?im)-{4,} Mapchange to $Map -{4,}"){
        return $result
    }
    $afterConfig=$Recent.Substring($config[0].Index+$config[0].Length)
    if($afterConfig -notmatch '(?im)^\s*VAC secure mode disabled\.'){return $result}
    $result.engine_ready=$true
    $admission=[regex]::Matches($afterConfig,"(?ms)^REFLEX_OWNER_ADMISSION_$SessionId[ \t]*\r?\n(.*?)^REFLEX_OWNER_RESTART_$SessionId[ \t]*\r?\n")
    if($admission.Count -ne 1){return $result}
    $admitted=[regex]::Matches($admission[0].Groups[1].Value,
        '(?m)^\[ReflexCore\] The server admitted the owned Reflex bot\.[ \t]*\r?$')
    if($admitted.Count -ne ($TCount+$CTCount)){return $result}
    $afterRestart=$afterConfig.Substring($admission[0].Index+$admission[0].Length)
    $status=[regex]::Matches($afterRestart,"(?ms)^REFLEX_OWNER_ROSTER_$SessionId[ \t]*\r?\n(.*?)^REFLEX_OWNER_STATUS_$SessionId[ \t]*\r?\n")
    $roundTrace=if($status.Count){$afterRestart.Substring(0,$status[0].Index)}else{$afterRestart}
    if($roundTrace -notmatch '(?m)^L [^\r\n]*: World triggered "Round_Start"'){return $result}
    $result.round_ready=$true
    if($status.Count -ne 1){return $result}

    $body=$status[0].Groups[1].Value
    $pattern='(?m)^Reflex roster slot=([1-8]) userid=([1-9]\d{0,7}) life=([1-9]\d{0,7}) team=([12])\r?$'
    $lines=[regex]::Matches($body,$pattern)
    if($lines.Count -ne ($TCount+$CTCount) -or
       [regex]::Matches($body,'(?m)^Reflex roster ').Count -ne $lines.Count){return $result}
    $roster=@(foreach($row in $lines){
        [pscustomobject]@{
            slot=[int]$row.Groups[1].Value; userid=[int]$row.Groups[2].Value
            life=[int]$row.Groups[3].Value; team=[int]$row.Groups[4].Value
        }
    })
    if(@($roster | Group-Object slot | Where-Object Count -ne 1).Count -or
       @($roster | Group-Object userid | Where-Object Count -ne 1).Count -or
       @($roster | Where-Object team -eq 1).Count -ne $TCount -or
       @($roster | Where-Object team -eq 2).Count -ne $CTCount){
        return $result
    }
    $result.roster=$roster
    $result
}

function Get-Cs16OwnerMatchInventory($Seal) {
    $expected=[Collections.Generic.Dictionary[string,string]]::new([StringComparer]::OrdinalIgnoreCase)
    foreach($file in $Seal.files.PSObject.Properties){
        if($file.Value -isnot [string] -or $file.Value -cnotmatch '^[A-F0-9]{64}$'){
            throw 'The prepared match inventory is invalid.'
        }
        $expected.Add($file.Name,$file.Value)
    }
    if(!$expected.ContainsKey('hlds.exe')){throw 'The prepared match has no server receipt.'}
    return $expected
}

function Initialize-Cs16OwnerMatch([string]$StudioRoot,[string]$Session,[Alias('PerTeam')][int]$TCount,[int]$CTCount=$TCount) {
    $sessionId=Split-Path $Session -Leaf
    $commands=New-Cs16OwnerMatchConfig $sessionId $TCount $CTCount
    $destination=Get-Cs16OwnerMatchPath $Session
    if(Test-InlineLobbyCancelled){throw 'Match startup cancelled.'}
    $profile=Get-Cs16IntegrationProfile $StudioRoot
    if(!$profile){throw 'Install CS 1.6 Integration before starting a Reflex match.'}
    $source=Join-Path $profile.Slot 'server'
    $ownership=Join-Path $profile.Slot 'ownership.json'
    $receipt=Read-Cs16OwnerMatchOwnership $ownership $profile.Record.ownership_sha256 $profile.Record.manifest_sha256
    $upstream=Read-Cs16IntegrationJson (Join-Path $StudioRoot 'packaging/cs16/upstream.json')
    $pins=$upstream.owner_bots
    $mapSha=$upstream.valve.'cstrike/maps/de_dust2.bsp'
    $clientMap=$null
    if($profile.Settings.client_exe){
        try{$clientMap=Get-Cs16IntegrationClientMap $profile.Settings.client_exe $mapSha}catch{}
    }
    $privateAlias=$clientMap -ceq 'de_reflex_dust2'
    $map=if($privateAlias){'de_reflex_dust2'}else{'de_dust2'}
    $qualified=if($privateAlias){$pins.private_alias_package}else{$pins.four_actor_package}
    if($qualified.source -cnotmatch '^[a-f0-9]{40}$' -or $qualified.module_sha256 -cnotmatch '^[a-f0-9]{64}$' -or
       @($pins.route_sha256).Count -ne 4){throw 'The pinned Reflex package for this private map is unavailable.'}
    $packageName=if($privateAlias){'CS16 Private Match Alias'}else{'CS16 Owner Bots (2v2)'}
    $package=Join-Path $env:LOCALAPPDATA "ReflexCore/packages/$packageName"
    $module=Join-Path $package 'reflexcore_owner_bots.amxx'
    Assert-Cs16IntegrationHash $module $qualified.module_sha256
    for($i=0;$i -lt 4;$i++){Assert-Cs16IntegrationHash (Join-Path $package "route$i.txt") $pins.route_sha256[$i]}
    $plan=(& (Join-Path $StudioRoot 'tools/Get-CS16ServerPlan.ps1') -ServerFolder $source) | ConvertFrom-Json
    if($plan.state -cne 'pinned-files-verified'){throw 'This practice slot lacks the qualified stock Windows HLDS files.'}
    Assert-Cs16IntegrationHash (Get-Cs16IntegrationChild $source "cstrike/maps/$map.bsp") $mapSha

    # Copy only installed assets with sealed bytes. Never reuse runtime cfg, logs,
    # client files or add-ons registered for the ordinary practice server.
    $paths=[Collections.Generic.List[string]]::new()
    $digests=[Collections.Generic.List[string]]::new()
    foreach($property in $receipt.Inventory.PSObject.Properties){
        if($property.Name -clike 'server/*'){
            $relative=$property.Name.Substring('server/'.Length)
            if(Test-Cs16OwnerMatchAsset $relative){
                $paths.Add($relative)
                $digests.Add($property.Value)
            }
        }
    }
    if(!$paths.Contains('valve/valve.rc')){
        throw 'The verified Valve command-line bootstrap is missing from this integration.'
    }
    if(!('ReflexCore.CS16.OwnerMatchAssets' -as [type])){
        Add-Type -LiteralPath (Join-Path $StudioRoot 'tools/CS16OwnerMatchAssets.cs')
    }
    $cancel=[Func[bool]]{[bool](Test-InlineLobbyCancelled)}
    $relativePaths=$paths.ToArray()
    $parent=Split-Path $destination -Parent
    $sealPath=Join-Path $parent 'sealed.json'
    $lease=Join-Path $parent 'session.txt'
    $existing=[IO.Directory]::Exists($destination)
    Assert-Cs16OwnerMatchStopped $destination
    if([IO.File]::Exists($lease)){
        throw 'A prior Reflex match still owns the prepared profile. Check its Stop result before retrying.'
    }
    if($existing -ne [IO.File]::Exists($sealPath)){
        throw 'The private Reflex match profile is incomplete. Keep it stopped for recovery.'
    }
    Assert-LobbyClientPath $parent
    [void][IO.Directory]::CreateDirectory($parent)
    $script:ownerMatchSealHash=$null
    Write-Cs16OwnerMatchFile $lease $sessionId
    $directoryCreated=$false
    $sealed=$existing
    $reuseRejected=$false
    $success=$false
    try {
        $scriptSha=(Get-FileHash -LiteralPath (Join-Path $StudioRoot 'tools/ReflexCore-CS16OwnerMatch.ps1')).Hash
        $recipes=@(Get-Cs16OwnerMatchRecipes $scriptSha $pins.private_match_recipe)
        $assetReader=(Get-FileHash -LiteralPath (Join-Path $StudioRoot 'tools/CS16OwnerMatchAssets.cs')).Hash
        $game=Join-Path $destination 'cstrike'
        $utf8=[Text.UTF8Encoding]::new($false)
        $newline=[Environment]::NewLine
        $stockLiblist=Get-Cs16IntegrationChild $source 'cstrike/liblist.gam'
        Assert-Cs16IntegrationHash $stockLiblist $upstream.valve.'cstrike/liblist.gam'
        $liblistText=[IO.File]::ReadAllText($stockLiblist)
        $dll='(?im)^[ \t]*gamedll[ \t]+"dlls[\\/]mp\.dll"[ \t]*\r?$'
        if([regex]::Matches($liblistText,$dll).Count -ne 1){throw 'The stock match GameDLL entry could not be verified.'}
        $ownedLiblist=[regex]::Replace($liblistText,$dll,'gamedll "addons\metamod\dlls\metamod.dll"')
        $meta="win32 addons/amxmodx/dlls/amxmodx_mm.dll"+$newline
        $plugins="; Studio owner match uses a separate owner registration."+$newline
        if($existing){
            $reuseRejected=$true
            Assert-LobbyClientPath $sealPath
            $script:ownerMatchSealHash=(Get-FileHash -LiteralPath $sealPath).Hash
            $seal=Read-Cs16IntegrationJson $sealPath 4194304
            if(!(Test-Cs16OwnerMatchSeal $seal $profile.Record.ownership_sha256 $receipt.SourceSha $qualified.module_sha256 $recipes $assetReader)){
                throw 'The prepared match does not match the current integration or package. Keep it stopped for recovery.'
            }
            $expected=Get-Cs16OwnerMatchInventory $seal
            $generated=@('cstrike/addons/metamod/plugins.ini','cstrike/addons/amxmodx/configs/plugins.ini',
                'cstrike/addons/amxmodx/configs/plugins-reflexcore-owner.ini',
                'cstrike/addons/amxmodx/plugins/reflexcore_owner_bots.amxx',
                '.reflexcore-owner-bots/install.json','.reflexcore-owner-bots/owner.amxx','.reflexcore-owner-bots/registration.ini')
            foreach($i in 0..3){$generated+=@("cstrike/addons/reflex-lobby/route$i.txt",".reflexcore-owner-bots/route$i.txt")}
            if($expected.Count -ne $paths.Count+$generated.Count -or @($generated|Where-Object {!$expected.ContainsKey($_)}).Count){
                throw 'The prepared match inventory is invalid.'
            }
            for($i=0;$i -lt $paths.Count;$i++){
                if($paths[$i] -ceq 'cstrike/liblist.gam'){continue}
                if(!$expected.ContainsKey($paths[$i]) -or $expected[$paths[$i]] -ine $digests[$i]){
                    throw 'The prepared match inventory differs from the installed assets.'
                }
            }
            [ReflexCore.CS16.OwnerMatchAssets]::Verify($destination,$expected,$cancel)
        }else{
            $required=[ReflexCore.CS16.OwnerMatchAssets]::MeasureBytes($source,$relativePaths,$cancel)
            $drive=[IO.DriveInfo]::new([IO.Path]::GetPathRoot($destination))
            if(!$required -or $drive.AvailableFreeSpace -lt $required+192MB){
                throw 'There is not enough local disk space to prepare the separate Reflex match.'
            }
            Assert-LobbyClientPath $destination
            [void][IO.Directory]::CreateDirectory($destination)
            $directoryCreated=$true
            [ReflexCore.CS16.OwnerMatchAssets]::Copy($source,$destination,$relativePaths,$digests.ToArray(),$cancel)
            Assert-Cs16IntegrationHash $ownership $profile.Record.ownership_sha256
            if(Test-InlineLobbyCancelled){throw 'Match startup cancelled.'}
            [IO.File]::WriteAllText((Get-Cs16IntegrationChild $game 'liblist.gam'),$ownedLiblist,$utf8)
            Write-Cs16OwnerMatchFile (Get-Cs16IntegrationChild $game 'addons/metamod/plugins.ini') $meta
            Write-Cs16OwnerMatchFile (Get-Cs16IntegrationChild $game 'addons/amxmodx/configs/plugins.ini') $plugins
        }
        Assert-Cs16OwnerMatchGeneratedFile (Get-Cs16IntegrationChild $game 'liblist.gam') $ownedLiblist
        Assert-Cs16OwnerMatchGeneratedFile (Get-Cs16IntegrationChild $game 'addons/metamod/plugins.ini') $meta
        Assert-Cs16OwnerMatchGeneratedFile (Get-Cs16IntegrationChild $game 'addons/amxmodx/configs/plugins.ini') $plugins
        $installer=Join-Path $StudioRoot 'tools/Set-CS16OwnerBots.ps1'
        $result=if($existing){
            (& $installer -ServerFolder $destination -Action Verify -PrivateMatchAlias:$privateAlias) | ConvertFrom-Json
        }else{
            (& $installer -ServerFolder $destination -Module $module -RoutesFolder $package -Action Install -ConfirmServerOwner -PrivateMatchAlias:$privateAlias) | ConvertFrom-Json
        }
        if($result.state -cne 'files-verified' -or $result.source -cne $qualified.source){
            throw 'The verified four-actor Reflex package is unavailable in the match profile.'
        }
        Assert-Cs16IntegrationHash $ownership $profile.Record.ownership_sha256
        Assert-Cs16IntegrationHash (Join-Path $profile.Slot 'integration.json') $profile.Record.manifest_sha256
        if(!$existing){
            $seal=[ordered]@{schema='reflexcore.cs16.owner-match-profile.v2'; integration=$profile.Record.ownership_sha256;source=$receipt.SourceSha
                package=$qualified.module_sha256;recipe=$recipes[0];assets=$assetReader
                files=[ReflexCore.CS16.OwnerMatchAssets]::Inventory($destination,$cancel)}
            $sealedText=$seal|ConvertTo-Json -Depth 4 -Compress
            Write-Cs16OwnerMatchFile $sealPath $sealedText
            $script:ownerMatchSealHash=Get-Cs16OwnerMatchSha256 ([Text.Encoding]::UTF8.GetBytes($sealedText))
            $sealed=$true
        }
        Assert-Cs16IntegrationHash $sealPath $script:ownerMatchSealHash
        $reuseRejected=$false
        if(Test-InlineLobbyCancelled){throw 'Match startup cancelled.'}
        $rosterConfig=Get-Cs16IntegrationChild $game 'rc_owner_match_roster.cfg'
        $statusConfig=Get-Cs16IntegrationChild $game 'rc_owner_match_status.cfg'
        Write-Cs16OwnerMatchFile (Get-Cs16IntegrationChild $game 'rc_owner_match.cfg') (($commands -join $newline)+$newline)
        Write-Cs16OwnerMatchFile $rosterConfig ((@(New-Cs16OwnerMatchRosterCommand $sessionId $TCount $CTCount) -join $newline)+$newline)
        Write-Cs16OwnerMatchFile $statusConfig ((@(New-Cs16OwnerMatchStatusCommand $sessionId) -join $newline)+$newline)
        $rosterConfigSha=(Get-FileHash -LiteralPath $rosterConfig).Hash
        $statusConfigSha=(Get-FileHash -LiteralPath $statusConfig).Hash
        $installed=Join-Path $game 'addons/amxmodx/plugins/reflexcore_owner_bots.amxx'
        $exe=Join-Path $destination 'hlds.exe'
        $success=$true
        [pscustomobject]@{directory=$destination;exe=$exe;plugin=$installed;pluginSha=$qualified.module_sha256
            map=$map;mapSha=$mapSha;clientMapCompatible=($clientMap -ceq $map)
            client=$profile.Settings.client_exe;providerSha=$upstream.valve.'steamclient.dll'
            rosterConfig=$rosterConfig;rosterConfigSha=$rosterConfigSha
            statusConfig=$statusConfig;statusConfigSha=$statusConfigSha;reusedProfile=$existing}
    }finally{
        if(!$success){
            if($reuseRejected){
                # Refusal must preserve the unexpected profile exactly as found.
                [IO.File]::Delete($lease)
            }elseif($sealed){
                Remove-Cs16OwnerMatch $Session
            }elseif($directoryCreated){
                # The current lease created this incomplete profile. Retain it
                # on any uncertain cleanup and never admit it as sealed.
                Clear-Cs16OwnerMatchIncomplete $Session
                [IO.File]::Delete($sealPath)
                [IO.File]::Delete($lease)
            }else{
                [IO.File]::Delete($lease)
            }
        }
    }
}

function Clear-Cs16OwnerMatchIncomplete([string]$Session) {
    $Directory=Get-Cs16OwnerMatchPath $Session
    if(![IO.Directory]::Exists($Directory)){return}
    $lease=Join-Path (Split-Path $Directory -Parent) 'session.txt'
    Assert-LobbyClientPath $lease
    if(([IO.File]::ReadAllText($lease)) -cne (Split-Path $Session -Leaf)){
        throw 'The incomplete profile belongs to another Studio session.'
    }
    Assert-Cs16OwnerMatchStopped $Directory
    # PowerShell 5.1 must not traverse a junction installed after staging.
    $pending=[Collections.Generic.Stack[string]]::new()
    $pending.Push($Directory)
    while($pending.Count){
        foreach($entry in [IO.Directory]::EnumerateFileSystemEntries($pending.Pop())){
            $attributes=[IO.File]::GetAttributes($entry)
            if($attributes -band [IO.FileAttributes]::ReparsePoint){
                throw 'A linked file prevents automatic cleanup of the Reflex match profile.'
            }
            if($attributes -band [IO.FileAttributes]::Directory){$pending.Push($entry)}
        }
    }
    Assert-LobbyClientPath $Directory
    [IO.Directory]::Delete($Directory,$true)
}

function Remove-Cs16OwnerMatch([string]$Session) {
    $directory=Get-Cs16OwnerMatchPath $Session
    $lease=Join-Path (Split-Path $directory -Parent) 'session.txt'
    Assert-LobbyClientPath $lease
    if(![IO.File]::Exists($lease)){
        if($script:ownerMatchSealHash){throw 'The private match lease disappeared before cleanup.'}
        return
    }
    if(([IO.File]::ReadAllText($lease)) -cne (Split-Path $Session -Leaf)){
        throw 'The private match still belongs to another Studio session.'
    }
    Assert-Cs16OwnerMatchStopped $directory
    # Pin the receipt to this startup, even if Stop has signalled cancellation.
    $sealPath=Join-Path (Split-Path $directory -Parent) 'sealed.json'
    Assert-Cs16IntegrationHash $sealPath $script:ownerMatchSealHash
    $expected=Get-Cs16OwnerMatchInventory (Read-Cs16IntegrationJson $sealPath 4194304)
    Assert-Cs16IntegrationHash $sealPath $script:ownerMatchSealHash
    $archive=Join-Path $Session 'owner-match-log'
    Assert-LobbyClientPath $archive
    foreach($relative in 'qconsole.log','cstrike/rc_owner_match.cfg','cstrike/rc_owner_match_roster.cfg',
                         'cstrike/rc_owner_match_status.cfg','cstrike/logs','cstrike/addons/amxmodx/logs'){
        $source=Get-Cs16IntegrationChild $directory $relative
        $target=Get-Cs16IntegrationChild $archive $relative
        if(![IO.File]::Exists($source) -and ![IO.Directory]::Exists($source)){continue}
        [void][IO.Directory]::CreateDirectory((Split-Path $target -Parent))
        if([IO.Directory]::Exists($source)){[IO.Directory]::Move($source,$target)}
        else{[IO.File]::Move($source,$target)}
    }
    # Compare the complete tree before removing any asset. Extra files, changed
    # bytes and links leave the profile and its lease available for inspection.
    [ReflexCore.CS16.OwnerMatchAssets]::Verify($directory,$expected,[Func[bool]]{$false})
    Assert-Cs16OwnerMatchStopped $directory
    Assert-LobbyClientPath $lease
    if([IO.File]::ReadAllText($lease) -cne (Split-Path $Session -Leaf)){
        throw 'The private match lease changed during cleanup.'
    }
    Assert-Cs16IntegrationHash $sealPath $script:ownerMatchSealHash
    # Delete only listed files. Non-recursive directory removal also catches
    # a file arriving between verification and retirement.
    $folders=[Collections.Generic.Stack[string]]::new()
    $pending=[Collections.Generic.Stack[string]]::new()
    $pending.Push($directory)
    while($pending.Count){
        $dir=$pending.Pop()
        Assert-LobbyClientPath $dir
        $folders.Push($dir)
        foreach($child in [IO.Directory]::EnumerateDirectories($dir)){$pending.Push($child)}
    }
    foreach($name in $expected.Keys){
        # The inventory is already validated. Recheck the local boundary before unlinking.
        $path=[IO.Path]::GetFullPath([IO.Path]::Combine($directory,$name))
        if(!$path.StartsWith($directory+'\',[StringComparison]::OrdinalIgnoreCase)){
            throw 'Unexpected path during private match cleanup.'
        }
        [IO.File]::Delete($path)
    }
    while($folders.Count){[IO.Directory]::Delete($folders.Pop(),$false)}
    if(Test-Path -LiteralPath $directory -ErrorAction Stop){throw 'The private server copy is still present.'}
    [IO.File]::Delete($sealPath)
    [IO.File]::Delete($lease)
    if((Test-Path -LiteralPath $sealPath -ErrorAction Stop) -or (Test-Path -LiteralPath $lease -ErrorAction Stop)){
        throw 'The private match receipt or lease was not released.'
    }
    $script:ownerMatchSealHash=$null
}


function Get-Cs16OwnerMatchUdpEndpoints([int]$Port) {
    try { Get-NetUDPEndpoint -LocalPort $Port -ErrorAction Stop }
    catch {
        if($_.FullyQualifiedErrorId -cne 'CmdletizationQuery_NotFound_LocalPort,Get-NetUDPEndpoint'){
            throw [InvalidOperationException]::new('Windows could not verify the private Reflex match UDP port.', $_.Exception)
        }
    }
}

function Test-Cs16OwnerMatchUdpOwnership([object[]]$Endpoints,[int]$ServerPid) {
    if(!$Endpoints.Count){return $false}
    foreach($endpoint in $Endpoints){
        if($endpoint.LocalAddress -cne '127.0.0.1' -or $endpoint.OwningProcess -ne $ServerPid){return $false}
    }
    $true
}

function Start-Cs16OwnerMatch([string]$StudioRoot,[string]$Session,[Alias('PerTeam')][int]$TCount,[int]$MatchPort=27164,[int]$CTCount=$TCount) {
    $bind='127.0.0.1'
    if($MatchPort -lt 1024 -or $MatchPort -gt 65533){throw 'Invalid private match port.'}
    if(Get-Cs16OwnerMatchUdpEndpoints $matchPort){throw 'The local match port is already in use.'}
    $match=Initialize-Cs16OwnerMatch $StudioRoot $Session $TCount $CTCount
    $sessionId=Split-Path $Session -Leaf
    $script:logPath=Join-Path $match.directory 'qconsole.log'
    $script:offset=0
    $process=$null
    try {
        if(!('ReflexCore.CS16.OwnerConsole' -as [type])){
            Add-Type -LiteralPath (Join-Path $StudioRoot 'tools/CS16OwnerConsole.cs')
        }
        [ReflexCore.CS16.OwnerConsole]::ReleasePrivateWorkerConsole()
        if(Test-InlineLobbyCancelled){throw 'Match startup cancelled.'}
        $arguments="-console -game cstrike -nomaster -insecure -condebug +ip $bind +sv_lan 1 -port $matchPort +maxplayers 8 +servercfgfile rc_owner_match.cfg +map $($match.map)"
        $priorApp=$env:SteamAppId
        $priorGame=$env:SteamGameId
        try{
            $env:SteamAppId='10'
            $env:SteamGameId='10'
            if($IsolateServer){
                $process=Start-Cs16SandboxServer $match.exe $arguments (Join-Path $match.directory 'cstrike') $match.client $Session $match.providerSha $matchPort $isolationLease -OwnerMatch
            }else{
                $process=Start-Process -FilePath $match.exe -ArgumentList $arguments -WorkingDirectory $match.directory -WindowStyle Hidden -PassThru
            }
        }finally{
            $env:SteamAppId=$priorApp
            $env:SteamGameId=$priorGame
        }
        if(!$process){throw 'The owned Reflex match server could not start.'}
        [void]$process.Handle
        $clock=[Diagnostics.Stopwatch]::StartNew()
        $engineSince=$null
        $readySince=$null
        $ownedEndpoint=$false
        $rosterSubmitted=$false
        $statusSubmitted=$false
        $lastLog=$null
        while($clock.Elapsed.TotalSeconds -lt 40){
            if(Test-InlineLobbyCancelled){throw 'Match startup cancelled.'}
            $recent=Read-LobbyStartupLog $script:logPath $script:offset
            # Only reuse parsing for identical text in this startup. Probe
            # process, dialogs, cancellation and listener ownership every poll.
            if($null -eq $lastLog -or ![string]::Equals($lastLog,$recent,[StringComparison]::Ordinal)){
                $health=Get-LobbyStartupEvidence $recent $sessionId -OwnerMatch
                $observed=Read-Cs16OwnerMatchProgress $recent $sessionId $TCount $match.map $CTCount
                $lastLog=$recent
            }
            Assert-LobbyServerHealthy $process $health -Starting -ClientPath ''
            $endpoints=@(Get-Cs16OwnerMatchUdpEndpoints $matchPort)
            $ownedEndpoint=Test-Cs16OwnerMatchUdpOwnership $endpoints $process.Id
            if($endpoints.Count -and !$ownedEndpoint){
                throw 'The private Reflex match UDP port has a non-loopback or independently owned listener. Retry after the port is free.'
            }
            $bound=$observed.engine_ready -and $ownedEndpoint
            if($bound){
                if($null -eq $engineSince){$engineSince=$clock.Elapsed.TotalSeconds}
                if(!$rosterSubmitted -and $clock.Elapsed.TotalSeconds-$engineSince -ge 1){
                    if($IsolateServer){Assert-Cs16SandboxProvider $process $script:lobbyIsolation.provider}
                    Assert-Cs16IntegrationHash $match.rosterConfig $match.rosterConfigSha
                    if(Test-InlineLobbyCancelled){throw 'Match startup cancelled.'}
                    [ReflexCore.CS16.OwnerConsole]::RunMatchConfig($process,$false)
                    $rosterSubmitted=$true
                }
                if($rosterSubmitted -and !$statusSubmitted -and $observed.round_ready){
                    Assert-Cs16IntegrationHash $match.statusConfig $match.statusConfigSha
                    if(Test-InlineLobbyCancelled){throw 'Match startup cancelled.'}
                    [ReflexCore.CS16.OwnerConsole]::RunMatchConfig($process,$true)
                    $statusSubmitted=$true
                }
            }else{$engineSince=$null}
            if($bound -and $statusSubmitted -and $observed.roster){
                if($null -eq $readySince){$readySince=$clock.Elapsed.TotalSeconds}
                if($clock.Elapsed.TotalSeconds-$readySince -ge 1){
                    Assert-Cs16IntegrationHash $match.plugin $match.pluginSha
                    $teamT=@($observed.roster | Where-Object team -eq 1).Count
                    $teamCT=@($observed.roster | Where-Object team -eq 2).Count
                    $script:lobbyWitness=@{mode='owner-match';plugin_sha256=$match.pluginSha;map_sha256=$match.mapSha
                        server_pid=$process.Id;server_created=$process.StartTime.ToUniversalTime().ToFileTimeUtc()
                        endpoint="$($bind):$matchPort";startup_stage='ready';roster=$observed.roster;reused_profile=$match.reusedProfile
                        roster_t=$teamT;roster_ct=$teamCT;map=$match.map;client_map_compatible=$match.clientMapCompatible}
                    return $process
                }
            }else{$readySince=$null}
            Start-Sleep -Milliseconds 200
        }
        $failure=[InvalidOperationException]::new('HLDS did not confirm the requested Reflex roster and a live round within 40 seconds.')
        # Retain exact startup milestones before the owned profile is removed.
        $failure.Data['OwnerMatchStartup']=[ordered]@{
            map=($recent -match "(?im)-{4,} Mapchange to $($match.map) -{4,}")
            plugin=($recent -match '(?im)^\s*\[\s*\d+\]\s+\d+\s+ReflexCore Owner Bots\s+[^\r\n]+\s+running\s*$')
            config=$recent.Contains("REFLEX_OWNER_CONFIG_$sessionId")
            roster_submitted=$rosterSubmitted
            status_submitted=$statusSubmitted
            routes_refused=$recent.Contains('Owner bots require the prepared Dust II routes.')
            owner_command_unknown=($recent -match '(?im)^Unknown command "?rc_reflex_owner_bots"?\s*$')
            owner_admissions=[regex]::Matches($recent,'(?im)^\[ReflexCore\] The server admitted the owned Reflex bot\.[ \t]*\r?$').Count
            roster_rows=[regex]::Matches($recent,'(?m)^Reflex roster ').Count
            insecure_engine=($recent -match '(?im)^\s*VAC secure mode disabled\.')
            round=($recent -match '(?m)^L [^\r\n]*: World triggered "Round_Start"')
            owned_endpoint=$ownedEndpoint
        }
        throw $failure
    }catch{
        $failure=$_
        try{
            if($process){Stop-LobbyServer $process $matchPort}
            # The worker must confirm the complete box handoff before archiving the profile.
            if(!$script:lobbyIsolation){Remove-Cs16OwnerMatch $Session}
        }catch{
            $cleanup=[InvalidOperationException]::new("$($failure.Exception.Message) Owned HLDS cleanup is unconfirmed.",$_.Exception)
            $cleanup.Data['LobbyCleanupUnconfirmed']=$true
            throw $cleanup
        }finally{if($process){$process.Dispose()}}
        throw $failure
    }
}
