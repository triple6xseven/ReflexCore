#Requires -Version 5.1
# The shared repository/build-output -> installed-path contract. External
# pinned inputs and generated Setup metadata are verified separately.
. (Join-Path $PSScriptRoot 'ReflexCore-GitInventory.ps1')

function Get-ReflexWindowsDependencyPackages([string]$Repository) {
    Push-Location $Repository
    try {
        $json = & cargo metadata --format-version 1 --locked --offline --filter-platform x86_64-pc-windows-msvc
        if($LASTEXITCODE){throw 'Rust dependency inventory failed.'}
        ($json | ConvertFrom-Json).packages
    } finally { Pop-Location }
}

function Get-ReflexWindowsPayloadCopies([string]$Repository,[object[]]$DependencyPackages) {
    $root=[IO.Path]::GetFullPath($Repository)
    $targets=[Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    function Register-Copy([string]$Source,[string]$Relative){
        if(!$targets.Add($Relative)){throw "Conflicting Windows payload destination: $Relative"}
        [pscustomobject]@{Source=$Source;Relative=$Relative}
    }
    foreach($name in (Get-ReflexTrackedPaths $root)){
        $source=Join-Path $root $name
        # Put font data next to the assembly. Keep provenance and notices in
        # ui/Fonts, including a second copy of the catalog, as before.
        if($name -match '^ui/Fonts/([^/]+\.ttf|catalog\.json)$'){
            Register-Copy $source "ui/bin/Release/net48/Fonts/$($Matches[1])"
            if($name -notlike '*catalog.json'){continue}
        }
        if($name -match '^(tools|companion3d|examples|tasks|docs|games|assets|src|ui|packaging|sandbox|browser/chrome|plugins/reflexcore)/' -or
           $name -in @('LICENSE','README.md','CHANGELOG.md','SECURITY.md','Cargo.toml','Cargo.lock','.agents/plugins/marketplace.json')){
            Register-Copy $source $name
        }
    }
    foreach($crate in $DependencyPackages){
        if(!$crate.source){continue}
        $sourceFolder=Split-Path $crate.manifest_path -Parent
        foreach($license in (Get-ChildItem -LiteralPath $sourceFolder -File | Where-Object Name -match '^(LICENSE|LICENCE|COPYING|COPYRIGHT|NOTICE|UNLICENSE)')){
            Register-Copy $license.FullName "runtime/licenses/$($crate.name)-$($crate.version)/$($license.Name)"
        }
    }
    foreach($relative in 'target/release/reflexcore.exe','target/release/reflex-vision-capture.exe',
        'target/release/reflex-strategy-field.exe','target/release/reflex-strategy-contour.exe',
        'target/release/reflex-observer.exe','ui/bin/Release/net48/ReflexCore.Studio.dll'){
        Register-Copy (Join-Path $root $relative) $relative
    }
    foreach($name in 'ReflexCore.StudioHost.exe','ReflexCore.StudioHost.exe.config'){
        Register-Copy (Join-Path $root "tools/bin/Release/net48/$name") "ui/bin/Release/net48/$name"
    }
}

function Copy-ReflexWindowsPayloadFiles([string]$Destination,[object[]]$Copies) {
    foreach($copy in $Copies){
        $target=Join-Path $Destination $copy.Relative
        [void][IO.Directory]::CreateDirectory((Split-Path $target -Parent))
        if(![IO.File]::Exists($copy.Source)){throw "Missing package source for $($copy.Relative)"}
        Copy-Item -LiteralPath $copy.Source -Destination $target -ErrorAction Stop
    }
}

function Get-ReflexWindowsPayloadEvidence([object[]]$Copies) {
    foreach($copy in $Copies){
        if(![IO.File]::Exists($copy.Source)){throw "Missing package source for $($copy.Relative)"}
        [pscustomobject]@{
            Relative=$copy.Relative
            Hash=(Get-FileHash -LiteralPath $copy.Source -Algorithm SHA256 -ErrorAction Stop).Hash
        }
    }
}

function Assert-ReflexWindowsPayloadEvidence([string]$Destination,[object[]]$Evidence,[string[]]$ManagedFiles) {
    if(!$Evidence.Count){throw 'Empty Windows payload evidence.'}
    $managed=$null
    if($PSBoundParameters.ContainsKey('ManagedFiles')){
        $managed=[Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
        foreach($file in $ManagedFiles){[void]$managed.Add($file.Replace('\','/'))}
    }
    foreach($entry in $Evidence){
        if($null -ne $managed -and !$managed.Contains($entry.Relative)){
            throw "Missing managed payload record: $($entry.Relative)"
        }

        $actual=Join-Path $Destination $entry.Relative
        if(![IO.File]::Exists($actual)){throw "Missing payload file: $($entry.Relative)"}
        if((Get-FileHash -LiteralPath $actual -Algorithm SHA256 -ErrorAction Stop).Hash -cne $entry.Hash){
            throw "Payload bytes differ for $($entry.Relative)"
        }
    }
}
