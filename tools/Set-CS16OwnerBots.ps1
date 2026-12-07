#requires -Version 5.1
param(
    [Parameter(Mandatory)][string]$ServerFolder,
    [ValidateSet('Plan','Install','Verify','Repair','Uninstall','Rollback')][string]$Action='Plan',
    [string]$Module,
    [string]$RoutesFolder,
    [switch]$ConfirmServerOwner,
    [switch]$PrivateMatchAlias
)
$ErrorActionPreference='Stop'
Import-Module (Join-Path $PSHOME 'Modules/Microsoft.PowerShell.Utility/Microsoft.PowerShell.Utility.psd1') -ErrorAction Stop
. (Join-Path $PSScriptRoot 'CS16IntegrationProfile.ps1')

if($ServerFolder -notmatch '^[A-Za-z]:[\\/]' -or $ServerFolder.Substring(2).Contains(':')){
    throw 'Select an existing server folder on a local drive.'
}
$server=[IO.Path]::GetFullPath($ServerFolder).TrimEnd('\')
if($server.Length -le 3){throw 'Select a dedicated folder instead of the drive root.'}
$drive=[IO.DriveInfo]::new([IO.Path]::GetPathRoot($server))
if($drive.DriveType -notin 'Fixed','Removable'){throw 'Run the installer on the computer that stores the selected server files.'}
Assert-LobbyClientPath $server
if(![IO.Directory]::Exists($server)){throw 'Select an existing server folder.'}
if($PrivateMatchAlias){
    $privateRoot=[IO.Path]::GetFullPath((Join-Path $env:LOCALAPPDATA 'ReflexCore/runtime/cs16-lobby/owner-match-profile-v1/server'))
    if($server -ine $privateRoot -or $Action -cnotin 'Install','Verify'){
        throw 'The practice-map package belongs only to the private Studio match profile.'
    }
}
$ownerAction=$Action -in 'Install','Repair','Uninstall','Rollback'
if($ownerAction -and !$ConfirmServerOwner){throw 'Confirm authorization to change this stopped server with -ConfirmServerOwner.'}
if(($Module -or $RoutesFolder) -and $Action -ne 'Install'){throw 'Supply the package only during Install.'}
$parent=Split-Path -Parent $server
if([IO.File]::Exists((Join-Path $parent 'integration.json')) -and [IO.File]::Exists((Join-Path $parent 'ownership.json'))){
    throw 'This is a managed Studio practice server. Select a separate owner-managed server.'
}

$project=Split-Path -Parent $PSScriptRoot
$pins=(Read-Cs16IntegrationJson (Join-Path $project 'packaging/cs16/upstream.json')).owner_bots
if($pins.source -cnotmatch '^[a-f0-9]{40}$' -or $pins.module_sha256 -cnotmatch '^[a-f0-9]{64}$' -or
    @($pins.route_sha256).Count -ne 4 -or @($pins.route_sha256 | Where-Object {$_ -cnotmatch '^[a-f0-9]{64}$'}).Count){
    throw 'The qualified owner-bot package lock is unavailable.'
}

$registration='cstrike/addons/amxmodx/configs/plugins-reflexcore-owner.ini'
$plugin='cstrike/addons/amxmodx/plugins/reflexcore_owner_bots.amxx'
$configs='cstrike/addons/amxmodx/configs'
$journal=Join-Path $server '.reflexcore-owner-bots'
$receipt=Join-Path $journal 'install.json'
$encoding=[Text.UTF8Encoding]::new($false)
$registrationBytes=$encoding.GetBytes("; Managed by ReflexCore owner bots.`r`nreflexcore_owner_bots.amxx`r`n")
$sha=[Security.Cryptography.SHA256]::Create()
try{$registrationHash=[BitConverter]::ToString($sha.ComputeHash($registrationBytes)).Replace('-','')}
finally{$sha.Dispose()}
function Get-FileState([string]$path,[string]$hash){
    Assert-LobbyClientPath $path
    try{$attributes=[IO.File]::GetAttributes($path)}
    catch [IO.FileNotFoundException], [IO.DirectoryNotFoundException]{return 'absent'}
    if(($attributes -band [IO.FileAttributes]::Directory) -or ([IO.FileInfo]::new($path)).Length -gt 8MB){
        return 'changed'
    }
    if((Get-FileHash -LiteralPath $path).Hash -ieq $hash){return 'matching'}
    'changed'
}

function Assert-ServerStopped {
    $image=Join-Path $server 'hlds.exe'
    foreach($process in @(Get-Process hlds -ErrorAction SilentlyContinue)){
        try {
            # An inaccessible HLDS cannot be distinguished from the selected one.
            if(!$process.HasExited -and (!$process.Path -or $process.Path -ieq $image)){
                throw 'Stop the selected dedicated server and keep it stopped during installation.'
            }
        }finally{$process.Dispose()}
    }
}

function Read-LoaderText([string]$path){
    Assert-LobbyClientPath $path
    $file=Get-Item -LiteralPath $path -ErrorAction Stop
    if($file.PSIsContainer -or $file.Length -gt 128KB){throw 'An existing loader configuration is not a supported file.'}
    [IO.File]::ReadAllText($path).Replace('\','/')
}

function Assert-OwnerLoader {
    $liblist=Read-LoaderText (Join-Path $server 'cstrike/liblist.gam')
    $dll=@([regex]::Matches($liblist,'(?im)^[ \t]*gamedll[ \t]+"([^"]+)"'))
    if($dll.Count -ne 1 -or $dll[0].Groups[1].Value -ine 'addons/metamod/dlls/metamod.dll'){
        throw 'Configure the existing Windows Metamod loader in liblist.gam before installing owner bots.'
    }
    $meta=Read-LoaderText (Join-Path $server 'cstrike/addons/metamod/plugins.ini')
    $amxx=@([regex]::Matches($meta,'(?im)^[ \t]*win32[ \t]+(?:"([^"]+amxmodx_mm\.dll)"|(\S*amxmodx_mm\.dll))(?=[ \t\r;#]|$)'))
    $amxxPath=if($amxx.Count -eq 1){$amxx[0].Groups[1].Value+$amxx[0].Groups[2].Value}
    if($amxxPath -ine 'addons/amxmodx/dlls/amxmodx_mm.dll' -or
       $meta -match '(?im)^[ \t]*win32[ \t]+[^\r\n;#]*reflexcore_pilot_mm\.dll(?:[" \t\r;#]|$)'){
        throw 'Register the existing AMX Mod X loader without the local-practice movement adapter.'
    }
    $configRoot=Get-Cs16IntegrationChild $server $configs
    $core=Read-LoaderText (Join-Path $configRoot 'core.ini')
    $custom=@([regex]::Matches($core,'(?im)^[ \t]*(amxx_configsdir|amxx_pluginsdir|amxx_plugins)[ \t]+([^\r\n;#]+)'))
    $standard=@{amxx_configsdir='addons/amxmodx/configs';amxx_pluginsdir='addons/amxmodx/plugins';amxx_plugins='addons/amxmodx/configs/plugins.ini'}
    foreach($setting in $custom){
        if($setting.Groups[2].Value.Trim().Trim('"') -ine $standard[$setting.Groups[1].Value]){
            throw 'The server uses a custom AMX Mod X loader path. Review its configuration before installing owner bots.'
        }
    }
    $lists=@(Get-ChildItem -LiteralPath $configRoot -File -Filter 'plugins*.ini')
    $maps=Join-Path $configRoot 'maps'
    Assert-LobbyClientPath $maps
    if([IO.Directory]::Exists($maps)){$lists+=@(Get-ChildItem -LiteralPath $maps -File -Filter 'plugins*.ini')}
    foreach($list in $lists){
        if($list.FullName -ieq (Join-Path $server $registration)){continue}
        if((Read-LoaderText $list.FullName) -match '(?im)^[ \t]*reflexcore_(?:lobby|owner_bots)\.amxx(?:[ \t\r;#]|$)'){
            throw 'A ReflexCore plugin is already registered elsewhere. Use only one ReflexCore server module.'
        }
    }
}

function Read-OwnerReceipt {
    Assert-LobbyClientPath $journal
    if(![IO.Directory]::Exists($journal)){return}
    $record=Read-Cs16IntegrationJson $receipt 8192
    $identities=@($record.owned)+@($record.shared)
    if($record.schema -cne 'reflexcore.cs16.owner-install.v1' -or $record.server -ine $server -or
       $record.source -cne $package.source -or $identities.Count -ne $files.Count -or
       ($identities | Group-Object | Where-Object Count -ne 1) -or
       ($identities | Where-Object {$_ -cnotin $files.path}) -or
       $record.owned -cnotcontains $plugin -or $record.owned -cnotcontains $registration){
        throw 'The owner-bot recovery receipt does not match this server or package.'
    }
    foreach($file in $files){
        if((Get-FileState (Join-Path $journal $file.backup) $file.hash) -cne 'matching'){
            throw "An owner-bot recovery file changed: $($file.backup)."
        }
    }
    $record
}

function Publish-OwnerFile($file){
    $path=Get-Cs16IntegrationChild $server $file.path
    $state=Get-FileState $path $file.hash
    if($state -ceq 'matching'){return $false}
    if($state -cne 'absent'){throw "An existing file changed: $($file.path)."}
    [void][IO.Directory]::CreateDirectory((Split-Path -Parent $path))
    $temporary=Join-Path (Split-Path -Parent $path) ('.reflexcore-'+[guid]::NewGuid().ToString('N')+'.tmp')
    try {
        [IO.File]::Copy((Join-Path $journal $file.backup),$temporary,$false)
        Assert-Cs16IntegrationHash $temporary $file.hash
        Assert-LobbyClientPath $path
        [IO.File]::Move($temporary,$path)
    } finally {[IO.File]::Delete($temporary)}
    $true
}

function Remove-OwnerFile($file){
    $path=Get-Cs16IntegrationChild $server $file.path
    $state=Get-FileState $path $file.hash
    if($state -ceq 'absent'){return $false}
    if($state -cne 'matching'){throw "An owned file changed: $($file.path)."}
    $retired=Join-Path $journal ('.removed-'+[guid]::NewGuid().ToString('N'))
    Assert-LobbyClientPath $retired
    [IO.File]::Move($path,$retired)
    try {
        if((Get-FileState $retired $file.hash) -cne 'matching'){
            throw "The recorded file changed during removal: $($file.path)."
        }
        [IO.File]::Delete($retired)
    }catch{
        $reason=$_.Exception.Message
        try{
            Assert-LobbyClientPath $retired
            Assert-LobbyClientPath $path
            if([IO.File]::Exists($retired)){[IO.File]::Move($retired,$path)}
        }catch{
            $retained='.reflexcore-owner-bots/'+[IO.Path]::GetFileName($retired)
            $failure=[IO.IOException]::new("$reason Could not restore $($file.path). Recovery file path: $retained.",$_.Exception)
            $failure.Data['Cs16OwnerRecoveryPending']=$true
            throw $failure
        }
        throw
    }
    $true
}

$mutexName=(Get-Cs16IntegrationMutexName $server).Replace('Local\','Global\')+'-OwnerBots'
$mutex=[Threading.Mutex]::new($false,$mutexName)
$locked=$false
try{
    try{$locked=$mutex.WaitOne(0)}catch [Threading.AbandonedMutexException]{$locked=$true}
    if(!$locked){throw 'Another owner-bot operation is already in progress for this server.'}
    # Select a trusted package under the transaction lock. A receipt selects
    # only a known source and all of its archived bytes are still verified.
    $package=$pins
    $four=$pins.four_actor_package
    if($PrivateMatchAlias){
        $four=$pins.private_alias_package
        if(!$four){throw 'The private practice-map package lock is unavailable.'}
    }
    if($four -and ($four.source -cnotmatch '^[a-f0-9]{40}$' -or
       $four.module_sha256 -cnotmatch '^[a-f0-9]{64}$' -or $four.source -ceq $pins.source)){
        throw 'The four-actor owner-bot package lock is invalid.'
    }
    Assert-LobbyClientPath $journal
    if([IO.Directory]::Exists($journal)){
        $recordSource=(Read-Cs16IntegrationJson $receipt 8192).source
        if($four -and $recordSource -ceq $four.source){$package=$four}
    }elseif($four -and $Action -ceq 'Install' -and $Module -and
             (Get-FileState $Module $four.module_sha256) -ceq 'matching'){
        $package=$four
    }
    if($PrivateMatchAlias -and $package.source -cne $four.source){
        throw 'The private match does not own the pinned practice-map package.'
    }
    $files=@([pscustomobject]@{path=$plugin;backup='owner.amxx';hash=$package.module_sha256})
    foreach($index in 0..3){
        $files+=[pscustomobject]@{path="cstrike/addons/reflex-lobby/route$index.txt";backup="route$index.txt";hash=$pins.route_sha256[$index]}
    }
    # Add the activation file last and remove it first.
    $files+=[pscustomobject]@{path=$registration;backup='registration.ini';hash=$registrationHash}
    $record=Read-OwnerReceipt
    $removal=$Action -in 'Uninstall','Rollback'
    if(!$removal){
        $compatibility=& (Join-Path $PSScriptRoot 'Get-CS16ServerPlan.ps1') -ServerFolder $server | ConvertFrom-Json
        if($compatibility.state -cne 'pinned-files-verified'){throw "The selected server is unsupported: $($compatibility.state)."}
        Assert-OwnerLoader
    }
    $before=@(foreach($file in $files){
        [pscustomobject]@{path=$file.path;current=(Get-FileState (Get-Cs16IntegrationChild $server $file.path) $file.hash)
            owned=($record -and $record.owned -ccontains $file.path)}
    })
    if($Action -eq 'Plan'){
        $conflicts=@($before | Where-Object {$_.current -eq 'changed' -or
            ($record -and $record.shared -ccontains $_.path -and $_.current -cne 'matching') -or
            (!$record -and $_.path -cin $plugin,$registration -and $_.current -ne 'absent')})
        [ordered]@{schema='reflexcore.cs16.owner-plan.v1';state=$(if($conflicts.Count){'conflict'}else{'ready-to-review'});
            source=$package.source;targets=$before;preserves_loader_files=$true;runtime_verification='required'} | ConvertTo-Json -Depth 5
        return
    }
    if($Action -eq 'Verify'){
        $state=if(!$record){'unmanaged'}elseif(@($before|Where-Object current -eq 'changed').Count){'conflict'}
            elseif(!@($before|Where-Object current -ne 'matching').Count){'files-verified'}
            elseif(!@($before|Where-Object {$_.owned -and $_.current -ne 'absent'}).Count){'removed'}
            else{'incomplete'}
        [ordered]@{schema='reflexcore.cs16.owner-install-status.v1';state=$state;source=$package.source;targets=$before;runtime_verification='required'} |
            ConvertTo-Json -Depth 5
        return
    }
    Assert-ServerStopped
    if(!$record){
        if($Action -ne 'Install' -or !$Module -or !$RoutesFolder){throw 'No owner-bot receipt exists. Install with the qualified module and routes first.'}
        if(@($before | Where-Object {$_.current -eq 'changed' -or ($_.path -cin $plugin,$registration -and $_.current -ne 'absent')}).Count){
            throw 'The server has conflicting or unowned ReflexCore files. Review the plan before retrying.'
        }
        $owned=@($before | Where-Object current -eq 'absent' | Select-Object -ExpandProperty path)
        $shared=@($before | Where-Object current -eq 'matching' | Select-Object -ExpandProperty path)
        $stage=Join-Path $server ('.reflexcore-owner-stage-'+[guid]::NewGuid().ToString('N'))
        Assert-LobbyClientPath $stage
        [void][IO.Directory]::CreateDirectory($stage)
        try{
            Assert-LobbyClientPath $stage
            $index=0
            foreach($file in $files){
                $to=Join-Path $stage $file.backup
                Assert-LobbyClientPath $to
                if($file.path -ceq $registration){[IO.File]::WriteAllBytes($to,$registrationBytes)}
                else {
                    $from=if($file.path -ceq $plugin){$Module}else{Join-Path $RoutesFolder ("route"+($index++)+".txt")}
                    if((Get-FileState $from $file.hash) -cne 'matching'){throw "The supplied artifact is not qualified: $($file.backup)."}
                    [IO.File]::Copy($from,$to,$false)
                }
                Assert-Cs16IntegrationHash $to $file.hash
            }
            $initial=[ordered]@{schema='reflexcore.cs16.owner-install.v1';server=$server;source=$package.source;owned=$owned;shared=$shared}
            $stageReceipt=Join-Path $stage 'install.json'
            Assert-LobbyClientPath $stageReceipt
            [IO.File]::WriteAllText($stageReceipt,($initial|ConvertTo-Json -Depth 4),$encoding)
            Assert-ServerStopped
            Assert-LobbyClientPath $stage
            Assert-LobbyClientPath $journal
            [IO.Directory]::Move($stage,$journal)
        }finally{
            if([IO.Directory]::Exists($stage)){
                Assert-LobbyClientPath $stage
                foreach($name in @($files.backup)+@('install.json')){
                    $temporary=Join-Path $stage $name
                    Assert-LobbyClientPath $temporary
                    [IO.File]::Delete($temporary)
                }
                [IO.Directory]::Delete($stage,$false)
            }
        }
        $record=Read-OwnerReceipt
    }elseif($Module -or $RoutesFolder){
        throw 'An existing receipt owns this installation. Use Repair to restore its qualified files.'
    }

    foreach($file in $files){
        $state=Get-FileState (Get-Cs16IntegrationChild $server $file.path) $file.hash
        if(($record.owned -ccontains $file.path -and $state -ceq 'changed') -or
           (!$removal -and $record.shared -ccontains $file.path -and $state -cne 'matching')){
            throw "A recorded file changed: $($file.path). Keep it intact and reconcile the server before retrying."
        }
    }
    Assert-ServerStopped
    $targets=@($files | Where-Object {$record.owned -ccontains $_.path})
    if($removal){[array]::Reverse($targets)}
    $applied=[Collections.Generic.List[object]]::new()
    try{
        foreach($file in $targets){
            $changed=if($removal){Remove-OwnerFile $file}else{Publish-OwnerFile $file}
            if($changed){$applied.Add($file)}
        }
        foreach($file in $targets){
            $expected=if($removal){'absent'}else{'matching'}
            if((Get-FileState (Get-Cs16IntegrationChild $server $file.path) $file.hash) -cne $expected){
                throw "The server did not confirm the requested file state: $($file.path)."
            }
        }
    }catch{
        $failure=$_.Exception
        $reason=$failure.Message
        try{
            for($i=$applied.Count-1;$i -ge 0;$i--){
                if($removal){[void](Publish-OwnerFile $applied[$i])}else{[void](Remove-OwnerFile $applied[$i])}
            }
            foreach($file in $files){
                $expected=($before | Where-Object path -ceq $file.path).current
                if((Get-FileState (Get-Cs16IntegrationChild $server $file.path) $file.hash) -cne $expected){
                    throw "Prior file state was not confirmed: $($file.path)."
                }
            }
            if($failure.Data['Cs16OwnerRecoveryPending']){throw $failure}
        }catch{
            if($_.Exception.Message -cne $reason){$reason+=" "+$_.Exception.Message}
            throw "$reason Recovery was incomplete. Keep the receipt and reconcile the selected server before retrying."
        }
        throw "$reason The transaction restored its prior file state."
    }
    [ordered]@{schema='reflexcore.cs16.owner-install-status.v1';state=$(if($removal){'removed'}else{'files-verified'});
        source=$package.source;changed=@($applied | Select-Object -ExpandProperty path);runtime_verification='required'} | ConvertTo-Json -Depth 5
}finally{
    if($locked){$mutex.ReleaseMutex()}
    $mutex.Dispose()
}
