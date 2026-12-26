# Windows PowerShell 5.1. The installer and the lobby share this readback.
. (Join-Path $PSScriptRoot 'CS16ClientBindings.ps1')

function Read-Cs16IntegrationJson([string]$Path, [long]$Limit=65536) {
    Assert-LobbyClientPath $Path
    $file=Get-Item -LiteralPath $Path -ErrorAction Stop
    if($file.PSIsContainer -or $file.Length -gt $Limit){throw 'Invalid CS 1.6 integration record.'}
    try { Get-Content -LiteralPath $Path -Raw -Encoding UTF8 | ConvertFrom-Json }
    catch [ArgumentException] { throw [IO.InvalidDataException]::new('The integration record contains invalid JSON.') }
}

function Get-Cs16IntegrationPointer([string]$StudioRoot) {
    Join-Path $StudioRoot 'data/settings/cs16-integration.json'
}

function Get-Cs16IntegrationMutexName([string]$StudioRoot) {
    $canonical=[IO.Path]::GetFullPath($StudioRoot).TrimEnd('\').ToUpperInvariant()
    $sha=[Security.Cryptography.SHA256]::Create()
    try {
        $digest=[BitConverter]::ToString($sha.ComputeHash([Text.Encoding]::UTF8.GetBytes($canonical))).Replace('-','')
        'Local\ReflexCoreCS16Setup-'+$digest
    }finally{$sha.Dispose()}
}

function Get-Cs16IntegrationChild([string]$Root,[string]$Relative) {
    if(!$Relative -or $Relative.Length -gt 220 -or $Relative.Contains('\') -or
        @($Relative -split '/' | Where-Object { !$_.Length -or $_.EndsWith('.') -or $_.EndsWith(' ') -or
            $_.IndexOfAny([IO.Path]::GetInvalidFileNameChars()) -ge 0 }).Count){
        throw 'Invalid path in the CS 1.6 package.'
    }
    $path=Join-Path $Root $Relative
    Assert-LobbyClientPath $path
    $path
}

function Assert-Cs16IntegrationHash([string]$Path, [string]$Digest) {
    Assert-LobbyClientPath $Path
    $name=[IO.Path]::GetFileName($Path)
    if($Digest -notmatch '^[a-fA-F0-9]{64}$'){throw "Invalid checksum in the integration record for $name."}
    try {
        $stream=[IO.File]::OpenRead($Path)
    } catch [IO.FileNotFoundException], [IO.DirectoryNotFoundException] {
        throw "Missing integration file: $name. Check the selected server or restore its verified copy."
    }
    try {
        $hash=[Security.Cryptography.SHA256]::Create()
        try{$actual=([BitConverter]::ToString($hash.ComputeHash($stream))).Replace('-','')}
        finally{$hash.Dispose()}
    } finally {$stream.Dispose()}
    if($actual -ine $Digest) {
        $failure=[IO.InvalidDataException]::new("Integration file changed: $name. Restore the verified copy or open Setup to review repair.")
        $failure.Data['Cs16IntegrationState']='changes'
        throw $failure
    }
}

function Assert-Cs16IntegrationX86([string]$Path, [switch]$Dll) {
    Assert-LobbyClientPath $Path
    $stream=[IO.File]::OpenRead($Path)
    try {
        $reader=[IO.BinaryReader]::new($stream)
        if($stream.Length -lt 128 -or $reader.ReadUInt16() -ne 0x5a4d){throw 'The selected file is not a Windows executable.'}
        $stream.Position=0x3c
        $offset=$reader.ReadUInt32()
        if($offset -lt 64 -or $offset -gt $stream.Length-26){throw 'Invalid Windows executable header.'}
        $stream.Position=$offset
        if($reader.ReadUInt32() -ne 0x4550 -or $reader.ReadUInt16() -ne 0x14c){
            throw 'The selected game and modules must be Windows x86.'
        }
        $stream.Position=$offset+22
        $characteristics=$reader.ReadUInt16()
        if([bool]($characteristics -band 0x2000) -ne [bool]$Dll -or $reader.ReadUInt16() -ne 0x10b){
            throw 'The selected game or module has an unsupported executable type.'
        }
    }finally{$stream.Dispose()}
}

function Get-Cs16IntegrationClientMap([string]$Client,[string]$Digest) {
    Assert-Cs16IntegrationX86 $Client
    if([IO.Path]::GetFileName($Client) -ine 'hl.exe'){throw 'Choose the Counter-Strike hl.exe file.'}
    $game=Join-Path (Split-Path $Client -Parent) 'cstrike'
    Assert-Cs16IntegrationX86 (Join-Path $game 'dlls/mp.dll') -Dll
    foreach($name in 'de_dust2','de_reflex_dust2'){
        $path=Get-Cs16IntegrationChild $game "maps/$name.bsp"
        if([IO.File]::Exists($path) -and (Get-FileHash -LiteralPath $path).Hash -ieq $Digest){return $name}
    }
    throw 'This client has neither the supported Dust II map nor the verified ReflexCore practice map.'
}

function Get-Cs16IntegrationProfile([string]$StudioRoot,[switch]$Verify) {
    $pointer=Get-Cs16IntegrationPointer $StudioRoot
    Assert-LobbyClientPath $pointer
    if(![IO.File]::Exists($pointer)){return}
    $record=Read-Cs16IntegrationJson $pointer
    if($record.schema -cne 'reflexcore.cs16.integration-selection.v1' -or $record.slot -cnotmatch '^[a-f0-9]{32}$' -or
        $record.location -notmatch '^[A-Za-z]:[\\/]'){
        throw 'Invalid integration selection. Run CS 1.6 Integration Setup for repair.'
    }
    $slot=Join-Path $record.location $record.slot
    $manifestPath=Join-Path $slot 'integration.json'
    Assert-Cs16IntegrationHash $manifestPath $record.manifest_sha256
    $manifest=Read-Cs16IntegrationJson $manifestPath 524288
    if($manifest.schema -cne 'reflexcore.cs16.integration.v1' -or $manifest.build.schema -cne 'reflexcore.cs16.lobby-build.v1' -or
        $manifest.version -cnotmatch '\A[0-9]+\.[0-9]+\.[0-9]+-(?:alpha|beta)\.[0-9]+-windows\.[0-9]+\z' -or
        $manifest.revision -cnotmatch '^[a-f0-9]{40}$'){
        throw 'Unsupported CS 1.6 integration manifest.'
    }
    $versionPath=Join-Path $StudioRoot 'VERSION.txt'
    $revisionPath=Join-Path $StudioRoot 'SOURCE-REVISION.txt'
    Assert-LobbyClientPath $versionPath
    Assert-LobbyClientPath $revisionPath
    $studioVersion=([IO.File]::ReadAllText($versionPath)).Trim()
    if($manifest.version -cne $studioVersion -or $manifest.revision -cne ([IO.File]::ReadAllText($revisionPath)).Trim()){
        throw 'The selected integration record and Studio build differ. Check the active Studio and its integration selection before repairing or replacing any files.'
    }
    $server=Join-Path $slot 'server'
    $exe=Join-Path $server 'hlds.exe'
    $map=if($manifest.map){$manifest.map}else{'de_dust2'}
    if($map -cnotin 'de_dust2','de_reflex_dust2' -or
        $manifest.critical."cstrike/maps/$map.bsp" -ine $manifest.build.map_sha256){
        throw 'The practice map is not sealed in this integration.'
    }
    if($Verify){
        foreach($file in $manifest.critical.PSObject.Properties){
            Assert-Cs16IntegrationHash (Get-Cs16IntegrationChild $server $file.Name) $file.Value
        }
        Assert-Cs16IntegrationX86 $exe
        Assert-Cs16IntegrationX86 (Join-Path $server 'cstrike/dlls/mp.dll') -Dll
        if($record.client){
            $clientMap=Get-Cs16IntegrationClientMap $record.client $manifest.build.map_sha256
            if($clientMap -cne $map){
                Assert-Cs16IntegrationHash (Get-Cs16IntegrationChild (Split-Path $record.client -Parent) "cstrike/maps/$map.bsp") $manifest.build.map_sha256
            }
        }
    }
    [pscustomobject]@{
        Settings=[pscustomobject]@{server_exe=$exe;client_exe=$record.client;map=$map}
        Build=$manifest.build
        Record=$record
        Manifest=$manifest
        Slot=$slot
    }
}

function Get-LobbyConfiguration([string]$StudioRoot,[switch]$Verify) {
    $profile=Get-Cs16IntegrationProfile $StudioRoot -Verify:$Verify
    if($profile){return $profile}
    # Keep developer-prepared installations usable while public packages use the managed profile.
    $settingsDir=Join-Path $StudioRoot 'data/settings'
    $settingsFile=Join-Path $settingsDir 'cs16-practice.json'
    $buildFile=Join-Path $settingsDir 'cs16-lobby-build.json'
    if(![IO.File]::Exists($settingsFile)){throw 'Install CS 1.6 Integration before starting a local server.'}
    [pscustomobject]@{
        Settings=(Read-Cs16IntegrationJson $settingsFile)
        Build=$(if([IO.File]::Exists($buildFile)){Read-Cs16IntegrationJson $buildFile 8192})
    }
}
