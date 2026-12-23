#Requires -Version 5.1
# Synthetic files only, no compilation, Godot, installer or machine state.
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot '../packaging/PayloadArchive.ps1')
Add-Type -AssemblyName System.IO.Compression.FileSystem
$root=Join-Path ([IO.Path]::GetTempPath()) ('reflex-archive-'+[Guid]::NewGuid().ToString('N'))
[void][IO.Directory]::CreateDirectory($root)
try {
    $archives=@()
    $legacy=@()
    for($i=0;$i -lt 2;$i++){
        $src=Join-Path $root "tree$i"
        [void][IO.Directory]::CreateDirectory((Join-Path $src 'empty'))
        [void][IO.Directory]::CreateDirectory((Join-Path $src 'nested'))
        $names=if($i){'nested/b','a'}else{'a','nested/b'}
        foreach($name in $names){
            $file=Join-Path $src $name
            [IO.File]::WriteAllText($file,"content:$name")
            [IO.File]::SetLastWriteTimeUtc($file,[datetime]::new((2010+2*$i),2,3,4,5,6,[DateTimeKind]::Utc))
        }
        $old=Join-Path $root "old$i.zip"
        [IO.Compression.ZipFile]::CreateFromDirectory($src,$old,[IO.Compression.CompressionLevel]::Optimal,$false)
        $legacy+=((Get-FileHash $old).Hash)
        $new=Join-Path $root "new$i.zip"
        New-ReflexPayloadArchive $src $new
        $archives+=((Get-FileHash $new).Hash)
        $zip=[IO.Compression.ZipFile]::OpenRead($new)
        try {
            if(($zip.Entries.FullName -join '|') -cne 'a|empty/|nested/b'){throw 'Incorrect canonical entry set/order.'}
            foreach($entry in $zip.Entries){
                if($entry.LastWriteTime.Year -ne 2000){throw 'Unstable entry timestamp.'}
                if($entry.FullName.EndsWith('/')){continue}
                $reader=[IO.StreamReader]::new($entry.Open())
                try {if($reader.ReadToEnd() -cne "content:$($entry.FullName)"){throw 'Wrong entry content.'}}
                finally {$reader.Dispose()}
            }
        } finally {$zip.Dispose()}
        $refused=$false
        try {New-ReflexPayloadArchive $src $new} catch [IO.IOException] {$refused=$true}
        if(!$refused -or (Get-FileHash $new).Hash -cne $archives[-1]){throw 'An existing archive was replaced.'}
    }
    if($legacy[0] -ceq $legacy[1]){throw 'Fixture failed to exercise original time dependency.'}
    if($archives[0] -cne $archives[1]){throw 'Equivalent payloads produced different archive bytes.'}
    Write-Output "PASS: original ZIP bytes differ; canonical archives match with the same contents, empty directory and no overwrite."
} finally {
    [IO.Directory]::Delete($root,$true)
}
