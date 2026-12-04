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
function Resolve-LobbyClient([string]$PrivateRoot,$Configured,[switch]$OwnedProbe){
    $image=$Configured
    if(!$image -and $OwnedProbe){$image=Join-Path $PrivateRoot 'CS16ReplayClient/hl.exe'}
    if(!$image){
        foreach($name in 'cs16-lobby-client.txt','cs16-replay-client.txt'){
            $choice=Join-Path $PrivateRoot $name
            Assert-LobbyClientPath $choice
            if(![IO.File]::Exists($choice)){continue}
            if((Get-Item -LiteralPath $choice).Length -gt 4096){throw 'The saved client selection is too large. Choose the primary hl.exe again.'}
            $image=[IO.File]::ReadAllText($choice).Trim()
            if(!$image){throw 'The saved client selection is empty. Choose the primary hl.exe again.'}
            break
        }
    }
    if(!$image){throw 'Choose the primary CS client in Studio first.'}
    if($image -isnot [string] -or $image.Length -gt 4096 -or $image -notmatch '^[A-Za-z]:[\\/]' -or
        [IO.Path]::GetFileName($image) -ine 'hl.exe'){throw 'Choose an installed Counter-Strike hl.exe using an absolute local path.'}
    Assert-LobbyClientPath $image
    $game=Join-Path ([IO.Path]::GetDirectoryName($image)) 'cstrike/liblist.gam'
    Assert-LobbyClientPath $game
    if(![IO.File]::Exists($image) -or ![IO.File]::Exists($game)){throw 'The selected Counter-Strike installation is unavailable. Choose the primary hl.exe again.'}
    [IO.Path]::GetFullPath($image)
}
