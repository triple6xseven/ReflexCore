#requires -Version 5.1
param(
    [ValidateSet('Inspect','Install','Rollback','Uninstall')][string]$Action='Inspect',
    [Parameter(Mandatory)][string]$Studio,
    [string]$Client,
    [string]$ServerSource,
    [string]$DependencyCache,
    [string]$Destination,
    [switch]$AcquireServer,
    [switch]$AllowCancel,
    [int]$OwnerId,
    [long]$OwnerCreated
)
$ErrorActionPreference='Stop'
Import-Module (Join-Path $PSHOME 'Modules/Microsoft.PowerShell.Utility/Microsoft.PowerShell.Utility.psd1') -ErrorAction Stop
Import-Module (Join-Path $PSHOME 'Modules/Microsoft.PowerShell.Security/Microsoft.PowerShell.Security.psd1') -ErrorAction Stop
. (Join-Path $PSScriptRoot 'CS16IntegrationProfile.ps1')
Add-Type -AssemblyName System.IO.Compression.FileSystem
$utf8=[Text.UTF8Encoding]::new($false)
$cancelFile=Join-Path $PSScriptRoot 'cancel.signal'
$setupOwner=$null
if($OwnerId -or $OwnerCreated){
    try {
        $setupOwner=[Diagnostics.Process]::GetProcessById($OwnerId)
        if($setupOwner.StartTime.ToUniversalTime().ToFileTimeUtc() -ne $OwnerCreated){throw 'Setup owner changed.'}
        [void]$setupOwner.Handle
    } catch {throw 'The installer is no longer running.'}
}

function Assert-SetupRunning {
    if(($setupOwner -and $setupOwner.HasExited) -or ($AllowCancel -and [IO.File]::Exists($cancelFile))){
        throw 'Installation cancelled. Your active integration was preserved.'
    }
}

function Report-SetupProgress([string]$Message) {
    [Console]::WriteLine("progress: $Message")
}

function LocalPath([string]$Path) {
    if($Path -notmatch '^[A-Za-z]:[\\/]'){throw 'Choose an absolute folder on a local drive.'}
    $full=[IO.Path]::GetFullPath($Path).TrimEnd('\')
    if($full.Length -le 3){throw 'Choose a dedicated folder, not a drive root.'}
    Assert-LobbyClientPath $full
    $full
}

function Overlaps([string]$A,[string]$B) {
    $A -ieq $B -or $A.StartsWith($B+'\',[StringComparison]::OrdinalIgnoreCase) -or
        $B.StartsWith($A+'\',[StringComparison]::OrdinalIgnoreCase)
}

function Write-Json([string]$Path,$Value,[string]$Backup) {
    Assert-LobbyClientPath $Path
    [void][IO.Directory]::CreateDirectory((Split-Path $Path -Parent))
    $temp="$Path.$([guid]::NewGuid().ToString('N')).tmp"
    try {
        [IO.File]::WriteAllText($temp,($Value|ConvertTo-Json -Depth 14 -Compress),$utf8)
        if([IO.File]::Exists($Path)){
            if($Backup){[IO.File]::Replace($temp,$Path,$Backup)}
            else{[IO.File]::Replace($temp,$Path,[NullString]::Value)}
        }
        else{[IO.File]::Move($temp,$Path)}
    }finally{if([IO.File]::Exists($temp)){[IO.File]::Delete($temp)}}
}

function Copy-Plain([string]$From,[string]$To) {
    Assert-SetupRunning
    Assert-LobbyClientPath $From
    Assert-LobbyClientPath $To
    [void][IO.Directory]::CreateDirectory((Split-Path $To -Parent))
    [IO.File]::Copy($From,$To,$false)
}

function Install-ServerFile([string]$From,[string]$To) {
    if(!$AcquireServer){Copy-Plain $From $To;return}
    Assert-SetupRunning
    Assert-LobbyClientPath $From
    Assert-LobbyClientPath $To
    [void][IO.Directory]::CreateDirectory((Split-Path $To -Parent))
    # Valve's temporary source and the managed slot are on the same volume.
    [IO.File]::Move($From,$To)
}

function PlainFiles([string]$Path) {
    Assert-LobbyClientPath $Path
    foreach($entry in [IO.Directory]::EnumerateFileSystemEntries($Path)){
        $attributes=[IO.File]::GetAttributes($entry)
        if($attributes -band [IO.FileAttributes]::ReparsePoint){throw 'The game or destination contains a linked file.'}
        if($attributes -band [IO.FileAttributes]::Directory){PlainFiles $entry}else{$entry}
    }
}

function Remove-InstallStage([string]$Path) {
    if(![IO.Directory]::Exists($Path)){return}
    foreach($file in (PlainFiles $Path)){ }
    [IO.Directory]::Delete($Path,$true)
}

function Invoke-SetupProcess([string]$Image,[string]$Arguments,[string]$Folder,[int]$TimeoutSeconds,[switch]$SteamProgress) {
    Assert-SetupRunning
    $start=[Diagnostics.ProcessStartInfo]::new($Image,$Arguments)
    $start.WorkingDirectory=$Folder
    $start.CreateNoWindow=$true
    $start.UseShellExecute=$false
    $start.RedirectStandardOutput=[bool]$SteamProgress
    $worker=[Diagnostics.Process]::Start($start)
    if(!$worker){throw 'Setup could not start the download worker.'}
    try {
        # Keep a process handle until cleanup so its ID cannot be reused.
        [void]$worker.Handle
        $deadline=[DateTime]::UtcNow.AddSeconds($TimeoutSeconds)
        $line=if($SteamProgress){$worker.StandardOutput.ReadLineAsync()}
        $lastProgress=[DateTime]::MinValue
        $drive=[IO.DriveInfo]::new([IO.Path]::GetPathRoot($Folder))
        while(!$worker.HasExited){
            Assert-SetupRunning
            if([DateTime]::UtcNow -ge $deadline){throw 'The download timed out. Check your connection and retry.'}
            if($drive.AvailableFreeSpace -lt 192MB){throw 'The practice drive is running out of space. Free space or choose another drive.'}
            if(!$SteamProgress -or !$line.Wait(200)){if(!$SteamProgress){[void]$worker.WaitForExit(200)};continue}
            $value=$line.Result
            $line=if($null -ne $value){$worker.StandardOutput.ReadLineAsync()}else{$null}
            if($null -eq $line){
                # SteamCMD can close stdout before its final process exit.
                while(!$worker.WaitForExit(200)){
                    Assert-SetupRunning
                    if([DateTime]::UtcNow -ge $deadline){throw 'SteamCMD did not exit. Retry the download.'}
                }
                break
            }
            if(([DateTime]::UtcNow-$lastProgress).TotalSeconds -ge 1 -and $value -match 'progress:\s*(\d{1,3}(?:\.\d+)?)'){
                $lastProgress=[DateTime]::UtcNow
                Report-SetupProgress "Valve server download: $($matches[1])%"
            }
        }
        return $worker.ExitCode
    } finally {
        try {
            if(!$worker.HasExited){
                # SteamCMD launches additional copies of itself while updating.
                if($SteamProgress){
                    & (Join-Path $env:SystemRoot 'System32/taskkill.exe') /PID $worker.Id /T /F | Out-Null
                }
                if(!$worker.HasExited){$worker.Kill()}
                if(!$worker.WaitForExit(8000)){throw 'The download worker did not stop.'}
            }
        } finally {$worker.Dispose()}
    }
}

function Receive-SetupArchive([string]$Url,[string]$File,[string]$Folder,[string]$Name) {
    Report-SetupProgress "Downloading $Name..."
    $curl=Join-Path $env:SystemRoot 'System32/curl.exe'
    $argsLine="--fail --silent --location --proto =https --proto-redir =https --retry 2 --retry-max-time 120 --connect-timeout 15 --max-time 60 --max-filesize 67108864 --output $File $Url"
    if((Invoke-SetupProcess $curl $argsLine $Folder 150) -ne 0){
        throw "Could not download $Name. Check the connection and try again."
    }
    Join-Path $Folder $File
}

function Download-Archive($Dependency,[string]$Directory) {
    if($Dependency.url -cnotmatch '^https://github\.com/(alliedmodders/amxmodx|Bots-United/metamod-p|yapb/yapb)/releases/download/[A-Za-z0-9._/-]+$' -or
        $Dependency.file -notmatch '^[A-Za-z0-9][A-Za-z0-9._-]{1,120}$'){throw 'Invalid upstream dependency.'}
    if($DependencyCache){
        $cached=Get-Cs16IntegrationChild $DependencyCache $Dependency.file
        Assert-Cs16IntegrationHash $cached $Dependency.sha256
        $path=Join-Path $Directory $Dependency.file
        Copy-Plain $cached $path
    }else{
        $path=Receive-SetupArchive $Dependency.url $Dependency.file $Directory $Dependency.name
    }
    Assert-Cs16IntegrationHash $path $Dependency.sha256
    $path
}

function Assert-ValveServer([string]$Source) {
    foreach($check in $payload.valve.PSObject.Properties){
        Assert-Cs16IntegrationHash (Get-Cs16IntegrationChild $Source $check.Name) $check.Value
    }
    Assert-Cs16IntegrationX86 (Join-Path $Source 'hlds.exe')
    Assert-Cs16IntegrationX86 (Join-Path $Source 'cstrike/dlls/mp.dll') -Dll
}

function Get-ValveServer([string]$Acquisition) {
    $steam=Join-Path $Acquisition 'steamcmd'
    $source=Join-Path $Acquisition 'valve-server'
    [void][IO.Directory]::CreateDirectory($steam)
    $archive=Receive-SetupArchive 'https://steamcdn-a.akamaihd.net/client/installer/steamcmd.zip' 'steamcmd.zip' $steam 'Valve SteamCMD'
    Expand-RuntimeZip $archive $steam '^steamcmd\.exe$'
    $exe=Join-Path $steam 'steamcmd.exe'
    Assert-Cs16IntegrationX86 $exe
    $signature=Get-AuthenticodeSignature -LiteralPath $exe
    if($signature.Status -ne 'Valid' -or $signature.SignerCertificate.GetNameInfo('SimpleName',$false) -cnotmatch '^Valve( Corp\.| Corporation)?$'){
        throw 'The downloaded SteamCMD executable does not have a valid Valve signature.'
    }
    $lastFailure=''
    for($attempt=1;$attempt -le 3;$attempt++){
        Report-SetupProgress "Preparing the Valve CS 1.6 server (attempt $attempt of 3)..."
        $command='+force_install_dir ../valve-server +login anonymous +app_set_config 90 mod cstrike +app_update 90 validate +quit'
        $exit=Invoke-SetupProcess $exe $command $steam 900 -SteamProgress
        if($exit -eq 0){
            try{Assert-ValveServer $source;return $source}
            catch{$lastFailure=$_.Exception.Message}
        }else{$lastFailure="SteamCMD exited with code $exit."}
        Assert-SetupRunning
    }
    throw "Valve did not provide the supported CS 1.6 server build. Check the connection and retry, or choose Advanced with a compatible HLDS folder. $lastFailure"
}

function Expand-RuntimeZip([string]$Zip,[string]$Root,[string]$Pattern) {
    $archive=[IO.Compression.ZipFile]::OpenRead($Zip)
    try{
        $seen=[Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
        foreach($entry in $archive.Entries){
            $name=$entry.FullName
            if(!$entry.Name -or $name -cnotmatch $Pattern){continue}
            if($entry.Length -gt 32MB -or !$seen.Add($name) -or (($entry.ExternalAttributes -shr 16) -band 0xF000) -eq 0xA000){
                throw 'An upstream package contains an invalid runtime entry.'
            }
            $file=Get-Cs16IntegrationChild $Root $name
            [void][IO.Directory]::CreateDirectory((Split-Path $file -Parent))
            [IO.Compression.ZipFileExtensions]::ExtractToFile($entry,$file,$false)
        }
    }finally{$archive.Dispose()}
}

function Remove-OwnedSlot([string]$Slot,[string]$Expected) {
    $installed=Join-Path $Slot 'ownership.json'
    Assert-Cs16IntegrationHash $installed $Expected
    $inventory=Read-Cs16IntegrationJson $installed 16777216
    $listed=@($inventory.PSObject.Properties)
    foreach($file in $listed){[void](Get-Cs16IntegrationChild $Slot $file.Name)}
    $left=0
    foreach($file in $listed){
        $path=Get-Cs16IntegrationChild $Slot $file.Name
        if(![IO.File]::Exists($path)){continue}
        if((Get-FileHash -LiteralPath $path).Hash -ieq $file.Value){[IO.File]::Delete($path)}else{$left++}
    }
    # Prune only empty directories derived from inventory. Files created later remain on disk.
    $directories=@($listed | ForEach-Object { Split-Path (Join-Path $Slot $_.Name) -Parent })
    $directories=@(foreach($dir in $directories){
        while($dir.Length -gt $Slot.Length){$dir; $dir=Split-Path $dir -Parent}
    })
    foreach($dir in ($directories | Sort-Object -Unique | Sort-Object Length -Descending)){
        Assert-LobbyClientPath $dir
        if([IO.Directory]::Exists($dir) -and !([IO.Directory]::EnumerateFileSystemEntries($dir)|Select-Object -First 1)){
            [IO.Directory]::Delete($dir,$false)
        }
    }
    [IO.File]::Delete($installed)
    if(!([IO.Directory]::EnumerateFileSystemEntries($Slot)|Select-Object -First 1)){[IO.Directory]::Delete($Slot,$false)}
    [pscustomobject]@{ModifiedFilesRetained=$left;FolderRetained=[IO.Directory]::Exists($Slot)}
}

$Studio=LocalPath $Studio
$studioExe=Join-Path $Studio 'ReflexCore.exe'
if(![IO.File]::Exists($studioExe)){throw 'Choose the ReflexCore installation folder containing ReflexCore.exe.'}
Assert-LobbyClientPath $studioExe
$pointer=Get-Cs16IntegrationPointer $Studio
Assert-LobbyClientPath $pointer
$previousFile=$pointer+'.previous'
Assert-LobbyClientPath $previousFile
$payload=Read-Cs16IntegrationJson (Join-Path $PSScriptRoot 'payload.json')
$versionFile=Join-Path $Studio 'VERSION.txt'
Assert-LobbyClientPath $versionFile
if($Action -eq 'Install'){
    $currentVersion=[IO.File]::ReadAllText($versionFile).Trim()
    $revisionFile=Join-Path $Studio 'SOURCE-REVISION.txt'
    Assert-LobbyClientPath $revisionFile
    if($currentVersion -cne $payload.version -or [IO.File]::ReadAllText($revisionFile).Trim() -cne $payload.revision){
        throw 'Install the matching ReflexCore Windows package first.'
    }
}
if($Action -eq 'Inspect'){
    $profile=Get-Cs16IntegrationProfile $Studio -Verify
    if(!$profile){Write-Output 'Integration is missing.';return}
    Write-Output ("Files verified: {0}; lobby {1}; x86 adapter protocol {2}; Dust II." -f $profile.Manifest.version,
        $profile.Manifest.lobby_version,$profile.Build.pilot_movement_protocol)
    return
}

# Only this Studio root depends on the selected installation record.
$first=$false
$mutex=[Threading.Mutex]::new($true,(Get-Cs16IntegrationMutexName $Studio),[ref]$first)
try {
    if(!$first){throw 'Stop the ReflexCore local server before changing its integration.'}
    Assert-SetupRunning
    $old=if([IO.File]::Exists($pointer)){Read-Cs16IntegrationJson $pointer}
    if($old -and ($old.schema -cne 'reflexcore.cs16.integration-selection.v1' -or
        $old.slot -cnotmatch '^[a-f0-9]{32}$' -or $old.owner -cnotmatch '^[a-f0-9]{32}$')){
        throw 'The existing integration selection is unavailable or not owned by this setup.'
    }
    if($Action -eq 'Rollback'){
        $previous=Read-Cs16IntegrationJson $previousFile
        if(!$old -or $previous.owner -cne $old.owner -or $previous.location -ine $old.location -or
            $previous.slot -cnotmatch '^[a-f0-9]{32}$' -or $previous.slot -ceq $old.slot){throw 'No matching previous integration is available.'}
        $previousSlot=Join-Path (LocalPath $previous.location) $previous.slot
        Assert-Cs16IntegrationHash (Join-Path $previousSlot 'integration.json') $previous.manifest_sha256
        $manifest=Read-Cs16IntegrationJson (Join-Path $previousSlot 'integration.json') 524288
        $revisionFile=Join-Path $Studio 'SOURCE-REVISION.txt'
        Assert-LobbyClientPath $revisionFile
        if($manifest.version -cne ([IO.File]::ReadAllText($versionFile)).Trim() -or
           $manifest.revision -cne ([IO.File]::ReadAllText($revisionFile)).Trim()){
            throw 'Switch to the previous matching Studio build before rolling back its integration.'
        }
        foreach($file in $manifest.critical.PSObject.Properties){
            Assert-Cs16IntegrationHash (Get-Cs16IntegrationChild (Join-Path $previousSlot 'server') $file.Name) $file.Value
        }
        Assert-SetupRunning
        Write-Json $pointer $previous $previousFile
        Write-Output 'Previous verified integration selected.'
        return
    }
    if($Action -eq 'Uninstall'){
        if(!$old){Write-Output 'No integration to remove.';return}
        $base=LocalPath $old.location
        $current=Join-Path $base $old.slot
        Assert-Cs16IntegrationHash (Join-Path $current 'ownership.json') $old.ownership_sha256
        $records=@($old)
        if([IO.File]::Exists($previousFile)){
            $previous=Read-Cs16IntegrationJson $previousFile
            if($previous.owner -cne $old.owner -or $previous.location -ine $base -or
                $previous.slot -cnotmatch '^[a-f0-9]{32}$'){throw 'The previous install record is inconsistent.'}
            if($previous.slot -cne $old.slot){
                Assert-Cs16IntegrationHash (Join-Path (Join-Path $base $previous.slot) 'ownership.json') $previous.ownership_sha256
                $records+=@($previous)
            }
        }
        # The selection goes away before the server files. Studio cannot launch a partially removed server.
        $retired=Join-Path $base ('removed-'+[guid]::NewGuid().ToString('N')+'.json')
        Assert-SetupRunning
        [IO.File]::Move($pointer,$retired)
        if([IO.File]::Exists($previousFile)){[IO.File]::Delete($previousFile)}
        foreach($record in $records){Remove-OwnedSlot (Join-Path $base $record.slot) $record.ownership_sha256 | ConvertTo-Json -Compress}
        Write-Output 'Integration removed. Modified files and game-generated data were preserved.'
        return
    }

    if($AcquireServer -and $ServerSource){throw 'Choose either the automatic download or an existing HLDS source.'}
    if($AcquireServer -and !$Client){throw 'Choose hl.exe from your installed Counter-Strike 1.6 game.'}
    if(!$AcquireServer){$ServerSource=LocalPath $ServerSource}
    $Destination=LocalPath $Destination
    if($DependencyCache){
        $DependencyCache=LocalPath $DependencyCache
        if(Overlaps $Destination $DependencyCache){throw 'Use a separate folder for verified dependencies.'}
    }
    $map='de_dust2'
    if($Client){$Client=LocalPath $Client
        $clientRoot=Split-Path $Client -Parent
        $map=Get-Cs16IntegrationClientMap $Client $payload.build.map_sha256
    }
    if((!$AcquireServer -and (Overlaps $Destination $ServerSource)) -or (Overlaps $Destination $Studio) -or
        ($Client -and (Overlaps $Destination $clientRoot))){
        throw 'Choose a separate managed practice folder outside the game and Studio folders.'
    }
    if($old -and $old.location -ine $Destination){throw 'Use the existing practice folder for repair or uninstall it before moving the integration.'}
    if(!$old -and [IO.Directory]::Exists($Destination) -and
        ([IO.Directory]::EnumerateFileSystemEntries($Destination)|Select-Object -First 1)){
        throw 'Choose a new or empty dedicated practice folder.'
    }
    if(!$AcquireServer){Assert-ValveServer $ServerSource}
    $drive=[IO.DriveInfo]::new([IO.Path]::GetPathRoot($Destination))
    $required=if($AcquireServer){1350MB}else{1050MB}
    if($drive.AvailableFreeSpace -lt $required){
        throw "The practice drive needs at least $([math]::Ceiling($required / 1MB)) MB of free space. Existing rollback copies are kept."
    }
    Assert-SetupRunning

    [void][IO.Directory]::CreateDirectory($Destination)
    $id=[guid]::NewGuid().ToString('N')
    $stage=Join-Path $Destination ('.stage-'+$id)
    $slot=Join-Path $Destination $id
    $server=Join-Path $stage 'server'
    $game=Join-Path $server 'cstrike'
    $downloads=Join-Path $stage 'downloads'
    $acquisition=Join-Path $stage 'valve-acquisition'
    [void][IO.Directory]::CreateDirectory($downloads)
    try{
        if($AcquireServer){$ServerSource=Get-ValveServer $acquisition}
        Report-SetupProgress 'Preparing the managed practice files...'
        foreach($dll in [IO.Directory]::EnumerateFiles($ServerSource,'*.dll')){
            Install-ServerFile $dll (Join-Path $server ([IO.Path]::GetFileName($dll)))
        }
        Install-ServerFile (Join-Path $ServerSource 'hlds.exe') (Join-Path $server 'hlds.exe')
        Install-ServerFile (Join-Path $ServerSource 'hlds_steamgames.vdf') (Join-Path $server 'hlds_steamgames.vdf')
        foreach($sub in 'valve','platform','cstrike'){
            $origin=Join-Path $ServerSource $sub
            foreach($file in (PlainFiles $origin)){
                $relative=$file.Substring($ServerSource.Length+1)
                if($relative -match '^[^\\]+\\(addons|logs|download|downloads|save)\\' -or
                    $relative -match '(?i)\.(exe|bat|cmd|ps1|lnk|url)$'){continue}
                Install-ServerFile $file (Join-Path $server $relative)
            }
        }
        if($AcquireServer){Remove-InstallStage $acquisition}
        foreach($d in $payload.dependencies){
            $archive=Download-Archive $d $downloads
            if($d.id -eq 'metamod'){
                Push-Location -LiteralPath $downloads
                try {
                    # The Windows inbox extractor can narrow non-ASCII command
                    # arguments. Use the already verified archive's ASCII name.
                    & (Join-Path $env:SystemRoot 'System32/tar.exe') -xf $d.file metamod.dll
                    if($LASTEXITCODE){throw 'Could not extract the x86 Metamod runtime.'}
                }finally{Pop-Location}
                Copy-Plain (Join-Path $downloads 'metamod.dll') (Join-Path $game 'addons/metamod/dlls/metamod.dll')
            }elseif($d.id -eq 'yapb'){
                Expand-RuntimeZip $archive $game '^addons/yapb/'
                $cfg=Join-Path $game 'addons/yapb/conf/yapb.cfg'
                [IO.File]::WriteAllText($cfg,([IO.File]::ReadAllText($cfg) -replace '(?m)^yb_quota "9"','yb_quota "0"'),$utf8)
            }elseif($d.id -eq 'amxx-cstrike'){
                # The add-on also contains example configurations. The owned
                # server uses the base configuration and loads these modules.
                Expand-RuntimeZip $archive $game '^addons/amxmodx/modules/(?:cstrike|csx)_amxx\.dll$'
            }else{
                Expand-RuntimeZip $archive $game '^addons/amxmodx/(?:dlls/amxmodx_mm\.dll|modules/(?:fakemeta|fun|hamsandwich|cstrike|csx)_amxx\.dll|data/(?:gamedata|lang)/|configs/(?:core\.ini|modules\.ini))'
            }
        }
        foreach($asset in $payload.assets.PSObject.Properties){
            $source=Get-Cs16IntegrationChild $PSScriptRoot $asset.Name
            Assert-Cs16IntegrationHash $source $asset.Value
            Copy-Plain $source (Get-Cs16IntegrationChild $game $asset.Name)
        }
        [IO.File]::WriteAllText((Join-Path $game 'rc-practice.cfg'),'// Managed ReflexCore practice server.',$utf8)
        foreach($file in (PlainFiles $downloads)){[IO.File]::Delete($file)}
        [IO.Directory]::Delete($downloads,$false)
        Report-SetupProgress 'Verifying the server, map and integration files...'
        foreach($file in $payload.valve.PSObject.Properties){
            Assert-Cs16IntegrationHash (Get-Cs16IntegrationChild $server $file.Name) $file.Value
        }
        foreach($d in $payload.native_modules){
            Assert-Cs16IntegrationX86 (Get-Cs16IntegrationChild $game $d) -Dll
        }
        $critical=[ordered]@{}
        foreach($file in $payload.valve.PSObject.Properties){$critical[$file.Name]=$file.Value}
        foreach($file in $payload.assets.PSObject.Properties){$critical['cstrike/'+$file.Name]=$file.Value}
        foreach($directory in 'addons/amxmodx/data/gamedata','addons/amxmodx/modules','addons/yapb/bin','addons/metamod/dlls','addons/amxmodx/dlls'){
            foreach($file in (PlainFiles (Join-Path $game $directory))){
                $critical[$file.Substring($server.Length+1).Replace('\','/')]=(Get-FileHash -LiteralPath $file).Hash
            }
        }
        $graph='cstrike/addons/yapb/data/graph/de_dust2.graph'
        $critical[$graph]=(Get-FileHash -LiteralPath (Join-Path $server $graph)).Hash
        if($map -ceq 'de_reflex_dust2'){
            $alias="cstrike/maps/$map.bsp"
            $aliasGraph="cstrike/addons/yapb/data/graph/$map.graph"
            Copy-Plain (Join-Path $server 'cstrike/maps/de_dust2.bsp') (Join-Path $server $alias)
            Copy-Plain (Join-Path $server $graph) (Join-Path $server $aliasGraph)
            $critical[$alias]=$payload.build.map_sha256
            $critical[$aliasGraph]=$critical[$graph]
        }
        $manifest=[ordered]@{schema='reflexcore.cs16.integration.v1';version=$payload.version;revision=$payload.revision;
            lobby_version=$payload.lobby_version;dependencies=$payload.dependencies;build=$payload.build;critical=$critical;map=$map}
        Write-Json (Join-Path $stage 'integration.json') $manifest $null
        $inventory=[ordered]@{}
        foreach($file in (PlainFiles $stage)){
            $inventory[$file.Substring($stage.Length+1).Replace('\','/')]=(Get-FileHash -LiteralPath $file).Hash
        }
        Write-Json (Join-Path $stage 'ownership.json') $inventory $null
        $owner=if($old){$old.owner}else{[guid]::NewGuid().ToString('N')}
        $recordedSource=if(!$AcquireServer){$ServerSource}
        $next=[ordered]@{schema='reflexcore.cs16.integration-selection.v1';owner=$owner;location=$Destination;slot=$id;client=$Client;server_source=$recordedSource;
            manifest_sha256=(Get-FileHash -LiteralPath (Join-Path $stage 'integration.json')).Hash;
            ownership_sha256=(Get-FileHash -LiteralPath (Join-Path $stage 'ownership.json')).Hash}
        Assert-SetupRunning
        [IO.Directory]::Move($stage,$slot)
        try {
            Assert-SetupRunning
            Write-Json $pointer $next $previousFile
        } catch {
            # Keep any slot that may already have been published.
            $selected=if([IO.File]::Exists($pointer)){Read-Cs16IntegrationJson $pointer}
            if(!$selected -or $selected.slot -cne $id){Remove-InstallStage $slot}
            throw
        }
        Write-Output 'Integration installed and file identities verified. Start the server from Studio for live verification.'
    }finally{
        Remove-InstallStage $stage
    }
}finally{
    if($first){$mutex.ReleaseMutex()}
    $mutex.Dispose()
    if($setupOwner){$setupOwner.Dispose()}
}
