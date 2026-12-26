#requires -Version 5.1
[CmdletBinding()]
param([switch]$IncludeDetector)
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
$fixtures=Join-Path $PSScriptRoot 'vision'
$parent=Join-Path $env:LOCALAPPDATA 'ReflexCore\testing'
$dir=Join-Path $parent ('rvf-'+[guid]::NewGuid().ToString('N'))
if((Test-Path -LiteralPath $dir) -or [IO.Path]::GetFullPath($dir) -cne $dir){throw 'Invalid fixture directory'}
$previous=@($env:RV_NEXT,$env:RV_TEST,$env:TEMP,$env:TMP)
Write-Host "Owned test root $dir"
[void][IO.Directory]::CreateDirectory($parent)
if((Get-Item $parent).Attributes -band [IO.FileAttributes]::ReparsePoint){throw 'Unexpected link'}
$null=New-Item -ItemType Directory -Path $dir
try{
    $env:TMP=$env:TEMP=$dir
    $tool=Join-Path $dir 'target\release'
    [void][IO.Directory]::CreateDirectory($tool)
    $csc=Join-Path ([System.Runtime.InteropServices.RuntimeEnvironment]::GetRuntimeDirectory()) 'csc.exe'
    & $csc /nologo /target:exe /optimize+ "/out:$tool\reflex-vision-capture.exe" "$fixtures\Packets.cs"
    if($LASTEXITCODE){throw 'Fixture compilation failed'}
    Add-Type -AssemblyName System.Windows.Forms,System.Drawing,System.Web.Extensions,WindowsBase,PresentationCore
    $sources=@("$root\tools\ReflexVision-WindowSession.cs","$root\tools\ReflexVision-PersonSession.cs",
        "$root\ui\VisionFrameDispatch.cs","$root\ui\VisionPreview.cs","$fixtures\Packets.cs","$fixtures\Lifecycle.cs",
        "$root\ui\TextReadRequest.cs","$fixtures\TextReadRequestFixture.cs")
    $windowsBase=[System.Windows.Threading.Dispatcher].Assembly.Location
    $presentation=[System.Windows.Media.Imaging.WriteableBitmap].Assembly.Location
    Add-Type -Path $sources -ReferencedAssemblies 'System.dll','System.Core.dll','System.Drawing.dll','System.Windows.Forms.dll','System.Web.Extensions.dll',$windowsBase,$presentation
    [TextReadRequestFixture]::Run()
    Write-Output 'Verified eight OCR admission, cancellation and deadline fixtures.'
    [Lifecycle]::Run($dir)
    Write-Output 'Verified RVF1 ownership, frame expiry, reset recovery, lost helpers and shared preview delivery.'
    if($IncludeDetector){
        # Exercise the normal interpreter and model-presence checks on a configured PC.
        # The worker is an owned test double. It never loads weights or captures a screen.
        foreach($mode in 'invalid','once','always'){
            $case=Join-Path $dir $mode
            [void][IO.Directory]::CreateDirectory("$case\tools")
            Copy-Item -LiteralPath "$fixtures\Held.py" -Destination "$case\tools\reflexvision_players.py"
            [Lifecycle]::Held($case,$mode)
        }
        Write-Output 'Verified owned process deadlines, one retry, invalid output and retirement.'
    }
}finally{
    $env:RV_NEXT,$env:RV_TEST,$env:TEMP,$env:TMP=$previous
    if((Resolve-Path -LiteralPath $dir).ProviderPath -cne $dir -or (Get-Item $dir).Parent.FullName -cne $parent -or
       (Get-Item $dir).Attributes -band [IO.FileAttributes]::ReparsePoint -or (Get-ChildItem -LiteralPath $dir -Recurse -Force -Attributes ReparsePoint)){
        throw 'Fixture identity changed'
    }
    Remove-Item -LiteralPath $dir -Force -Recurse
    if(Test-Path -LiteralPath $dir){throw 'Fixture cleanup incomplete'}
}
