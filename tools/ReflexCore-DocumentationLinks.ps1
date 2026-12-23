#Requires -Version 5.1
. (Join-Path $PSScriptRoot 'ReflexCore-GitInventory.ps1')

# Validate Markdown path targets against the spelling Git will publish,
# not just whatever happens to be present in the local working directory.
function Assert-ReflexDocumentationLinks([string]$Root,[string[]]$Files) {
    $known=[Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    [void]$known.Add('') # Link to the repository root.
    foreach($name in $Files){
        $part=$name
        while($known.Add($part)){
            $slash=$part.LastIndexOf('/')
            if($slash -lt 0){break}
            $part=$part.Substring(0,$slash)
        }
    }
    $sep=[IO.Path]::DirectorySeparatorChar
    $base=[IO.Path]::GetFullPath($Root).TrimEnd($sep)
    $prefix=$base+$sep
    foreach($file in $Files){
        if($file -notlike '*.md'){continue}
        $source=Join-Path $base $file
        $parent=[IO.Path]::GetDirectoryName($source)
        foreach($match in [regex]::Matches([IO.File]::ReadAllText($source),'\[[^\]\r\n]*\]\(([^\s)]+)\)')){
            $uri=$match.Groups[1].Value
            if($uri -match '^([a-z]+:|//|#)'){continue}
            $path=[Uri]::UnescapeDataString(($uri -split '#',2)[0])
            if([IO.Path]::IsPathRooted($path)){throw "Broken local link in ${file}: $path"}
            $full=[IO.Path]::GetFullPath([IO.Path]::Combine($parent,$path)).TrimEnd($sep)
            # Worktree existence still matters (e.g. a tracked but deleted file).
            if($full -ceq $base){$key=''}
            elseif($full.StartsWith($prefix,[StringComparison]::Ordinal)){$key=$full.Substring($prefix.Length).Replace($sep,[char]'/')}
            else{throw "Broken local link in ${file}: $path"}
            if(!$known.Contains($key) -or !(Test-Path -LiteralPath $full) -or
               ($path.EndsWith('/') -and ![IO.Directory]::Exists($full))){throw "Broken local link in ${file}: $path"}
        }
    }
}
