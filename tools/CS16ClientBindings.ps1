function Assert-LobbyClientPath([string]$Path){
    $part=[IO.Path]::GetFullPath($Path)
    if($part.StartsWith('\\')){throw 'Choose an ordinary local CS installation.'}
    while($part){
        $entry=Get-Item -LiteralPath $part -Force -ErrorAction SilentlyContinue
        if($entry -and ($entry.Attributes -band [IO.FileAttributes]::ReparsePoint)){
            throw 'Choose a client installation without linked configuration files or folders.'
        }
        $part=[IO.Path]::GetDirectoryName($part)
    }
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
