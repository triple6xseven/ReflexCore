# Only a prepared build may admit the optional GoldSrc movement adapter.
function Get-LobbyMovementAdapter($Build,[string]$Game){
    if(!$Build){return}
    $hasProtocol=$null -ne $Build.PSObject.Properties['pilot_movement_protocol']
    $hasDigest=$null -ne $Build.PSObject.Properties['pilot_movement_sha256']
    if(!$hasProtocol -and !$hasDigest){return}
    if($Build.pilot_protocol -ne 1 -or $Build.pilot_movement_protocol -ne 1 -or
        $Build.pilot_movement_sha256 -isnot [string] -or $Build.pilot_movement_sha256 -notmatch '^[a-f0-9]{64}$'){
        throw 'Invalid host movement adapter in the prepared lobby manifest.'
    }
    $file=Join-Path $Game 'addons/reflex-lobby/reflexcore_pilot_mm.dll'
    $part=[IO.Path]::GetFullPath($file)
    if($part.StartsWith('\\')){throw 'The host movement adapter must be installed locally.'}
    while($part){
        $item=Get-Item -LiteralPath $part -Force -ErrorAction SilentlyContinue
        if($item -and ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)){
            throw 'The host movement adapter must use ordinary files and directories.'
        }
        $part=[IO.Path]::GetDirectoryName($part)
    }
    if(![IO.File]::Exists($file) -or (Get-FileHash -LiteralPath $file).Hash -ine $Build.pilot_movement_sha256){
        throw 'The host movement adapter differs from its prepared build. Restore the matching server package.'
    }
    $stream=[IO.File]::OpenRead($file)
    try{
        $reader=[IO.BinaryReader]::new($stream)
        if($stream.Length -lt 128 -or $reader.ReadUInt16() -ne 0x5a4d){throw 'The host movement adapter must be a Windows x86 DLL.'}
        $stream.Position=0x3c
        $pe=$reader.ReadUInt32()
        if($pe -lt 64 -or $pe -gt $stream.Length-26){throw 'Invalid host movement adapter header.'}
        $stream.Position=$pe
        if($reader.ReadUInt32() -ne 0x4550 -or $reader.ReadUInt16() -ne 0x14c){throw 'The host movement adapter must be a Windows x86 DLL.'}
        $stream.Position=$pe+22
        if(!($reader.ReadUInt16() -band 0x2000) -or $reader.ReadUInt16() -ne 0x10b){throw 'The host movement adapter must be a Windows x86 DLL.'}
    }finally{$stream.Dispose()}
    [pscustomobject]@{Path=$file;Digest=$Build.pilot_movement_sha256.ToLowerInvariant()}
}
