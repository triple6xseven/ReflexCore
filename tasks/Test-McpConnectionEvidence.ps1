#Requires -Version 5.1
# Exact source bridge and two owned synthetic runtimes; never starts Studio or a worker.
$ErrorActionPreference='Stop'
$root=Join-Path ([IO.Path]::GetTempPath()) ('Reflex-connection-evidence-'+[guid]::NewGuid().ToString('N'))
if(Test-Path -LiteralPath $root){throw 'Use a fresh scratch directory'}
[void][IO.Directory]::CreateDirectory($root)
$tag=[guid]::NewGuid().ToString('N')
$marker=Join-Path $root 'fixture.owned'
[IO.File]::WriteAllText($marker,$tag)
$link=Join-Path $root 'linked-parent'
$fileLink=$null
try{
    # Mandatory junction target and linked-runtime ancestor both remain in scratch.
    $target=Join-Path $root 'owned-target'
    $runtime=Join-Path $target 'runtime'
    [void][IO.Directory]::CreateDirectory((Join-Path $runtime 'data\settings'))
    [IO.File]::WriteAllText((Join-Path $runtime 'data\settings\mcp.enabled'),'on')
    [IO.File]::WriteAllText((Join-Path $runtime 'SOURCE-REVISION.txt'),('c'*40))
    [void](New-Item -ItemType Junction -Path $link -Target $target -ErrorAction Stop)
    $linkedRoot=Join-Path $link 'runtime'
    # File symlink privileges vary on Windows. The mandatory directory junction
    # already tests ancestor rejection; exercise the direct file link if available.
    $linkedStampRoot=Join-Path $root 'linked-stamp-runtime'
    [void][IO.Directory]::CreateDirectory((Join-Path $linkedStampRoot 'data\settings'))
    [IO.File]::WriteAllText((Join-Path $linkedStampRoot 'data\settings\mcp.enabled'),'on')
    $candidate=Join-Path $linkedStampRoot 'SOURCE-REVISION.txt'
    try {
        [void](New-Item -ItemType SymbolicLink -Path $candidate -Target (Join-Path $runtime 'SOURCE-REVISION.txt') -ErrorAction Stop)
        $fileLink=$candidate
    }catch{
        $linkedStampRoot=''
        'Direct file-link privilege unavailable; linked-runtime ancestor still required.'
    }
    $net=Join-Path $env:SystemRoot 'Microsoft.NET\Framework64\v4.0.30319'
    $tools=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\tools')).ProviderPath
    $exe=Join-Path $root 'ConnectionEvidenceFixture.exe'
    & "$net\csc.exe" /nologo /target:exe "/out:$exe" /reference:System.Web.Extensions.dll (Join-Path $tools 'ReflexCore-Queue.cs') (Join-Path $tools 'ReflexCore-Mcp.cs') (Join-Path $tools 'ReflexCore-McpLab.cs') (Join-Path $tools 'ReflexCore-OracleObservationProtocol.cs') (Join-Path $PSScriptRoot 'ConnectionEvidenceFixture.cs')
    if($LASTEXITCODE){throw 'Connection evidence fixture compilation failed'}
    if($linkedStampRoot){& $exe $root $tools $linkedRoot $linkedStampRoot}
    else{& $exe $root $tools $linkedRoot}
    if($LASTEXITCODE){throw 'Connection evidence fixture failed'}
}finally{
    # Remove only verified owned links, non-recursively, before fixture cleanup.
    if($fileLink -and (Test-Path -LiteralPath $fileLink)){
        if(!((Get-Item -LiteralPath $fileLink -Force).Attributes -band [IO.FileAttributes]::ReparsePoint)){throw 'Invalid fixture file link'}
        [IO.File]::Delete($fileLink)
    }
    if(Test-Path -LiteralPath $link){
        if(!((Get-Item -LiteralPath $link -Force).Attributes -band [IO.FileAttributes]::ReparsePoint)){throw 'Invalid fixture directory link'}
        [IO.Directory]::Delete($link,$false)
    }
    $actual=(Resolve-Path -LiteralPath $root).ProviderPath
    if($actual -cne $root -or [IO.File]::ReadAllText($marker) -cne $tag -or
       ((Get-Item -LiteralPath $root).Attributes -band [IO.FileAttributes]::ReparsePoint) -or
       @(Get-ChildItem -LiteralPath $root -Recurse -Force -Attributes ReparsePoint).Count){throw 'Review fixture identity before cleanup'}
    Remove-Item -LiteralPath $actual -Recurse -Force
}
