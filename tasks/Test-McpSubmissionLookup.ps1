#Requires -Version 5.1
# Exact C# bridge and inert owned queue files. No worker/Studio or live settings.
$ErrorActionPreference='Stop'
$root=Join-Path ([IO.Path]::GetTempPath()) ('Reflex-submission-lookup-'+[guid]::NewGuid().ToString('N'))
if(Test-Path -LiteralPath $root){throw 'Use a fresh scratch directory'}
[void][IO.Directory]::CreateDirectory($root)
$tag=[guid]::NewGuid().ToString('N')
$marker=Join-Path $root 'fixture.owned'
[IO.File]::WriteAllText($marker,$tag)
$link=Join-Path $root 'linked-parent'
$fileLink=$null
try{
    $target=Join-Path $root 'owned-target'
    [void][IO.Directory]::CreateDirectory($target)
    [void](New-Item -ItemType Junction -Path $link -Target $target -ErrorAction Stop)
    $linkedRoot=Join-Path $link 'runtime'
    $fileLinkRoot=Join-Path $root 'linked-claim-runtime'
    $ledger=Join-Path $fileLinkRoot 'data\private\mcp-submissions'
    [void][IO.Directory]::CreateDirectory($ledger)
    $linkTarget=Join-Path $root 'owned-claim-target'
    [IO.File]::WriteAllText($linkTarget,'inert')
    $candidate=Join-Path $ledger ('1'*32+'.claim')
    try{
        [void](New-Item -ItemType SymbolicLink -Path $candidate -Target $linkTarget -ErrorAction Stop)
        $fileLink=$candidate
    }catch{
        $fileLinkRoot='-'
        'Direct file-link privilege unavailable; linked-ledger ancestor still required.'
    }
    $net=Join-Path $env:SystemRoot 'Microsoft.NET\Framework64\v4.0.30319'
    $tools=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\tools')).ProviderPath
    $exe=Join-Path $root 'McpSubmissionLookupFixture.exe'
    & "$net\csc.exe" /nologo /target:exe "/out:$exe" /reference:System.Web.Extensions.dll (Join-Path $tools 'ReflexCore-Queue.cs') (Join-Path $tools 'ReflexCore-Mcp.cs') (Join-Path $tools 'ReflexCore-McpLab.cs') (Join-Path $tools 'ReflexCore-OracleObservationProtocol.cs') (Join-Path $PSScriptRoot 'McpSubmissionLookupFixture.cs')
    if($LASTEXITCODE){throw 'Submission lookup fixture compilation failed'}
    & $exe $root $linkedRoot $fileLinkRoot
    if($LASTEXITCODE){throw 'Submission lookup fixture failed'}
}finally{
    # Delete verified owned links non-recursively before checking scratch for reparse points.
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
