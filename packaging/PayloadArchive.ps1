#Requires -Version 5.1
# One canonical ZIP layout for identical staged input bytes on the same .NET
# compression implementation. This does not make compiler outputs reproducible.
function New-ReflexPayloadArchive([string]$SourceDirectory,[string]$Destination) {
    Add-Type -AssemblyName System.IO.Compression
    $source=[IO.Path]::GetFullPath($SourceDirectory).TrimEnd([IO.Path]::DirectorySeparatorChar)
    $prefix=$source+[IO.Path]::DirectorySeparatorChar
    $dest=[IO.Path]::GetFullPath($Destination)
    if($dest.StartsWith($prefix,[StringComparison]::OrdinalIgnoreCase) -or
       ![IO.Directory]::Exists($source) -or
       ([IO.File]::GetAttributes($source) -band [IO.FileAttributes]::ReparsePoint)){
        throw 'Use an owned, non-linked payload and an archive outside it.'
    }
    $dirs=[Collections.Generic.Stack[string]]::new()
    $names=[Collections.Generic.List[string]]::new()
    $dirs.Push($source)
    while($dirs.Count){
        $dir=$dirs.Pop()
        $children=[IO.Directory]::GetFileSystemEntries($dir)
        if(!$children.Length -and $dir -cne $source){
            $names.Add($dir.Substring($prefix.Length).Replace([IO.Path]::DirectorySeparatorChar,'/')+'/')
        }
        foreach($child in $children){
            $attr=[IO.File]::GetAttributes($child)
            if($attr -band [IO.FileAttributes]::ReparsePoint){throw 'Linked payload entry is not packageable.'}
            if($attr -band [IO.FileAttributes]::Directory){$dirs.Push($child)}
            else{$names.Add($child.Substring($prefix.Length).Replace([IO.Path]::DirectorySeparatorChar,'/'))}
        }
    }
    $names.Sort([StringComparer]::Ordinal)
    $stamp=[DateTimeOffset]::new(2000,1,1,0,0,0,[TimeSpan]::Zero)
    $output=[IO.File]::Open($dest,'CreateNew','Write','None')
    $complete=$false
    try {
        try {
            $archive=[IO.Compression.ZipArchive]::new($output,[IO.Compression.ZipArchiveMode]::Create,$true,[Text.Encoding]::UTF8)
            try {
                foreach($name in $names){
                    $entry=$archive.CreateEntry($name,[IO.Compression.CompressionLevel]::Optimal)
                    $entry.LastWriteTime=$stamp
                    if($name.EndsWith('/')){continue}
                    $inputStream=[IO.File]::Open((Join-Path $source $name),'Open','Read','Read')
                    try {
                        $target=$entry.Open()
                        try {$inputStream.CopyTo($target)} finally {$target.Dispose()}
                    } finally {$inputStream.Dispose()}
                }
            } finally {$archive.Dispose()}
        } finally {$output.Dispose()}
        $complete=$true
    } finally {
        if(!$complete){[IO.File]::Delete($dest)}
    }
}
