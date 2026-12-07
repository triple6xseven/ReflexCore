function Assert-LobbyClientPath([string]$Path){
    $part=[IO.Path]::GetFullPath($Path)
    if($part.StartsWith('\\')){throw 'Choose an ordinary local CS installation.'}
    while($part){
        # Inspect the directory entry itself, including links with a missing target.
        # A future output may be absent, but every existing ancestor must be plain.
        try {
            if([IO.File]::GetAttributes($part) -band [IO.FileAttributes]::ReparsePoint){
                throw 'Choose a client installation without linked configuration files or folders.'
            }
        } catch [IO.FileNotFoundException] {
        } catch [IO.DirectoryNotFoundException] {
        }
        $part=[IO.Path]::GetDirectoryName($part)
    }
}
function Resolve-LobbyClient([string]$PrivateRoot,$Configured,[switch]$OwnedProbe,[switch]$Spectator){
    $role=if($Spectator){'spectator'}else{'primary'}
    $image=$Configured
    if(!$image -and $OwnedProbe){$image=Join-Path $PrivateRoot 'CS16ReplayClient/hl.exe'}
    if(!$image){
        $choices=if($Spectator){'cs16-lobby-spectator.txt'}else{'cs16-lobby-client.txt','cs16-replay-client.txt'}
        foreach($name in $choices){
            $choice=Join-Path $PrivateRoot $name
            Assert-LobbyClientPath $choice
            if(![IO.File]::Exists($choice)){continue}
            if((Get-Item -LiteralPath $choice).Length -gt 4096){throw "The saved client selection is too large. Choose the $role hl.exe again."}
            $image=[IO.File]::ReadAllText($choice).Trim()
            if(!$image){throw "The saved client selection is empty. Choose the $role hl.exe again."}
            break
        }
    }
    if(!$image -and $Spectator){return}
    if(!$image){throw 'Choose the primary CS client in Studio first.'}
    if($image -isnot [string] -or $image.Length -gt 4096 -or $image -notmatch '^[A-Za-z]:[\\/]' -or
        [IO.Path]::GetFileName($image) -ine 'hl.exe'){throw 'Choose an installed Counter-Strike hl.exe using an absolute local path.'}
    Assert-LobbyClientPath $image
    $game=Join-Path ([IO.Path]::GetDirectoryName($image)) 'cstrike/liblist.gam'
    Assert-LobbyClientPath $game
    if(![IO.File]::Exists($image) -or ![IO.File]::Exists($game)){throw "The selected Counter-Strike installation is unavailable. Choose the $role hl.exe again."}
    [IO.Path]::GetFullPath($image)
}
function Save-LobbyConfig([string]$Path){
    Assert-LobbyClientPath $Path
    if(![IO.File]::Exists($Path)){return}
    if((Get-Item -LiteralPath $Path).Length -gt 1MB){throw 'The client configuration is too large to back up.'}
    $hash=(Get-FileHash -LiteralPath $Path).Hash
    $backup="$Path.reflex-$hash.bak"
    Assert-LobbyClientPath $backup
    if(![IO.File]::Exists($backup)){[IO.File]::Copy($Path,$backup,$false)}
    if((Get-FileHash -LiteralPath $backup).Hash -cne $hash){throw 'The saved client backup differs. Configuration update stopped.'}
    return $hash
}
function Write-LobbyConfig([string]$Path,[byte[]]$Bytes,[string]$Expected){
    Assert-LobbyClientPath $Path
    $temp=$Path+'.'+[guid]::NewGuid().ToString('N')+'.tmp'
    try{
        [IO.File]::WriteAllBytes($temp,$Bytes)
        $old=if([IO.File]::Exists($Path)){(Get-FileHash -LiteralPath $Path).Hash}else{'absent'}
        if($Expected -and $old -ine $Expected){throw 'Client settings changed during key setup. Retry when the game is idle.'}
        if($old -ceq (Get-FileHash -LiteralPath $temp).Hash){return}
        if($old -ceq 'absent'){[IO.File]::Move($temp,$Path);return}
        if((Save-LobbyConfig $Path) -cne $old){throw 'The client configuration changed during backup.'}
        if((Get-FileHash -LiteralPath $Path).Hash -cne $old){throw 'Client settings changed during key setup. Retry when the game is idle.'}
        [IO.File]::Replace($temp,$Path,[NullString]::Value)
    }finally{if([IO.File]::Exists($temp)){[IO.File]::Delete($temp)}}
}
function Get-LobbyQuickJoinPath([string]$Exe){
    Assert-LobbyClientPath $Exe
    if((Split-Path $Exe -Leaf) -ine 'hl.exe'){throw 'Choose the ordinary Counter-Strike client.'}
    $game=Join-Path (Split-Path $Exe -Parent) 'cstrike'
    $path=Join-Path $game 'reflexcore-join.cfg'
    Assert-LobbyClientPath $path
    return $path
}
function Get-LobbyQuickJoinUnavailable {
    'echo "No ReflexCore Studio server is ready. Open Studio and choose Join Studio server."'
}
function Set-LobbyQuickJoinTarget([string]$Exe,[string]$Endpoint){
    $parts=$Endpoint.Split(':')
    [Net.IPAddress]$address=$null
    [int]$portNumber=0
    if($parts.Length -ne 2 -or ![Net.IPAddress]::TryParse($parts[0],[ref]$address) -or
        $address.AddressFamily -ne [Net.Sockets.AddressFamily]::InterNetwork -or $address.ToString() -cne $parts[0] -or
        $parts[0] -cnotmatch '^(127\.0\.0\.1$|10\.|192\.168\.|172\.(1[6-9]|2[0-9]|3[01])\.)' -or
        $parts[1] -cnotmatch '^[1-9][0-9]{0,4}$' -or ![int]::TryParse($parts[1],[ref]$portNumber) -or $portNumber -gt 65535){
        throw 'Studio does not have a verified local join address.'
    }

    $path=Get-LobbyQuickJoinPath $Exe
    # Native client commands are available before a connection. The server
    # plugins are never involved in dispatching this attempt.
    $content="echo `"ReflexCore Quick Join: $Endpoint`"`r`nsetinfo _rcspec 0`r`nconnect $Endpoint`r`n"
    $bytes=[Text.Encoding]::ASCII.GetBytes($content)
    Write-LobbyConfig $path $bytes
    $sha=[Security.Cryptography.SHA256]::Create()
    try { $expected=[BitConverter]::ToString($sha.ComputeHash($bytes)).Replace('-','') }
    finally { $sha.Dispose() }
    return @{path=$path;digest=$expected}
}
function Clear-LobbyQuickJoinTarget($Target){
    $path=$Target.path
    Assert-LobbyClientPath $path
    if(![IO.File]::Exists($path) -or (Get-Item -LiteralPath $path).Length -gt 1024 -or
        (Get-FileHash -LiteralPath $path).Hash -cne $Target.digest){return}
    Write-LobbyConfig $path ([Text.Encoding]::ASCII.GetBytes((Get-LobbyQuickJoinUnavailable)+"`r`n")) $Target.digest
}
function Set-LobbyKeys([string]$Exe,[string]$AssetsRoot){
    Assert-LobbyClientPath $Exe
    if(!(Test-Path -LiteralPath $Exe -PathType Leaf) -or (Split-Path $Exe -Leaf) -ine 'hl.exe'){throw 'Choose hl.exe from Counter-Strike 1.6.'}
    $game=Join-Path (Split-Path $Exe -Parent) 'cstrike'
    if(!(Test-Path -LiteralPath $game -PathType Container)){throw 'Missing cstrike folder.'}
    $src=Join-Path $AssetsRoot 'reflexcore-lobby.cfg'
    $dest=Join-Path $game 'reflexcore-lobby.cfg'
    [void](Save-LobbyConfig (Join-Path $game 'config.cfg'))
    Write-LobbyConfig $dest ([IO.File]::ReadAllBytes($src))
    # GoldSrc splits +exec arguments at hyphens before its config parser runs.
    # Keep the canonical cfg for existing userconfig and manual callers.
    Write-LobbyConfig (Join-Path $game 'reflexcore_lobby.cfg') ([Text.Encoding]::ASCII.GetBytes("exec reflexcore-lobby.cfg`r`n"))
    $join=Get-LobbyQuickJoinPath $Exe
    if(![IO.File]::Exists($join)){
        Write-LobbyConfig $join ([Text.Encoding]::ASCII.GetBytes((Get-LobbyQuickJoinUnavailable)+"`r`n")) 'absent'
    }
    $cfg=Join-Path $game 'userconfig.cfg'
    Assert-LobbyClientPath $cfg
    [byte[]]$prefix=@()
    $expected='absent'
    if(Test-Path -LiteralPath $cfg){
        if((Get-Item -LiteralPath $cfg).Length -gt 1MB){throw 'The user configuration is too large to update.'}
        $prefix=[IO.File]::ReadAllBytes($cfg)
        $lastCommand=[Text.Encoding]::ASCII.GetString($prefix) -split '\r?\n' |
            Where-Object { $_ -notmatch '^\s*(//|$)' } | Select-Object -Last 1
        if($lastCommand -match '^\s*exec\s+"?reflexcore-lobby\.cfg"?\s*(?://.*)?$'){return}
        $sha=[Security.Cryptography.SHA256]::Create()
        try{$expected=[BitConverter]::ToString($sha.ComputeHash($prefix)).Replace('-','')}finally{$sha.Dispose()}
    }
    $suffix=[Text.Encoding]::ASCII.GetBytes([Environment]::NewLine+'exec reflexcore-lobby.cfg'+[Environment]::NewLine)
    Write-LobbyConfig $cfg ([byte[]]($prefix+$suffix)) $expected
}

# GoldSrc reads these bindings at startup. Saving files for an open client
# does not change the command currently assigned to its physical F9 key.
function Set-LobbyKeysForRunningClient([string]$Exe,[DateTime]$StartedUtc,[string]$AssetsRoot){
    Set-LobbyKeys $Exe $AssetsRoot
    $game=Join-Path ([IO.Path]::GetDirectoryName($Exe)) 'cstrike'
    foreach($name in 'reflexcore-lobby.cfg','userconfig.cfg'){
        if([IO.File]::GetLastWriteTimeUtc((Join-Path $game $name)) -gt $StartedUtc){return $true}
    }
    return $false
}
